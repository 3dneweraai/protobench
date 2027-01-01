//! The SPI as a master: every edge of the clock, every bit and every flag at
//! its cycle.
//!
//! The programs are written here, instruction by instruction, so that every
//! cycle on the way to what a test looks at can be counted by hand. All of
//! them begin the same way, and the SPI is on at cycle 13.

use protobench_conformance::{Scenario, check};
use protobench_contracts::{Hertz, Input, Ohm, PinId, Span, Time, Volt};
use protobench_core::{Bench, NetId};
use protobench_engine_avr::{Atmega328p, PINS, pb, pd};
use protobench_library::ours;
use protobench_parts::{Button, Load, works};

mod asm;
mod slave;
use asm::*;
use slave::Slave;

const SPIE: u16 = 0x80;
/// `SPE` and `MSTR`: on, and a master.
const ON: u16 = 0x50;
const DORD: u16 = 0x20;
const CPOL: u16 = 0x08;
const CPHA: u16 = 0x04;

const SS: PinId = pb(2);
const MOSI: PinId = pb(3);
const MISO: PinId = pb(4);
const SCK: PinId = pb(5);

/// `SPR1`, `SPR0` and `SPI2X`, and by how much each divides the clock.
const RATES: [(u16, bool, u64); 8] = [
    (0, true, 2),
    (0, false, 4),
    (1, true, 8),
    (1, false, 16),
    (2, true, 32),
    (2, false, 64),
    (3, true, 64),
    (3, false, 128),
];

fn uno(program: &[u16]) -> Atmega328p {
    Atmega328p::new(program, Hertz::new(16_000_000).unwrap(), Volt(5.0)).unwrap()
}

fn cycles(n: u64) -> Time {
    Time::from_ps(n * 62_500)
}

/// What is on the bus with the chip, if anything.
#[derive(Default)]
struct With {
    slave: Option<Slave>,
    /// A button to ground on a pin, and when it is pressed and let go.
    button: Option<(PinId, Vec<Time>)>,
}

/// A chip on a bench, with a net on every pin.
fn bench(program: &[u16]) -> (Bench, Vec<NetId>) {
    wired(program, With::default())
}

fn wired(program: &[u16], with: With) -> (Bench, Vec<NetId>) {
    let mut bench = Bench::new();
    let chip = bench.add(uno(program));
    let nets: Vec<_> = (0..PINS)
        .map(|pin| {
            let net = bench.net(format!("pin {pin}"));
            bench.connect(net, chip, PinId(pin)).unwrap();
            net
        })
        .collect();
    let on = |pin: PinId| nets[usize::from(pin.0)];
    if let Some(slave) = with.slave {
        let slave = bench.add(slave);
        for (pin, of_chip) in [SCK, MOSI, MISO, SS].into_iter().enumerate() {
            let pin = PinId(u16::try_from(pin).unwrap());
            bench.connect(on(of_chip), slave, pin).unwrap();
        }
    }
    if let Some((pin, toggles)) = with.button {
        let button = bench.add(Button::new(toggles));
        bench.connect(on(pin), button, Button::PIN).unwrap();
    }
    (bench, nets)
}

fn volts(bench: &Bench, nets: &[NetId], pin: PinId) -> Option<f64> {
    bench.voltage(nets[usize::from(pin.0)]).map(|v| v.0)
}

fn is_high(bench: &Bench, nets: &[NetId], pin: PinId) -> bool {
    volts(bench, nets, pin).is_some_and(|v| v > 2.5)
}

/// What the program put on port D.
fn port_d(bench: &Bench, nets: &[NetId]) -> u8 {
    (0..8).fold(0, |all, n| all | u8::from(is_high(bench, nets, pd(n))) << n)
}

/// Every value port D takes up to the cycle `until`, looked at cycle by
/// cycle, in order.
fn shown(bench: &mut Bench, nets: &[NetId], until: u64) -> Vec<u8> {
    let mut all = vec![port_d(bench, nets)];
    for cycle in 1..=until {
        if cycles(cycle) <= bench.now() {
            continue;
        }
        bench.run_until(cycles(cycle)).unwrap();
        let now = port_d(bench, nets);
        if all.last() != Some(&now) {
            all.push(now);
        }
    }
    all
}

