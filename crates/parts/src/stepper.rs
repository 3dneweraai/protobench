//! A stepper motor: what its coils pull, and whether its rotor keeps up.
//!
//! The rotor is a magnet that turns to where the field of the coils points. A
//! step is the field pointing somewhere else. Nothing here counts steps to
//! decide where the motor is: the rotor has inertia, drag and friction, and
//! goes where they and the field take it. That is why one that is stepped too
//! fast stays behind and hums, why it reaches more speed when it is taken there
//! little by little, and why coils switched in the wrong order do not tell it
//! which way to go.
//!
//! There is nothing on its shaft: with a load it would fall behind sooner.

use std::f64::consts::FRAC_PI_2;

use protobench_contracts::{
    Descriptor, Engine, EngineError, Input, Output, PinId, Span, Stop, Time, snapshots, state,
};

use crate::{
    Dial,
    modules::{describe, hear},
};

/// How a rotor answers its field, in steps of the motor and seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Make {
    /// How much a coil at its rated current speeds it up when it pulls square
    /// to it, in steps per second, each second.
    pub(crate) pull: f64,
    /// How much it is held back for each step per second it goes at: the
    /// voltage it makes as it turns, and the grease.
    pub(crate) drag: f64,
    /// What holds it back however slow it goes.
    pub(crate) friction: f64,
}

/// The rotor, between two fields: four steps take it around one turn of the
/// field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rotor {
    make: Make,
    /// Where it is, in steps from where it started, and how fast it goes.
    pub(crate) place: f64,
    speed: f64,
    /// The pull of the two pairs of coils, at right angles.
    field: [f64; 2],
    /// Until when it was followed.
    at: Time,
    /// Where the field points, if it does, in steps up to four.
    heading: Option<f64>,
    /// Where it would be had it followed every step.
    asked: f64,
    /// Since when that is only the nearest place the field points to.
    guessed: Option<Time>,
    /// Whether it is where nothing moves it.
    pub(crate) is_still: bool,
}
state!(struct Rotor {
    place, speed, field, at, heading, asked, guessed, is_still,
} leaves { make });

impl Rotor {
    /// The longest it is taken to be pulled the same way for.
    const PIECE: Span = Span::from_us(50);
    /// How long a program takes to put all its pins where it wants them.
    const SETTLES: Span = Span::from_ms(1);
    /// Steps in a turn of the field.
    const AROUND: f64 = 4.0;

    pub(crate) fn new(make: Make) -> Self {
        Self {
            make,
            place: 0.0,
            speed: 0.0,
            field: [0.0; 2],
            at: Time::ZERO,
            heading: None,
            asked: 0.0,
            guessed: None,
            is_still: true,
        }
    }

    /// Follows it until `to`.
    pub(crate) fn pass(&mut self, to: Time) {
        while !self.is_still && self.at < to {
            let next = (self.at + Self::PIECE).min(to);
            self.turn((next - self.at).as_secs_f64());
            self.at = next;
        }
        self.at = to;
    }

    fn turn(&mut self, seconds: f64) {
        let Make {
            pull,
            drag,
            friction,
        } = self.make;
        let angle = self.place * FRAC_PI_2;
        let [x, y] = self.field;
        let pulled = pull * (y * libm::cos(angle) - x * libm::sin(angle));
        let speed = self.speed + (pulled - drag * self.speed) * seconds;
        // Friction stops it, and never sends it back.
        let held = friction * seconds;
        if speed.abs() > held {
            self.speed = speed - held.copysign(speed);
            self.place += self.speed * seconds;
        } else {
            self.speed = 0.0;
            self.is_still = pulled.abs() <= friction;
        }
    }

    /// The field changes, at `at`.
    pub(crate) fn feel(&mut self, at: Time, field: [f64; 2]) {
        self.pass(at);
        self.field = field;
        self.is_still = false;
        let [x, y] = field;
        if x == 0.0 && y == 0.0 {
            // It points nowhere: the last step it showed still counts.
            return;
        }
        let heading = libm::atan2(y, x) / FRAC_PI_2;
        let around = |steps: f64| steps - Self::AROUND * libm::round(steps / Self::AROUND);
        let step = self.heading.map(|before| around(heading - before));
        // From nowhere, or straight to the other side, it is not told which
        // way: the nearest is as good as any. Pins that go up one by one
        // point somewhere else on the way, so it guesses again until they are
        // all there.
        self.guessed = self.guessed.filter(|since| at - *since < Self::SETTLES);
        match step {
            Some(step) if self.guessed.is_none() && step.abs() < Self::AROUND / 2.0 - 1e-6 => {
                self.asked += step;
            }
            _ => {
                self.asked = self.place + around(heading - self.place);
                self.guessed.get_or_insert(at);
            }
        }
        self.heading = Some(heading);
    }

