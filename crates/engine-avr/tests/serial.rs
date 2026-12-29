//! The serial port, each bit and each interrupt at the cycle the datasheet
//! says.
//!
//! The programs are written here, instruction by instruction, with the cycle
//! each one ends at beside it, as in the tests of the timers.

use protobench_conformance::{Scenario, Trace, check, trace};
use protobench_contracts::{
    Drive, Engine, EngineError, Hertz, Input, Ohm, Output, PinId, Span, Time, Volt,
};
use protobench_core::{Bench, NetId};
use protobench_engine_avr::{Atmega328p, PINS, pb, pc, pd};
use protobench_parts::Button;

mod asm;
use asm::serial::*;
use asm::*;

fn uno(program: &[u16]) -> Atmega328p {
    Atmega328p::new(program, Hertz::new(16_000_000).unwrap(), Volt(5.0)).unwrap()
}

/// What the chip does to its pins in `cycles`, with `inputs` on the way.
fn run(program: &[u16], inputs: Vec<(Time, Input)>, cycles: u64) -> Trace {
    let scenario = Scenario {
        length: Span::from_ps(cycles * 62_500),
        inputs,
    };
    trace(&mut uno(program), &scenario, scenario.length).unwrap()
}

/// The edges of TXD while the port holds it.
fn sent(trace: &Trace) -> Vec<(u64, bool)> {
    let held = line(trace, TXD).into_iter();
    held.filter_map(|(at, level)| Some((at, level?))).collect()
}

/// A chip alone on a bench with a net on every pin, and TXD wired to RXD if
/// asked.
fn wired(program: &[u16], looped: bool) -> (Bench, Vec<NetId>) {
    let mut bench = Bench::new();
    let chip = bench.add(uno(program));
    let mut nets = Vec::new();
    for pin in 0..PINS {
        let net = if looped && PinId(pin) == TXD {
            nets[usize::from(RXD.0)]
        } else {
            bench.net(format!("pin {pin}"))
        };
        bench.connect(net, chip, PinId(pin)).unwrap();
        nets.push(net);
    }
    (bench, nets)
}

fn is_high(bench: &Bench, nets: &[NetId], pin: PinId) -> bool {
    bench
        .voltage(nets[usize::from(pin.0)])
        .is_some_and(|v| v.0 > 2.5)
}

/// The number on the eight pins that start at `first`.
fn shown(bench: &Bench, nets: &[NetId], first: PinId, pins: u16) -> u8 {
    (0..pins)
        .map(|n| u8::from(is_high(bench, nets, PinId(first.0 + n))) << n)
        .sum()
}

/// Checks that `pin` changes level at each of these cycles, and at no other
/// up to the last.
fn changes_at(bench: &mut Bench, nets: &[NetId], pin: PinId, at: &[u64]) {
    let mut level = is_high(bench, nets, pin);
    let mut from = bench.now();
    for &now in at {
        for before in [(now - 1).min(now / 2), now - 1] {
            if cycle(before) > from {
                bench.run_until(cycle(before)).unwrap();
                assert_eq!(is_high(bench, nets, pin), level, "before {now}");
            }
        }
        bench.run_until(cycle(now)).unwrap();
        level = !level;
        assert_eq!(is_high(bench, nets, pin), level, "at cycle {now}");
        from = bench.now();
    }
}

fn alone(main: &[u16]) -> Vec<u16> {
    program(main, USART_RX, &[RETI])
}

#[test]
fn a_byte_goes_out_on_txd_bit_by_bit() {
    let main = words![
        ldi(16, 103),    // 3 to 4
        sts(UBRR0L, 16), // to 6: 9600 baud, 104 cycles a tick of the generator
        ldi(16, TXEN),   // to 7
        sts(UCSR0B, 16), // to 9: TXD is the port's now, and rests high
        ldi(16, 0x4b),   // to 10
        sts(UDR0, 16),   // to 12
        rjmp(-1),
    ];
    let trace = run(&alone(&main), Vec::new(), 20_000);
    // The generator starts over at 6 and ticks at 110. The divider after it
    // had ticked at 0 and counted the 6 ticks up to cycle 6: with the one
    // at 110 that is 7, and its sixteenth is 9 ticks later, at 1046. There
    // the transmitter takes the byte, and a bit is 16 ticks: 1664 cycles.
    let bit = |n: u64| 1_046 + 1_664 * n;
    // A start bit, then 0x4b from its low end, 1101 0010, and a stop bit.
    assert_eq!(
        sent(&trace),
        [
            (9, true),
            (bit(0), false),
            (bit(1), true),
            (bit(3), false),
            (bit(4), true),
            (bit(5), false),
            (bit(7), true),
            (bit(8), false),
            (bit(9), true),
        ]
    );
    assert_eq!(
        frames(&sent(&trace), 1_664, Format::PLAIN, 20_000),
        [(bit(0), 0x4b)]
    );
}