/// Checks that `pin` changes level at each of these cycles, and at no other
/// up to the last.
fn changes_at(bench: &mut Bench, nets: &[NetId], pin: PinId, at: &[u64]) {
    let mut level = is_high(bench, nets, pin);
    let mut from = bench.now();
    for &cycle in at {
        // Cycle by cycle would take long: twice is enough to tell an edge
        // that came early, and the cycle before it tells one that came late.
        for before in [(cycle - 1).min(cycle / 2), cycle - 1] {
            if cycles(before) > from {
                bench.run_until(cycles(before)).unwrap();
                assert_eq!(is_high(bench, nets, pin), level, "before {cycle}");
            }
        }
        bench.run_until(cycles(cycle)).unwrap();
        level = !level;
        assert_eq!(is_high(bench, nets, pin), level, "at cycle {cycle}");
        from = bench.now();
    }
}

/// Turns the SPI on as a master, by cycle 13. Port D is all outputs, to show
/// what a test wants seen; `ddrb` and `portb` say what its own pins are.
fn master(control: u16, double: bool, ddrb: u16, portb: u16) -> Vec<u16> {
    words![
        ldi(16, 0xff),              // 3 to 4
        out(DDRD, 16),              // to 5
        ldi(16, portb),             // to 6
        out(PORTB, 16),             // to 7
        ldi(16, ddrb),              // to 8
        out(DDRB, 16),              // to 9
        ldi(16, u16::from(double)), // to 10
        out(SPSR, 16),              // to 11
        ldi(16, control),           // to 12
        out(SPCR, 16),              // to 13
    ]
}

/// The usual one: SS, MOSI and SCK are outputs, and SS is high.
fn plain(control: u16, double: bool) -> Vec<u16> {
    master(control, double, 0x2c, 0x04)
}

/// Exactly `n` cycles of nothing.
fn idle(mut n: u64) -> Vec<u16> {
    let mut words = Vec::new();
    // Three cycles a turn: the last `brne` takes one less, which `ldi` took.
    while n >= 3 {
        let turns = (n / 3).min(255);
        words.extend([ldi(19, u16::try_from(turns).unwrap()), dec(19), brne(-2)]);
        n -= 3 * turns;
    }
    words.extend((0..n).map(|_| NOP));
    words
}

/// A program with no interrupts, and where its `main` is.
fn alone(main: &[u16]) -> Vec<u16> {
    program(main, SPI_STC, &[RETI])
}

#[test]
fn the_clock_ticks_at_every_rate() {
    for (rate, double, divided) in RATES {
        let mut main = plain(ON | rate, double);
        main.extend([
            ldi(16, 0x53), // to 14
            out(SPDR, 16), // to 15: the byte starts
            rjmp(-1),
        ]);
        let (mut bench, nets) = bench(&alone(&main));
        // Sixteen edges, half a period of the clock apart.
        let edges: Vec<u64> = (1..=16).map(|n| 15 + n * divided / 2).collect();
        changes_at(&mut bench, &nets, SCK, &edges);
        // And then it rests, low.
        bench.run_until(cycles(15 + 40 * divided)).unwrap();
        assert!(!is_high(&bench, &nets, SCK), "over {divided}");
    }
}

#[test]
fn the_flag_goes_up_a_cycle_after_the_last_edge() {
    for (rate, double, divided) in RATES {
        // The last edge is at 15 + 8 times the divider. `in` reads in the
        // cycle before the one it ends in.
        for (wait, flag) in [(8 * divided, 0x00), (8 * divided + 1, 0x80)] {
            let mut main = plain(ON | rate, double);
            main.extend([ldi(16, 0x53), out(SPDR, 16)]); // to 15
            main.extend(idle(wait)); // to 15 + wait
            main.extend([
                inp(17, SPSR),  // reads at 15 + wait
                out(PORTD, 17), // to 17 + wait
                rjmp(-1),
            ]);
            let (mut bench, nets) = bench(&alone(&main));
            bench.run_until(cycles(20 + wait)).unwrap();
            let double = u8::from(double);
            assert_eq!(port_d(&bench, &nets), flag | double, "over {divided}");
        }
    }
}