    /// How many steps it was told to take and did not, less than none when it
    /// was to go backwards. It loses them by the turn of the field, four at a
    /// time.
    pub(crate) fn lost(&self) -> f64 {
        Self::AROUND * libm::round((self.asked - self.place) / Self::AROUND)
    }
}

/// How the steps of a motor go, for whoever tells of them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Steps {
    /// How many it was told to take and did not, less than none when it was to
    /// go backwards.
    pub lost: f64,
    /// Whether coils of it that undo each other are on together.
    pub is_clashing: bool,
}
state!(struct Steps { lost, is_clashing });

/// What is seen of a stepper motor by whoever draws it, or asks how it goes.
/// Cloned, it is the same one.
#[derive(Debug, Clone, Default)]
pub struct Shaft {
    degrees: Dial,
    lost: Dial,
    amperes: Dial,
    clash: Dial,
}
state!(struct Shaft { degrees, lost, amperes, clash });

impl Shaft {
    /// How far it turned, as [`GearedStepper::degrees`].
    pub fn degrees(&self) -> f64 {
        self.degrees.get()
    }

    /// How many steps it did not take, as [`GearedStepper::lost`].
    pub fn lost(&self) -> f64 {
        self.lost.get()
    }

    /// What the motor takes, as [`GearedStepper::amperes`].
    pub fn amperes(&self) -> f64 {
        self.amperes.get()
    }

    /// Whether two coils that undo each other were on together of late, for
    /// longer than a program takes from one pin to the next.
    pub fn is_clashing(&self) -> bool {
        self.clash.get() != 0.0
    }

    /// Tells how far it turned, and how many steps it did not take.
    pub(crate) fn tell(&self, degrees: f64, lost: f64) {
        self.degrees.set(degrees);
        self.lost.set(lost);
    }

    /// How its steps go.
    pub fn steps(&self) -> Steps {
        Steps {
            lost: self.lost(),
            is_clashing: self.is_clashing(),
        }
    }
}

/// The little geared motor of every kit, a 28BYJ-48 of 5 V, with the board it
/// is sold with: a ULN2003, whose four switches each pull a coil to ground
/// while its input is high.
///
/// The five wires of the motor are plugged into the board, so the pins are
/// those of the board.
///
/// The makers of the motor promise that it starts at 600 half steps a second.
/// This one starts at up to some 1,100, which is 550 whole ones, and taken
/// there little by little it goes on at some 1,000 whole ones: what is usual on
/// a table, with nothing on its shaft.
#[derive(Debug)]
pub struct GearedStepper {
    descriptor: Descriptor,
    volts: [f64; 6],
    rotor: Rotor,
    /// Which coils are on, and the supply they were last felt with.
    coils: [bool; 4],
    fed: f64,
    /// When it is looked at next, while it moves.
    look: Option<Time>,
    /// Since when two coils pull against each other, and for how long they did
    /// before.
    fights: Option<Time>,
    fought: Span,
    /// Until when that is still told.
    clashes: Option<Time>,
    shaft: Shaft,
    now: Time,
}
state!(struct GearedStepper {
    volts, rotor, coils, fed, look, fights, fought, clashes, shaft, now,
} leaves { descriptor });

impl GearedStepper {
    /// The input of each coil, in the order they are printed.
    pub const IN: [PinId; 4] = [PinId(0), PinId(1), PinId(2), PinId(3)];
    /// Ground, printed as a minus.
    pub const GND: PinId = PinId(4);
    /// What feeds the coils, printed as a plus: 5 V for this motor.
    pub const VCC: PinId = PinId(5);

    /// Whole steps in a turn of the motor, before the gears.
    const STEPS: f64 = 32.0;
    /// Turns of the motor in one of the shaft: 32/9 × 22/11 × 26/9 × 31/10.
    /// Not 64, which is what is printed on it.
    pub const GEARS: f64 = 25_792.0 / 405.0;

    const MAKE: Make = Make {
        pull: 220_000.0,
        drag: 228.0,
        friction: 44_000.0,
    };

    /// What a coil is, in ohms.
    const COIL: f64 = 50.0;
    /// What a switch of the ULN2003 keeps for itself.
    const SWITCH: f64 = 1.0;
    /// What the light of each coil on the board takes, for each volt.
    const LIGHT: f64 = 0.6e-3;
    /// An input is on from the first of these up, and off below the second.
    const TURNS_ON: f64 = 2.0;
    const TURNS_OFF: f64 = 1.2;
    /// How often it is looked at while it moves.
    const LOOK: Span = Span::from_ms(1);

