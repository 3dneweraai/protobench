//! A device on an I²C bus, bit by bit on its two wires.

use std::fmt;

use protobench_contracts::{
    Capability, Descriptor, Drive, Engine, EngineError, Input, Ohm, Output, PinId, Span, Stop,
    Time, Unfit, Value, Volt, state,
};

use crate::pins::{describe, hear};

/// What a device does with a pin of its own, beside the two wires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Own {
    /// Lets go of it.
    Free,
    /// Holds it at ground.
    Low,
    /// Holds it at its supply.
    High,
}
state!(
    enum Own {
        Free,
        Low,
        High,
    }
);

/// What a device does with the bytes that come to it. The wires, the bits
/// and its address on them are [`I2c`]'s to mind.
pub trait Device: fmt::Debug + Send {
    /// The name of a pin of its own that it moves, if it has one: the one it
    /// tells of an alarm with, or of something to read.
    const OWN: Option<&'static str> = None;
    /// The name of a pin that is wired high or low to say something to it,
    /// such as which of two addresses is its own. It comes after
    /// [`Device::OWN`], which one with this has too.
    const STRAP: Option<&'static str> = None;

    /// Whether this address, of 7 bits, is its own.
    fn answers(&self, address: u8) -> bool;

    /// Whether it answers a call at its own address: one that is busy with
    /// something else may not, and is to the master as one that is not there.
    ///
    /// # Errors
    ///
    /// Returns why it goes no further.
    fn is_listening(&mut self, _at: Time, _reads: bool) -> Result<bool, EngineError> {
        Ok(true)
    }

    /// A master called it; `reads` if to read from it.
    ///
    /// # Errors
    ///
    /// Returns why it goes no further.
    fn called(&mut self, _at: Time, _reads: bool) -> Result<(), EngineError> {
        Ok(())
    }

    /// A byte the master sent. `false` refuses it, and the rest until the
    /// master lets go.
    fn take(&mut self, at: Time, byte: u8) -> Result<bool, EngineError>;

    /// The next byte for the master.
    fn give(&mut self, at: Time) -> Result<u8, EngineError>;

    /// The master let go of it: a STOP, or a START again.
    ///
    /// # Errors
    ///
    /// Returns why it goes no further.
    fn released(&mut self, _at: Time) -> Result<(), EngineError> {
        Ok(())
    }

    /// When it next does something by itself, if it ever does, and the
    /// doing of it. Nothing of it shows on the bus, but its own pin may move.
    fn next(&self) -> Option<Time> {
        None
    }

    /// See [`Device::next`].
    fn wake(&mut self, _at: Time) {}

    /// What it does with its own pin at `at`, while it is fed. It changes
    /// with what the master says, or as it does something by itself.
    fn own(&self, _at: Time) -> Own {
        Own::Free
    }

    /// Whether [`Device::STRAP`] is high. With nothing on it, it is not.
    fn strapped(&mut self, _is_high: bool) {}

    /// The volts of its inputs and of its own pin, when that is not what it is
    /// fed with.
    fn logic(&self, supply: f64) -> f64 {
        supply
    }

    /// The least supply it works with, in volts.
    fn least(&self) -> f64 {
        4.0
    }

    /// Power came.
    fn powered(&mut self, _at: Time) {}

    /// Power went. What has no battery forgets.
    fn unpowered(&mut self, _at: Time) {
        self.reset();
    }

    /// As it was made.
    fn reset(&mut self);

    /// Appends its state: see [`Engine::snapshot`].
    fn snapshot(&self, _to: &mut Vec<u8>) -> Result<(), EngineError> {
        Err(EngineError::Unsupported("keeping its state".into()))
    }

    /// Goes to a state it gave: see [`Engine::rewind`].
    fn rewind(&mut self, _from: &mut &[u8]) -> Result<(), EngineError> {
        Err(EngineError::Unsupported("going back to a state".into()))
    }
}

/// Where it is in a transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Not called: until a START, the bus is nothing to it.
    Idle,
    /// Hearing eight bits: the address after a START, a byte after that.
    Hears { address: bool },
    /// In the ninth clock after a byte it heard. Then it sends, if the master
    /// reads, or hears another.
    Answers { reads: bool },
    /// Sending eight bits.
    Sends,
    /// In the ninth clock after a byte it sent, where the master says whether
    /// it wants more.
    Waits { more: bool },
}
impl Value for State {
    fn to_state(&self, to: &mut Vec<u8>) {
        match *self {
            Self::Idle => (0_u8, false),
            Self::Hears { address } => (1, address),
            Self::Answers { reads } => (2, reads),
            Self::Sends => (3, false),
            Self::Waits { more } => (4, more),
        }
        .to_state(to);
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        Ok(match <(u8, bool)>::from_state(from)? {
            (0, _) => Self::Idle,
            (1, address) => Self::Hears { address },
            (2, reads) => Self::Answers { reads },
            (3, _) => Self::Sends,
            (4, more) => Self::Waits { more },
            _ => return Err(Unfit),
        })
    }
}

