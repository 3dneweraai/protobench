//! The wires of an SPI bus, bit by bit, for a part whose code hears words.

use protobench_contracts::{Drive, EngineError, Ohm, Span, Time, Unfit, Value, Volt};
use protobench_library::{OnSpi, Threshold};

use super::{Guest, ps};

/// Of what it sends by.
const OUTPUT: Ohm = Ohm(50.0);

/// What is on its way in and out of a part on an SPI bus.
///
/// It takes a bit as the clock rises and puts the next one out as it falls, the
/// highest first: the modes 0 and 3, which are what most chips speak. It lets
/// go of its output while it is not selected.
#[derive(Debug)]
pub(super) struct Shift {
    bus: OnSpi,
    /// How many bits make a word.
    bits: u8,
    /// When its inputs are high.
    at: Threshold,
    /// What it sends a 1 as, above its ground. `None` for its supply.
    gives: Option<f64>,
    /// From the clock to what it sends.
    after: Span,
    /// Whether it is selected, and whether the clock is high.
    is_on: bool,
    ticks: bool,
    /// The word on its way in, how many of its bits came, and the word on its
    /// way out.
    comes: u16,
    count: u8,
    goes: u16,
    /// What it does to its output, and what it will, from when.
    shown: Option<bool>,
    next: Option<(Time, Option<bool>)>,
}

/// The lowest bits of what a module answers. One that has nothing to say sends
/// ones, as a wire that is pulled up does.
fn word(answer: Option<i32>) -> u16 {
    answer.map_or(u16::MAX, |answer| {
        let [low, high, ..] = answer.to_le_bytes();
        u16::from_le_bytes([low, high])
    })
}

impl Shift {
    pub(super) fn new(
        bus: OnSpi,
        bits: u8,
        at: Threshold,
        gives: Option<f64>,
        after: Span,
    ) -> Self {
        Self {
            bus,
            bits,
            at,
            gives,
            after,
            is_on: false,
            ticks: false,
            comes: 0,
            count: 0,
            goes: u16::MAX,
            shown: None,
            next: None,
        }
    }

    /// The legs it hears, and when each is high.
    pub(super) fn levels(&self) -> impl Iterator<Item = (usize, Threshold)> {
        self.bus.hears().map(|leg| (leg, self.at))
    }

    /// Hears its wires, by which of them are high.
    pub(super) fn hears(
        &mut self,
        at: Time,
        high: u64,
        is_fed: bool,
        guest: &mut Guest,
    ) -> Result<(), EngineError> {
        let is_high = |leg: usize| high >> leg & 1 == 1;
        let is_on = is_fed && self.bus.cs.is_none_or(|cs| !is_high(cs));
        let ticks = is_high(self.bus.sck);
        let has_ticked = ticks != std::mem::replace(&mut self.ticks, ticks);
        if is_on != std::mem::replace(&mut self.is_on, is_on) {
            (self.comes, self.count) = (0, 0);
            if is_on {
                guest.at(at)?;
                let first = guest.call(|calls| calls.selected.as_ref(), ps(at))?;
                self.goes = word(first);
                self.put(at + self.after, Some(self.bit()));
            } else if is_fed {
                guest.at(at)?;
                guest.call(|calls| calls.deselected.as_ref(), ps(at))?;
                self.put(at + self.after, None);
            } else {
                // Without power it is not there, and lets go.
                self.put(at, None);
            }
        } else if is_on && has_ticked {
            if ticks {
                let bit = self.bus.mosi.is_some_and(is_high);
                self.comes = self.comes << 1 | u16::from(bit);
                self.count += 1;
                if self.count == self.bits {
                    guest.at(at)?;
                    let with = (ps(at), i32::from(self.comes));
                    let next = guest.call(|calls| calls.swap.as_ref(), with)?;
                    (self.goes, self.comes, self.count) = (word(next), 0, 0);
                }
            } else {
                self.put(at + self.after, Some(self.bit()));
            }
        }
        Ok(())
    }

    /// The bit of its word that is next to go.
    fn bit(&self) -> bool {
        self.goes >> (self.bits - 1 - self.count) & 1 == 1
    }

    fn put(&mut self, at: Time, to: Option<bool>) {
        if self.bus.miso.is_some() {
            self.next = Some((at, to));
        }
    }

    /// When its output changes next.
    pub(super) fn moves(&self) -> Option<Time> {
        let (at, to) = self.next?;
        (to != self.shown).then_some(at)
    }

    /// Changes its output, for a part with this ground and this supply above it.
    pub(super) fn turns(&mut self, ground: f64, supply: f64) -> Option<(usize, Drive)> {
        self.shown = self.next.take()?.1;
        let high = self.gives.unwrap_or(supply);
        let drive = self.shown.map_or(Drive::HighZ, |is_high| Drive::Source {
            voltage: Volt(ground + if is_high { high } else { 0.0 }),
            resistance: OUTPUT,
        });
        Some((self.bus.miso?, drive))
    }

    /// As it is before there is power.
    pub(super) fn reset(&mut self) {
        (self.is_on, self.ticks) = (false, false);
        (self.comes, self.count, self.goes) = (0, 0, u16::MAX);
        (self.shown, self.next) = (None, None);
    }

    pub(super) fn save(&self, to: &mut Vec<u8>) {
        self.is_on.to_state(to);
        self.ticks.to_state(to);
        self.comes.to_state(to);
        self.count.to_state(to);
        self.goes.to_state(to);
        self.shown.to_state(to);
        self.next.to_state(to);
    }

    pub(super) fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.is_on = Value::from_state(from)?;
        self.ticks = Value::from_state(from)?;
        self.comes = Value::from_state(from)?;
        self.count = Value::from_state(from)?;
        self.goes = Value::from_state(from)?;
        self.shown = Value::from_state(from)?;
        self.next = Value::from_state(from)?;
        if self.count >= self.bits {
            return Err(Unfit);
        }
        Ok(())
    }
}
