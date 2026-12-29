//! The two-wire interface, I²C, on its two pins: every edge of SDA and SCL at
//! its cycle, the status after each step, and what stops the run.
//!
//! The datasheet gives the period of SCL and the order of things; where each
//! edge falls inside a period is this engine's own model, which its module
//! tells. These tests hold it to that. The programs are written here,
//! instruction by instruction, so that every cycle can be counted by hand,
//! and the other devices of the bus are buttons to ground, pressed and let go
//! at cycles counted the same way.

use protobench_conformance::{Scenario, check};
use protobench_contracts::{Capability, Engine, Hertz, Input, PinId, Time, Volt};
use protobench_core::{Bench, NetId};
use protobench_engine_avr::{Atmega328p, PINS, pb, pc, pd};
use protobench_parts::Button;

mod asm;
use asm::*;

const SDA: PinId = pc(4);
const SCL: PinId = pc(5);

// What goes into TWCR: the flag written down with TWEN, alone or with
// TWSTA, TWSTO or TWEA.
const GO: u16 = 0x84;
const START: u16 = 0xa4;
const STOP: u16 = 0x94;
const ACK: u16 = 0xc4;

fn uno(program: &[u16]) -> Atmega328p {
    Atmega328p::new(program, Hertz::new(16_000_000).unwrap(), Volt(5.0)).unwrap()
}

fn cycles(n: u64) -> Time {
    Time::from_ps(n * 62_500)
}

/// A chip on a bench, with a net on every pin, and buttons to ground on some:
/// each is pressed at the first of its cycles, let go at the second, and so
/// on.
fn bus(program: &[u16], others: &[(PinId, &[u64])]) -> (Bench, Vec<NetId>) {
    let mut bench = Bench::new();
    let chip = bench.add(uno(program));
    let nets: Vec<_> = (0..PINS)
        .map(|pin| {
            let net = bench.net(format!("pin {pin}"));
            bench.connect(net, chip, PinId(pin)).unwrap();
            net
        })
        .collect();
    for (pin, toggles) in others {
        let toggles = toggles.iter().map(|at| cycles(*at)).collect();
        let button = bench.add(Button::new(toggles));
        bench
            .connect(nets[usize::from(pin.0)], button, Button::PIN)
            .unwrap();
    }
    (bench, nets)
}

fn is_high(bench: &Bench, nets: &[NetId], pin: PinId) -> bool {
    bench
        .voltage(nets[usize::from(pin.0)])
        .is_some_and(|v| v.0 > 2.5)
}

/// What a whole port shows at the cycle `at`.
fn shown(bench: &mut Bench, nets: &[NetId], port: fn(u16) -> PinId, at: u64) -> u8 {
    bench.run_until(cycles(at)).unwrap();
    (0..8)
        .map(|n| u8::from(is_high(bench, nets, port(n))) << n)
        .sum()
}

const FALLS: &str = "falls";
const RISES: &str = "rises";

/// Every change of level on SDA and SCL from now to the cycle `to`: the
/// cycle, the wire and which way it went.
fn wave(bench: &mut Bench, nets: &[NetId], to: u64) -> Vec<(u64, &'static str, &'static str)> {
    let wires = [(SDA, "SDA"), (SCL, "SCL")];
    let mut last = wires.map(|(pin, _)| is_high(bench, nets, pin));
    let mut seen = Vec::new();
    for cycle in bench.now().as_ps() / 62_500 + 1..=to {
        bench.run_until(cycles(cycle)).unwrap();
        for (was, (pin, name)) in last.iter_mut().zip(wires) {
            let level = is_high(bench, nets, pin);
            if level != *was {
                seen.push((cycle, name, if level { RISES } else { FALLS }));
            }
            *was = level;
        }
    }
    seen
}

