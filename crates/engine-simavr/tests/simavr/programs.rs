//! Whole programs, as people write them, on the Rust engine and on simavr:
//! sketches built by the Arduino core with the libraries everyone uses, and
//! the C of the examples. Every pin is compared edge by edge, and every byte
//! the serial port sends.
//!
//! The level is the same at every edge, or it is a difference. The time may be
//! a little apart, for a reason that is of simavr 1.6: it takes an interrupt in
//! no time, where the chip takes four cycles and four more to wake up
//! (datasheet, 6.7.1). The clock of the Arduino core interrupts every 16384
//! cycles, so a program that counts its own cycles falls behind by a few in
//! each, and one that waits for the clock is late or early by what is left of
//! a look at it.
//!
//! Left out, and measured against the datasheet alone, is what simavr does not
//! put on a pin: the pulses of `analogWrite`, and the wires of the SPI and of
//! the I²C.

use protobench_accuracy::{Case, Measure, Reference, Unit};
use protobench_conformance::{Scenario, trace};
use protobench_contracts::{Input, PinId, Span, Time, Volt};
use protobench_engine_avr::{Atmega328p, PINS, parse_hex, pb, pc, pd};

use super::asm::serial::{Format, RXD, TXD, cycle, frames, line, wave};
use super::serial::{ours, theirs};
use super::{SUPPLY, clock, simavr};

/// The cycles of a bit at 9600 baud and at 115200, as the Arduino core sets
/// the port up.
const SLOW: u64 = 1_664;
const QUICK: u64 = 136;

/// Cycles in a millisecond.
const MS: u64 = 16_000;

/// How far apart two edges may be, in cycles: what a look at the clock takes,
/// and then so much for each interrupt of the clock until there.
const LOOK: u64 = 200;
const EACH: u64 = 10;
const CLOCK: u64 = 16_384;

struct Program {
    name: &'static str,
    hex: &'static str,
    /// How long it runs, in ms.
    length: u64,
    /// What is put on its pins: when, in µs, and how many volts.
    inputs: Vec<(u64, PinId, f64)>,
    /// The cycles of a bit, when it says something.
    says: Option<u64>,
    /// How much more its edges may be apart, in cycles: a loop of it, when it
    /// looks at a pin once in each.
    turn: u64,
    /// How many edges it has to have at least, or nothing was compared.
    edges: u64,
}

impl Program {
    fn new(name: &'static str, hex: &'static str, length: u64, edges: u64) -> Self {
        Self {
            name,
            hex,
            length,
            inputs: Vec::new(),
            says: None,
            turn: 0,
            edges,
        }
    }

    fn with(mut self, inputs: &[(u64, PinId, f64)]) -> Self {
        self.inputs.extend(inputs);
        self.inputs.sort_by_key(|(at, ..)| *at);
        self
    }

    fn turning(mut self, turn: u64) -> Self {
        self.turn = turn;
        self
    }

    fn saying(mut self, bit: u64) -> Self {
        self.says = Some(bit);
        self
    }

    /// Runs it on both and compares all it did.
    fn compared(&self) -> Vec<Case> {
        let program = parse_hex(self.hex).unwrap();
        let end = self.length * MS;
        let inputs = self.inputs.iter().map(|&(at, pin, volts)| {
            let voltage = Some(Volt(volts));
            (Time::ZERO + Span::from_us(at), Input::Pin { pin, voltage })
        });
        let scenario = Scenario {
            length: Span::from_ps(end * 62_500),
            inputs: inputs.collect(),
        };
        let whole = scenario.length;
        let mut rust = Atmega328p::new(&program, clock(), SUPPLY).unwrap();
        let ours = trace(&mut rust, &scenario, whole)
            .unwrap_or_else(|error| panic!("{error}, {}", self.name));
        let mut chip = simavr(&program);
        let theirs = trace(&mut chip, &scenario, whole)
            .unwrap_or_else(|error| panic!("simavr: {error}, {}", self.name));

        let mut pins = Case::new(self.name);
        for pin in (0..PINS.len()).map(|n| PinId(u16::try_from(n).unwrap())) {
            // simavr has no wave on these: what they say is compared below.
            if [RXD, TXD].contains(&pin) {
                continue;
            }
            let (a, b) = (edges(&line(&ours, pin)), edges(&line(&theirs, pin)));
            let most = a.len().max(b.len());
            for n in 0..most {
                let (a, b) = (a.get(n), b.get(n));
                let at = a.or(b).map_or(0, |(at, _)| *at);
                let allowed = LOOK + self.turn + at / CLOCK * EACH;
                let (is_alike, apart) = match (a, b) {
                    (Some(a), Some(b)) => {
                        let apart = a.0.abs_diff(b.0);
                        (a.1 == b.1 && apart <= allowed, apart)
                    }
                    // The last of one may fall after the end of the other.
                    _ if at + allowed >= end => continue,
                    _ => (false, 0),
                };
                let apart = f64::from(u32::try_from(apart).unwrap());
                pins.saw(is_alike, apart, || {
                    format!("edge {n} of {pin:?}: {a:?} and {b:?}, {allowed} cycles allowed")
                });
            }
        }
        assert!(
            pins.compared >= self.edges,
            "only {} edges: {}",
            pins.compared,
            self.name
        );
        let mut cases = vec![pins];

        if let Some(bit) = self.says {
            let edges: Vec<_> = line(&ours, TXD)
                .into_iter()
                .filter_map(|(at, level)| Some((at, level?)))
                .collect();
            let sent = frames(&edges, bit, Format::PLAIN, end);
            let told: Vec<u8> = chip.sent().iter().map(|(_, byte)| *byte).collect();
            let sent: Vec<u16> = sent.into_iter().map(|(_, byte)| byte).collect();
            cases.push(said(format!("{}, what it says", self.name), &sent, &told));
        }
        cases
    }
}

