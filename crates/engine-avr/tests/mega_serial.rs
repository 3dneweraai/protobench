//! The four serial ports of an `ATmega2560`, by hand from the datasheet: each
//! with its own pins, its own registers and its own vectors, and all of them
//! at once.
//!
//! What a port makes of a frame is in the tests of the one of the
//! `ATmega328P`, which is the same.

use protobench_contracts::{Engine, PinId, Span, Time};

mod asm;
use asm::mega::*;
use asm::serial::{Format, RXC, RXEN, TXC, TXEN, UDRE, frames, line, open_at, wave};
use asm::*;

/// A port, by where it is on the chip.
struct Port {
    /// `UCSRnA`, and with the others counted from it: B, C, two of `UBRRn`
    /// from the fourth on, and `UDRn`, the sixth.
    at: u16,
    /// `RXDn`. `TXDn` is the bit after it.
    receives: (char, u16),
    /// The vector of a byte that came. After it, that of room for the next,
    /// and that of a frame that is over.
    vector: usize,
}

const PORTS: [Port; 4] = [
    Port {
        at: 0xc0,
        receives: ('E', 0),
        vector: 25,
    },
    Port {
        at: 0xc8,
        receives: ('D', 2),
        vector: 36,
    },
    Port {
        at: 0xd0,
        receives: ('H', 0),
        vector: 51,
    },
    Port {
        at: 0x130,
        receives: ('J', 0),
        vector: 54,
    },
];

impl Port {
    fn rxd(&self) -> PinId {
        pin(self.receives.0, self.receives.1)
    }

    fn txd(&self) -> PinId {
        pin(self.receives.0, self.receives.1 + 1)
    }

    fn data(&self) -> u16 {
        self.at + 6
    }

    /// 8N1, at 16 cycles for each of the divisor and one more.
    fn open(&self, divisor: u16, control: u16) -> Vec<u16> {
        open_at(self.at, divisor, false, Format::PLAIN, control)
    }
}

/// The bytes on a wire, at `bit` cycles each bit.
fn sent(trace: &protobench_conformance::Trace, pin: PinId, bit: u64, end: u64) -> Vec<u16> {
    let edges: Vec<_> = line(trace, pin)
        .into_iter()
        .filter_map(|(at, level)| Some((at, level?)))
        .collect();
    let frames = frames(&edges, bit, Format::PLAIN, end);
    frames.into_iter().map(|(_, data)| data).collect()
}

#[test]
fn four_ports_talk_at_once_each_at_its_own_rate() {
    let mut main = Vec::new();
    for (n, port) in (0..).zip(&PORTS) {
        main.extend(port.open(n, TXEN));
    }
    // Two bytes each. The first leaves room for the other on the next beat of
    // the slowest port, 64 cycles at the most.
    for (first, wait) in [(0x41, 64), (0xa0, 0)] {
        for (n, port) in (0..).zip(&PORTS) {
            main.extend(set(port.data(), first + n));
        }
        main.extend(vec![NOP; wait]);
    }
    main.push(rjmp(-1));
    let trace = run(&image(&main, &[]), Vec::new(), 3_000);
    for (n, port) in (0..).zip(&PORTS) {
        let bytes = sent(&trace, port.txd(), 16 * (u64::from(n) + 1), 3_000);
        assert_eq!(bytes, [0x41 + n, 0xa0 + n], "port {n}");
    }
}

#[test]
fn each_port_hears_its_own_pin_and_asks_from_its_own_vectors() {
    for (n, port) in PORTS.iter().enumerate() {
        let main = words![
            ldi(16, 0xff),
            out(DDRB, 16),
            port.open(0, RXEN | RXC),
            SEI,
            rjmp(-1)
        ];
        // Any other interrupt stops the run.
        let handler = words![lds(17, port.data()), out(PORTB, 17), RETI];
        let mut chip = mega(&image(&main, &[(port.vector, &handler)]));
        let mut inputs: Vec<_> = PORTS.iter().map(|port| volts(0, port.rxd(), 5.0)).collect();
        // Another byte on every other port, which no one listens to.
        for (other, at) in PORTS.iter().enumerate() {
            let byte = if other == n { 0x5a } else { 0x33 };
            inputs.extend(wave(at.rxd(), 200, 16, &Format::PLAIN.levels(byte)));
        }
        inputs.sort_by_key(|(at, _)| *at);
        follow(&mut chip, inputs, 600);
        assert_eq!(chip.data(0x25), Some(0x5a), "port {n}");
    }
}

