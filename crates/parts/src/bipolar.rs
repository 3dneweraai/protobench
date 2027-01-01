//! A stepper motor with two coils, as a 3D printer has, and the little board
//! that drives it, an A4988.
//!
//! A motor of these is fed far more volts than its coils would stand, so that
//! their current comes fast, and the driver cuts them off and on again some
//! 30,000 times a second to keep the current where its screw says. Here the
//! driver puts on each coil the voltage that comes to on average: the current
//! is the same, and the whistle is not there.

use protobench_contracts::{
    Descriptor, Drive, Engine, EngineError, Input, Ohm, Output, PinId, Span, Stop, Time, Volt,
    snapshots, state,
};

use crate::{
    Dial,
    modules::{describe, hear},
    stepper::{Make, Rotor},
};

/// A motor of 200 steps a turn and two coils of 1.7 A, a NEMA 17 as most
/// printers have.
///
/// Its coils are resistors on the bench: this is what they turn. With nothing
/// on its shaft it starts at up to some 1,200 steps a second, and taken there
/// little by little it goes on at some 2,500: what is usual on a table, and
/// not what each motor does, which depends on its volts too.
#[derive(Debug)]
pub struct BipolarStepper {
    descriptor: Descriptor,
    volts: [f64; 4],
    rotor: Rotor,
    /// The current its coils were last felt with, as a part of what they are
    /// made for.
    field: [f64; 2],
    /// When it is looked at next: at once after its pins moved, and then while
    /// it does.
    look: Option<Time>,
    is_told: bool,
    now: Time,
}
state!(struct BipolarStepper {
    volts, rotor, field, look, is_told, now,
} leaves { descriptor });

impl BipolarStepper {
    /// The ends of the first coil.
    pub const A: [PinId; 2] = [PinId(0), PinId(1)];
    /// The ends of the second.
    pub const B: [PinId; 2] = [PinId(2), PinId(3)];
    /// What each coil is, in ohms.
    pub const COIL: f64 = 1.5;
    /// The current each is made for, in amperes.
    pub const RATED: f64 = 1.7;
    /// Steps in a turn.
    pub const STEPS: f64 = 200.0;

    const MAKE: Make = Make {
        pull: 1_000_000.0,
        drag: 300.0,
        friction: 55_000.0,
    };
    const LOOK: Span = Span::from_ms(1);

    /// A motor at rest.
    pub fn new() -> Self {
        Self {
            descriptor: describe("nema17", &["A+", "A-", "B+", "B-"]),
            volts: [0.0; 4],
            rotor: Rotor::new(Self::MAKE),
            field: [0.0; 2],
            look: None,
            is_told: false,
            now: Time::ZERO,
        }
    }

    /// How far it turned since it was made, in degrees. More is where a
    /// current that goes in by A+ and then by B+ takes it.
    pub fn degrees(&self) -> f64 {
        self.steps() / Self::STEPS * 360.0
    }

    /// The same in whole steps.
    pub fn steps(&self) -> f64 {
        self.rotor.place
    }

    /// How many steps it was told to take and did not.
    pub fn lost(&self) -> f64 {
        self.rotor.lost()
    }

    /// The current in each coil, in amperes.
    pub fn amperes(&self) -> [f64; 2] {
        let [a, b, c, d] = self.volts;
        [a - b, c - d].map(|volts| volts / Self::COIL)
    }
}

impl Default for BipolarStepper {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine for BipolarStepper {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        self.look
    }

