//! The serial port: every edge of every bit it sends, at every format and at
//! the rates an Arduino uses, and frames that come as much too fast or too
//! slow as the datasheet says it can take.

use super::*;
use crate::asm::{serial::*, *};
use protobench_engine_avr::{pb, pc};

/// Every frame the chip can make: 5 to 9 bits, a parity bit or none, and one
/// stop bit or two.
fn formats() -> Vec<Format> {
    let mut all = Vec::new();
    for bits in 5..=9 {
        for parity in [None, Some(false), Some(true)] {
            for stops in [1, 2] {
                all.push(Format {
                    bits,
                    parity,
                    stops,
                });
            }
        }
    }
    all
}

fn named(format: Format) -> String {
    let parity = match format.parity {
        None => 'N',
        Some(false) => 'E',
        Some(true) => 'O',
    };
    format!("{}{parity}{}", format.bits, format.stops)
}

/// The rate, as an Arduino asks for it, and what `Serial.begin` makes of it:
/// the divisor, at twice the speed or not.
const RATES: [(&str, u16, bool); 8] = [
    ("300", 3_332, false),
    ("9600", 207, true),
    ("9600, not doubled", 103, false),
    ("19200", 103, true),
    ("57600", 34, true),
    ("115200", 16, true),
    ("1000000", 1, true),
    ("2000000", 0, true),
];

/// Cycles in a bit (table 19-1).
fn bit(divisor: u16, double: bool) -> u64 {
    (u64::from(divisor) + 1) * if double { 8 } else { 16 }
}

#[test]
fn the_serial_port_is_as_the_datasheet_says() {
    let mut cases = Vec::new();
    for (rate, divisor, double) in RATES {
        let mut case = Case::new(format!("sending at {rate}"));
        for format in formats() {
            sends(&mut case, divisor, double, format);
        }
        cases.push(case);
    }
    for (name, divisor, double, errors) in [
        ("receiving", 103, false, [30, 25, 20, 20, 15, 15]),
        (
            "receiving at twice the speed",
            207,
            true,
            [25, 20, 15, 15, 15, 10],
        ),
    ] {
        let mut case = Case::new(name);
        for format in formats() {
            // The error to stand, in thousandths, by the bits of data and
            // parity (tables 19-2 and 19-3).
            let bits = format.bits + u16::from(format.parity.is_some());
            let error = errors[usize::from(bits - 5)];
            for rate in [1_000 - error, 1_000, 1_000 + error] {
                receives(&mut case, divisor, double, format, rate);
            }
        }
        cases.push(case);
    }
    keep("serial", Unit::Cycles, cases, &[]);
}

/// Two bytes sent one after the other: every edge, counted from the first.
fn sends(case: &mut Case, divisor: u16, double: bool, format: Format) {
    let mut main = open(divisor, double, format, TXEN | TXB8);
    main.extend(words![ldi(17, 0x55), sts(UDR0, 17), ldi(17, 0xa3)]);
    main.extend(send());
    main.push(rjmp(-1));
    let bit = bit(divisor, double);
    let trace = follow(
        &program(&main, WDT, &[RETI]),
        Vec::new(),
        100 + (2 * format.length() + 3) * bit,
    );
    let found = edges(&trace, TXD);
    let from = found.first().map_or(0, |(at, _)| *at);
    let mut said = Vec::new();
    let mut last = true;
    // The ninth bit, where there is one, is up in both.
    let levels = [0x155, 0x1a3].map(|data| format.levels(data)).concat();
    for (n, level) in (0..).zip(levels) {
        if level != last {
            said.push((from + n * bit, level));
        }
        last = level;
    }
    let what = |n: usize| format!("{}, edge {n}", named(format));
    for (n, (at, level)) in said.iter().enumerate() {
        let found = found.get(n).filter(|(_, found)| found == level);
        same(case, found.map(|(at, _)| *at), *at, || what(n));
    }
    if found.len() > said.len() {
        case.saw(false, 0.0, || format!("{} more", what(said.len())));
    }
}

/// Four frames whose bits last `long` thousandths of what they should: each is
/// to come in whole, with no error told.
fn receives(case: &mut Case, divisor: u16, double: bool, format: Format, long: u64) {
    let main = words![
        put(0x53, 1),
        put(0x24, 0xff),
        put(0x27, 0x1c),
        open(divisor, double, format, RXEN | RXC),
        SEI,
        SLEEP,
        rjmp(-2),
    ];
    let shows = words![
        lds(18, UCSR0A),
        lds(17, UDR0),
        out(PORTB, 17),
        out(PORTC, 18),
        RETI,
    ];
    let data = [0x155, 0x1a3, 0x100, 0x1ff_u16].map(|data| data & format.mask());
    let bit = bit(divisor, double) * long / 1_000;
    let levels = data.map(|data| format.levels(data)).concat();
    let from = 1_000;
    let mut inputs = vec![volts(0, RXD, 5.0)];
    inputs.extend(wave(RXD, from, bit, &levels));
    let frame = format.length() * bit;
    let trace = follow(
        &program(&main, USART_RX, &shows),
        inputs,
        from + 4 * frame + 1_000,
    );
    let byte: Vec<_> = (0..8).map(|n| line(&trace, pb(n))).collect();
    let errors: Vec<_> = (2..5).map(|n| line(&trace, pc(n))).collect();
    for (n, data) in (1..).zip(data) {
        // Into the next, before the end of it.
        let at = from + n * frame + 100;
        let shown = byte
            .iter()
            .rev()
            .fold(0_u16, |all, line| all << 1 | u16::from(level_at(line, at)));
        let is_wrong = errors.iter().any(|line| level_at(line, at));
        case.saw(shown == data & 0xff && !is_wrong, 0.0, || {
            let name = named(format);
            format!(
                "{name}, bits of {long} thousandths: {shown:#x}, not {data:#x}, error {is_wrong}"
            )
        });
    }
}