#[test]
fn the_byte_that_came_in_can_be_read_from_the_last_edge_that_samples() {
    // MISO has its pull-up, so what comes in is all ones. With the first
    // edge sampling the last sample is at the fifteenth edge, and with the
    // second at the sixteenth.
    for (control, edge) in [(ON, 15), (ON | CPHA, 16)] {
        for (rate, double, divided) in [(0, true, 2), (1, false, 16)] {
            let last = edge * divided / 2;
            for (wait, byte) in [(last - 1, 0x00), (last, 0xff)] {
                let mut main = master(control | rate, double, 0x2c, 0x14);
                main.extend([ldi(16, 0x53), out(SPDR, 16)]); // to 15
                main.extend(idle(wait)); // to 15 + wait
                main.extend([
                    inp(17, SPDR), // reads at 15 + wait
                    out(PORTD, 17),
                    rjmp(-1),
                ]);
                let (mut bench, nets) = bench(&alone(&main));
                bench.run_until(cycles(20 + wait)).unwrap();
                assert_eq!(port_d(&bench, &nets), byte, "{control:#x} over {divided}");
            }
        }
    }
}

/// Sends 0x53 at the clock over 4 and checks when MOSI changes after it
/// went high with the SPI, at 13, and how it rests.
fn mosi_changes(control: u16, at: &[u64], rests_high: bool) {
    let mut main = plain(control, false);
    main.extend([ldi(16, 0x53), out(SPDR, 16), rjmp(-1)]); // the byte starts at 15
    let (mut bench, nets) = bench(&alone(&main));
    let mut all = vec![13];
    all.extend(at);
    changes_at(&mut bench, &nets, MOSI, &all);
    bench.run_until(cycles(200)).unwrap();
    assert_eq!(is_high(&bench, &nets, MOSI), rests_high, "{control:#x}");
}

#[test]
fn bits_go_out_before_the_edge_that_samples_them() {
    // 0, 1, 0, 1, 0, 0, 1, 1: the first is out with the write, at 15, and
    // each of the others at an edge that comes back, 19, 23 and so on. After
    // the last, at 47, the pin rests high.
    mosi_changes(ON, &[15, 19, 23, 27, 31, 39], true);
    // The last bit first: 1, 1, 0, 0, 1, 0, 1, 0, and up again at 47.
    mosi_changes(ON | DORD, &[23, 31, 35, 39, 43, 47], true);
}

#[test]
fn sampling_at_the_second_edge_bits_go_out_at_the_first() {
    // The same bits, each at an edge that leaves: 17, 21 and so on to 45. The
    // pin keeps the last one.
    mosi_changes(ON | CPHA, &[17, 21, 25, 29, 33, 41], true);
    mosi_changes(ON | CPHA | DORD, &[25, 33, 37, 41, 45], false);
}

#[test]
fn the_clock_rests_high_when_asked_to() {
    for control in [ON | CPOL, ON | CPOL | CPHA] {
        let mut main = plain(control, false);
        main.extend([ldi(16, 0x53), out(SPDR, 16), rjmp(-1)]);
        let (mut bench, nets) = bench(&alone(&main));
        // Up with the SPI, at 13, and sixteen edges from 17 to 47.
        let mut edges = vec![13];
        edges.extend((1..=16).map(|n| 15 + 2 * n));
        changes_at(&mut bench, &nets, SCK, &edges);
        bench.run_until(cycles(200)).unwrap();
        assert!(is_high(&bench, &nets, SCK));
    }
}

/// Selects the slave, sends each byte waiting for the flag, and shows on
/// port D what came back.
fn exchange(control: u16, double: bool, bytes: &[u8]) -> Vec<u16> {
    let mut main = plain(control, double);
    main.push(cbi(PORTB, 2));
    for byte in bytes {
        main.extend([
            ldi(16, u16::from(*byte)),
            out(SPDR, 16),
            inp(17, SPSR),
            sbrs(17, 7),
            rjmp(-3),
            inp(17, SPDR),
            out(PORTD, 17),
        ]);
    }
    main.extend([sbi(PORTB, 2), rjmp(-1)]);
    alone(&main)
}

#[test]
fn bytes_go_both_ways_in_every_mode_and_order() {
    let (sent, answers) = ([0x53, 0xa7, 0x1e], [0x8d, 0x31, 0xc6]);
    for mode in [0, CPHA, CPOL, CPOL | CPHA] {
        for order in [0, DORD] {
            for (rate, double, divided) in [(0, true, 2), (0, false, 4), (1, false, 16)] {
                let control = ON | mode | order | rate;
                let (slave, heard) = Slave::answering(control, &answers);
                let with = With {
                    slave: Some(slave),
                    ..With::default()
                };
                let (mut bench, nets) = wired(&exchange(control, double, &sent), with);
                let came = shown(&mut bench, &nets, 100 + 30 * divided);
                let what = format!("{control:#x} over {divided}");
                assert_eq!(came, [&[0][..], &answers].concat(), "{what}");
                assert_eq!(*heard.lock().unwrap(), sent, "{what}");
            }
        }
    }
}