/// A [`Device`] on the two wires of an I²C bus, as an engine on the bench.
///
/// It reads SCL and SDA against its own supply, and only ever pulls SDA low
/// or lets it go: the bus needs its pull-ups. It moves SDA a little after SCL
/// falls, never while it is up, and never holds the clock.
#[derive(Debug)]
pub struct I2c<D> {
    descriptor: Descriptor,
    device: D,
    volts: [f64; 6],
    fed: bool,
    /// What it does with the pin of its own.
    own: Own,
    /// SDA and SCL, as it last read them.
    high: [bool; 2],
    state: State,
    /// Called by its address, and not let go yet.
    called: bool,
    /// The byte on its way in or out, and how many of its bits are done.
    shift: u8,
    bits: u8,
    /// Whether it pulls SDA low, and whether it will, from when.
    pulls: bool,
    next: Option<(Time, bool)>,
    now: Time,
}

impl<D: Device> I2c<D> {
    /// Ground.
    pub const GND: PinId = PinId(0);
    /// Supply, 5 V.
    pub const VCC: PinId = PinId(1);
    /// Data.
    pub const SDA: PinId = PinId(2);
    /// Clock.
    pub const SCL: PinId = PinId(3);
    /// The pin of its own, if the device has one.
    pub const OWN: PinId = PinId(4);
    /// The one that is wired high or low, if it has one.
    pub const STRAP: PinId = PinId(5);

    /// How long after SCL falls it moves SDA.
    pub const HOLD: Span = Span::from_ns(300);
    /// What its output is to ground while it pulls SDA low.
    pub const LOW: Ohm = Ohm(50.0);

    /// `device` on a bus, under `name`.
    pub fn new(name: &str, device: D) -> Self {
        let mut pins = vec!["GND", "VCC", "SDA", "SCL"];
        pins.extend(D::OWN);
        pins.extend(D::STRAP);
        let mut descriptor = describe(name, &pins);
        descriptor.capabilities.push(Capability::I2c);
        Self {
            descriptor,
            device,
            volts: [0.0; 6],
            fed: false,
            own: Own::Free,
            high: [false; 2],
            state: State::Idle,
            called: false,
            shift: 0,
            bits: 0,
            pulls: false,
            next: None,
            now: Time::ZERO,
        }
    }

    /// The device itself.
    pub fn device(&self) -> &D {
        &self.device
    }

    /// The same, for a hand to set: what the master sees of it is what it
    /// says from then on.
    pub fn device_mut(&mut self) -> &mut D {
        &mut self.device
    }

    /// What it is to do now with the pin of its own, if it does not yet.
    fn moves_own(&self) -> Option<Own> {
        let own = if self.fed {
            self.device.own(self.now)
        } else {
            Own::Free
        };
        (own != self.own).then_some(own)
    }

    fn hold(&self, pin: PinId, own: Own) -> Output {
        let [ground, supply, ..] = self.volts;
        let at = |volts| Drive::Source {
            voltage: Volt(volts),
            resistance: Self::LOW,
        };
        let drive = match own {
            Own::Free => Drive::HighZ,
            Own::Low => at(ground),
            Own::High => at(ground + self.device.logic(supply - ground)),
        };
        Output::Drive { pin, drive }
    }

    /// The change of SDA it has yet to make, and when.
    fn moves(&self) -> Option<Time> {
        let (at, pulls) = self.next?;
        (pulls != self.pulls).then_some(at.max(self.now))
    }

    /// Pulls SDA low, or lets it go, a little after `at`.
    fn drive(&mut self, at: Time, pulls: bool) {
        self.next = Some((at + Self::HOLD, pulls));
    }

    fn let_go(&mut self, at: Time) -> Result<(), EngineError> {
        if std::mem::take(&mut self.called) {
            self.device.released(at)?;
        }
        Ok(())
    }

    /// SCL went up: a bit counts.
    fn rose(&mut self) {
        let bit = self.high[0];
        match &mut self.state {
            State::Hears { .. } if self.bits < 8 => {
                self.shift = self.shift << 1 | u8::from(bit);
                self.bits += 1;
            }
            // Low is the master asking for another byte.
            State::Waits { more } => *more = !bit,
            _ => {}
        }
    }

    /// SCL went down: SDA may move.
    fn fell(&mut self, at: Time) -> Result<(), EngineError> {
        match self.state {
            State::Idle => {}
            State::Hears { .. } if self.bits < 8 => {}
            State::Hears { address: true } => {
                let (address, reads) = (self.shift >> 1, self.shift & 1 == 1);
                if self.device.answers(address) && self.device.is_listening(at, reads)? {
                    self.called = true;
                    self.device.called(at, reads)?;
                    self.drive(at, true);
                    self.state = State::Answers { reads };
                } else {
                    self.state = State::Idle;
                }
            }
            State::Hears { address: false } => {
                if self.device.take(at, self.shift)? {
                    self.drive(at, true);
                    self.state = State::Answers { reads: false };
                } else {
                    self.state = State::Idle;
                }
            }
            State::Answers { reads: false } => {
                self.drive(at, false);
                (self.state, self.bits) = (State::Hears { address: false }, 0);
            }
            State::Answers { reads: true } | State::Waits { more: true } => {
                (self.shift, self.bits) = (self.device.give(at)?, 0);
                self.drive(at, self.shift & 0x80 == 0);
                self.state = State::Sends;
            }
            State::Sends => {
                self.bits += 1;
                if self.bits < 8 {
                    self.drive(at, self.shift << self.bits & 0x80 == 0);
                } else {
                    self.drive(at, false);
                    self.state = State::Waits { more: false };
                }
            }
            State::Waits { more: false } => self.state = State::Idle,
        }
        Ok(())
    }
}