/// The edges among what was done to a pin: where it is let go, or held at
/// another level.
fn edges(line: &[(u64, Option<bool>)]) -> Vec<(u64, Option<bool>)> {
    let mut last = None;
    let mut edges = line.to_vec();
    edges.retain(|(_, level)| std::mem::replace(&mut last, Some(*level)) != Some(*level));
    edges
}

/// The bytes of both, one by one. What one was still sending when the time was
/// over is left out: simavr tells of a byte when it is written, and the wire
/// of ours when it is over.
fn said(name: String, ours: &[u16], theirs: &[u8]) -> Case {
    let mut case = Case::new(name);
    let both = ours.len().min(theirs.len());
    assert!(
        both >= 20 && ours.len().abs_diff(theirs.len()) <= 2 + both / 8,
        "{} and {} bytes: {}",
        ours.len(),
        theirs.len(),
        case.name
    );
    for (n, (a, b)) in ours.iter().zip(theirs).enumerate() {
        case.saw(*a == u16::from(*b), 0.0, || {
            format!("byte {n}: {a:#04x} and {b:#04x}")
        });
    }
    case
}

macro_rules! sketch {
    ($name:literal, $length:expr, $edges:expr) => {
        Program::new(
            concat!("sketch ", $name),
            include_str!(concat!("../../../accuracy/programs/", $name, ".hex")),
            $length,
            $edges,
        )
    };
}

macro_rules! example {
    ($name:literal, $length:expr, $edges:expr) => {
        Program::new(
            concat!("example ", $name),
            include_str!(concat!("../../../../examples/", $name, "/", $name, ".hex")),
            $length,
            $edges,
        )
    };
}

/// A pin that goes up and down: from when, every how much and for how long
/// high, all in µs, and until when.
fn square(pin: PinId, from: u64, every: u64, high: u64, until: u64) -> Vec<(u64, PinId, f64)> {
    let mut all = vec![(0, pin, 0.0)];
    let mut at = from;
    while at + high < until {
        all.extend([(at, pin, 5.0), (at + high, pin, 0.0)]);
        at += every;
    }
    all
}