/// One of the eighteen cases measured on a chip, at the clock over two: a
/// read of `SPSR`, then `SPDR` read or written 16, 17 or 18 cycles after the
/// write that started a byte, with a flag up or none. Port D shows `SPSR`
/// before, a cycle after, and 34 cycles after, with 0x3c in between.
fn flags_around(case: usize) -> Vec<u16> {
    let (flags, access) = (case / 6, case % 6);
    let gap = 16 + u64::try_from(access % 3).unwrap();
    let mut main = plain(ON, true);
    main.push(ldi(16, 0));
    match flags {
        // An old flag: a byte that ended and nobody looked.
        0 => {
            main.push(out(SPDR, 16));
            main.extend(idle(17));
            main.extend([out(SPDR, 16), inp(20, SPSR)]);
            main.extend(idle(gap - 2));
        }
        // A byte written over another, 6 cycles into it.
        1 => {
            main.push(out(SPDR, 16));
            main.extend(idle(5));
            main.extend([out(SPDR, 16), inp(20, SPSR)]);
            main.extend(idle(gap - 8));
        }
        _ => {
            main.push(out(SPDR, 16));
            main.extend(idle(6));
            main.push(inp(20, SPSR));
            main.extend(idle(gap - 8));
        }
    }
    main.push(if access < 3 {
        inp(23, SPDR)
    } else {
        out(SPDR, 16)
    });
    main.push(inp(21, SPSR));
    main.extend(idle(32));
    main.push(inp(22, SPSR));
    main.extend([
        ldi(16, 0x3c),
        out(PORTD, 20),
        out(PORTD, 16),
        out(PORTD, 21),
        out(PORTD, 16),
        out(PORTD, 22),
        rjmp(-1),
    ]);
    alone(&main)
}

#[test]
fn flags_go_up_and_down_as_measured_on_a_chip() {
    // From the probe in the Ardens emulator's tests, run on an ATmega32U4:
    // 0x81 is SPIF, 0x41 is WCOL, and bit 0 is SPI2X.
    let measured: [[u8; 3]; 18] = [
        [0x81, 0x01, 0x81],
        [0x81, 0x81, 0x81],
        [0x81, 0x01, 0x01],
        [0x81, 0x41, 0xc1],
        [0x81, 0xc1, 0xc1],
        [0x81, 0x01, 0x81],
        [0x41, 0x01, 0x81],
        [0x41, 0x81, 0x81],
        [0x41, 0x81, 0x81],
        [0x41, 0x41, 0xc1],
        [0x41, 0xc1, 0xc1],
        [0x41, 0x81, 0x81],
        [0x01, 0x01, 0x81],
        [0x01, 0x81, 0x81],
        [0x01, 0x81, 0x81],
        [0x01, 0x41, 0xc1],
        [0x01, 0xc1, 0xc1],
        [0x01, 0x81, 0x81],
    ];
    for (case, [before, after, late]) in measured.into_iter().enumerate() {
        let (mut bench, nets) = bench(&flags_around(case));
        let came = shown(&mut bench, &nets, 150);
        assert_eq!(came, [0, before, 0x3c, after, 0x3c, late], "case {case}");
    }
}

#[test]
fn a_byte_written_over_another_is_lost_and_the_other_goes_on() {
    for (gap, hears) in [
        // Too early: the first byte goes on alone.
        (10, vec![0x53]),
        (16, vec![0x53]),
        // In the very cycle the flag goes up a byte starts, of zeros.
        (17, vec![0x53, 0x00]),
        (18, vec![0x53, 0xa7]),
    ] {
        let mut main = plain(ON, true);
        main.extend([cbi(PORTB, 2), ldi(17, 0xa7), ldi(16, 0x53), out(SPDR, 16)]);
        main.extend(idle(gap - 1));
        main.extend([out(SPDR, 17), rjmp(-1)]);
        let (slave, heard) = Slave::answering(ON, &[0xef, 0x40]);
        let with = With {
            slave: Some(slave),
            ..With::default()
        };
        let (mut bench, _) = wired(&alone(&main), with);
        bench.run_until(cycles(200)).unwrap();
        assert_eq!(*heard.lock().unwrap(), hears, "{gap} cycles apart");
    }
}