impl<D: Device + 'static> Engine for I2c<D> {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        if self.moves_own().is_some() {
            return Some(self.now);
        }
        let device = self.device.next().map(|at| at.max(self.now));
        match (self.moves(), device) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        loop {
            if let Some(own) = self.moves_own() {
                self.own = own;
                out.push(self.hold(Self::OWN, own));
                return Ok(Stop::Output);
            }
            // What the device does by itself shows on no other.
            let next = self.device.next().filter(|at| *at <= deadline);
            let Some(at) = next.filter(|at| self.moves().is_none_or(|moves| moves > *at)) else {
                break;
            };
            self.now = self.now.max(at);
            self.device.wake(self.now);
        }
        let Some(at) = self.moves().filter(|at| *at <= deadline) else {
            self.now = deadline;
            return Ok(Stop::Deadline);
        };
        self.now = at;
        self.pulls = !self.pulls;
        self.next = None;
        let sda = if self.pulls { Own::Low } else { Own::Free };
        out.push(self.hold(Self::SDA, sda));
        Ok(Stop::Output)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        hear(&mut self.volts[..self.descriptor.pins.len()], input)?;
        let fed = self.volts[1] - self.volts[0] > self.device.least();
        if fed != std::mem::replace(&mut self.fed, fed) {
            if fed {
                self.device.powered(at);
            } else {
                self.device.unpowered(at);
            }
        }
        if !fed {
            // Without power it is not there: it forgets, and lets go.
            (self.state, self.called, self.high) = (State::Idle, false, [false; 2]);
            self.next = Some((at, false));
            return Ok(());
        }
        let [ground, supply, ..] = self.volts;
        let logic = self.device.logic(supply - ground);
        let before = self.high;
        self.device.strapped(self.volts[5] - ground > 0.7 * logic);
        for (high, volts) in self.high.iter_mut().zip(&self.volts[2..4]) {
            // Low under three tenths of what it goes by, high over seven, and as
            // it was between.
            let part = (volts - ground) / logic;
            *high = part > 0.7 || (*high && part >= 0.3);
        }
        let [sda, scl] = self.high;
        if scl && before[1] && sda != before[0] {
            // SDA moved with SCL up: a START as it falls, a STOP as it rises.
            self.let_go(at)?;
            self.state = if sda {
                State::Idle
            } else {
                State::Hears { address: true }
            };
            (self.bits, self.shift) = (0, 0);
            // Whatever it was in the middle of, it is over.
            self.next = Some((at, false));
        } else if scl != before[1] {
            if scl {
                self.rose();
            } else {
                self.fell(at)?;
            }
        }
        Ok(())
    }

    fn reset(&mut self) {
        self.device.reset();
        self.volts = [0.0; 6];
        (self.fed, self.own, self.high) = (false, Own::Free, [false; 2]);
        (self.state, self.called) = (State::Idle, false);
        (self.shift, self.bits) = (0, 0);
        (self.pulls, self.next) = (false, None);
        self.now = Time::ZERO;
    }

    fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), EngineError> {
        let Self {
            descriptor: _,
            device,
            volts,
            fed,
            own,
            high,
            state,
            called,
            shift,
            bits,
            pulls,
            next,
            now,
        } = self;
        volts.to_state(to);
        fed.to_state(to);
        own.to_state(to);
        high.to_state(to);
        state.to_state(to);
        called.to_state(to);
        shift.to_state(to);
        bits.to_state(to);
        pulls.to_state(to);
        next.to_state(to);
        now.to_state(to);
        device.snapshot(to)
    }

    fn rewind(&mut self, from: &mut &[u8]) -> Result<(), EngineError> {
        let Self {
            descriptor: _,
            device,
            volts,
            fed,
            own,
            high,
            state,
            called,
            shift,
            bits,
            pulls,
            next,
            now,
        } = self;
        *volts = Value::from_state(from)?;
        *fed = Value::from_state(from)?;
        *own = Value::from_state(from)?;
        *high = Value::from_state(from)?;
        *state = Value::from_state(from)?;
        *called = Value::from_state(from)?;
        *shift = Value::from_state(from)?;
        *bits = Value::from_state(from)?;
        *pulls = Value::from_state(from)?;
        *next = Value::from_state(from)?;
        *now = Value::from_state(from)?;
        device.rewind(from)
    }
}