fn programs() -> Vec<Program> {
    let press = |at: u64, volts: f64| {
        // It bounces before it stays.
        [
            (at, pd(2), volts),
            (at + 300, pd(2), 5.0 - volts),
            (at + 700, pd(2), volts),
            (at + 1_100, pd(2), 5.0 - volts),
            (at + 1_300, pd(2), volts),
        ]
    };
    let mut pressed = vec![(0, pd(2), 5.0)];
    for (n, at) in (0..8).zip((50_400..).step_by(61_300)) {
        pressed.extend(press(at, if n % 2 == 0 { 0.0 } else { 5.0 }));
    }
    let knob: Vec<_> = [0.4, 1.0, 3.4, 4.6, 2.2, 1.6]
        .into_iter()
        .zip((0..).step_by(20_000))
        .map(|(volts, at)| (at, pc(0), volts))
        .collect();
    // Clicks of an encoder: one contact, then the other.
    let mut clicks = vec![(0, pd(4), 5.0), (0, pd(2), 5.0), (0, pd(3), 5.0)];
    for at in (20_000..400_000).step_by(40_000) {
        clicks.extend([
            (at, pd(2), 0.0),
            (at + 5_000, pd(3), 0.0),
            (at + 10_000, pd(2), 5.0),
            (at + 15_000, pd(3), 5.0),
        ]);
    }
    vec![
        sketch!("blink", 2_050, 20),
        sketch!("button", 600, 4).with(&pressed).turning(CLOCK),
        sketch!("tones", 900, 1_000),
        sketch!("sweep", 1_200, 60),
        sketch!("states", 2_000, 60),
        sketch!("shift", 400, 5_000),
        sketch!("strip", 300, 5_000),
        sketch!("second", 300, 300),
        sketch!("knob", 120, 8).with(&knob).turning(4_000),
        sketch!("numbers", 150, 0).saying(QUICK),
        sketch!("pulses", 300, 100)
            .with(&square(pd(7), 1_000, 9_700, 700, 150_000))
            .with(&square(pd(7), 160_000, 9_700, 1_800, 300_000)[1..])
            .with(&square(pd(2), 500, 7_300, 2_000, 300_000))
            .turning(100),
        example!("blink", 2_000, 2),
        example!("crossing", 3_000, 4).with(&[
            (0, pb(0), 5.0),
            (0, pb(1), 5.0),
            (300_000, pb(0), 0.0),
            (420_000, pb(0), 5.0),
        ]),
        example!("nightlight", 1_000, 2).with(&[(0, pd(2), 0.0), (300_000, pd(2), 5.0)]),
        example!("fan", 1_000, 20).with(&[(0, pc(0), 1.1), (0, pc(1), 3.3)]),
        example!("parking", 1_000, 20).with(&square(pd(3), 2_000, 60_000, 2_000, 1_000_000)),
        example!("melody", 1_500, 500),
        example!("rainbow", 200, 1_000),
        example!("safe", 300, 40).with(&[
            (0, pd(2), 5.0),
            (0, pd(3), 5.0),
            (0, pd(4), 5.0),
            (0, pd(5), 5.0),
        ]),
        example!("volume", 500, 2).with(&clicks).saying(SLOW),
    ]
}

/// A sketch that answers: what it is told goes to ours as a wave on its pin
/// and to simavr as bytes, for it has no wave.
fn answers() -> Case {
    let program = parse_hex(include_str!("../../../accuracy/programs/echo.hex")).unwrap();
    let told = b"Hello, World! 0123456789 The quick brown fox jumps over the LAZY dog.\r\n";
    let (mut inputs, mut comes) = (vec![(cycle(0), high(RXD))], Vec::new());
    for (n, &byte) in (0..).zip(told) {
        let at = 20 * MS + n * 12 * SLOW;
        let levels = Format::PLAIN.levels(u16::from(byte));
        inputs.extend(wave(RXD, at, SLOW, &levels));
        comes.push((at, byte));
    }
    let cycles = 20 * MS + 100 * 12 * SLOW;
    let (_, sent) = ours(&program, inputs, cycles, (SLOW, Format::PLAIN), "echo");
    let (_, heard) = theirs(&program, &comes, cycles, "echo");
    assert_eq!(sent.len(), told.len() + "ready\r\n".len());
    said("sketch echo, what it says".into(), &sent, &heard)
}

fn high(pin: PinId) -> Input {
    Input::Pin {
        pin,
        voltage: Some(SUPPLY),
    }
}

#[test]
#[ignore = "needs tools/simavr-bridge"]
fn whole_programs_do_what_they_do_in_simavr() {
    let programs = programs();
    let mut cases: Vec<Case> = std::thread::scope(|scope| {
        let running: Vec<_> = programs
            .iter()
            .map(|program| scope.spawn(|| program.compared()))
            .collect();
        let found = running.into_iter().map(|one| one.join().unwrap());
        found.flatten().filter(|case| case.compared > 0).collect()
    });
    cases.push(answers());
    let measure = Measure {
        id: "programs".into(),
        against: Reference::Simavr,
        unit: Unit::Cycles,
        cases,
    };
    println!("{}", measure.told());
    for case in &measure.cases {
        println!("  {}: {}, {} cycles", case.name, case.compared, case.worst);
    }
    measure.keep().unwrap();
    assert!(measure.is_whole(), "{}", measure.told());
}