#[test]
fn a_bit_lasts_what_the_divisor_says_at_any_rate() {
    // 300, 9600 twice, 115 200 as an Arduino sets it and as the datasheet's
    // table does, and the fastest there are.
    for (divisor, double) in [
        (3_332, false),
        (103, false),
        (207, true),
        (16, true),
        (8, false),
        (1, false),
        (0, false),
        (0, true),
    ] {
        let mut main = open(divisor, double, Format::PLAIN, TXEN);
        main.extend(words![ldi(17, 0x55), sts(UDR0, 17), ldi(17, 0xa3)]); // to 22
        main.extend(send());
        main.push(rjmp(-1));
        let tick = u64::from(divisor) + 1;
        let bit = tick * if double { 8 } else { 16 };
        let trace = run(&alone(&main), Vec::new(), 100 + 22 * bit);
        let frames = frames(&sent(&trace), bit, Format::PLAIN, 100 + 22 * bit);
        let what = format!("divisor {divisor}, double {double}");
        // The second waited for the first, and follows it with no gap.
        let [(first, 0x55), (second, 0xa3)] = frames[..] else {
            panic!("{frames:x?}, {what}");
        };
        assert_eq!(second, first + 10 * bit, "{what}");
        // UDR0 is written at 21, and the transmitter takes it on its next
        // clock, which is less than a bit away.
        assert!(first > 21 && first <= 21 + bit, "{first}, {what}");
        if divisor < 256 {
            // The generator starts over at 15, where the divider after it
            // had just ticked: its clocks are whole bits from there.
            assert_eq!((first - 15 - tick) % bit, 0, "{first}, {what}");
        }
    }
}

#[test]
fn frames_are_as_long_as_their_format_says() {
    let odd = Some(true);
    let even = Some(false);
    for (bits, parity, stops) in [
        (5, None, 1),
        (6, None, 2),
        (7, even, 1),
        (8, odd, 2),
        (9, even, 1),
    ] {
        let format = Format {
            bits,
            parity,
            stops,
        };
        // Nine bits take the ninth from TXB80.
        let ninth = if bits == 9 { TXB8 } else { 0 };
        let mut main = open(1, false, format, TXEN | ninth);
        for data in [0x96, 0x0f, 0xe1] {
            main.push(ldi(17, data));
            main.extend(send());
        }
        main.push(rjmp(-1));
        let trace = run(&alone(&main), Vec::new(), 2_000);
        let frames = frames(&sent(&trace), 32, format, 2_000);
        let data: Vec<u16> = frames.iter().map(|(_, data)| *data).collect();
        let whole = |data: u16| (data | ninth << 8) & format.mask();
        assert_eq!(data, [whole(0x96), whole(0x0f), whole(0xe1)], "{format:?}");
        // One right after the other.
        let length = format.length() * 32;
        assert_eq!(frames[1].0 - frames[0].0, length, "{format:?}");
        assert_eq!(frames[2].0 - frames[1].0, length, "{format:?}");
    }
}