/// The SPI with its interrupt, which flips PD7.
fn interrupting(main: &[u16]) -> Vec<u16> {
    program(main, SPI_STC, &[sbi(PIND, 7), RETI])
}

#[test]
fn the_end_of_a_byte_interrupts() {
    let mut main = plain(SPIE | ON, false);
    main.extend([
        SEI,           // to 14
        ldi(16, 0x53), // to 15
        out(SPDR, 16), // to 16: the flag goes up at 49
        rjmp(-1),      // two by two: the one under way then ends at 50
    ]);
    let (mut bench, nets) = bench(&interrupting(&main));
    // 4 cycles to get to the vector, 3 in its `jmp` and 2 in `sbi`.
    changes_at(&mut bench, &nets, pd(7), &[59]);
    // Being served took the flag down: it does not interrupt again.
    bench.run_until(cycles(1_000)).unwrap();
    assert!(is_high(&bench, &nets, pd(7)));
}

#[test]
fn the_end_of_a_byte_wakes_the_chip() {
    let mut main = plain(SPIE | ON, false);
    main.extend([
        ldi(16, 1),    // to 14
        out(SMCR, 16), // to 15: SLEEP may sleep, and lightly
        SEI,           // to 16
        ldi(16, 0x53), // to 17
        out(SPDR, 16), // to 18: the flag goes up at 51
        SLEEP,         // to 19
        rjmp(-2),
    ]);
    let (mut bench, nets) = bench(&interrupting(&main));
    // Asleep, the clock goes on ticking.
    let edges: Vec<u64> = (1..=16).map(|n| 18 + 2 * n).collect();
    changes_at(&mut bench, &nets, SCK, &edges);
    // 8 cycles to wake and get to the vector, 3 in `jmp` and 2 in `sbi`.
    changes_at(&mut bench, &nets, pd(7), &[64]);
}

#[test]
fn miso_is_an_input_whatever_ddrb_says() {
    // PB4 is made an output too, and low.
    let mut main = master(ON, false, 0x3c, 0x04);
    main.extend([ldi(16, 0x53), out(SPDR, 16), rjmp(-1)]);
    let (mut bench, nets) = bench(&alone(&main));
    bench.run_until(cycles(12)).unwrap();
    assert_eq!(volts(&bench, &nets, MISO), Some(0.0));
    // With the SPI on, nothing holds it.
    bench.run_until(cycles(13)).unwrap();
    assert_eq!(volts(&bench, &nets, MISO), None);
    bench.run_until(cycles(100)).unwrap();
    assert_eq!(volts(&bench, &nets, MISO), None);
}

#[test]
fn mosi_and_sck_left_as_inputs_are_not_driven() {
    // Only SS is an output. The byte goes on inside, and the flag comes.
    let mut main = master(ON, false, 0x04, 0x04);
    main.extend([ldi(16, 0x53), out(SPDR, 16)]); // to 15
    main.extend(idle(33));
    main.extend([inp(17, SPSR), out(PORTD, 17), rjmp(-1)]);
    let (mut bench, nets) = bench(&alone(&main));
    for cycle in 1..60 {
        bench.run_until(cycles(cycle)).unwrap();
        assert_eq!(volts(&bench, &nets, MOSI), None, "at {cycle}");
        assert_eq!(volts(&bench, &nets, SCK), None, "at {cycle}");
    }
    assert_eq!(port_d(&bench, &nets), 0x80);
}

#[test]
fn turned_off_it_gives_the_pins_back_to_the_port() {
    // PORTB has PB5 high and PB3 low, the opposite of how the SPI rests.
    let mut main = master(ON, false, 0x2c, 0x24);
    main.extend([
        NOP,           // to 14
        NOP,           // to 15
        ldi(16, 0),    // to 16
        out(SPCR, 16), // to 17
        rjmp(-1),
    ]);
    let (mut bench, nets) = bench(&alone(&main));
    let levels = |bench: &Bench| (is_high(bench, &nets, MOSI), is_high(bench, &nets, SCK));
    bench.run_until(cycles(12)).unwrap();
    assert_eq!(levels(&bench), (false, true));
    bench.run_until(cycles(16)).unwrap();
    assert_eq!(levels(&bench), (true, false));
    bench.run_until(cycles(17)).unwrap();
    assert_eq!(levels(&bench), (false, true));
}

