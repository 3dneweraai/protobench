//! A slave on the SPI, for the tests: while it is selected it answers bit by
//! bit on MISO, and keeps every byte that came on MOSI.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use protobench_contracts::{
    Descriptor, Drive, Engine, EngineError, Fidelity, Input, Ohm, Output, PinId, PinInfo, Stop,
    Time, Volt,
};

/// The bits of `SPCR` that say how a byte goes: the last bit first, the
/// clock high between bytes, the second edge sampling.
const DORD: u16 = 0x20;
const CPOL: u16 = 0x08;
const CPHA: u16 = 0x04;

/// What it answers the first time when it [`Slave::talking`].
pub(crate) const FIRST: u8 = 0x5a;

/// What it answers next, having answered `last` and heard `heard`: every
/// answer depends on all it was sent before.
pub(crate) fn next(last: u8, heard: u8) -> u8 {
    last.wrapping_mul(5).wrapping_add(heard).wrapping_add(1)
}

/// The bytes it heard, in order.
pub(crate) type Heard = Arc<Mutex<Vec<u8>>>;

#[derive(Debug)]
pub(crate) struct Slave {
    descriptor: Descriptor,
    /// The `SPCR` of the master it listens to.
    control: u16,
    /// What it answers with, byte after byte; zeros after the last. With
    /// none, each answer comes from the one before and from what it heard.
    answers: Option<Vec<u8>>,
    /// The byte on its way out, how many it has answered, and how many bits
    /// of this one are out.
    answer: u8,
    answered: usize,
    sent: u8,
    volts: [f64; 4],
    clock: bool,
    miso: bool,
    got: u8,
    count: u8,
    shown: Drive,
    heard: Heard,
    now: Time,
}

impl Slave {
    pub(crate) const SCK: PinId = PinId(0);
    pub(crate) const MOSI: PinId = PinId(1);
    pub(crate) const MISO: PinId = PinId(2);
    pub(crate) const SS: PinId = PinId(3);

    /// A slave for a master set up as `control`, its `SPCR`, says. It
    /// answers with these bytes.
    pub(crate) fn answering(control: u16, answers: &[u8]) -> (Self, Heard) {
        Self::new(control, Some(answers.to_vec()))
    }

    /// One that answers [`FIRST`], and then what [`next`] says.
    pub(crate) fn talking(control: u16) -> (Self, Heard) {
        Self::new(control, None)
    }

    fn new(control: u16, answers: Option<Vec<u8>>) -> (Self, Heard) {
        let heard = Heard::default();
        let pin = |name: &str| PinInfo { name: name.into() };
        let first = answers.as_ref().map_or(FIRST, |all| all[0]);
        let slave = Self {
            descriptor: Descriptor {
                name: "slave".into(),
                fidelity: Fidelity::Behaviour,
                capabilities: Vec::new(),
                pins: ["SCK", "MOSI", "MISO", "SS"].map(pin).to_vec(),
            },
            control,
            answers,
            answer: first,
            answered: 0,
            sent: 0,
            // Not selected until something pulls SS down.
            volts: [0.0, 0.0, 0.0, 5.0],
            clock: false,
            miso: false,
            got: 0,
            count: 0,
            shown: Drive::HighZ,
            heard: heard.clone(),
            now: Time::ZERO,
        };
        (slave, heard)
    }

    fn is(&self, bit: u16) -> bool {
        self.control & bit != 0
    }

    fn is_high(&self, pin: PinId) -> bool {
        self.volts[usize::from(pin.0)] > 2.5
    }

    /// The bit of the answer that is on MISO now.
    fn bit(&self) -> bool {
        let n = self.sent.min(7);
        self.answer >> (if self.is(DORD) { n } else { 7 - n }) & 1 == 1
    }

    /// A whole byte came: the next answer is known.
    fn hear(&mut self) {
        self.heard.lock().unwrap().push(self.got);
        self.answered += 1;
        self.answer = match &self.answers {
            Some(all) => all.get(self.answered).copied().unwrap_or(0),
            None => next(self.answer, self.got),
        };
    }

    fn wanted(&self) -> Drive {
        if self.is_high(Self::SS) {
            return Drive::HighZ;
        }
        Drive::Source {
            voltage: Volt(if self.miso { 5.0 } else { 0.0 }),
            resistance: Ohm(50.0),
        }
    }
}

impl Engine for Slave {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        (self.wanted() != self.shown).then_some(self.now)
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        if self.wanted() == self.shown {
            self.now = deadline;
            return Ok(Stop::Deadline);
        }
        self.shown = self.wanted();
        out.push(Output::Drive {
            pin: Self::MISO,
            drive: self.shown,
        });
        Ok(Stop::Output)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        let Input::Pin { pin, voltage } = input else {
            return Err(EngineError::Unsupported(format!("{input:?}")));
        };
        let was_selected = !self.is_high(Self::SS);
        if let Some(voltage) = voltage {
            self.volts[usize::from(pin.0)] = voltage.0;
        }
        let clock = self.is_high(Self::SCK);
        if self.is_high(Self::SS) {
            // Let go, it starts the byte afresh.
            (self.clock, self.count, self.sent) = (clock, 0, 0);
            return Ok(());
        }
        if !was_selected {
            (self.clock, self.miso) = (clock, self.bit());
        }
        if clock == self.clock {
            return Ok(());
        }
        self.clock = clock;
        let leaves = clock != self.is(CPOL);
        if leaves != self.is(CPHA) {
            // The edge that samples.
            let bit = u8::from(self.is_high(Self::MOSI));
            self.got = if self.is(DORD) {
                self.got >> 1 | bit << 7
            } else {
                self.got << 1 | bit
            };
            self.count += 1;
            if self.count == 8 {
                self.count = 0;
                self.hear();
                // Its first bit goes out at the next edge that does not
                // sample.
                if self.is(CPHA) {
                    self.sent = 0;
                }
            }
        } else if self.is(CPHA) {
            // The first bit goes out at the first edge.
            self.miso = self.bit();
            self.sent += 1;
        } else {
            // The first bit was out since it was selected.
            self.sent = (self.sent + 1) % 8;
            self.miso = self.bit();
        }
        Ok(())
    }

    fn reset(&mut self) {}
}
