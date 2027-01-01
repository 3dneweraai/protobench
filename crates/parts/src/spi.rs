//! A device on an SPI bus, bit by bit on its wires.

use std::fmt;

use protobench_contracts::{
    Capability, Descriptor, Drive, Engine, EngineError, Input, Ohm, Output, PinId, Span, Stop,
    Time, Value, Volt,
};

use crate::modules::{describe, hear};

/// What a device does with the bytes that come to it while it is selected.
/// The wires and the bits are [`Spi`]'s to mind.
pub trait Slave: fmt::Debug + Send {
    /// Whether it sends anything. One that does not leaves MISO alone.
    const ANSWERS: bool = true;
    /// The names of the inputs it has besides the four of the bus, two at
    /// most: they come after them.
    const MORE: &'static [&'static str] = &[];

    /// One of [`Slave::MORE`] went high or low. As power comes they are low.
    fn heard(&mut self, _at: Time, _which: usize, _is_high: bool) {}

    /// Its select went low. Answers the first byte it sends.
    fn selected(&mut self, _at: Time) -> u8 {
        0xff
    }

    /// A whole byte came. Answers the next one it sends.
    fn swap(&mut self, at: Time, byte: u8) -> Result<u8, EngineError>;

    /// Its select went high.
    fn released(&mut self, _at: Time) {}

    /// The least supply it works with, in volts.
    fn least(&self) -> f64 {
        4.0
    }

    /// Power went. What keeps nothing forgets.
    fn unpowered(&mut self, _at: Time) {
        self.reset();
    }

    /// As it was made.
    fn reset(&mut self);

    /// Appends its state: see [`Engine::snapshot`].
    fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), EngineError>;

    /// Goes to a state it gave: see [`Engine::rewind`].
    fn rewind(&mut self, from: &mut &[u8]) -> Result<(), EngineError>;
}

/// A [`Slave`] on the four wires of an SPI bus, as an engine on the bench.
///
/// It takes a bit as the clock rises and puts the next one out as it falls,
/// the highest first: the modes 0 and 3, which are what most devices speak.
/// Its inputs are high from 2 V up, so that a chip of 3.3 V drives it, and it
/// lets go of MISO while it is not selected.
#[derive(Debug)]
pub struct Spi<D> {
    descriptor: Descriptor,
    device: D,
    volts: [f64; 8],
    fed: bool,
    /// MOSI, SCK and CS, as it last read them.
    high: [bool; 3],
    /// And those it has besides.
    more: [bool; 2],
    /// The byte on its way in, how many of its bits came, and the byte on its
    /// way out.
    comes: u8,
    bits: u8,
    goes: u8,
    /// What it does to MISO, and what it will, from when.
    shown: Option<bool>,
    next: Option<(Time, Option<bool>)>,
    now: Time,
}

impl<D: Slave> Spi<D> {
    /// Ground.
    pub const GND: PinId = PinId(0);
    /// Supply.
    pub const VCC: PinId = PinId(1);
    /// What it sends.
    pub const MISO: PinId = PinId(2);
    /// What it is sent.
    pub const MOSI: PinId = PinId(3);
    /// The clock.
    pub const SCK: PinId = PinId(4);
    /// Low while it is the one that is talked to.
    pub const CS: PinId = PinId(5);

    /// The first of [`Slave::MORE`].
    pub const MORE: PinId = PinId(6);

    /// From the clock to MISO.
    pub const DELAY: Span = Span::from_ns(14);
    /// Of its output.
    pub const OUTPUT: Ohm = Ohm(50.0);
    /// What its output is when it is high: its own supply, made from what
    /// feeds it.
    pub const HIGH: Volt = Volt(3.3);

    /// `device` on a bus, under `name`.
    pub fn new(name: &str, device: D) -> Self {
        let mut pins = vec!["GND", "VCC", "MISO", "MOSI", "SCK", "CS"];
        pins.extend(D::MORE);
        let mut descriptor = describe(name, &pins);
        descriptor.capabilities.push(Capability::Spi);
        Self {
            descriptor,
            device,
            volts: [0.0; 8],
            fed: false,
            high: [false, false, true],
            more: [false; 2],
            comes: 0,
            bits: 0,
            goes: 0xff,
            shown: None,
            next: None,
            now: Time::ZERO,
        }
    }

    /// The device itself.
    pub fn device(&self) -> &D {
        &self.device
    }