#[test]
fn mosi_is_high_when_timer_2_wants_it_high_too() {
    // Timer 2 flips OC2A, the same pin, every 10 cycles. A byte of zeros
    // takes 512 cycles at the clock over 64.
    let both = |control: u16| {
        let mut main = plain(control, false);
        main.extend(words![
            ldi(16, 9),
            sts(OCR2A, 16),
            ldi(16, 0x42), // flips at each match, and starts over
            sts(TCCR2A, 16),
            ldi(16, 1),
            sts(TCCR2B, 16),
            ldi(16, 0),
            out(SPDR, 16), // to 27
            rjmp(-1),
        ]);
        bench(&alone(&main))
    };
    let (mut with, nets) = both(ON | 2);
    // The same program with the SPI off: the pin is the timer's alone.
    let (mut without, others) = both(2);
    let (mut highs, mut lows) = (0, 0);
    for cycle in 28..=530 {
        with.run_until(cycles(cycle)).unwrap();
        without.run_until(cycles(cycle)).unwrap();
        let timer = is_high(&without, &others, MOSI);
        assert_eq!(is_high(&with, &nets, MOSI), timer, "at {cycle}");
        highs += u32::from(timer);
        lows += u32::from(!timer);
    }
    assert!(highs > 200 && lows > 200);
    // Between bytes the SPI holds it high, whatever the timer does.
    for cycle in 545..600 {
        with.run_until(cycles(cycle)).unwrap();
        assert!(is_high(&with, &nets, MOSI), "at {cycle}");
    }
}

/// SS is an input with its pull-up and a button to ground, pressed at cycle
/// 1000. Port D shows `SPCR`, or `SPSR`, over and over.
fn fallen(control: u16, shows: u16, starts: bool) -> (Bench, Vec<NetId>) {
    let mut main = master(control, false, 0x28, 0x04);
    if starts {
        main.extend([ldi(16, 0), out(SPDR, 16)]);
    }
    main.extend([inp(17, shows), out(PORTD, 17), rjmp(-3)]);
    let with = With {
        button: Some((SS, vec![cycles(1_000)])),
        ..With::default()
    };
    wired(&alone(&main), with)
}

#[test]
fn ss_as_an_input_held_high_leaves_it_a_master() {
    let (mut bench, nets) = fallen(ON, SPCR, true);
    let edges: Vec<u64> = (1..=16).map(|n| 15 + 2 * n).collect();
    changes_at(&mut bench, &nets, SCK, &edges);
    bench.run_until(cycles(999)).unwrap();
    assert_eq!(port_d(&bench, &nets), 0x50);
}

#[test]
fn ss_pulled_low_takes_it_out_of_master_mode() {
    let (mut bench, nets) = fallen(ON, SPCR, false);
    bench.run_until(cycles(1_000)).unwrap();
    assert_eq!(port_d(&bench, &nets), 0x50);
    assert_eq!(volts(&bench, &nets, MOSI), Some(5.0));
    assert_eq!(volts(&bench, &nets, SCK), Some(0.0));
    // In the next cycle it lets go of its pins.
    bench.run_until(cycles(1_001)).unwrap();
    assert_eq!(volts(&bench, &nets, MOSI), None);
    assert_eq!(volts(&bench, &nets, SCK), None);
    // MSTR is down, and stays so.
    bench.run_until(cycles(1_010)).unwrap();
    assert_eq!(port_d(&bench, &nets), 0x40);
    // The flag is up for it.
    let (mut bench, nets) = fallen(ON, SPSR, false);
    bench.run_until(cycles(1_000)).unwrap();
    assert_eq!(port_d(&bench, &nets), 0x00);
    bench.run_until(cycles(1_010)).unwrap();
    assert_eq!(port_d(&bench, &nets), 0x80);
}