#[test]
fn the_port_takes_its_pins_and_gives_them_back() {
    let main = words![
        ldi(16, 0x01),        // 3 to 4
        out(DDRD, 16),        // to 5: PD0 an output, low
        out(PORTD, 16),       // to 6: and high
        ldi(16, RXEN | TXEN), // to 7
        sts(UCSR0B, 16),      // to 9
        ldi(16, 0),           // to 10
        sts(UCSR0B, 16),      // to 12
        rjmp(-1),
    ];
    let drive = |pin, volts, ohms| Output::Drive {
        pin,
        drive: Drive::Source {
            voltage: Volt(volts),
            resistance: Ohm(ohms),
        },
    };
    let let_go = Output::Drive {
        pin: TXD,
        drive: Drive::HighZ,
    };
    assert_eq!(
        run(&alone(&main), Vec::new(), 100),
        [
            (cycle(5), vec![drive(RXD, 0.0, 25.0)]),
            (cycle(6), vec![drive(RXD, 5.0, 25.0)]),
            // RXD is an input whatever DDRD says, with the pull-up PORTD
            // asks for; TXD an output, high between frames.
            (
                cycle(9),
                vec![drive(RXD, 5.0, 35_000.0), drive(TXD, 5.0, 25.0)]
            ),
            (cycle(12), vec![drive(RXD, 5.0, 25.0), let_go]),
        ]
    );
}

#[test]
fn the_end_of_a_frame_interrupts_and_wakes() {
    let main = words![
        sbi(DDRB, 5),    // 3 to 5
        ldi(16, 1),      // to 6
        out(SMCR, 16),   // to 7: SLEEP may sleep, and lightly
        ldi(16, 0x48),   // to 8: TXCIE0 and TXEN0
        sts(UCSR0B, 16), // to 10
        sts(UDR0, 16),   // to 12: an "H", at a bit every 16 cycles
        SEI,             // to 13
        SLEEP,           // to 14
        rjmp(-2),
    ];
    let handler = words![sbi(PINB, 5), sts(UDR0, 16), RETI];
    let (mut bench, nets) = wired(&program(&main, USART_TX, &handler), false);
    // The transmitter takes the byte at its clock of cycle 16 and is done
    // ten bits later, at 176. Asleep, the chip takes 8 cycles to wake and
    // get to the vector, 3 in its `jmp` and 2 in `sbi`. The handler sends
    // another at 191, which goes out from 192 to 352: one every 176 cycles.
    changes_at(&mut bench, &nets, pb(5), &[189, 365, 541, 717]);
}

#[test]
fn room_in_udr0_interrupts_for_as_long_as_there_is_room() {
    let main = words![
        sbi(DDRB, 5),    // 3 to 5
        ldi(16, 0x28),   // to 6: UDRIE0 and TXEN0
        sts(UCSR0B, 16), // to 8
        SEI,             // to 9
        NOP,             // to 10: one instruction runs first
        rjmp(-1),
    ];
    // 4 cycles on the way, 3 of `jmp`, 2 of `sbi`. After `reti`, 4 more, one
    // `rjmp` runs, and it is asked again: nothing took the request back.
    let handler = [sbi(PINB, 5), RETI];
    let (mut bench, nets) = wired(&program(&main, USART_UDRE, &handler), false);
    changes_at(&mut bench, &nets, pb(5), &[19, 34, 49, 64]);

    // Writing UDR0 is what takes it back, until the byte moves on.
    let handler = words![sts(UDR0, 16), sbi(PINB, 5), RETI];
    let (mut bench, nets) = wired(&program(&main, USART_UDRE, &handler), false);
    // Written at 19, the byte moves on at the clock of 32, and the `rjmp`
    // under way ends at 33: 4, 3, 2 and 2 more. The second byte, written at
    // 42, waits for the first to be out at 192, where an `rjmp` ends. The
    // third waits until 352, and the `rjmp` then until 353.
    changes_at(&mut bench, &nets, pb(5), &[21, 44, 203, 364, 523, 684]);
}

