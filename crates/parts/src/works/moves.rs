//! Parts that move.

use protobench_contracts::{Engine, EngineError, Span, State, Unfit, state};

use super::{Moves, Setting, Works, at, contact};
use crate::{BipolarStepper, Dial, GearedStepper, Knob, ServoEar, Shaft, StepDriver, Steps};

/// What a servo takes holding still, and moving, in ohms.
const HOLDING: f64 = 500.0;
const SLEWING: f64 = 28.0;
/// Degrees a second: 60° in 0.12 s.
const SLEW: f64 = 500.0;

/// The windings of the motor, in ohms, and how much of the voltage it gives
/// back at full speed: 250 mA to start and 70 mA to go on, at 5 V.
const WINDING: f64 = 20.0;
const FULL_SPIN: f64 = 0.72;
/// Seconds it takes to get up to speed, and turns a second at 5 V.
const INERTIA: f64 = 0.12;
const TURNS: f64 = 6.0;

/// The voltages a relay pulls and lets go at.
const PULLS: f64 = 3.5;
const LETS_GO: f64 = 1.0;

/// An SG90.
#[derive(Debug, Default)]
pub(super) struct Servo {
    /// Where it is told to go, which its ear keeps.
    told: Dial,
    angle: f64,
}
state!(struct Servo { angle } leaves { told });

impl Works for Servo {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        Some(Box::new(ServoEar::new(self.told.clone())))
    }

    fn is_restless(&self) -> bool {
        true
    }

    fn pass(
        &mut self,
        span: Span,
        volts: f64,
        now: &mut Vec<(usize, f64)>,
    ) -> Result<(), EngineError> {
        let seconds = span.as_secs_f64();
        let way = self.told.get() - self.angle;
        let is_moving = volts > 4.0 && way.abs() > 0.5;
        if is_moving {
            self.angle += way.clamp(-SLEW * seconds, SLEW * seconds);
        }
        now.push((0, if is_moving { SLEWING } else { HOLDING }));
        Ok(())
    }

    fn moves(&self) -> Moves {
        Moves {
            angle: self.angle,
            ..Moves::default()
        }
    }
}

/// What the board of a stepper takes with no coil on, in ohms.
const IDLE: f64 = 1e5;

/// What a board that takes so many amperes is, in ohms, where it `was` so many:
/// told in `now` when it is another.
fn taken(amperes: f64, volts: f64, was: f64, now: &mut Vec<(usize, f64)>) -> f64 {
    let ohms = if amperes > 0.0 { volts / amperes } else { IDLE };
    // Not for a hair of a change: each one solves the circuit.
    if ohms > 0.0 && (ohms - was).abs() > 0.02 * was {
        now.push((0, ohms));
        return ohms;
    }
    was
}

/// A 28BYJ-48 on its ULN2003.
#[derive(Debug, Default)]
pub(super) struct Stepper {
    /// What its motor shows, which is kept with what drives its legs.
    shaft: Shaft,
    /// What it was last said to take, in ohms.
    ohms: f64,
}
state!(struct Stepper { ohms } leaves { shaft });

impl Works for Stepper {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        Some(Box::new(GearedStepper::turning(self.shaft.clone())))
    }

    fn is_restless(&self) -> bool {
        true
    }

    fn pass(
        &mut self,
        _: Span,
        volts: f64,
        now: &mut Vec<(usize, f64)>,
    ) -> Result<(), EngineError> {
        self.ohms = taken(self.shaft.amperes(), volts, self.ohms, now);
        Ok(())
    }

    fn moves(&self) -> Moves {
        Moves {
            angle: self.shaft.degrees(),
            ..Moves::default()
        }
    }

    fn steps(&self) -> Option<Steps> {
        Some(self.shaft.steps())
    }
}

/// An A4988 on its board.
#[derive(Debug)]
pub(super) struct Driver {
    /// What its screw is set to, in amperes.
    limit: Dial,
    /// What it takes for the motor, which is kept with what drives its legs.
    takes: Dial,
    /// What it was last said to take, in ohms.
    ohms: f64,
}
state!(struct Driver { ohms } leaves { limit, takes });

impl Driver {
    pub(super) fn new(settings: &[Setting]) -> Self {
        Self {
            limit: Dial::new(at(settings, "limit")),
            takes: Dial::new(0.0),
            ohms: 0.0,
        }
    }
}

impl Works for Driver {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        let driver = StepDriver::taking(self.limit.clone(), self.takes.clone());
        Some(Box::new(driver))
    }

    fn is_restless(&self) -> bool {
        true
    }

    fn pass(
        &mut self,
        _: Span,
        volts: f64,
        now: &mut Vec<(usize, f64)>,
    ) -> Result<(), EngineError> {
        self.ohms = taken(self.takes.get(), volts, self.ohms, now);
        Ok(())
    }
}