#[test]
fn ss_pulled_low_stops_a_byte_on_its_way() {
    // At the clock over 128 the byte would go on to cycle 1039.
    let (mut bench, nets) = fallen(ON | 3, SPSR, true);
    let edges: Vec<u64> = (1..=15).map(|n| 15 + 64 * n).collect();
    changes_at(&mut bench, &nets, SCK, &edges);
    bench.run_until(cycles(1_000)).unwrap();
    assert_eq!(port_d(&bench, &nets), 0x00);
    bench.run_until(cycles(1_010)).unwrap();
    assert_eq!(port_d(&bench, &nets), 0x80);
    bench.run_until(cycles(3_000)).unwrap();
    assert_eq!(volts(&bench, &nets, SCK), None);
}

#[test]
fn ss_pulled_low_interrupts() {
    let mut main = master(SPIE | ON, false, 0x28, 0x04);
    main.extend([
        SEI,      // to 14
        rjmp(-1), // two by two: one ends at 1000, as the button goes down
    ]);
    let with = With {
        button: Some((SS, vec![cycles(1_000)])),
        ..With::default()
    };
    let (mut bench, nets) = wired(&interrupting(&main), with);
    // 4 cycles to get to the vector, 3 in its `jmp` and 2 in `sbi`.
    changes_at(&mut bench, &nets, pd(7), &[1_009]);
}

#[test]
fn as_a_slave_it_stops_the_run() {
    let fell = "the SPI as a slave, which it became when SS was an input and low";
    // SS is an input nothing holds, which reads low: it gives way as soon as
    // it is turned on, and a byte written then waits for a master.
    let mut main = master(ON, false, 0x28, 0x00);
    main.extend([ldi(16, 0x53), out(SPDR, 16), rjmp(-1)]);
    let (mut bench, _) = bench(&alone(&main));
    let error = bench.run_until(cycles(100)).unwrap_err().to_string();
    let at = "written to SPDR at 0x4e, by the instruction at 0x007e";
    assert_eq!(error, format!("atmega328p: not simulated: {fell}, {at}"));

    // Given way with MISO an output, it would answer on it.
    let (mut bench, _) = wired(
        &alone(&[master(ON, false, 0x38, 0x04), vec![rjmp(-1)]].concat()),
        With {
            button: Some((SS, vec![cycles(1_000)])),
            ..With::default()
        },
    );
    let error = bench.run_until(cycles(2_000)).unwrap_err().to_string();
    assert_eq!(error, format!("atmega328p: not simulated: {fell}"));
}

#[test]
fn what_is_not_simulated_stops_the_run() {
    // Each says what it was, the register it was written to, and where.
    let at = "by the instruction at 0x007e";
    for (register, value, what, name) in [
        (0x20 + SPCR, 0x40, "the SPI as a slave", "SPCR at 0x4c"),
        (0x20 + SPCR, 0xc0, "the SPI as a slave", "SPCR at 0x4c"),
        (PRR, 0x04, "the SPI turned off to save power", "PRR at 0x64"),
    ] {
        let mut main = master(0, false, 0x2c, 0x04);
        main.extend(words![ldi(16, value), sts(register, 16), rjmp(-1)]);
        let (mut bench, _) = bench(&alone(&main));
        let error = bench.run_until(cycles(100)).unwrap_err().to_string();
        let told = format!("{what}, written to {name}, {at}");
        assert_eq!(error, format!("atmega328p: not simulated: {told}"));
    }
    // The clock, the mode or the order changed with a byte on its way.
    let again = "the SPI set up again in the middle of a byte";
    for (register, value) in [(SPCR, ON | 1), (SPCR, ON | CPHA), (SPCR, 0), (SPSR, 1)] {
        let mut main = plain(ON, false);
        main.extend([
            ldi(17, value),
            ldi(16, 0x53),
            out(SPDR, 16),
            out(register, 17),
            rjmp(-1),
        ]);
        let (mut bench, _) = bench(&alone(&main));
        let error = bench.run_until(cycles(100)).unwrap_err().to_string();
        let name = if register == SPCR {
            "SPCR at 0x4c"
        } else {
            "SPSR at 0x4d"
        };
        let at = format!("written to {name}, by the instruction at 0x0082");
        assert_eq!(error, format!("atmega328p: not simulated: {again}, {at}"));
    }
    // The interrupt alone may be turned on or off then.
    let mut main = plain(ON, false);
    main.extend([
        ldi(17, SPIE | ON),
        ldi(16, 0x53),
        out(SPDR, 16),
        out(SPCR, 17),
        rjmp(-1),
    ]);
    let (mut bench, _) = bench(&alone(&main));
    bench.run_until(cycles(100)).unwrap();
}

