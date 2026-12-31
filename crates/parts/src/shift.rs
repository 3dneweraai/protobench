//! A shift register: eight outputs out of three pins.

use protobench_contracts::{
    Descriptor, Drive, Engine, EngineError, Input, Ohm, Output, PinId, Span, Stop, Time, Volt,
    snapshots, state,
};

use crate::modules::{describe, hear};

/// The shift register everyone has, a 74HC595. Each time `SHCP` goes up the
/// bit on `DS` goes into the first of eight stages and the others move one
/// along; when `STCP` goes up, what the stages hold comes out on `Q0` to
/// `Q7`. The last stage is also on `Q7S`, to go into the next chip.
///
/// Its pins are in the order of the chip's own, from 1 to 16.
#[derive(Debug)]
pub struct ShiftRegister {
    descriptor: Descriptor,
    volts: [f64; 16],
    /// The eight stages, the newest bit in bit 0, and what the outputs hold.
    stages: u8,
    held: u8,
    /// The stages before the clock last ticked, and when that was: a latch
    /// at the same instant takes those.
    before: (Time, u8),
    /// The two clocks as it last saw them.
    clock: bool,
    latch: bool,
    /// When what its pins should show last changed.
    changed: Time,
    shown: [Drive; 9],
    now: Time,
}
state!(struct ShiftRegister {
    volts, stages, held, before, clock, latch, changed, shown, now,
} leaves { descriptor });

impl ShiftRegister {
    /// The outputs, `Q0` to `Q7`: pin 15, then pins 1 to 7.
    pub const Q: [PinId; 8] = [
        PinId(14),
        PinId(0),
        PinId(1),
        PinId(2),
        PinId(3),
        PinId(4),
        PinId(5),
        PinId(6),
    ];
    /// Ground, pin 8.
    pub const GND: PinId = PinId(7);
    /// The last stage, for the next chip in the chain: pin 9.
    pub const Q7S: PinId = PinId(8);
    /// Empties the stages while it is low: pin 10.
    pub const MR: PinId = PinId(9);
    /// The clock that shifts, pin 11.
    pub const SHCP: PinId = PinId(10);
    /// The clock that shows what was shifted, pin 12.
    pub const STCP: PinId = PinId(11);
    /// Lets go of the outputs while it is high: pin 13.
    pub const OE: PinId = PinId(12);
    /// The bit that goes in, pin 14.
    pub const DS: PinId = PinId(13);
    /// Supply, 2 to 6 V: pin 16.
    pub const VCC: PinId = PinId(15);

    /// From a clock to the output it moves, at 5 V.
    pub const DELAY: Span = Span::from_ns(20);
    /// Of an output: it loses about 0.2 V giving or taking 6 mA.
    pub const OUTPUT: Ohm = Ohm(30.0);

    /// A chip with nothing in it.
    pub fn new() -> Self {
        let names = [
            "Q1", "Q2", "Q3", "Q4", "Q5", "Q6", "Q7", "GND", "Q7S", "MR", "SHCP", "STCP", "OE",
            "DS", "Q0", "VCC",
        ];
        Self {
            descriptor: describe("74hc595", &names),
            volts: [0.0; 16],
            stages: 0,
            held: 0,
            before: (Time::ZERO, 0),
            clock: false,
            latch: false,
            changed: Time::ZERO,
            shown: [Drive::HighZ; 9],
            now: Time::ZERO,
        }
    }

    fn volts(&self, pin: PinId) -> f64 {
        self.volts[usize::from(pin.0)]
    }

    fn is_fed(&self) -> bool {
        self.volts(Self::VCC) - self.volts(Self::GND) > 2.0
    }

    /// Above half the supply.
    fn is_high(&self, pin: PinId) -> bool {
        let (low, high) = (self.volts(Self::GND), self.volts(Self::VCC));
        self.volts(pin) > f64::midpoint(low, high)
    }

    /// What `Q0` to `Q7` and `Q7S` should show.
    fn wanted(&self) -> [Drive; 9] {
        if !self.is_fed() {
            return [Drive::HighZ; 9];
        }
        let level = |high: bool| Drive::Source {
            voltage: Volt(self.volts(if high { Self::VCC } else { Self::GND })),
            resistance: Self::OUTPUT,
        };
        let lets_go = self.is_high(Self::OE);
        let mut all = [level(self.stages & 0x80 != 0); 9];
        for (n, drive) in all.iter_mut().take(8).enumerate() {
            *drive = if lets_go {
                Drive::HighZ
            } else {
                level(self.held >> n & 1 == 1)
            };
        }
        all
    }
}

impl Default for ShiftRegister {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine for ShiftRegister {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        (self.wanted() != self.shown).then(|| self.now.max(self.changed + Self::DELAY))
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        let Some(at) = self.next_event().filter(|at| *at <= deadline) else {
            self.now = deadline;
            return Ok(Stop::Deadline);
        };
        self.now = at;
        let wanted = self.wanted();
        let pins = Self::Q.into_iter().chain([Self::Q7S]);
        for (pin, (drive, shown)) in pins.zip(wanted.into_iter().zip(self.shown)) {
            if drive != shown {
                out.push(Output::Drive { pin, drive });
            }
        }
        self.shown = wanted;
        Ok(Stop::Output)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        let wanted = self.wanted();
        hear(&mut self.volts, input)?;
        let (clock, latch) = (self.is_high(Self::SHCP), self.is_high(Self::STCP));
        if !self.is_fed() {
            // Without power it forgets.
            (self.stages, self.held) = (0, 0);
        } else if !self.is_high(Self::MR) {
            self.stages = 0;
        } else if clock && !self.clock {
            self.before = (at, self.stages);
            self.stages = self.stages << 1 | u8::from(self.is_high(Self::DS));
        }
        if self.is_fed() && latch && !self.latch {
            // Both clocks at once: what is shown is one tick behind.
            let (ticked, before) = self.before;
            self.held = if ticked == at { before } else { self.stages };
        }
        (self.clock, self.latch) = (clock, latch);
        if self.wanted() != wanted {
            self.changed = at;
        }
        Ok(())
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    snapshots!();
}