    fn advance(&mut self, deadline: Time, _: &mut Vec<Output>) -> Result<Stop, EngineError> {
        while let Some(at) = self.look.filter(|at| *at <= deadline) {
            if std::mem::take(&mut self.is_told) {
                // Its four wires by now are where they were to go.
                let field = self.amperes().map(|amperes| amperes / Self::RATED);
                let moved = |(a, b): (f64, f64)| (a - b).abs() > 1e-3;
                if field.into_iter().zip(self.field).any(moved) {
                    self.field = field;
                    self.rotor.feel(at, field);
                }
            }
            self.rotor.pass(at);
            self.look = (!self.rotor.is_still).then(|| at + Self::LOOK);
        }
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        hear(&mut self.volts, input)?;
        (self.look, self.is_told) = (Some(at), true);
        Ok(())
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    snapshots!();
}

/// The A4988 on its red board: a step of the motor for each rise of STEP,
/// whole or in parts, with the current its screw is set to.
#[derive(Debug)]
pub struct StepDriver {
    descriptor: Descriptor,
    /// What its screw is set to, in amperes.
    limit: Dial,
    volts: [f64; 15],
    /// Its inputs, by the pins they are: whether each is high.
    high: [bool; 8],
    /// Where it is in the turn of the field, in sixteenths of a step, 64 of
    /// them.
    place: u8,
    /// When STEP last rose, or fell, and whether that was long enough.
    edge: Time,
    /// Until when it is not awake enough to step.
    wakes: Time,
    /// What each coil seems to be, in ohms, and the voltage it was given.
    ohms: [f64; 2],
    given: [f64; 2],
    shown: [Drive; 4],
    is_told: bool,
    now: Time,
}
state!(struct StepDriver {
    limit, volts, high, place, edge, wakes, ohms, given, shown, is_told, now,
} leaves { descriptor });

/// Its inputs, by their place among its pins.
const ENABLE: usize = 0;
const MS1: usize = 1;
const RESET: usize = 4;
const SLEEP: usize = 5;
const STEP: usize = 6;
const DIR: usize = 7;

impl StepDriver {
    /// Its pins, in the order of the board: down one side and up the other.
    pub const PINS: [&'static str; 15] = [
        "ENABLE", "MS1", "MS2", "MS3", "RESET", "SLEEP", "STEP", "DIR", "VDD", "GND", "1A", "1B",
        "2A", "2B", "VMOT",
    ];
    /// Off while it is high. With nothing on it, it is low.
    pub const ENABLE: PinId = PinId(0);
    /// How small the steps are. With nothing on them, low, they are whole.
    pub const MS: [PinId; 3] = [PinId(1), PinId(2), PinId(3)];
    /// Off, and back to where it starts, while it is low. The board leaves it
    /// to its own.
    pub const RESET: PinId = PinId(4);
    /// Asleep while it is low. With nothing on it, it is high.
    pub const SLEEP: PinId = PinId(5);
    /// A step as it rises.
    pub const STEP: PinId = PinId(6);
    /// Which way.
    pub const DIR: PinId = PinId(7);
    /// What feeds its logic, 3 to 5.5 V.
    pub const VDD: PinId = PinId(8);
    /// Ground.
    pub const GND: PinId = PinId(9);
    /// The first coil.
    pub const COIL_1: [PinId; 2] = [PinId(10), PinId(11)];
    /// The second.
    pub const COIL_2: [PinId; 2] = [PinId(12), PinId(13)];
    /// What feeds the motor, 8 to 35 V.
    pub const VMOT: PinId = PinId(14);

    /// What each of its switches keeps for itself.
    const SWITCH: f64 = 0.32;
    /// The shortest STEP may be high, or low.
    const PULSE: Span = Span::from_us(1);
    /// From when it is woken to its first step.
    const WAKES: Span = Span::from_ms(1);
    /// Half way between its coils: where it starts.
    const HOME: u8 = 8;
    /// A coil that lets less through than this is not there.
    const NOTHING: f64 = 1e-3;

    /// A driver, and what its screw is set to, in amperes.
    pub fn new(limit: Dial) -> Self {
        Self {
            descriptor: describe("a4988", &Self::PINS),
            limit,
            volts: [0.0; 15],
            high: [false; 8],
            place: Self::HOME,
            edge: Time::ZERO,
            wakes: Time::ZERO,
            ohms: [1.0; 2],
            given: [0.0; 2],
            shown: [Drive::HighZ; 4],
            is_told: true,
            now: Time::ZERO,
        }
    }

    /// Whether its logic has power.
    fn is_fed(&self) -> bool {
        self.volts[8] - self.volts[9] >= 3.0
    }

    /// What feeds the motor.
    fn motor(&self) -> f64 {
        self.volts[14] - self.volts[9]
    }

    /// Whether it holds the motor.
    pub fn is_on(&self) -> bool {
        self.is_fed()
            && self.motor() >= 8.0
            && !self.high[ENABLE]
            && self.high[RESET]
            && self.high[SLEEP]
    }

    /// How many sixteenths of a step it takes at a time.
    pub fn sixteenths(&self) -> u8 {
        match [self.high[MS1], self.high[MS1 + 1], self.high[MS1 + 2]] {
            [false, false, false] => 16,
            [true, false, false] => 8,
            [false, true, false] => 4,
            [true, true, false] => 2,
            // The others are not in its datasheet but for all three.
            _ => 1,
        }
    }