#[test]
fn a_wire_from_txd_to_rxd_brings_each_byte_back() {
    let main = words![
        ldi(16, 0xff),   // 3 to 4
        out(DDRB, 16),   // to 5
        ldi(16, 1),      // to 6
        out(SMCR, 16),   // to 7
        ldi(16, 0x98),   // to 8: RXCIE0, RXEN0 and TXEN0
        sts(UCSR0B, 16), // to 10
        ldi(17, 0x31),   // to 11
        sts(UDR0, 17),   // to 13
        SEI,             // to 14
        SLEEP,           // to 15
        rjmp(-2),
    ];
    // Shows what came, and sends the next.
    let handler = words![lds(17, UDR0), out(PORTB, 17), inc(17), sts(UDR0, 17), RETI];
    let (mut bench, nets) = wired(&program(&main, USART_RX, &handler), true);
    // The start bit falls at 16, and the receiver samples every cycle from
    // 17 on: 16 samples a bit, and the frame is in at the tenth of its stop
    // bit, 9 × 16 + 10 = 154 samples in, at 170. It wakes in 8, and 3 of
    // `jmp`, 2 of `lds` and 1 of `out` make 184. The answer is written at
    // 187 and goes out at 192: the same again every 176 cycles.
    for (n, byte) in (0..).zip([0x31, 0x32, 0x33, 0x34]) {
        let at = 184 + 176 * n;
        let before = if n == 0 { 0 } else { byte - 1 };
        bench.run_until(cycle(at - 1)).unwrap();
        assert_eq!(shown(&bench, &nets, pb(0), 8), before, "before {at}");
        bench.run_until(cycle(at)).unwrap();
        assert_eq!(shown(&bench, &nets, pb(0), 8), byte, "at {at}");
    }
}

#[test]
fn a_frame_error_and_an_overrun_are_told_with_their_frames() {
    let mut main = words![
        ldi(16, 0xff),   // 3 to 4
        out(DDRB, 16),   // to 5
        out(DDRC, 16),   // to 6
        sbi(PORTD, 0),   // to 8: a pull-up on RXD
        ldi(16, RXEN),   // to 9
        sts(UCSR0B, 16), // to 11
        ldi(18, 250),    // to 12
        dec(18),         // 3 cycles a turn, 2 in the last: to 761,
        brne(-2),        // with four frames in and nothing read
    ];
    for _ in 0..3 {
        // 763, 764, 766 and 767, and so on every 6 cycles.
        main.extend(words![
            lds(16, UCSR0A),
            out(PORTB, 16),
            lds(16, UDR0),
            out(PORTC, 16)
        ]);
    }
    main.push(rjmp(-1));
    // Four frames in a row, 16 cycles a bit. The second has a stop bit that
    // is low, and the line goes up for a bit after it.
    let mut levels = Format::PLAIN.levels(0x11);
    levels.extend(Format::PLAIN.levels(0x22));
    levels.pop();
    levels.extend([false, true]);
    levels.extend(Format::PLAIN.levels(0x33));
    levels.extend(Format::PLAIN.levels(0x44));
    // A button to ground on RXD, pressed while the line is low.
    let mut bench = Bench::new();
    let chip = bench.add(uno(&alone(&main)));
    let nets: Vec<_> = (0..PINS)
        .map(|pin| {
            let net = bench.net(format!("pin {pin}"));
            bench.connect(net, chip, PinId(pin)).unwrap();
            net
        })
        .collect();
    let edges = wave(RXD, 100, 16, &levels).into_iter().map(|(at, _)| at);
    let button = bench.add(Button::new(edges.collect()));
    bench
        .connect(nets[usize::from(RXD.0)], button, Button::PIN)
        .unwrap();

    // The first two wait in the buffer. The third was in the shift register
    // when the fourth began, and is lost: the fourth says so.
    let both = RXC | UDRE;
    for (n, (flags, data)) in (0..).zip([(both, 0x11), (both | FE, 0x22), (both | DOR, 0x44)]) {
        bench.run_until(cycle(764 + 6 * n)).unwrap();
        assert_eq!(
            u16::from(shown(&bench, &nets, pb(0), 8)),
            flags,
            "frame {n}"
        );
        bench.run_until(cycle(767 + 6 * n)).unwrap();
        assert_eq!(shown(&bench, &nets, pc(0), 7), data, "frame {n}");
    }
}

/// Sends back each byte that comes, at 115 200 baud as an Arduino sets it.
fn echo() -> Vec<u16> {
    let mut main = open(16, true, Format::PLAIN, RXEN | TXEN);
    main.extend(words![
        lds(18, UCSR0A),
        sbrs(18, 7),
        rjmp(-4),
        lds(17, UDR0),
        sts(UDR0, 17),
        rjmp(-9),
    ]);
    alone(&main)
}