    /// For how long after it that two coils fought is told.
    const TOLD: Span = Span::from_ms(1_000);

    /// A motor on its board.
    pub fn new() -> Self {
        Self::turning(Shaft::default())
    }

    /// The same, seen by whoever holds `shaft`.
    pub fn turning(shaft: Shaft) -> Self {
        let motor = Self {
            descriptor: describe("28byj-48", &["IN1", "IN2", "IN3", "IN4", "GND", "VCC"]),
            volts: [0.0; 6],
            rotor: Rotor::new(Self::MAKE),
            coils: [false; 4],
            fed: 0.0,
            look: None,
            fights: None,
            fought: Span::default(),
            clashes: None,
            shaft,
            now: Time::ZERO,
        };
        motor.show();
        motor
    }

    fn show(&self) {
        self.shaft.degrees.set(self.degrees());
        self.shaft.lost.set(self.lost());
        self.shaft.amperes.set(self.amperes());
        let is_clash = self.clashes.is_some_and(|until| self.now < until);
        self.shaft.clash.set(f64::from(u8::from(is_clash)));
    }

    /// How far the shaft turned since it was made, in degrees. More is
    /// clockwise, looking at the shaft, which is where the coils on in the
    /// order they are printed take it.
    pub fn degrees(&self) -> f64 {
        self.steps() / (Self::STEPS * Self::GEARS) * 360.0
    }

    /// The same in whole steps of the motor, some 2,038 to a turn.
    pub fn steps(&self) -> f64 {
        self.rotor.place
    }

    /// How many steps the motor was told to take and did not.
    pub fn lost(&self) -> f64 {
        self.rotor.lost()
    }

    /// Which coils are on, each with a light on the board.
    pub fn coils(&self) -> [bool; 4] {
        self.coils
    }

    /// For how long two coils that undo each other were on together. Any
    /// longer than a sketch takes from one pin to the next, and its pins are
    /// not in the order it thinks: `Stepper` wants IN1, IN3, IN2, IN4.
    pub fn fought(&self) -> Span {
        self.fights
            .map_or(self.fought, |since| self.fought_until(since, self.now))
    }

    fn fought_until(&self, since: Time, at: Time) -> Span {
        Span::from_ps(self.fought.as_ps() + (at - since).as_ps())
    }

    /// What it takes from its supply now, in amperes.
    pub fn amperes(&self) -> f64 {
        let coil = self.current() + self.fed.max(0.0) * Self::LIGHT;
        self.coils.iter().filter(|on| **on).map(|_| coil).sum()
    }

    /// Of a coil that is on.
    fn current(&self) -> f64 {
        (self.fed - Self::SWITCH).max(0.0) / Self::COIL
    }

    /// What the pins say now.
    fn read(&mut self, at: Time) {
        let ground = self.volts[4];
        let fed = self.volts[5] - ground;
        let mut coils = self.coils;
        for (on, volts) in coils.iter_mut().zip(self.volts) {
            let least = if *on { Self::TURNS_OFF } else { Self::TURNS_ON };
            *on = volts - ground > least;
        }
        // Not for a hair of a change of the supply, which others move too.
        if coils == self.coils && (fed - self.fed).abs() < 0.05 {
            return;
        }
        (self.coils, self.fed) = (coils, fed);
        // At 5 V a coil pulls as one.
        let pull = self.current() * Self::COIL / (5.0 - Self::SWITCH);
        let of = |on: bool| if on { pull } else { 0.0 };
        let [a, b, c, d] = coils.map(of);
        self.rotor.feel(at, [a - c, b - d]);
        self.look = Some(at + Self::LOOK);
        let is_fight = pull > 0.0 && (coils[0] && coils[2] || coils[1] && coils[3]);
        if is_fight {
            self.fights.get_or_insert(at);
        } else if let Some(since) = self.fights.take() {
            self.fought = self.fought_until(since, at);
            self.clash(since, at);
        }
    }

    /// Two coils fought from `since` to `at`.
    fn clash(&mut self, since: Time, at: Time) {
        if at - since >= Rotor::SETTLES {
            self.clashes = Some(at + Self::TOLD);
        }
    }
}

impl Default for GearedStepper {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine for GearedStepper {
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
            self.rotor.pass(at);
            self.look = (!self.rotor.is_still).then(|| at + Self::LOOK);
        }
        self.now = deadline;
        if let Some(since) = self.fights {
            self.clash(since, deadline);
        }
        self.show();
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        hear(&mut self.volts, input)?;
        self.read(at);
        self.show();
        Ok(())
    }

    fn reset(&mut self) {
        *self = Self::turning(self.shaft.clone());
    }

    snapshots!();
}
