//! What the datasheet of the `ATmega328P` (Atmel 7810D) says of its
//! peripherals, worked out here by hand and compared with what the Rust engine
//! does, cycle by cycle.
//!
//! simavr is no reference for most of this: it puts no PWM on the pins, sends
//! whole bytes instead of bits, and goes into an interrupt in no time. The
//! datasheet is, so nothing here needs a C library and all of it runs
//! everywhere:
//! `cargo test -p protobench-accuracy --test datasheet`.
//!
//! What is known not to be as the datasheet says is named beside each measure,
//! with how far it may be. The day it is right the test fails, and the name is
//! to be taken off.

use std::fmt::Display;

use protobench_accuracy::{Case, Measure, Reference, Unit};
use protobench_conformance::{Scenario, Trace, trace};
use protobench_contracts::{Hertz, Input, PinId, Span, Time, Volt};
use protobench_engine_avr::Atmega328p;

#[path = "../../../engine-avr/tests/asm/mod.rs"]
mod asm;
mod converter;
mod i2c;
mod interrupts;
mod power;
mod programs;
mod pwm;
mod refused;
mod serial_port;
mod spi;

use asm::{ldi, serial::line, sts};

fn uno(program: &[u16]) -> Atmega328p {
    Atmega328p::new(program, Hertz::new(16_000_000).unwrap(), Volt(5.0)).unwrap()
}

fn cycle(n: u64) -> Time {
    Time::from_ps(n * 62_500)
}

/// A voltage put on a pin at a cycle.
fn volts(at: u64, pin: PinId, volts: f64) -> (Time, Input) {
    let voltage = Some(Volt(volts));
    (cycle(at), Input::Pin { pin, voltage })
}

/// What a chip alone does to its pins in so many cycles, or what stopped it.
fn tried(program: &[u16], inputs: Vec<(Time, Input)>, cycles: u64) -> Result<Trace, String> {
    let scenario = Scenario {
        length: Span::from_ps(cycles * 62_500),
        inputs,
    };
    trace(&mut uno(program), &scenario, scenario.length).map_err(|error| error.detail)
}

fn follow(program: &[u16], inputs: Vec<(Time, Input)>, cycles: u64) -> Trace {
    tried(program, inputs, cycles).unwrap()
}

/// Writes a register, by its address in the data space: 3 cycles.
fn put(at: u16, value: u16) -> Vec<u16> {
    let [first, second] = sts(at, 16);
    vec![ldi(16, value), first, second]
}

/// Each time the chip moves a pin it holds to the other level, with the level.
fn edges(trace: &Trace, pin: PinId) -> Vec<(u64, bool)> {
    let mut last = None;
    let mut edges = Vec::new();
    for (at, held) in line(trace, pin) {
        let Some(level) = held else { continue };
        if last.is_some_and(|last| last != level) {
            edges.push((at, level));
        }
        last = Some(level);
    }
    edges
}

fn flips(trace: &Trace, pin: PinId) -> Vec<u64> {
    edges(trace, pin).into_iter().map(|(at, _)| at).collect()
}

/// The level the chip holds a pin at, given all it did to it.
fn level_at(line: &[(u64, Option<bool>)], at: u64) -> bool {
    let after = line.partition_point(|(when, _)| *when <= at);
    after > 0 && line[after - 1].1 == Some(true)
}

fn apart(found: u64, said: u64) -> f64 {
    f64::from(u32::try_from(found.abs_diff(said)).unwrap_or(u32::MAX))
}

/// Compares a number with what the datasheet says it is. Nothing found is a
/// difference of no size.
fn same<T: Display>(case: &mut Case, found: Option<u64>, said: u64, what: impl FnOnce() -> T) {
    let far = found.map_or(0.0, |found| apart(found, said));
    case.saw(found == Some(said), far, || {
        let found = found.map_or_else(|| "nothing".to_owned(), |found| found.to_string());
        format!("{}: {found}, not {said}", what())
    });
}

/// Keeps a measure, and holds it to the datasheet: everything the same but
/// the cases named, which are off by no more than what is beside each.
fn keep(id: &str, unit: Unit, cases: Vec<Case>, known: &[(&str, f64)]) {
    let measure = Measure {
        id: id.into(),
        against: Reference::Datasheet,
        unit,
        cases,
    };
    let told = measure.told();
    println!("{told}");
    measure.keep().unwrap();
    for (name, _) in known {
        let is_there = measure.cases.iter().any(|case| case.name == *name);
        assert!(is_there, "no case is called {name}");
    }
    for case in &measure.cases {
        assert!(case.compared > 0, "nothing compared: {}", case.name);
        match known.iter().find(|(name, _)| *name == case.name) {
            None => assert_eq!(case.matched, case.compared, "{told}"),
            Some((name, far)) => {
                let is_right = case.matched == case.compared;
                assert!(!is_right, "as the datasheet says now: {name}");
                assert!(case.worst <= *far, "{told}");
            }
        }
    }
}
