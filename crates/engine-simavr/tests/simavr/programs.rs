//! Whole programs, as people write them, on the Rust engine and on simavr:
//! sketches built by the Arduino core with the libraries everyone uses, and
//! the C of the examples. Every pin is compared edge by edge, and every byte
//! the serial port sends.
//!
//! The level is the same at every edge, or it is a difference. The time may be
//! a little apart, for a reason that is of simavr 1.6: it takes an interrupt in
//! no time, where the chip takes four cycles and four more to wake up
//! (datasheet, 6.7.1). A program that waits for the clock of the Arduino core is
//! late or early by what is left of a look at it. One that counts its own
//! cycles falls behind by a few in each interrupt of that clock, which are
//! 16384 cycles apart, and says so here with `drifting`.
//!
//! Left out, and measured against the datasheet alone, is what simavr does not
//! put on a pin: the pulses of `analogWrite`, and the wires of the SPI and of
//! the I²C.

use protobench_accuracy::{Case, Measure, Reference, Unit};
use protobench_conformance::{Scenario, trace};
use protobench_contracts::{Input, PinId, Span, Time, Volt};
use protobench_engine_avr::{Atmega2560, parse_hex, pb, pc, pd};

use super::SUPPLY;
use super::asm::serial::{Format, RXD, cycle, frames, line, wave};
use super::rig::{MEGA, Rig, UNO};
use super::serial::{ONLY, Port, ours, theirs};

/// The cycles of a bit at 9600 baud and at 115200, as the Arduino core sets
/// the port up.
const SLOW: u64 = 1_664;
const QUICK: u64 = 136;

/// Cycles in a millisecond.
const MS: u64 = 16_000;

/// How far apart two edges may be, in cycles: what a look at the clock takes.
const LOOK: u64 = 250;
/// Cycles between two interrupts of the clock of the Arduino core.
const CLOCK: u64 = 16_384;
/// Longer than this with no edge, in cycles, is a rest between two notes.
const REST: u64 = 10 * MS;

struct Program {
    rig: Rig,
    name: &'static str,
    hex: &'static str,
    /// How long it runs, in ms.
    length: u64,
    /// What is put on its pins: when, in µs, and how many volts.
    inputs: Vec<(u64, PinId, f64)>,
    /// The serial ports it says something on, with the cycles of a bit.
    says: Vec<(Port, u64)>,
    /// The outputs a timer moves by itself, which simavr puts on no pin, as
    /// [`pulses`] has them.
    pulses: Vec<PinId>,
    /// How much more its edges may be apart, in cycles: a loop of it, when it
    /// looks at a pin once in each.
    turn: u64,
    /// And how much more for every [`CLOCK`] cycles it has run.
    drift: u64,
    /// A tune: each edge is timed from the one before.
    is_tune: bool,
    /// How many edges it has to have at least, or nothing was compared.
    edges: u64,
}