#[test]
fn room_and_the_end_of_a_frame_have_vectors_of_their_own() {
    for (n, port) in PORTS.iter().enumerate() {
        for (flag, after) in [(UDRE, 1), (TXC, 2)] {
            let main = words![
                sbi(DDRB, 0),
                port.open(0, TXEN | flag),
                set(port.data(), 0x55),
                SEI,
                rjmp(-1),
            ];
            let handler = words![sbi(PINB, 0), set(port.at + 1, TXEN), RETI];
            let handlers: &[(usize, &[u16])] = &[(port.vector + after, &handler)];
            let trace = run(&image(&main, handlers), Vec::new(), 600);
            let asked = flips(&trace, pin('B', 0));
            assert_eq!(asked.len(), 1, "port {n}, flag {flag:#04x}");
            // One at once, and the other after ten bits of 16 cycles.
            assert_eq!(asked[0] > 160, flag == TXC, "port {n}, flag {flag:#04x}");
        }
    }
}

#[test]
fn each_port_tells_outside_how_it_is_set_up() {
    let main = words![PORTS[2].open(103, TXEN | RXEN), rjmp(-1)];
    let mut chip = mega(&image(&main, &[]));
    let serials = chip.serials().to_vec();
    assert_eq!(serials.len(), 4);
    follow(&mut chip, Vec::new(), 100);
    let on: Vec<bool> = serials.iter().map(|serial| serial.setup().sends).collect();
    assert_eq!(on, [false, false, true, false]);
    assert_eq!(serials[2].setup().bit, Span::from_us(104));
    assert!(!chip.serial().setup().sends);
}

#[test]
fn a_port_has_its_pins_only_while_it_is_on() {
    let port = &PORTS[3];
    // PJ0 and PJ1 as outputs, high and low; then the port takes both.
    let main = words![
        set(0x104, 0x03),
        set(0x105, 0x01),
        port.open(0, TXEN | RXEN),
        rjmp(-1)
    ];
    let trace = run(&image(&main, &[]), Vec::new(), 100);
    let last = |pin| line(&trace, pin).last().unwrap().1;
    assert_eq!(last(port.rxd()), None);
    assert_eq!(last(port.txd()), Some(true));
}

/// How a run of `main` stops.
fn stops(main: &[u16]) -> String {
    let mut chip = mega(&image(main, &[]));
    let end = Time::from_ps(1_000 * 62_500);
    // It goes on after each pin that moves.
    let error = (0..100).find_map(|_| chip.advance(end, &mut Vec::new()).err());
    error.unwrap().to_string()
}

#[test]
fn what_a_port_has_not_stops_the_run() {
    let error = stops(&words![set(0x65, 0x02), rjmp(-1)]);
    assert!(error.contains("a serial port turned off"), "{error}");
    // UMSEL2 at the mode of the SPI.
    let error = stops(&words![set(0xd2, 0xc0), rjmp(-1)]);
    assert!(error.contains("as an SPI master"), "{error}");
    assert!(error.contains("UCSR2C"), "{error}");
    // Power-down with the fourth port in the middle of a byte.
    let error = stops(&words![
        PORTS[3].open(0, TXEN),
        set(PORTS[3].data(), 0),
        ldi(16, 0x05),
        out(SMCR, 16),
        vec![NOP; 20],
        SLEEP,
        rjmp(-1),
    ]);
    assert!(error.contains("in the middle of a frame"), "{error}");
}
