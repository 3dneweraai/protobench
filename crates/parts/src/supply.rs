//! What feeds a circuit from a socket on the wall, and not from the board.

use protobench_contracts::{
    Descriptor, Drive, Engine, EngineError, Fidelity, Input, Ohm, Output, PinId, PinInfo, Span,
    Stop, Time, Volt, snapshots, state,
};

/// A supply that goes in the wall: so many volts from its − to its +, up to
/// 2 A.
///
/// Its volts are from its own −, which is nowhere until something holds it. So
/// with that joined to nothing of the circuit it gives nothing here, as two
/// circuits with no ground in common hear nothing of each other.
///
/// It comes up little by little, so that what fills the capacitors on it is no
/// blow. One that gives more than it can turns itself off, and tries again
/// after a while. So do the real ones.
#[derive(Debug)]
pub struct Adapter {
    descriptor: Descriptor,
    volts: f64,
    /// How many of them it gives by now, as it comes up.
    given: f64,
    /// When it gives some more.
    climbs: Option<Time>,
    /// Where its + and its − are, once something holds them.
    held: [Option<f64>; 2],
    /// Since when it gives more than it can.
    over: Option<Time>,
    /// Until when it is off.
    off: Option<Time>,
    shown: Drive,
    is_told: bool,
    now: Time,
}
state!(struct Adapter {
    given, climbs, held, over, off, shown, is_told, now,
} leaves { descriptor, volts });

impl Adapter {
    /// Its positive side.
    pub const PLUS: PinId = PinId(0);
    /// Its other side, which its volts are from.
    pub const MINUS: PinId = PinId(1);

    /// The most it gives, in amperes.
    pub const MOST: f64 = 2.0;
    /// What it is like to pull at it, in ohms.
    const INNER: f64 = 0.05;
    /// Its − this far from the ground of the board is joined to something else.
    const ASTRAY: f64 = 1.0;
    /// For how long it gives more than it can: what fills a capacitor is over
    /// long before.
    const STANDS: Span = Span::from_ms(20);
    const RESTS: Span = Span::from_ms(1_000);
    /// It comes up by this many volts, this often: 12 V take 5 ms.
    const CLIMB: f64 = 0.25;
    const CLIMBS: Span = Span::from_us(100);

    /// One of so many volts.
    pub fn new(volts: f64) -> Self {
        let pin = |name: &str| PinInfo { name: name.into() };
        Self {
            descriptor: Descriptor {
                name: "adapter".into(),
                fidelity: Fidelity::Behaviour,
                capabilities: Vec::new(),
                pins: vec![pin("+"), pin("-")],
            },
            volts,
            given: 0.0,
            climbs: None,
            held: [None; 2],
            over: None,
            off: None,
            shown: Drive::HighZ,
            is_told: true,
            now: Time::ZERO,
        }
    }

    /// Whether it turned itself off.
    pub fn is_off(&self) -> bool {
        self.off.is_some()
    }

    /// What it gives now, in amperes.
    pub fn amperes(&self) -> f64 {
        match (self.shown, self.held[0]) {
            (Drive::Source { voltage, .. }, Some(at)) => (voltage.0 - at) / Self::INNER,
            _ => 0.0,
        }
    }

    /// What it does with its + now.
    fn drive(&mut self) -> Drive {
        let Some(minus) = self.held[1].filter(|_| self.off.is_none()) else {
            (self.given, self.climbs) = (0.0, None);
            return Drive::HighZ;
        };
        if minus.abs() > Self::ASTRAY {
            self.rest();
            return Drive::HighZ;
        }
        if self.given < self.volts && self.climbs.is_none_or(|at| at <= self.now) {
            self.given = (self.given + Self::CLIMB).min(self.volts);
            self.climbs = (self.given < self.volts).then(|| self.now + Self::CLIMBS);
        }
        // Not for a hair of a change: each one solves the circuit.
        let voltage = Volt(minus + self.given);
        match self.shown {
            Drive::Source { voltage: was, .. } if (was.0 - voltage.0).abs() < 1e-3 => self.shown,
            _ => Drive::Source {
                voltage,
                resistance: Ohm(Self::INNER),
            },
        }
    }

    fn rest(&mut self) {
        (self.over, self.off) = (None, Some(self.now + Self::RESTS));
        (self.given, self.climbs) = (0.0, None);
    }
}

impl Engine for Adapter {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        let stands = self.over.map(|since| since + Self::STANDS);
        let told = self.is_told.then_some(self.now);
        [told, stands, self.off, self.climbs]
            .into_iter()
            .flatten()
            .min()
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        while let Some(at) = self.next_event().filter(|at| *at <= deadline) {
            self.now = self.now.max(at);
            self.is_told = false;
            if self.off.is_some_and(|until| until <= self.now) {
                self.off = None;
            }
            if self
                .over
                .is_some_and(|since| since + Self::STANDS <= self.now)
            {
                self.rest();
            }
            let drive = self.drive();
            if drive != self.shown {
                self.shown = drive;
                let pin = Self::PLUS;
                out.push(Output::Drive { pin, drive });
                return Ok(Stop::Output);
            }
        }
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        match input {
            Input::Pin { pin, voltage } if usize::from(pin.0) < self.held.len() => {
                self.held[usize::from(pin.0)] = voltage.map(|volts| volts.0);
            }
            other => return Err(EngineError::Unsupported(format!("{other:?}"))),
        }
        let is_over = self.amperes() > Self::MOST;
        self.over = is_over.then(|| self.over.unwrap_or(at));
        self.is_told = true;
        Ok(())
    }

    fn reset(&mut self) {
        *self = Self::new(self.volts);
    }

    snapshots!();
}