impl Program {
    fn new(name: &'static str, hex: &'static str, length: u64, edges: u64) -> Self {
        Self {
            rig: UNO,
            name,
            hex,
            length,
            inputs: Vec::new(),
            says: Vec::new(),
            pulses: Vec::new(),
            turn: 0,
            drift: 0,
            is_tune: false,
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

    fn drifting(mut self, drift: u64) -> Self {
        self.drift = drift;
        self
    }

    /// The core starts each note with the timer comparing with zero, which
    /// has brought its flag up on the chip (17.11.7) and never does in simavr
    /// 1.6. So the first edge of a note comes half a wave sooner on the chip,
    /// and all the others with it: what is compared is the notes, and not when
    /// each starts.
    fn tuned(mut self) -> Self {
        self.is_tune = true;
        self
    }

    /// How far apart the edge `n` is on both, in cycles, if that is compared.
    fn apart(&self, ours: &[Edge], theirs: &[Edge], n: usize) -> Option<u64> {
        let (a, b) = (ours[n].0, theirs[n].0);
        if !self.is_tune {
            return Some(a.abs_diff(b));
        }
        // The first is the pin becoming an output, and is no wave.
        let before = n.checked_sub(1).filter(|before| *before > 0)?;
        let (a, b) = (a - ours[before].0, b - theirs[before].0);
        (a.max(b) < REST).then(|| a.abs_diff(b))
    }

    fn saying(mut self, bit: u64) -> Self {
        self.says.push((ONLY, bit));
        self
    }

    /// On the larger chip, with these its serial ports, from the first on, and
    /// the cycles of a bit of each.
    fn on_mega(mut self, says: &[u64]) -> Self {
        self.rig = MEGA;
        self.says = Port::all(MEGA)
            .into_iter()
            .zip(says.iter().copied())
            .collect();
        self
    }

    /// With these the pins that simavr does not move.
    fn pulsing(mut self, pulses: &[(PinId, u64, Option<u64>)]) -> Self {
        self.pulses = pulses.iter().map(|(pin, ..)| *pin).collect();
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
        let ours = trace(&mut *self.rig.ours(&program), &scenario, whole)
            .unwrap_or_else(|error| panic!("{error}, {}", self.name));
        let mut chip = self.rig.simavr(&program);
        let theirs = trace(&mut chip, &scenario, whole)
            .unwrap_or_else(|error| panic!("simavr: {error}, {}", self.name));

        let mut pins = Case::new(self.name);
        let count = u16::try_from(self.rig.pins().len()).unwrap();
        for pin in (0..count).map(PinId) {
            // simavr has no wave on these: what they say is compared below.
            let of = |port: &Port| [port.rxd, port.txd].contains(&pin);
            let has_wire = if self.rig.is_mega() {
                self.says.iter().any(|(port, _)| of(port))
            } else {
                of(&ONLY)
            };
            if has_wire || self.pulses.contains(&pin) {
                continue;
            }
            let (a, b) = (edges(&line(&ours, pin)), edges(&line(&theirs, pin)));
            let both = a.len().min(b.len());
            for n in 0..both {
                let allowed = LOOK + self.turn + a[n].0 / CLOCK * self.drift;
                let Some(apart) = self.apart(&a, &b, n) else {
                    continue;
                };
                let is_alike = a[n].1 == b[n].1 && apart <= allowed;
                let apart = f64::from(u32::try_from(apart).unwrap());
                pins.saw(is_alike, apart, || {
                    let (a, b) = (a[n], b[n]);
                    format!("edge {n} of {pin:?}: {a:?} and {b:?}, {allowed} cycles allowed")
                });
            }
            // The last of one may fall after the end of the other.
            let late = if self.is_tune {
                2 * CLOCK
            } else {
                LOOK + self.turn
            };
            let late = late + end / CLOCK * self.drift;
            for (at, level) in a[both..].iter().chain(&b[both..]) {
                if at + late < end {
                    pins.saw(false, 0.0, || {
                        format!("only one has {pin:?} at {level:?} at {at}")
                    });
                }
            }
        }
        let compared = pins.compared;
        if compared < self.edges {
            pins.saw(false, 0.0, || format!("only {compared} edges"));
        }
        let mut cases = vec![pins];

        for &(port, bit) in &self.says {
            let edges: Vec<_> = line(&ours, port.txd)
                .into_iter()
                .filter_map(|(at, level)| Some((at, level?)))
                .collect();
            let sent = frames(&edges, bit, Format::PLAIN, end);
            let told = chip.sent_on(port.n.into()).iter();
            let told: Vec<u8> = told.map(|(_, byte)| *byte).collect();
            let sent: Vec<u16> = sent.into_iter().map(|(_, byte)| byte).collect();
            let name = if self.rig.is_mega() {
                format!("{}, what port {} says", self.name, port.n)
            } else {
                format!("{}, what it says", self.name)
            };
            cases.push(said(name, &sent, &told));
        }
        cases
    }
}

/// When, and to which level; none is a pin let go.
type Edge = (u64, Option<bool>);

/// The edges among what was done to a pin: where it is let go, or held at
/// another level.
fn edges(line: &[Edge]) -> Vec<Edge> {
    let mut last = None;
    let mut edges = line.to_vec();
    edges.retain(|(_, level)| last.replace(*level) != Some(*level));
    edges
}

/// The bytes of both, one by one. What one was still sending when the time was
/// over is left out: simavr tells of a byte when it is written, and the wire
/// of ours when it is over.
fn said(name: String, ours: &[u16], theirs: &[u8]) -> Case {
    let mut case = Case::new(name);
    let both = ours.len().min(theirs.len());
    if both < 10 || ours.len().abs_diff(theirs.len()) > 2 + both / 8 {
        case.saw(false, 0.0, || {
            format!("{} and {} bytes", ours.len(), theirs.len())
        });
    }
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

macro_rules! mega {
    ($name:literal, $length:expr, $edges:expr) => {
        Program::new(
            concat!("sketch ", $name, " on a Mega 2560"),
            include_str!(concat!("../mega/", $name, ".hex")),
            $length,
            $edges,
        )
    };
}

/// Programs of an Arduino Mega 2560, on what it has and an Uno has not: pins
/// of all its ports, its four serial ports, the inputs A8 to A15, timers 3 to
/// 5, and more than 128 KB of flash. All but one were made by arduino-cli for
/// `arduino:avr:mega`, and `waves` by avr-gcc from C with no core.
fn on_mega() -> Vec<Program> {
    // Under the lowest reference, and over it. Of each, half the number is the
    // same whether the most is 1024, as on the chip, or 1023, as in simavr.
    let volts = [0.143, 0.708, 1.022, 1.353, 1.958, 2.554, 3.053, 4.363];
    let inputs: Vec<_> = (0..8)
        .zip(volts)
        .map(|(bit, volts)| (0, Atmega2560::pin('K', bit).unwrap(), volts))
        .collect();
    vec![
        mega!("blink", 600, 80).on_mega(&[]),
        mega!("analog", 120, 0).with(&inputs).on_mega(&[QUICK]),
        mega!("pwm", 300, 90).on_mega(&[]).pulsing(&pulses()),
        mega!("waves", 100, 5_000).on_mega(&[]),
        mega!("far", 200, 1_000).drifting(20).on_mega(&[QUICK]),
    ]
}

/// The outputs of timers 3, 4 and 5 in the sketch `pwm`: every how many cycles
/// each rises, and for how many it stays high. The second of timer 3 has
/// another length each time.
fn pulses() -> Vec<(PinId, u64, Option<u64>)> {
    let pin = |port, bit| Atmega2560::pin(port, bit).unwrap();
    let each = |divided: u64, top: u64, outputs: [(PinId, Option<u64>); 3]| {
        // High from 0 to the compare value, that one too (17.9.3).
        outputs.map(|(pin, compare)| {
            let high = compare.map(|compare| (compare + 1) * divided);
            (pin, (top + 1) * divided, high)
        })
    };
    let third = [('E', 3), ('E', 4), ('E', 5)].map(|(port, bit)| pin(port, bit));
    let fourth = [('H', 3), ('H', 4), ('H', 5)].map(|(port, bit)| pin(port, bit));
    let fifth = [('L', 3), ('L', 4), ('L', 5)].map(|(port, bit)| pin(port, bit));
    [
        each(
            64,
            511,
            [
                (third[0], Some(50)),
                (third[1], None),
                (third[2], Some(400)),
            ],
        ),
        each(
            8,
            1_999,
            [
                (fourth[0], Some(199)),
                (fourth[1], Some(999)),
                (fourth[2], Some(1_799)),
            ],
        ),
        each(
            8,
            1_023,
            [
                (fifth[0], Some(100)),
                (fifth[1], Some(500)),
                (fifth[2], Some(900)),
            ],
        ),
    ]
    .concat()
}

/// What simavr does not put on a pin, the pulses the timers make by themselves,
/// is held to the datasheet, and needs no simavr.
#[test]
fn a_sketch_of_a_mega_has_the_pulses_the_datasheet_says_on_nine_outputs() {
    let program = parse_hex(include_str!("../mega/pwm.hex")).unwrap();
    let scenario = Scenario {
        length: Span::from_ms(300),
        inputs: Vec::new(),
    };
    let ours = trace(&mut *MEGA.ours(&program), &scenario, scenario.length).unwrap();
    for (pin, every, high) in pulses() {
        let edges = edges(&line(&ours, pin));
        let to = |level| edges.iter().filter(move |(_, to)| *to == Some(level));
        let rises: Vec<u64> = to(true).map(|(at, _)| *at).collect();
        // The first fall is the pin becoming an output.
        let falls = to(false).map(|(at, _)| *at).skip(1);
        // What is left of the 300 ms once the core has started.
        assert!(rises.len() as u64 >= 4_780_000 / every, "{pin:?}");
        for pair in rises.windows(2) {
            assert_eq!(pair[1] - pair[0], every, "{pin:?} at {}", pair[0]);
        }
        let mut lengths: Vec<u64> = rises
            .iter()
            .zip(falls)
            .map(|(up, down)| down - up)
            .collect();
        if let Some(high) = high {
            assert!(
                lengths.iter().all(|length| *length == high),
                "{pin:?}: {lengths:?}"
            );
        } else {
            // The first pulse comes with the second round, and its new length.
            lengths.truncate(8);
            let steps = [250, 300, 350, 50, 100, 150, 200, 250].map(|compare| (compare + 1) * 64);
            assert_eq!(lengths, steps, "{pin:?}");
        }
    }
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
        sketch!("button", 600, 4).with(&pressed),
        sketch!("tones", 900, 1_000).tuned(),
        sketch!("sweep", 1_200, 60),
        sketch!("states", 2_000, 60),
        sketch!("shift", 400, 5_000).drifting(5),
        sketch!("strip", 300, 5_000),
        sketch!("second", 300, 300),
        sketch!("knob", 120, 8).with(&knob).turning(4_000),
        sketch!("numbers", 150, 0).saying(QUICK),
        sketch!("pulses", 300, 100)
            .with(&square(pd(7), 1_000, 9_700, 700, 150_000))
            .with(&square(pd(7), 160_000, 9_700, 1_800, 300_000)[1..])
            .with(&square(pd(2), 500, 7_300, 2_000, 300_000)),
        example!("blink", 2_000, 2),
        example!("crossing", 3_000, 4).with(&[
            (0, pb(0), 5.0),
            (0, pb(1), 5.0),
            (300_000, pb(0), 0.0),
            (420_000, pb(0), 5.0),
        ]),
        example!("nightlight", 1_000, 2).with(&[(0, pd(2), 0.0), (300_000, pd(2), 5.0)]),
        example!("fan", 1_000, 20)
            .with(&[(0, pc(0), 1.1), (0, pc(1), 3.3)])
            // It waits for one conversion after the other.
            .drifting(10),
        example!("parking", 1_000, 20).with(&square(pd(3), 2_000, 60_000, 2_000, 1_000_000)),
        example!("melody", 1_500, 500),
        example!("rainbow", 200, 1_000),
        example!("safe", 300, 40).with(&[
            (0, pd(2), 5.0),
            (0, pd(3), 5.0),
            (0, pd(4), 5.0),
            (0, pd(5), 5.0),
        ]),
        example!("turntable", 1_000, 100).with(&[
            (0, pd(2), 5.0),
            (50_000, pd(2), 0.0),
            (150_000, pd(2), 5.0),
        ]),
        example!("conveyor", 1_000, 1_000).with(&[
            (0, pd(2), 5.0),
            (50_000, pd(2), 0.0),
            (150_000, pd(2), 5.0),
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
    let (_, sent) = ours(
        ONLY,
        &program,
        inputs,
        cycles,
        (SLOW, Format::PLAIN),
        "echo",
    );
    let (_, heard) = theirs(ONLY, &program, &comes, cycles, "echo");
    assert_eq!(sent.len(), told.len() + "ready\r\n".len());
    said("sketch echo, what it says".into(), &sent, &heard)
}

/// A sketch that says something on each of the four serial ports of a Mega, and
/// sends back on each what it hears there, one more. Each hears another text,
/// all of them at once.
fn four_answer() -> Vec<Case> {
    let program = parse_hex(include_str!("../mega/ports.hex")).unwrap();
    // The cycles of a bit as the core sets each up: 115200, 57600, 38400 and
    // 9600 baud. The second is the one rate at which it does not double the
    // clock of the port.
    let bits = [QUICK, 272, 416, SLOW];
    let texts: [&[u8]; 4] = [b"one, two, three", b"QUATRO", b"5, 6, 7, 8!", b"nove e dez"];
    let ports: Vec<_> = Port::all(MEGA).into_iter().zip(bits).zip(texts).collect();
    let mut inputs: Vec<_> = ports
        .iter()
        .map(|((port, _), _)| (cycle(0), high(port.rxd)))
        .collect();
    for ((port, bit), text) in &ports {
        for (n, &byte) in (0..).zip(*text) {
            let at = 20 * MS + n * 12 * SLOW;
            inputs.extend(wave(port.rxd, at, *bit, &Format::PLAIN.levels(byte.into())));
        }
    }
    inputs.sort_by_key(|(at, _)| *at);
    let cycles = 20 * MS + 20 * 12 * SLOW;
    let mut cases = Vec::new();
    for ((port, bit), text) in &ports {
        let how = (*bit, Format::PLAIN);
        let (_, sent) = ours(*port, &program, inputs.clone(), cycles, how, "ports");
        let comes: Vec<_> = (0..)
            .zip(*text)
            .map(|(n, byte)| (20 * MS + n * 12 * SLOW, *byte))
            .collect();
        let (_, heard) = theirs(*port, &program, &comes, cycles, "ports");
        let expected = format!("port {}\r\n", port.n).into_bytes();
        let expected = expected.into_iter().chain(text.iter().map(|byte| byte + 1));
        assert_eq!(sent, expected.map(u16::from).collect::<Vec<_>>());
        let name = format!("sketch ports on a Mega 2560, what port {} answers", port.n);
        cases.push(said(name, &sent, &heard));
    }
    cases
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
    whole_programs("programs", &programs(), vec![answers()]);
}

#[test]
#[ignore = "needs tools/simavr-bridge"]
fn whole_programs_of_a_mega_do_what_they_do_in_simavr() {
    whole_programs("programs-atmega2560", &on_mega(), four_answer());
}

fn whole_programs(id: &str, programs: &[Program], answers: Vec<Case>) {
    let mut cases: Vec<Case> = std::thread::scope(|scope| {
        let running: Vec<_> = programs
            .iter()
            .map(|program| scope.spawn(move || program.compared()))
            .collect();
        let found = running.into_iter().map(|one| one.join().unwrap());
        found.flatten().filter(|case| case.compared > 0).collect()
    });
    cases.extend(answers);
    let measure = Measure {
        id: id.into(),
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