/// A wave to compare with: what SDA does, and `clocks` whole clocks of SCL,
/// the first going up at `first` and each half taking `half` cycles.
fn expected(
    sda: &[(u64, &'static str)],
    first: u64,
    half: u64,
    clocks: u64,
) -> Vec<(u64, &'static str, &'static str)> {
    let mut wave: Vec<_> = sda.iter().map(|(at, way)| (*at, "SDA", *way)).collect();
    for n in 0..clocks {
        wave.push((first + 2 * n * half, "SCL", RISES));
        wave.push((first + (2 * n + 1) * half, "SCL", FALLS));
    }
    wave.sort_by_key(|(at, ..)| *at);
    wave
}

/// Ports B and D as outputs, the pull-ups of the two wires, half a period of
/// SCL of 8 + 2 cycles, and a START.
fn begin() -> Vec<u16> {
    words![
        ldi(16, 0xff),  // 3 to 4
        out(DDRD, 16),  // to 5
        out(DDRB, 16),  // to 6
        ldi(16, 0x30),  // to 7
        out(PORTC, 16), // to 8: both wires go up
        ldi(16, 2),     // to 9
        sts(TWBR, 16),  // to 11
        ldi(16, START), // to 12
        sts(TWCR, 16),  // to 14: the START
    ]
}

/// Waits for the flag, shows the status on port D and the data on port B, and
/// answers: `data` into TWDR, if any, and `control` into TWCR.
///
/// After a write to TWCR at the cycle `w` that raises the flag at `f`, the
/// loop reads TWCR at `w` + 1, + 6 and so on, five cycles a turn. From the
/// read that finds the flag, the status is on port D 6 cycles later, the data
/// on port B 9 later, and TWCR is written 15 later with `data`, 12 without.
fn then(data: Option<u16>, control: u16) -> Vec<u16> {
    let mut block = words![
        lds(17, TWCR),  // 2 cycles, and it reads in the first
        sbrs(17, 7),    // 1, or 2 as it skips
        rjmp(-4),       // 2
        lds(18, TWSR),  // 2
        out(PORTD, 18), // 1
        lds(19, TWDR),  // 2
        out(PORTB, 19), // 1
    ];
    if let Some(data) = data {
        block.extend(words![ldi(16, data), sts(TWDR, 16)]); // 1 and 2
    }
    block.extend(words![ldi(16, control), sts(TWCR, 16)]); // 1 and 2
    block
}

/// A program with nothing in its interrupt vectors.
fn polled(parts: &[Vec<u16>]) -> Vec<u16> {
    let mut main = parts.concat();
    main.push(rjmp(-1));
    program(&main, TWI, &[RETI])
}

#[test]
fn the_chip_says_it_speaks_i2c() {
    let chip = uno(&polled(&[]));
    assert!(chip.descriptor().capabilities.contains(&Capability::I2c));
}

#[test]
fn a_write_is_on_the_two_wires_cycle_by_cycle() {
    // The START is written at 14 and raises the flag at 24. The loop reads
    // TWCR at 15, 20 and 25: the address is written at 40. Its flag goes up
    // nine clocks later, at 220, and is read at 221: the data is written at
    // 236. That one is read at 417, and the STOP is written at 429.
    let main = [
        begin(),
        then(Some(0x4e), GO), // the device at 0x27, to write to
        then(Some(0xa5), GO),
        then(None, STOP),
        // What TWCR and TWSR say, over and over.
        words![
            lds(18, TWCR),
            out(PORTD, 18),
            lds(19, TWSR),
            out(PORTB, 19),
            rjmp(-7)
        ],
    ];
    // The device holds SDA down through the ninth clock of each byte: from
    // after the eighth has fallen, at 200 and at 396, until after the ninth
    // has, at 220 and at 416.
    let (mut bench, nets) = bus(&polled(&main), &[(SDA, &[202, 222, 398, 418])]);

    // The pull-ups first, then SDA falls with SCL up, and SCL half a period
    // later.
    let start = [
        (8, "SDA", RISES),
        (8, "SCL", RISES),
        (14, "SDA", FALLS),
        (24, "SCL", FALLS),
    ];
    assert_eq!(wave(&mut bench, &nets, 39), start);
    assert_eq!(shown(&mut bench, &nets, pd, 30), 0x08, "before 31");
    assert_eq!(shown(&mut bench, &nets, pd, 31), 0x08);

    // 0100 1110, highest bit first. SDA moves in the middle of the low half
    // of the clock, 5 cycles after SCL fell, and only where a bit differs
    // from the one before. In the ninth clock the chip lets go of SDA, at
    // 205, and the device, which holds it, lets go at 222.
    let address = [
        (65, RISES),
        (85, FALLS),
        (125, RISES),
        (185, FALLS),
        (222, RISES),
    ];
    assert_eq!(wave(&mut bench, &nets, 235), expected(&address, 50, 10, 9));
    // The flag went up at 220, with the status of an address acknowledged.
    assert_eq!(shown(&mut bench, &nets, pd, 235), 0x18);

    // 1010 0101. The device pulls SDA down at 398, for the ninth clock.
    let data = [
        (261, FALLS),
        (281, RISES),
        (301, FALLS),
        (341, RISES),
        (361, FALLS),
        (381, RISES),
        (398, FALLS),
        (418, RISES),
    ];
    assert_eq!(wave(&mut bench, &nets, 428), expected(&data, 246, 10, 9));
    assert_eq!(shown(&mut bench, &nets, pd, 428), 0x28);

    // The STOP: SDA down in the low half, SCL up, and SDA up after it.
    let stop = [
        (434, "SDA", FALLS),
        (439, "SCL", RISES),
        (449, "SDA", RISES),
    ];
    assert_eq!(wave(&mut bench, &nets, 600), stop);
    // TWSTO was up until it was done, and the status says nothing since the
    // flag went down.
    assert_eq!(shown(&mut bench, &nets, pd, 600), 0x04);
    assert_eq!(shown(&mut bench, &nets, pb, 600), 0xf8);
}

#[test]
fn twsto_stays_up_until_the_stop_is_done() {
    let main = [
        begin(),
        then(None, STOP),       // written at 37: SDA is let go at 57
        vec![NOP; 14],          // to 51
        lds(18, TWCR).to_vec(), // read at 52
        vec![out(PORTD, 18)],   // to 54
        vec![NOP; 2],           // to 56
        lds(18, TWCR).to_vec(), // read at 57: not yet
        vec![out(PORTB, 18)],   // to 59
        lds(18, TWCR).to_vec(), // read at 60
        vec![out(PORTD, 18)],   // to 62
    ];
    let (mut bench, nets) = bus(&polled(&main), &[]);
    let stop = [
        (14, "SDA", FALLS),
        (24, "SCL", FALLS),
        (47, "SCL", RISES),
        (57, "SDA", RISES),
    ];
    bench.run_until(cycles(10)).unwrap();
    assert_eq!(wave(&mut bench, &nets, 58), stop);
    assert_eq!(shown(&mut bench, &nets, pd, 58), 0x14);
    assert_eq!(shown(&mut bench, &nets, pb, 59), 0x14);
    assert_eq!(shown(&mut bench, &nets, pd, 62), 0x04);
}

#[test]
fn with_nobody_there_the_ninth_bit_stays_up() {
    let main = [
        begin(),
        then(Some(0x4e), GO),
        then(Some(0xa5), GO),
        then(None, STOP),
    ];
    let (mut bench, nets) = bus(&polled(&main), &[]);
    bench.run_until(cycles(200)).unwrap();
    // The chip lets go of SDA for the ninth clock, and nothing holds it.
    assert_eq!(
        wave(&mut bench, &nets, 225),
        expected(&[(205, RISES)], 210, 10, 1)
    );
    assert_eq!(shown(&mut bench, &nets, pd, 226), 0x08);
    assert_eq!(shown(&mut bench, &nets, pd, 227), 0x20);
    assert_eq!(shown(&mut bench, &nets, pd, 422), 0x20);
    assert_eq!(shown(&mut bench, &nets, pd, 423), 0x30);
    // The register kept the byte it sent.
    assert_eq!(shown(&mut bench, &nets, pb, 426), 0xa5);
}

#[test]
fn a_start_can_be_repeated() {
    // The address is refused at 220, and the START is written at 233. SDA is
    // up already: SCL goes up half a period later, SDA down after another,
    // and SCL down after one more, with the flag.
    let main = [
        begin(),
        then(Some(0x4e), GO),
        then(None, START),
        then(Some(0x4f), GO), // written at 279
        then(None, STOP),
    ];
    let (mut bench, nets) = bus(&polled(&main), &[]);
    bench.run_until(cycles(232)).unwrap();
    let again = [
        (243, "SCL", RISES),
        (253, "SDA", FALLS),
        (263, "SCL", FALLS),
    ];
    assert_eq!(wave(&mut bench, &nets, 268), again);
    assert_eq!(shown(&mut bench, &nets, pd, 269), 0x20);
    assert_eq!(shown(&mut bench, &nets, pd, 270), 0x10);
    // An address to read from, and nobody there.
    assert_eq!(shown(&mut bench, &nets, pd, 465), 0x10);
    assert_eq!(shown(&mut bench, &nets, pd, 466), 0x48);
}

/// What the device does to SDA while the chip reads: it acknowledges its
/// address, sends 1010 0101, lets the chip answer, and sends 0011 1100.
const SENDS: [u64; 12] = [202, 222, 256, 276, 296, 336, 356, 376, 416, 469, 549, 589];

#[test]
fn it_reads_bytes_and_answers_each() {
    let main = [
        begin(),
        then(Some(0x4f), GO), // written at 40, the flag at 220
        then(None, ACK),      // at 233: a byte comes, and it will acknowledge
        then(None, GO),       // at 426: another, which it will not
        then(None, STOP),     // at 619
    ];
    let (mut bench, nets) = bus(&polled(&main), &[(SDA, &SENDS)]);
    assert_eq!(shown(&mut bench, &nets, pd, 227), 0x40);

    // The device moves SDA after each fall of SCL; the chip only listens,
    // until it pulls SDA down itself for the ninth clock, at 398.
    let first = [
        (256, FALLS),
        (276, RISES),
        (296, FALLS),
        (336, RISES),
        (356, FALLS),
        (376, RISES),
        (398, FALLS),
    ];
    bench.run_until(cycles(232)).unwrap();
    assert_eq!(wave(&mut bench, &nets, 415), expected(&first, 243, 10, 9));
    assert_eq!(shown(&mut bench, &nets, pd, 420), 0x50);
    assert_eq!(shown(&mut bench, &nets, pb, 423), 0xa5);

    // The device holds SDA down from 416, so the chip letting go at 431 does
    // not show. In the ninth clock both let go, the device first: a NACK.
    // Then the STOP.
    let mut second = expected(&[(469, RISES), (549, FALLS), (589, RISES)], 436, 10, 9);
    second.extend([
        (624, "SDA", FALLS),
        (629, "SCL", RISES),
        (639, "SDA", RISES),
    ]);
    assert_eq!(wave(&mut bench, &nets, 700), second);
    assert_eq!(shown(&mut bench, &nets, pd, 700), 0x58);
    assert_eq!(shown(&mut bench, &nets, pb, 700), 0x3c);
}

#[test]
fn a_start_repeats_after_the_chip_answered_too() {
    // It holds SDA down since its own acknowledge: it lets go first.
    let main = [
        begin(),
        then(Some(0x4f), GO),
        then(None, ACK),
        then(None, START), // at 426
        then(None, STOP),
    ];
    let (mut bench, nets) = bus(&polled(&main), &[(SDA, &SENDS[..8])]);
    bench.run_until(cycles(425)).unwrap();
    let again = [
        (431, "SDA", RISES),
        (436, "SCL", RISES),
        (446, "SDA", FALLS),
        (456, "SCL", FALLS),
    ];
    assert_eq!(wave(&mut bench, &nets, 462), again);
    // The flag is found at 457.
    assert_eq!(shown(&mut bench, &nets, pd, 462), 0x50);
    assert_eq!(shown(&mut bench, &nets, pd, 463), 0x10);
}

#[test]
fn the_clock_follows_twbr_and_its_prescaler() {
    // Half a period is 8 + TWBR × 4 to the power of the prescaler: 100 kHz
    // and 400 kHz as the Arduino sets them, the fastest and the slowest
    // there are, and one that does not halve evenly.
    for (rate, prescaler, half) in [
        (72, 0, 80_u64),
        (12, 0, 20),
        (0, 0, 8),
        (1, 0, 9),
        (3, 1, 20),
        (5, 2, 88),
        (255, 3, 16_328),
    ] {
        let main = [
            words![
                ldi(16, 0x30),      // 3 to 4
                out(PORTC, 16),     // to 5
                ldi(16, rate),      // to 6
                sts(TWBR, 16),      // to 8
                ldi(16, prescaler), // to 9
                sts(TWSR, 16),      // to 11
                ldi(16, START),     // to 12
                sts(TWCR, 16),      // to 14
            ],
            then(Some(0x81), GO),
            then(None, STOP),
        ];
        let (mut bench, nets) = bus(&polled(&main), &[]);
        bench.run_until(cycles(10)).unwrap();
        // The loop finds the flag in the first of its reads at or after it,
        // and the address is written 15 cycles after that read.
        let read = 15 + (half - 1).div_ceil(5) * 5;
        let written = read + 15;
        let quarter = half / 2;
        let start = [(14, "SDA", FALLS), (14 + half, "SCL", FALLS)];
        assert_eq!(wave(&mut bench, &nets, written), start, "TWBR {rate}");
        // 1000 0001, an address to read from, and nobody to acknowledge it.
        let sda = [
            (written + quarter, RISES),
            (written + 2 * half + quarter, FALLS),
            (written + 14 * half + quarter, RISES),
        ];
        let byte = expected(&sda, written + half, half, 9);
        let end = written + 18 * half;
        assert_eq!(wave(&mut bench, &nets, end + 5), byte, "TWBR {rate}");
        // The flag goes up as the ninth clock falls: seen a read later. The
        // two bits of the prescaler are in the same register as the status.
        let seen = written + 1 + (18 * half - 1).div_ceil(5) * 5 + 6;
        let status = |bench: &mut Bench, at| u16::from(shown(bench, &nets, pd, at));
        assert_eq!(
            status(&mut bench, seen - 1),
            0x08 | prescaler,
            "TWBR {rate}"
        );
        assert_eq!(status(&mut bench, seen), 0x48 | prescaler, "TWBR {rate}");
    }
}

#[test]
fn a_device_that_holds_the_clock_makes_it_wait() {
    // The address is written at 40, and the chip lets go of SCL at 50. A
    // device holds it down until 100: everything after is 50 cycles late.
    let main = [begin(), then(Some(0x4e), GO), then(None, STOP)];
    let (mut bench, nets) = bus(&polled(&main), &[(SCL, &[45, 100])]);
    bench.run_until(cycles(40)).unwrap();
    let address = [
        (115, RISES),
        (135, FALLS),
        (175, RISES),
        (235, FALLS),
        (255, RISES),
    ];
    assert_eq!(wave(&mut bench, &nets, 275), expected(&address, 100, 10, 9));
    // The flag is up at 270, and found at 271.
    assert_eq!(shown(&mut bench, &nets, pd, 276), 0x08);
    assert_eq!(shown(&mut bench, &nets, pd, 277), 0x20);
}

#[test]
fn without_pull_ups_it_waits_for_the_bus() {
    let main = words![
        sbi(DDRB, 5),   // 3 to 5
        ldi(16, START), // to 6
        sts(TWCR, 16),  // to 8: a START, on wires that are not up
        ldi(17, 200),   // to 9
        dec(17),        // 3 cycles a turn, 2 in the last: to 608
        brne(-2),
        ldi(16, 0x30),  // to 609
        out(PORTC, 16), // to 610: the pull-ups, at last
        lds(17, TWCR),
        sbrs(17, 7),
        rjmp(-4),
        sbi(PORTB, 5),
        rjmp(-1),
    ];
    let (mut bench, nets) = bus(&program(&main, TWI, &[RETI]), &[]);
    // The bus has to be free for half a period, 8 cycles here.
    let start = [
        (610, "SDA", RISES),
        (610, "SCL", RISES),
        (618, "SDA", FALLS),
        (626, "SCL", FALLS),
    ];
    assert_eq!(wave(&mut bench, &nets, 640), start);
    bench.run_until(cycles(700)).unwrap();
    assert!(is_high(&bench, &nets, pb(5)));

    // And for ever, if they never come.
    let main = words![
        sbi(DDRB, 5),
        ldi(16, START),
        sts(TWCR, 16),
        lds(17, TWCR),
        sbrs(17, 7),
        rjmp(-4),
        sbi(PORTB, 5),
        rjmp(-1),
    ];
    let (mut bench, nets) = bus(&program(&main, TWI, &[RETI]), &[]);
    bench.run_until(cycles(1_000_000)).unwrap();
    assert!(!is_high(&bench, &nets, pb(5)));
}

/// A START with the interrupt of the interface enabled, at cycle 13 and with
/// a half period of 8: the flag goes up at 21. Then `wait`, over and over.
fn interrupted(wait: &[u16], handler: &[u16]) -> Vec<u16> {
    let mut main = words![
        sbi(DDRB, 5),   // 3 to 5
        ldi(16, 0x30),  // to 6
        out(PORTC, 16), // to 7
        ldi(16, 1),     // to 8
        out(SMCR, 16),  // to 9: SLEEP may sleep, and lightly
        SEI,            // to 10
        ldi(16, 0xa5),  // to 11: TWIE too
        sts(TWCR, 16),  // to 13
    ];
    main.extend(wait);
    program(&main, TWI, handler)
}

/// Checks that PB5 changes level at each of these cycles and at no other up
/// to `to`.
fn flips_at(program: &[u16], at: &[u64], to: u64) {
    let (mut bench, nets) = bus(program, &[]);
    let mut level = false;
    let mut seen = Vec::new();
    for cycle in 1..=to {
        bench.run_until(cycles(cycle)).unwrap();
        if is_high(&bench, &nets, pb(5)) != level {
            level = !level;
            seen.push(cycle);
        }
    }
    assert_eq!(seen, at);
}

#[test]
fn the_flag_interrupts_at_the_end_of_an_instruction() {
    // `rjmp` runs from 13, two cycles each: one ends at 21, and the
    // interrupt starts there. 4 cycles to the vector, 3 in its `jmp` and 2
    // in `sbi`. The handler turns the interrupt off, with the flag still up.
    let handler = words![sbi(PINB, 5), ldi(16, 0x04), sts(TWCR, 16), RETI];
    flips_at(&interrupted(&[rjmp(-1)], &handler), &[30], 2_000);
}

#[test]
fn the_flag_wakes_the_chip() {
    // Asleep since 14, and the flag goes up at 21: 8 cycles to wake and get
    // to the vector, 3 in `jmp`, 2 in `sbi`.
    let handler = words![sbi(PINB, 5), ldi(16, 0x04), sts(TWCR, 16), RETI];
    flips_at(&interrupted(&[SLEEP, rjmp(-2)], &handler), &[34], 2_000);
}

#[test]
fn the_flag_asks_until_it_is_written_down() {
    // Being served does not take this request back: after `reti`, 4 cycles,
    // one instruction runs and the interrupt comes again. From 34: `reti` to
    // 38, `rjmp` to 40, 4 to the vector, `jmp`, `sbi` at 49. Then `reti` to
    // 53, SLEEP to 54, 8 to wake, `jmp`, `sbi` at 67. And around.
    let program = interrupted(&[SLEEP, rjmp(-2)], &[sbi(PINB, 5), RETI]);
    flips_at(&program, &[34, 49, 67, 82, 100, 115], 120);
}

#[test]
fn a_one_that_reads_as_zero_loses_the_bus() {
    // The second bit of the address is a one: the chip lets go of SDA at 65,
    // and another master pulls it down at 67. As SCL goes up at 70 the chip
    // sees it lost. It clocks the byte to its end without touching SDA, and
    // lets go of SCL too: the last clock never falls.
    let main = [
        begin(),
        then(Some(0x4e), GO),
        then(None, START), // written at 233: it waits for the bus
        then(None, STOP),
    ];
    let (mut bench, nets) = bus(&polled(&main), &[(SDA, &[67, 300])]);
    bench.run_until(cycles(40)).unwrap();
    let mut lost = expected(&[(65, RISES), (67, FALLS)], 50, 10, 9);
    assert_eq!(lost.pop(), Some((220, "SCL", FALLS)));
    // The other master lets go of SDA with SCL up, at 300: a STOP. Half a
    // period later the bus is the chip's.
    lost.extend([
        (300, "SDA", RISES),
        (310, "SDA", FALLS),
        (320, "SCL", FALLS),
    ]);
    assert_eq!(wave(&mut bench, &nets, 329), lost);
    assert_eq!(shown(&mut bench, &nets, pd, 329), 0x38);
    assert_eq!(shown(&mut bench, &nets, pd, 330), 0x08);
}

/// Another master, played by two buttons from cycle 1 000 on: a START, the
/// address 0x10 to write to, a ninth clock, and a STOP at 3 000. Each clock
/// is up for 100 cycles of every 200.
fn other_master() -> (Vec<u64>, Vec<u64>) {
    // 0010 0000: SDA is down from the START, up for the third bit only.
    let sda = vec![1_000, 1_500, 1_700, 3_000];
    let mut scl = vec![1_050];
    for clock in 0..9 {
        scl.extend([1_150 + 200 * clock, 1_250 + 200 * clock]);
    }
    scl.push(2_950);
    (sda, scl)
}

#[test]
fn it_waits_for_another_master_to_finish() {
    let main = words![
        ldi(16, 0x30),  // 3 to 4
        out(PORTC, 16), // to 5
        ldi(16, 0x04),  // to 6
        sts(TWCR, 16),  // to 8: on, to hear the other begin
        ldi(17, 0),     // to 9
        dec(17),        // 256 turns: to 776
        brne(-2),
        dec(17), // and 256 more: to 1 543
        brne(-2),
        ldi(16, START), // to 1 544
        sts(TWCR, 16),  // to 1 546: the bus is taken
    ];
    let (sda, scl) = other_master();
    let (mut bench, nets) = bus(&polled(&[main]), &[(SDA, &sda), (SCL, &scl)]);
    bench.run_until(cycles(3_000)).unwrap();
    assert!(is_high(&bench, &nets, SDA) && is_high(&bench, &nets, SCL));
    let start = [(3_008, "SDA", FALLS), (3_016, "SCL", FALLS)];
    assert_eq!(wave(&mut bench, &nets, 3_100), start);
}

/// What stops a run, as the bench tells it.
fn stopped(program: &[u16], others: &[(PinId, &[u64])]) -> Option<String> {
    let (mut bench, _) = bus(program, others);
    let error = bench.run_until(cycles(5_000)).err()?.to_string();
    Some(
        error
            .strip_prefix("atmega328p: not simulated: ")
            .expect(&error)
            .to_owned(),
    )
}

#[test]
fn being_called_as_a_slave_stops_the_run() {
    // The other master calls 0x10. The chip is in slave mode only if it
    // acknowledges, and the address is its own.
    let called = "slave mode: another master called the chip by its address";
    for (own, mask, control, stops) in [
        (0x20, 0, 0x44, true),
        // Another address, and one that the mask makes the same.
        (0x22, 0, 0x44, false),
        (0x22, 0x02, 0x44, true),
        // The address it has out of reset, which the Arduino leaves.
        (0xfe, 0, 0x44, false),
        // Not acknowledging, it is not there.
        (0x20, 0, 0x04, false),
    ] {
        let main = words![
            ldi(16, 0x30),
            out(PORTC, 16),
            ldi(16, own),
            sts(TWAR, 16),
            ldi(16, mask),
            sts(TWAMR, 16),
            ldi(16, control),
            sts(TWCR, 16),
        ];
        let (sda, scl) = other_master();
        let error = stopped(&polled(&[main]), &[(SDA, &sda), (SCL, &scl)]);
        let expected = stops.then(|| called.to_owned());
        assert_eq!(error, expected, "TWAR {own:#04x}, TWAMR {mask:#04x}");
    }
}

#[test]
fn what_is_not_simulated_stops_the_run() {
    let at = |main: &[Vec<u16>], register: u16| {
        // The last instruction of each is a write of two words, and it says
        // the register it wrote to.
        let words: usize = main.iter().map(Vec::len).sum();
        let name = if register == PRR { "PRR" } else { "TWCR" };
        let place = (MAIN + words - 2) * 2;
        format!(", written to {name} at {register:#04x}, by the instruction at {place:#06x}")
    };

    // The datasheet has nothing a master receiver can do after a NACK but a
    // START or a STOP.
    let main = [
        begin(),
        then(Some(0x4f), GO),
        then(None, ACK),
        then(None, GO),
        then(None, GO),
    ];
    let what = "going on after a NACK as master receiver, which the datasheet does not define";
    assert_eq!(
        stopped(&polled(&main), &[(SDA, &SENDS)]),
        Some(format!("{what}{}", at(&main, TWCR)))
    );

    // The interface with its clock taken away, in either order.
    let off = "the two-wire interface turned off to save power";
    for (first, second) in [(PRR, TWCR), (TWCR, PRR)] {
        let value = |register| if register == PRR { 0x80 } else { 0x04 };
        let main = [words![
            ldi(16, value(first)),
            sts(first, 16),
            ldi(16, value(second)),
            sts(second, 16),
        ]];
        assert_eq!(
            stopped(&polled(&main), &[]),
            Some(format!("{off}{}", at(&main, second)))
        );
    }

    // A device that moves SDA with SCL up in the middle of a byte: a bus
    // error. SCL is up from 70 to 80, and the chip has let go of SDA.
    let main = [begin(), then(Some(0x4e), GO)];
    assert_eq!(
        stopped(&polled(&main), &[(SDA, &[75])]).as_deref(),
        Some("a START or STOP in the middle of a byte on the I²C bus (bus error)")
    );

    // A device that holds SDA down while the chip tries to stop, or to start
    // again: neither can be made.
    for (control, what) in [
        (STOP, "a STOP while another device holds SDA low"),
        (START, "a repeated START while another device holds SDA low"),
    ] {
        let main = [begin(), then(None, control)];
        assert_eq!(
            stopped(&polled(&main), &[(SDA, &[30])]).as_deref(),
            Some(what)
        );
    }
}

#[test]
fn losing_the_bus_to_a_master_that_calls_it_stops_the_run() {
    // The chip sends 0101 0000 and loses at the second bit to a master that
    // sends 0010 0000: the address in its own TWAR, which it acknowledges.
    let main = [
        words![ldi(16, 0x20), sts(TWAR, 16)], // 3 to 6
        begin(),                              // the START at 17
        then(Some(0x50), 0xc4),               // the address at 43
    ];
    // The other master holds SDA down for all but its third bit: the clocks
    // go up at 53, 73, 93 and so on.
    let other = [67, 87, 107];
    assert_eq!(
        stopped(&polled(&main), &[(SDA, &other)]).as_deref(),
        Some("slave mode: the chip was called by its address after losing the bus")
    );
    // With another address in TWAR it only loses.
    let main = [
        words![ldi(16, 0x22), sts(TWAR, 16)],
        begin(),
        then(Some(0x50), 0xc4),
        then(None, 0x84),
    ];
    let (mut bench, nets) = bus(&polled(&main), &[(SDA, &other)]);
    assert_eq!(shown(&mut bench, &nets, pd, 400), 0x38);
    // The register has what was on the bus, not what it sent.
    assert_eq!(shown(&mut bench, &nets, pb, 400), 0x20);
}

#[test]
fn the_data_register_is_only_written_with_the_flag_up() {
    let main = [words![
        ldi(16, 0xff),
        out(DDRD, 16),
        out(DDRB, 16),
        ldi(16, 0x04),
        sts(TWCR, 16),
        ldi(16, 0x55),
        sts(TWDR, 16), // the flag is down: this is refused
        lds(18, TWCR),
        out(PORTD, 18),
        lds(19, TWDR),
        out(PORTB, 19),
    ]];
    let (mut bench, nets) = bus(&polled(&main), &[]);
    // TWWC and TWEN, and the register as the reset left it.
    assert_eq!(shown(&mut bench, &nets, pd, 100), 0x0c);
    assert_eq!(shown(&mut bench, &nets, pb, 100), 0xff);

    // With the flag up it is taken, and TWWC goes down.
    let main = [
        begin(),
        then(Some(0x55), 0x04), // the flag stays up
        words![lds(18, TWCR), out(PORTD, 18), lds(19, TWDR), out(PORTB, 19)],
    ];
    let (mut bench, nets) = bus(&polled(&main), &[]);
    assert_eq!(shown(&mut bench, &nets, pd, 100), 0x84);
    assert_eq!(shown(&mut bench, &nets, pb, 100), 0x55);
}

#[test]
fn its_registers_read_back() {
    for (register, written, read) in [
        (TWBR, 0xa7, 0xa7),
        // The status reads 0xF8 with the flag down; the prescaler is kept.
        (TWSR, 0xff, 0xfb),
        (TWAR, 0x5b, 0x5b),
        // The mask has no bit for the general call.
        (TWAMR, 0xff, 0xfe),
        // TWEA, TWEN and TWIE stay; the flag is not the program's to raise.
        (TWCR, 0xc5, 0x45),
    ] {
        let main = [words![
            ldi(16, 0xff),
            out(DDRD, 16),
            ldi(16, written),
            sts(register, 16),
            lds(18, register),
            out(PORTD, 18),
        ]];
        let (mut bench, nets) = bus(&polled(&main), &[]);
        assert_eq!(shown(&mut bench, &nets, pd, 50), read, "{register:#04x}");
    }
    // And out of reset.
    for (register, read) in [
        (TWBR, 0),
        (TWSR, 0xf8),
        (TWAR, 0xfe),
        (TWDR, 0xff),
        (TWCR, 0),
    ] {
        let main = [words![
            ldi(16, 0xff),
            out(DDRD, 16),
            lds(18, register),
            out(PORTD, 18)
        ]];
        let (mut bench, nets) = bus(&polled(&main), &[]);
        assert_eq!(shown(&mut bench, &nets, pd, 50), read, "{register:#04x}");
    }
}

#[test]
fn turned_off_it_gives_the_pins_back_to_the_port() {
    let main = [
        begin(),       // the START at 14: SDA down, and SCL at 24
        vec![NOP; 11], // to 25
        words![
            ldi(16, 0),     // to 26
            sts(TWCR, 16),  // to 28: off, and the pull-ups of PORTC are back
            ldi(16, 0x10),  // to 29
            out(DDRC, 16),  // to 30: PC4 an output, and up as it was
            ldi(16, 0x20),  // to 31
            out(PORTC, 16), // to 32: and down
        ],
    ];
    let (mut bench, nets) = bus(&polled(&main), &[]);
    bench.run_until(cycles(10)).unwrap();
    let seen = [
        (14, "SDA", FALLS),
        (24, "SCL", FALLS),
        (28, "SDA", RISES),
        (28, "SCL", RISES),
        (32, "SDA", FALLS),
    ];
    assert_eq!(wave(&mut bench, &nets, 100), seen);
}

#[test]
fn the_avr_conforms_with_the_bus() {
    // Each time the flag goes up the handler shows the status and sends a
    // byte of zeros, each at a slower rate than the last. Asleep between.
    let main = words![
        ldi(16, 0xff),
        out(DDRD, 16),
        ldi(16, 0x30),
        out(PORTC, 16),
        ldi(16, 3),
        sts(TWBR, 16),
        ldi(16, 1),
        out(SMCR, 16),
        SEI,
        ldi(16, 0xa5),
        sts(TWCR, 16),
        SLEEP,
        rjmp(-2),
    ];
    let handler = words![
        lds(18, TWSR),
        out(PORTD, 18),
        inc(20),
        sts(TWBR, 20),
        ldi(16, 0),
        sts(TWDR, 16),
        ldi(16, 0x85),
        sts(TWCR, 16),
        RETI,
    ];
    let words = program(&main, TWI, &handler);
    // A chip alone does not hear its own pins: the scenario is the bus. Both
    // wires go up, and then SCL is held down now and then, with SDA moving
    // while it is: a device that stretches the clock and acknowledges some
    // of the bytes.
    let pin = |at: u64, pin: PinId, volts: f64| {
        let input = Input::Pin {
            pin,
            voltage: Some(Volt(volts)),
        };
        (cycles(at), input)
    };
    let mut inputs = vec![pin(20, SDA, 5.0), pin(20, SCL, 5.0)];
    let mut sda = 5.0;
    for n in 0..40_u64 {
        let at = 300 + 331 * n;
        inputs.push(pin(at, SCL, 0.0));
        if n % 3 != 1 {
            sda = 5.0 - sda;
            inputs.push(pin(at + 7 + n, SDA, sda));
        }
        inputs.push(pin(at + 40 + 5 * (n % 7), SCL, 5.0));
    }
    let scenario = Scenario {
        length: cycles(15_000) - Time::ZERO,
        inputs,
    };
    check(|| Box::new(uno(&words)), &scenario).unwrap();

    // And it is a run in which much happens.
    let mut chip = uno(&words);
    let trace = protobench_conformance::trace(&mut chip, &scenario, scenario.length).unwrap();
    assert!(trace.len() > 200, "{} instants", trace.len());
}
