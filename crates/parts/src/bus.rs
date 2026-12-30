//! A device on an I²C bus, bit by bit on its two wires.

use std::fmt;

use protobench_contracts::{
    Capability, Descriptor, Drive, Engine, EngineError, Input, Ohm, Output, PinId, Span, Stop,
    Time, Unfit, Value, Volt,
};

use crate::modules::{describe, hear};

/// What a device does with the bytes that come to it. The wires, the bits
/// and its address on them are [`I2c`]'s to mind.
pub trait Device: fmt::Debug + Send {
    /// Whether this address, of 7 bits, is its own.
    fn answers(&self, address: u8) -> bool;

    /// A master called it; `reads` if to read from it.
    fn called(&mut self, _at: Time, _reads: bool) {}

    /// A byte the master sent. `false` refuses it, and the rest until the
    /// master lets go.
    fn take(&mut self, at: Time, byte: u8) -> Result<bool, EngineError>;

    /// The next byte for the master.
    fn give(&mut self, at: Time) -> Result<u8, EngineError>;

    /// The master let go of it: a STOP, or a START again.
    fn released(&mut self, _at: Time) {}

    /// When it next does something by itself, if it ever does, and the
    /// doing of it. Nothing of it shows on the bus.
    fn next(&self) -> Option<Time> {
        None
    }

    /// See [`Device::next`].
    fn wake(&mut self, _at: Time) {}

    /// Power came.
    fn powered(&mut self, _at: Time) {}

    /// As it is with no power.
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
    volts: [f64; 4],
    fed: bool,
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

    /// How long after SCL falls it moves SDA.
    pub const HOLD: Span = Span::from_ns(300);
    /// What its output is to ground while it pulls SDA low.
    pub const LOW: Ohm = Ohm(50.0);

    /// `device` on a bus, under `name`.
    pub fn new(name: &str, device: D) -> Self {
        let mut descriptor = describe(name, &["GND", "VCC", "SDA", "SCL"]);
        descriptor.capabilities.push(Capability::I2c);
        Self {
            descriptor,
            device,
            volts: [0.0; 4],
            fed: false,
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

    /// The change of SDA it has yet to make, and when.
    fn moves(&self) -> Option<Time> {
        let (at, pulls) = self.next?;
        (pulls != self.pulls).then_some(at.max(self.now))
    }

    /// Pulls SDA low, or lets it go, a little after `at`.
    fn drive(&mut self, at: Time, pulls: bool) {
        self.next = Some((at + Self::HOLD, pulls));
    }

    fn let_go(&mut self, at: Time) {
        if std::mem::take(&mut self.called) {
            self.device.released(at);
        }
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
                if self.device.answers(address) {
                    self.called = true;
                    self.device.called(at, reads);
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
        let device = self.device.next().map(|at| at.max(self.now));
        match (self.moves(), device) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        // What the device does by itself is not an output.
        while let Some(at) = self.device.next().filter(|at| *at <= deadline) {
            if self.moves().is_some_and(|moves| moves <= at) {
                break;
            }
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
        let drive = if self.pulls {
            Drive::Source {
                voltage: Volt(self.volts[0]),
                resistance: Self::LOW,
            }
        } else {
            Drive::HighZ
        };
        out.push(Output::Drive {
            pin: Self::SDA,
            drive,
        });
        Ok(Stop::Output)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        hear(&mut self.volts, input)?;
        let fed = self.volts[1] - self.volts[0] > 4.0;
        if fed != std::mem::replace(&mut self.fed, fed) {
            if fed {
                self.device.powered(at);
            } else {
                self.device.reset();
            }
        }
        if !fed {
            // Without power it is not there: it forgets, and lets go.
            (self.state, self.called, self.high) = (State::Idle, false, [false; 2]);
            self.next = Some((at, false));
            return Ok(());
        }
        let [ground, supply, ..] = self.volts;
        let before = self.high;
        for (high, volts) in self.high.iter_mut().zip(&self.volts[2..]) {
            // Low under three tenths of the supply, high over seven, and as
            // it was between.
            let part = (volts - ground) / (supply - ground);
            *high = part > 0.7 || (*high && part >= 0.3);
        }
        let [sda, scl] = self.high;
        if scl && before[1] && sda != before[0] {
            // SDA moved with SCL up: a START as it falls, a STOP as it rises.
            self.let_go(at);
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
        self.volts = [0.0; 4];
        (self.fed, self.high) = (false, [false; 2]);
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