    /// The current it means to put in each coil, in amperes.
    pub fn wants(&self) -> [f64; 2] {
        if !self.is_on() {
            return [0.0; 2];
        }
        let limit = self.limit.get().max(0.0);
        let angle = f64::from(self.place) * std::f64::consts::PI / 32.0;
        [libm::cos(angle), libm::sin(angle)].map(|part| part * limit)
    }

    /// What it takes from the supply of the motor, in amperes, on average.
    pub fn amperes(&self) -> f64 {
        if !self.is_on() {
            return 0.0;
        }
        let watts = |(given, amperes): (f64, f64)| given * amperes;
        self.given
            .into_iter()
            .zip(self.flows())
            .map(watts)
            .sum::<f64>()
            / self.motor()
    }

    /// The current in each coil, by what is left of what it was given.
    fn flows(&self) -> [f64; 2] {
        [0, 1].map(|n| {
            let [a, b] = [self.volts[10 + 2 * n], self.volts[11 + 2 * n]];
            let rest = self.given[n] - (a - b);
            rest / (2.0 * Self::SWITCH)
        })
    }

    /// Its inputs, as its pins say.
    fn read(&mut self, at: Time) {
        let [logic, ground] = [self.volts[8], self.volts[9]];
        let before = self.high;
        if self.is_fed() {
            for (high, volts) in self.high.iter_mut().zip(self.volts) {
                let part = (volts - ground) / (logic - ground);
                *high = part > 0.7 || (*high && part >= 0.3);
            }
        } else {
            self.high = [false; 8];
        }
        if self.high[SLEEP] && !before[SLEEP] {
            self.wakes = at + Self::WAKES;
        }
        if !self.high[RESET] || !self.high[SLEEP] {
            self.place = Self::HOME;
        }
        if self.high[STEP] == before[STEP] {
            return;
        }
        // One that is too short, or comes while it cannot, is no step.
        let lasted = at - std::mem::replace(&mut self.edge, at);
        let hears = self.high[RESET] && self.high[SLEEP] && at >= self.wakes;
        if self.high[STEP] && hears && lasted >= Self::PULSE {
            self.step();
        }
    }

    /// To the next place there is for steps of this size.
    fn step(&mut self) {
        let size = self.sixteenths();
        // Whole steps are between the coils, where both pull the same.
        let first = if size == 16 { Self::HOME } else { 0 };
        let from = self.place + 64 - first;
        let to = if self.high[DIR] {
            (from / size + 1) * size
        } else {
            from.div_ceil(size) * size - size
        };
        self.place = (to + first) % 64;
    }

    /// The voltage that takes each coil to its current, by what it seems to
    /// be, and what that makes of its four outputs.
    fn drives(&mut self) -> [Drive; 4] {
        if !self.is_on() {
            self.given = [0.0; 2];
            return [Drive::HighZ; 4];
        }
        let (most, ground) = (self.motor(), self.volts[9]);
        let flows = self.flows();
        for (n, wants) in self.wants().into_iter().enumerate() {
            let given = self.given[n];
            if given != 0.0 {
                let across = self.volts[10 + 2 * n] - self.volts[11 + 2 * n];
                self.ohms[n] = if flows[n].abs() < Self::NOTHING {
                    f64::INFINITY
                } else {
                    (across / flows[n]).max(0.0)
                };
            }
            let needs = if wants.abs() < Self::NOTHING {
                0.0
            } else {
                (wants * (self.ohms[n] + 2.0 * Self::SWITCH)).clamp(-most, most)
            };
            // What it has is near enough.
            if (needs - given).abs() > 1e-3 * needs.abs().max(1e-3) {
                self.given[n] = needs;
            }
        }
        let at = |volts: f64| Drive::Source {
            voltage: Volt(ground + volts.max(0.0)),
            resistance: Ohm(Self::SWITCH),
        };
        let [one, two] = self.given;
        [at(one), at(-one), at(two), at(-two)]
    }
}

impl Engine for StepDriver {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        self.is_told.then_some(self.now)
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        if std::mem::take(&mut self.is_told) {
            let drives = self.drives();
            for (n, drive) in (10_u16..).zip(drives) {
                let shown = &mut self.shown[usize::from(n) - 10];
                if *shown != drive {
                    *shown = drive;
                    let pin = PinId(n);
                    out.push(Output::Drive { pin, drive });
                }
            }
            if !out.is_empty() {
                return Ok(Stop::Output);
            }
        }
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        hear(&mut self.volts, input)?;
        self.read(at);
        self.is_told = true;
        Ok(())
    }

    fn reset(&mut self) {
        *self = Self::new(self.limit.clone());
    }

    snapshots!();
}
