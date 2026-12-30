//! The analog converter: the number each voltage makes, and how long each
//! number takes.

use super::*;
use crate::asm::*;
use protobench_engine_avr::{pb, pc, pd};

/// Steps of the converter.
const STEPS: u16 = 1_024;

/// "`ADC = VIN × 1024 / VREF`" (23.7), for a voltage at the bottom, in the
/// middle and at the top of every step, on every pin, against the supply and
/// against the 1.1 V of the chip.
#[test]
fn every_voltage_makes_the_number_the_datasheet_says() {
    let mut cases = Vec::new();
    for (reference, bits, name) in [
        (5.0, 1, "against the supply"),
        (1.1, 3, "against the 1.1 V of the chip"),
    ] {
        let mut case = Case::new(name);
        for channel in 0..6 {
            let mut asked = Vec::new();
            for within in [1.0 / 16.0, 0.5, 15.0 / 16.0] {
                asked.extend((0..STEPS).map(|step| {
                    let volts = (f64::from(step) + within) * reference / f64::from(STEPS);
                    (step, volts)
                }));
            }
            let found = numbers(channel, bits, &asked);
            for ((said, volts), found) in asked.into_iter().zip(found) {
                same(&mut case, Some(found.into()), said.into(), || {
                    format!("{volts} V on ADC{channel}")
                });
            }
        }
        cases.push(case);
    }
    keep("converter", Unit::Steps, cases, &[]);
}

/// The number each voltage makes, one conversion after the other.
fn numbers(channel: u16, reference: u16, asked: &[(u16, f64)]) -> Vec<u16> {
    let setup = [
        put(0x2a, 0xff),
        put(0x24, 0x03),
        put(0x53, 1),
        put(ADMUX, reference << 6 | channel),
        // On, started, by itself again and again, asking, over 4.
        put(ADCSRA, 0xea),
        vec![SEI, SLEEP, rjmp(-2)],
    ]
    .concat();
    let shows = words![
        lds(17, ADCL),
        lds(18, ADCH),
        out(PORTD, 17),
        out(PORTB, 18),
        RETI
    ];
    // The first ends 25 clocks of the converter after the write to ADCSRA,
    // near cycle 18, and each of the others 13 clocks after that: 52 cycles.
    // A voltage is changed as soon as the last was measured.
    let ends = |n: usize| 118 + 52 * u64::try_from(n).unwrap();
    let on = pc(channel);
    let inputs = asked.iter().enumerate().map(|(n, (_, voltage))| {
        let at = if n == 0 { 0 } else { ends(n - 1) + 1 };
        volts(at, on, *voltage)
    });
    let program = program(&setup, ADC, &shows);
    let trace = follow(&program, inputs.collect(), ends(asked.len()));
    let pins: Vec<_> = (0..8).map(pd).chain((0..2).map(pb)).collect();
    let lines: Vec<_> = pins.into_iter().map(|pin| line(&trace, pin)).collect();
    let number = |at: u64| {
        let bits = lines.iter().map(|line| u16::from(level_at(line, at)));
        bits.rev().fold(0_u16, |number, bit| number << 1 | bit)
    };
    (0..asked.len()).map(|n| number(ends(n) + 45)).collect()
}

/// `ADPS`, and what it divides the clock by.
const DIVIDES: [(u16, u64); 8] = [
    (0, 2),
    (1, 2),
    (2, 4),
    (3, 8),
    (4, 16),
    (5, 32),
    (6, 64),
    (7, 128),
];
/// From `ADIF` to PB5, asleep: 4 to wake, 4 to the vector, 3 of its jump and
/// 2 of SBI.
const TOLD: u64 = 13;

