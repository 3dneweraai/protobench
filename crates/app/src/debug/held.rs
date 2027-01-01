//! What a chip holds, as it is now or as it was the last time the program
//! stopped.

use protobench_engine_avr::{AnyAvr, ConverterLook, Model, OutputLook, TimerLook};

/// Something with the memories of a chip.
pub(crate) trait Held {
    /// Which chip it is.
    fn model(&self) -> Model;
    /// A byte of the space the registers, the I/O and the RAM share.
    fn data(&self, at: u16) -> Option<u8>;
    fn flash(&self, at: u32) -> Option<u8>;
    fn eeprom(&self, at: u16) -> Option<u8>;
    /// The instruction that is next.
    fn pc(&self) -> u32;

    /// Two bytes of the data, the low one first.
    fn word(&self, at: u16) -> u16 {
        let byte = |at: u16| self.data(at).unwrap_or(0);
        u16::from_le_bytes([byte(at), byte(at.wrapping_add(1))])
    }
}

impl Held for AnyAvr {
    fn model(&self) -> Model {
        self.model()
    }

    fn data(&self, at: u16) -> Option<u8> {
        self.data(at)
    }

    fn flash(&self, at: u32) -> Option<u8> {
        (at < self.model().flash()).then(|| self.flash(at))
    }

    fn eeprom(&self, at: u16) -> Option<u8> {
        self.eeprom().get(usize::from(at)).copied()
    }

    fn pc(&self) -> u32 {
        self.program_counter()
    }
}

/// A chip as it was when the program stopped.
#[derive(Debug, Clone)]
pub(crate) struct Image {
    model: Model,
    data: Vec<Option<u8>>,
    flash: Vec<u8>,
    eeprom: Vec<u8>,
    pc: u32,
    pub(crate) cycles: u64,
    pub(crate) timers: Vec<TimerLook<Vec<OutputLook>>>,
    pub(crate) converter: ConverterLook,
}

impl Image {
    pub(crate) fn of(chip: &AnyAvr) -> Self {
        let model = chip.model();
        Self {
            model,
            data: (0..model.ram().end).map(|at| chip.data(at)).collect(),
            flash: (0..model.flash()).map(|at| chip.flash(at)).collect(),
            eeprom: chip.eeprom().to_vec(),
            pc: chip.program_counter(),
            cycles: chip.cycles(),
            timers: chip.timers(),
            converter: chip.converter(),
        }
    }
}

impl Image {
    /// The same with these bytes in the data, from an address on.
    pub(crate) fn with(mut self, from: u16, bytes: &[u8]) -> Self {
        let places = self.data.iter_mut().skip(usize::from(from));
        for (place, byte) in places.zip(bytes) {
            *place = Some(*byte);
        }
        self
    }
}

impl Held for Image {
    fn model(&self) -> Model {
        self.model
    }

    fn data(&self, at: u16) -> Option<u8> {
        self.data.get(usize::from(at)).copied().flatten()
    }

    fn flash(&self, at: u32) -> Option<u8> {
        self.flash.get(usize::try_from(at).ok()?).copied()
    }

    fn eeprom(&self, at: u16) -> Option<u8> {
        self.eeprom.get(usize::from(at)).copied()
    }

    fn pc(&self) -> u32 {
        self.pc
    }
}