    /// The change of MISO it has yet to make, and when.
    fn moves(&self) -> Option<Time> {
        let (at, to) = self.next?;
        (to != self.shown).then_some(at.max(self.now))
    }

    fn put(&mut self, at: Time, to: Option<bool>) {
        if D::ANSWERS {
            self.next = Some((at + Self::DELAY, to));
        }
    }

    /// The bit of its byte that is next to go.
    fn bit(&self) -> bool {
        self.goes << self.bits & 0x80 != 0
    }
}

impl<D: Slave + 'static> Engine for Spi<D> {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        self.moves()
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        let Some(at) = self.moves().filter(|at| *at <= deadline) else {
            self.now = deadline;
            return Ok(Stop::Deadline);
        };
        self.now = at;
        self.shown = self.next.take().and_then(|(_, to)| to);
        let ground = self.volts[0];
        let drive = self.shown.map_or(Drive::HighZ, |is_high| Drive::Source {
            voltage: Volt(ground + if is_high { Self::HIGH.0 } else { 0.0 }),
            resistance: Self::OUTPUT,
        });
        out.push(Output::Drive {
            pin: Self::MISO,
            drive,
        });
        Ok(Stop::Output)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        let pin = hear(&mut self.volts, input)?;
        if pin == usize::from(Self::MISO.0) {
            return Ok(());
        }
        let ground = self.volts[0];
        let fed = self.volts[1] - ground > self.device.least();
        if fed != std::mem::replace(&mut self.fed, fed) && !fed {
            self.device.unpowered(at);
        }
        if !fed {
            // Without power it is not there, and lets go.
            (self.high, self.more) = ([false, false, true], [false; 2]);
            self.next = Some((at, None));
            return Ok(());
        }
        let [_, sck, cs] = self.high;
        // High from 2 V, low under 0.8, and as it was between.
        let level = |volts: f64, was: bool| {
            let volts = volts - ground;
            volts > 2.0 || (was && volts >= 0.8)
        };
        for (high, volts) in self.high.iter_mut().zip(&self.volts[3..]) {
            *high = level(*volts, *high);
        }
        for which in 0..D::MORE.len() {
            let is_high = level(self.volts[6 + which], self.more[which]);
            if is_high != std::mem::replace(&mut self.more[which], is_high) {
                self.device.heard(at, which, is_high);
            }
        }
        let [mosi, ticks, lets_go] = self.high;
        if lets_go != cs {
            (self.comes, self.bits) = (0, 0);
            if lets_go {
                self.device.released(at);
                self.put(at, None);
            } else {
                self.goes = self.device.selected(at);
                self.put(at, Some(self.bit()));
            }
        } else if !lets_go && ticks != sck {
            if ticks {
                self.comes = self.comes << 1 | u8::from(mosi);
                self.bits += 1;
                if self.bits == 8 {
                    self.goes = self.device.swap(at, self.comes)?;
                    (self.comes, self.bits) = (0, 0);
                }
            } else {
                self.put(at, Some(self.bit()));
            }
        }
        Ok(())
    }

    fn reset(&mut self) {
        self.device.reset();
        self.volts = [0.0; 8];
        (self.fed, self.high) = (false, [false, false, true]);
        self.more = [false; 2];
        (self.comes, self.bits, self.goes) = (0, 0, 0xff);
        (self.shown, self.next) = (None, None);
        self.now = Time::ZERO;
    }

    fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), EngineError> {
        let Self {
            descriptor: _,
            device,
            volts,
            fed,
            high,
            more,
            comes,
            bits,
            goes,
            shown,
            next,
            now,
        } = self;
        volts.to_state(to);
        fed.to_state(to);
        high.to_state(to);
        more.to_state(to);
        comes.to_state(to);
        bits.to_state(to);
        goes.to_state(to);
        shown.to_state(to);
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
            more,
            comes,
            bits,
            goes,
            shown,
            next,
            now,
        } = self;
        *volts = Value::from_state(from)?;
        *fed = Value::from_state(from)?;
        *high = Value::from_state(from)?;
        *more = Value::from_state(from)?;
        *comes = Value::from_state(from)?;
        *bits = Value::from_state(from)?;
        *goes = Value::from_state(from)?;
        *shown = Value::from_state(from)?;
        *next = Value::from_state(from)?;
        *now = Value::from_state(from)?;
        device.rewind(from)
    }
}