/// "A normal conversion takes 13 ADC clock cycles. The first conversion [...]
/// takes 25" (23.4), and one that a flag starts takes 13 and a half
/// (table 23-1).
#[test]
fn every_conversion_takes_what_the_datasheet_says() {
    let mut first = Case::new("the first, to a clock of the converter");
    let mut free = Case::new("one after the other");
    let mut asked = Case::new("started by the program");
    let mut flagged = Case::new("started by a timer");
    let handler = [sbi(PINB, 5), RETI];
    for (bits, divided) in DIVIDES {
        // Free running. ADCSRA is written up to cycle 11.
        let main = [
            vec![sbi(DDRB, 5)],
            put(0x53, 1),
            put(ADCSRA, 0xe8 | bits),
            vec![SEI, SLEEP, rjmp(-2)],
        ]
        .concat();
        let trace = follow(&program(&main, ADC, &handler), Vec::new(), 100 * divided);
        let ends = flips(&trace, pb(5));
        for n in 0..4 {
            let took = ends.get(n + 1).map(|end| end - ends[n]);
            same(&mut free, took, 13 * divided, || format!("over {divided}"));
        }
        let said = 11 + 25 * divided + TOLD;
        let found = ends.first().copied().unwrap_or(0);
        let far = apart(found, said);
        first.saw(found.abs_diff(said) <= divided, far, || {
            format!("over {divided}: {found}, not {said}")
        });

        for late in 0..2 * divided {
            let (found, said) = started(bits, divided, late);
            same(&mut asked, found, said, || {
                format!("over {divided}, {late} cycles late")
            });
        }
        for (n, (found, said)) in triggered(bits, divided).into_iter().enumerate() {
            same(&mut flagged, found, said, || {
                format!("over {divided}, number {n}")
            });
        }
    }
    // "The prescaler starts counting from the moment the ADC is switched on",
    // and a conversion "starts at the following rising edge of the ADC clock
    // cycle" (23.4). Ours starts at once: up to a clock of the converter
    // early.
    let early = ("started by the program", 130.0);
    // "Three additional CPU clock cycles are used for synchronization logic."
    // (23.4) Ours has none.
    let known = [early, ("started by a timer", 3.0)];
    let cases = vec![first, free, asked, flagged];
    keep("converter-time", Unit::Cycles, cases, &known);
}

/// A conversion the program starts `late` cycles after the one before was
/// told: when it ended, and when it was to.
fn started(bits: u16, divided: u64, late: u64) -> (Option<u64>, u64) {
    let again = sts(ADCSRA, 16);
    let main = words![
        sbi(DDRB, 5),
        put(0x53, 1),
        put(ADCSRA, 0xc8 | bits),
        SEI,
        SLEEP,
        // Here the first has been told, and RETI is over.
        vec![NOP; usize::try_from(late).unwrap()],
        again,
        SLEEP,
        rjmp(-1),
    ];
    let program = program(&main, ADC, &[sbi(PINB, 5), RETI]);
    let trace = follow(&program, Vec::new(), 100 + 45 * divided + late);
    let ends = flips(&trace, pb(5));
    // The clock of the converter has an edge where the first ended, and goes
    // on from there. The write is over 4 cycles of RETI, those of the wait and
    // its own 2 after the first was told.
    let Some(&told) = ends.first() else {
        return (None, 0);
    };
    let written = told + 4 + late + 2;
    let edge = told - TOLD;
    let starts = edge + (written - edge).div_ceil(divided) * divided;
    (ends.get(1).copied(), starts + 13 * divided + TOLD)
}

/// Three conversions started by the compare match of timer 0, every 6 400
/// cycles: when each was told, and when it was to be.
fn triggered(bits: u16, divided: u64) -> [(Option<u64>, u64); 3] {
    let main = [
        vec![sbi(DDRB, 5), ldi(18, 2)],
        put(0x53, 1),
        put(ADCSRB, 3),
        put(ADCSRA, 0xa8 | bits),
        put(0x44, 2),
        put(0x47, 99),
        // Written up to cycle 24.
        put(0x45, 3),
        vec![SEI, SLEEP, rjmp(-2)],
    ]
    .concat();
    // The flag has to go down for the next to be an edge.
    let handler = [sbi(PINB, 5), out(TIFR0, 18), RETI];
    let trace = follow(&program(&main, ADC, &handler), Vec::new(), 30_000);
    let told = flips(&trace, pb(5));
    // The first of them is the first of the converter, which takes 25.
    [2, 3, 4].map(|n: u64| {
        let said = 6_400 * n + 27 * divided / 2 + 3 + TOLD;
        (told.get(usize::try_from(n).unwrap() - 1).copied(), said)
    })
}