#[test]
fn the_avr_conforms_with_the_spi() {
    // Byte after byte from the interrupt, asleep in between, with MISO going
    // up and down under it and SS pulled low at the end: however the run is
    // cut, it is the same run.
    let mut main = master(SPIE | ON | 1, false, 0x28, 0x04);
    main.extend([
        ldi(16, 1),
        out(SMCR, 16),
        SEI,
        ldi(16, 0x53),
        out(SPDR, 16),
        SLEEP,
        rjmp(-2),
    ]);
    // What came in goes to port D and back out, while it is still a master.
    let handler = [
        inp(17, SPDR),
        out(PORTD, 17),
        inp(18, SPCR),
        sbrs(18, 4),
        RETI,
        out(SPDR, 17),
        RETI,
    ];
    let words = program(&main, SPI_STC, &handler);
    let pin = |us: u64, pin, volts| {
        let voltage = Some(Volt(volts));
        (Time::from_ps(us * 1_000_000), Input::Pin { pin, voltage })
    };
    let scenario = Scenario {
        length: Span::from_us(900),
        inputs: vec![
            pin(0, SS, 5.0),
            pin(13, MISO, 5.0),
            pin(41, MISO, 0.0),
            pin(97, MISO, 5.0),
            pin(210, MISO, 0.0),
            pin(333, MISO, 5.0),
            pin(600, SS, 0.0),
            pin(700, SS, 5.0),
        ],
    };
    check(|| Box::new(uno(&words)), &scenario).unwrap();
}

#[test]
fn a_shift_register_on_the_bus_takes_the_bytes() {
    // MOSI to DS, SCK to SHCP and SS to STCP, which shows the byte as it
    // goes up; Q7S comes back on MISO.
    let (mut bench, nets) = bench(&exchange(ON, false, &[0xa6, 0x3d]));
    let on = |pin: PinId| nets[usize::from(pin.0)];
    let register = ours().iter().find(|part| part.id == "shift_register");
    let register = register.unwrap();
    let leg = |name: &str| {
        let leg = register.legs.iter().position(|leg| leg.name == name);
        PinId(u16::try_from(leg.unwrap()).unwrap())
    };
    let code = works(register, &[]).unwrap().unwrap();
    let chip = bench.add_boxed(code.engine().unwrap());
    for (pin, to) in [
        (leg("DS"), MOSI),
        (leg("SHCP"), SCK),
        (leg("STCP"), SS),
        (leg("Q7S"), MISO),
    ] {
        bench.connect(on(to), chip, pin).unwrap();
    }
    let outputs: Vec<NetId> = (0..8).map(|n| bench.net(format!("Q{n}"))).collect();
    for (pin, net) in (0..8).map(|n| leg(&format!("Q{n}"))).zip(&outputs) {
        bench.connect(*net, chip, pin).unwrap();
    }
    for (name, volts, pins) in [
        ("5 V", 5.0, &[leg("VCC"), leg("MR")][..]),
        ("ground", 0.0, &[leg("GND"), leg("OE")][..]),
    ] {
        let net = bench.net(name);
        let rail = bench.add(Load::new(Volt(volts), Ohm(0.1)));
        bench.connect(net, rail, Load::PIN).unwrap();
        for pin in pins {
            bench.connect(net, chip, *pin).unwrap();
        }
    }
    let shows = |bench: &Bench| {
        outputs.iter().enumerate().fold(0, |all, (n, net)| {
            all | u8::from(bench.voltage(*net).is_some_and(|v| v.0 > 2.5)) << n
        })
    };
    // The first byte starts at 17. Its flag goes up at 50 and the loop,
    // which looks every 4 cycles, sees it at 53: the second starts at 60,
    // and the same again. SS goes up at 103, and the outputs 20 ns after.
    let came = shown(&mut bench, &nets, 102);
    assert_eq!(shows(&bench), 0x00);
    bench.run_until(cycles(103)).unwrap();
    assert_eq!(shows(&bench), 0x00);
    bench.run_until(cycles(103) + Span::from_ns(20)).unwrap();
    // Two bytes went through the eight stages: the second is what is left.
    assert_eq!(shows(&bench), 0x3d);
    // And the first came back while the second went out.
    assert_eq!(came, [0x00, 0xa6]);
}