/// A motor of four wires, whose coils are all there is of it in the circuit.
#[derive(Debug, Default)]
pub(super) struct FourWires {
    /// What it shows, which is kept with what its legs hear.
    shaft: Shaft,
}

impl State for FourWires {
    fn save(&self, _: &mut Vec<u8>) {}

    fn restore(&mut self, _: &mut &[u8]) -> Result<(), Unfit> {
        Ok(())
    }
}

impl Works for FourWires {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        Some(Box::new(BipolarStepper::turning(self.shaft.clone())))
    }

    fn moves(&self) -> Moves {
        Moves {
            angle: self.shaft.degrees(),
            ..Moves::default()
        }
    }

    fn steps(&self) -> Option<Steps> {
        Some(self.shaft.steps())
    }
}

/// A small motor, with a propeller.
#[derive(Debug, Default)]
pub(super) struct Motor {
    angle: f64,
    /// Between 0 and 1, how much of the voltage it makes against what feeds
    /// it.
    spin: f64,
}
state!(struct Motor { angle, spin });

impl Works for Motor {
    fn is_restless(&self) -> bool {
        true
    }

    fn pass(
        &mut self,
        span: Span,
        volts: f64,
        now: &mut Vec<(usize, f64)>,
    ) -> Result<(), EngineError> {
        let seconds = span.as_secs_f64();
        let goal = if volts.abs() > 0.3 { FULL_SPIN } else { 0.0 };
        let before = self.spin;
        let spin = before + (goal - before) * (seconds / INERTIA).min(1.0);
        self.spin = spin;
        let turns = volts / 5.0 * spin / FULL_SPIN * TURNS;
        self.angle = (self.angle + turns * seconds * 360.0).rem_euclid(360.0);
        // Not for a hair of a change: each one solves the circuit.
        if (spin - before).abs() >= 1e-4 {
            now.push((0, WINDING / (1.0 - spin)));
        }
        Ok(())
    }

    fn moves(&self) -> Moves {
        Moves {
            angle: self.angle,
            speed: self.spin / FULL_SPIN,
            ..Moves::default()
        }
    }
}

/// A relay: its coil, and the contacts it moves.
#[derive(Debug, Default)]
pub(super) struct Relay {
    is_pulled: bool,
}
state!(struct Relay { is_pulled });

impl Works for Relay {
    fn is_restless(&self) -> bool {
        true
    }

    fn pass(
        &mut self,
        _: Span,
        volts: f64,
        now: &mut Vec<(usize, f64)>,
    ) -> Result<(), EngineError> {
        let is_pulled = volts.abs() > if self.is_pulled { LETS_GO } else { PULLS };
        if is_pulled == self.is_pulled {
            return Ok(());
        }
        self.is_pulled = is_pulled;
        now.push((1, contact(!is_pulled)));
        now.push((2, contact(is_pulled)));
        Ok(())
    }

    fn moves(&self) -> Moves {
        Moves {
            is_pulled: self.is_pulled,
            ..Moves::default()
        }
    }
}

/// A KY-040.
#[derive(Debug)]
pub(super) struct Encoder(Knob);

impl State for Encoder {
    fn save(&self, to: &mut Vec<u8>) {
        self.0.save(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.0.restore(from)
    }
}

/// The click a hand takes it to. Whole ones, and far fewer than would not fit.
#[allow(clippy::cast_possible_truncation)]
fn click(settings: &[Setting]) -> i32 {
    at(settings, "position") as i32
}

impl Encoder {
    pub(super) fn new(settings: &[Setting]) -> Self {
        Self(Knob::new(click(settings)))
    }
}

impl Works for Encoder {
    fn set(&mut self, settings: &[Setting]) -> Result<(), EngineError> {
        // A hand takes it there, click by click.
        self.0.turn_to(click(settings));
        Ok(())
    }

    fn is_restless(&self) -> bool {
        true
    }

    fn pass(&mut self, span: Span, _: f64, now: &mut Vec<(usize, f64)>) -> Result<(), EngineError> {
        if self.0.pass(span) {
            let [closes_a, closes_b] = self.0.contacts();
            now.push((2, contact(closes_a)));
            now.push((3, contact(closes_b)));
        }
        Ok(())
    }

    fn moves(&self) -> Moves {
        Moves {
            angle: self.0.degrees(),
            ..Moves::default()
        }
    }

    fn knob(&self) -> Option<Knob> {
        Some(self.0)
    }
}
