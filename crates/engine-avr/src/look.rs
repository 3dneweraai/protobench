//! What is inside the chip, for a debugger to show, and where it stops the
//! program. Looking changes nothing: a run goes on as if nobody had looked.

use protobench_contracts::Time;

use crate::{
    TimerLook,
    chip::{Chip, M328p, Many},
    disassemble,
    engine::Avr,
};

/// How the converter is set up, and what it last measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConverterLook {
    /// Whether it is turned on.
    pub on: bool,
    /// Whether a conversion is under way.
    pub busy: bool,
    /// The input: 0 to 7 for A0 to A7, 14 for the 1.1 V of the chip, 15 for
    /// ground.
    pub input: u8,
    /// `REFS`: 0 for `AREF`, 1 for the supply, 3 for the 1.1 V of the chip.
    pub reference: u8,
    /// Cycles of the chip in one of its clocks.
    pub divider: u64,
    /// The number the last conversion made.
    pub value: u16,
}

impl<C: Chip> Avr<C> {
    pub(crate) fn program_counter(&self) -> u16 {
        bytes::<C>(self.cpu.program_counter())
    }

    pub(crate) fn stack_pointer(&self) -> u16 {
        self.cpu.stack_pointer()
    }

    pub(crate) fn deepest_stack(&self) -> u16 {
        self.cpu.deepest.min(self.cpu.stack_pointer())
    }

    pub(crate) fn cycles(&self) -> u64 {
        self.cpu.cycles
    }

    /// The instant the last instruction was over. It may be past the bench's,
    /// for the chip goes ahead while nobody is told of anything.
    pub(crate) fn time(&self) -> Time {
        self.clock.time_of(self.cpu.cycles)
    }

    pub(crate) fn is_asleep(&self) -> bool {
        self.cpu.is_asleep()
    }

    pub(crate) fn data(&self, at: u16) -> Option<u8> {
        self.cpu.look(at)
    }

    pub(crate) fn flash(&self, at: u16) -> u8 {
        let word = self.cpu.word(usize::from(at / 2));
        word.to_le_bytes()[usize::from(at % 2)]
    }

    pub(crate) fn eeprom(&self) -> &C::Eeprom {
        self.cpu.eeprom()
    }

    pub(crate) fn timers(&self) -> C::Timers<TimerLook> {
        let hertz = self.clock.frequency().0.get();
        let cycle = self.cpu.cycles;
        let timers = self.cpu.timers();
        C::Timers::each(|n| timers[n].look(cycle, hertz))
    }

    pub(crate) fn converter(&self) -> ConverterLook {
        self.cpu.look_converter()
    }

    pub(crate) fn instruction(&self, at: u16) -> (String, u16) {
        let at = usize::from(at / 2);
        let (word, next) = (self.cpu.word(at), self.cpu.word(at + 1));
        disassemble::text::<C>(word, next, bytes::<C>(at))
    }

    pub(crate) fn stop_at(&mut self, addresses: &[u16]) {
        let words = addresses.iter().map(|at| usize::from(at / 2));
        self.cpu.stop_at(words);
    }

    pub(crate) fn stops(&self) -> Vec<u16> {
        self.cpu.stops().map(bytes::<C>).collect()
    }

    pub(crate) fn pass_stop(&mut self) {
        self.cpu.pass();
    }
}

/// The address in bytes of a word of the flash.
fn bytes<C: Chip>(word: usize) -> u16 {
    // The flash is 16 K words: it fits.
    u16::try_from(word % C::FLASH * 2).unwrap_or(0)
}

/// The name the datasheet gives a register of the I/O, by its address among
/// the data.
pub fn register_name(at: u16) -> Option<&'static str> {
    M328p::register(at).map(|(_, name, ..)| name)
}