#[test]
fn the_serial_port_conforms() {
    let high = Input::Pin {
        pin: RXD,
        voltage: Some(Volt(5.0)),
    };
    let mut inputs = vec![(Time::ZERO, high)];
    // 136 cycles a bit, and three bytes: two in a row, one a while later.
    for (from, data) in [(1_000, 0x48), (2_360, 0x69), (6_001, 0x21)] {
        inputs.extend(wave(RXD, from, 136, &Format::PLAIN.levels(data)));
    }
    let scenario = Scenario {
        length: Span::from_ps(10_000 * 62_500),
        inputs,
    };
    check(|| Box::new(uno(&echo())), &scenario).unwrap();
    let trace = trace(&mut uno(&echo()), &scenario, scenario.length).unwrap();
    let back: Vec<u16> = frames(&sent(&trace), 136, Format::PLAIN, 10_000)
        .into_iter()
        .map(|(_, data)| data)
        .collect();
    assert_eq!(back, [0x48, 0x69, 0x21]);
}

#[test]
fn what_the_port_does_not_do_stops_the_run() {
    let stops = |main: &[u16]| {
        let mut chip = uno(&alone(main));
        chip.advance(cycle(100), &mut Vec::new()).unwrap_err()
    };
    // Each says what it was, the register it was written to, and where.
    let not = |what: &str, register: &str| {
        let at = "by the instruction at 0x006a";
        EngineError::Unsupported(format!("{what}, written to {register}, {at}"))
    };
    let (control, status) = ("UCSR0C at 0xc2", "UCSR0A at 0xc0");
    for (at, value, what, register) in [
        (UCSR0C, 0x46, "the serial port in synchronous mode", control),
        (UCSR0C, 0xc6, "the serial port as an SPI master", control),
        (
            UCSR0C,
            0x16,
            "the serial port with a parity the chip has not",
            control,
        ),
        (
            UCSR0A,
            0x01,
            "the multi-processor mode of the serial port",
            status,
        ),
        (
            0x64,
            0x02,
            "the serial port turned off to save power",
            "PRR at 0x64",
        ),
    ] {
        let stopped = stops(&words![ldi(16, value), sts(at, 16)]);
        assert_eq!(stopped, not(what, register));
    }
}

#[test]
fn the_chip_tells_how_its_port_is_set_up() {
    use protobench_engine_avr::SerialSetup;
    let even = Format {
        bits: 7,
        parity: Some(false),
        stops: 2,
    };
    // 9600 baud at twice the rate, written from cycle 3 to 18.
    let mut main = open(207, true, even, RXEN);
    main.extend(words![ldi(16, TXEN), sts(UCSR0B, 16), rjmp(-1)]); // to 21
    let mut chip = uno(&alone(&main));
    let port = chip.serial();
    let cycles = |n: u64| Span::from_ps(n * 62_500);
    // As the chip starts: a million baud, 8N1, and nothing on.
    let mut setup = SerialSetup {
        bit: cycles(16),
        bits: 8,
        odd: None,
        stops: 1,
        sends: false,
        listens: false,
    };
    assert_eq!(port.setup(), setup);
    let mut run = |to: u64| chip.advance(cycle(to), &mut Vec::new()).unwrap();

    run(5);
    assert_eq!(port.setup(), setup);
    run(6);
    setup.bit = cycles(8);
    assert_eq!(port.setup(), setup);
    run(9);
    (setup.bits, setup.odd, setup.stops) = (7, Some(false), 2);
    assert_eq!(port.setup(), setup);
    run(15);
    setup.bit = cycles(8 * 208);
    assert_eq!(port.setup(), setup);
    run(18);
    setup.listens = true;
    assert_eq!(port.setup(), setup);
    run(21);
    (setup.sends, setup.listens) = (true, false);
    assert_eq!(port.setup(), setup);

    // And what it goes back to.
    chip.reset();
    assert_eq!(port.setup().bit, cycles(16));
    assert!(!port.setup().sends);
}

#[test]
fn the_engine_says_it_has_a_serial_port() {
    use protobench_contracts::Capability;
    let chip = uno(&[]);
    assert!(chip.descriptor().capabilities.contains(&Capability::Uart));
    assert_eq!(pd(0), RXD);
    assert_eq!(pd(1), TXD);
}
