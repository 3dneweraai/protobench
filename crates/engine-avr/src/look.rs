//! What is inside the chip, for a debugger to show, and where it stops the
//! program. Looking changes nothing: a run goes on as if nobody had looked.

use protobench_contracts::Time;

use crate::{
    Atmega328p, disassemble, names,
    timer::{Look as TimerLook, Timer},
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

impl Atmega328p {
    /// The address in bytes of the instruction it does next, as a listing of
    /// the program gives it.
    pub fn program_counter(&self) -> u16 {
        bytes(self.cpu.program_counter())
    }

    /// The stack pointer: the next thing put on the stack goes there.
    pub fn stack_pointer(&self) -> u16 {
        self.cpu.stack_pointer()
    }

    /// The lowest the stack pointer has been since power-on.
    pub fn deepest_stack(&self) -> u16 {
        self.cpu.deepest.min(self.cpu.stack_pointer())
    }

    /// Cycles since power-on, by the end of the last instruction.
    pub fn cycles(&self) -> u64 {
        self.cpu.cycles
    }

    /// The instant the last instruction was over. It may be past the bench's,
    /// for the chip goes ahead while nobody is told of anything.
    pub fn time(&self) -> Time {
        self.clock.time_of(self.cpu.cycles)
    }

    /// Whether it is asleep, waiting for something to wake it.
    pub fn is_asleep(&self) -> bool {
        self.cpu.is_asleep()
    }

    /// A byte of the space its registers, its I/O and its RAM share: 0 to 31
    /// for `r0` to `r31`, the I/O from 0x20, the RAM from 0x100 to 0x8FF. As
    /// the program would read it now, without what reading it would do.
    /// `None` where the chip has nothing.
    pub fn data(&self, at: u16) -> Option<u8> {
        self.cpu.look(at)
    }

    /// A byte of the flash.
    pub fn flash(&self, at: u16) -> u8 {
        let word = self.cpu.word(usize::from(at / 2));
        word.to_le_bytes()[usize::from(at % 2)]
    }

    /// The EEPROM.
    pub fn eeprom(&self) -> &[u8; 1_024] {
        self.cpu.eeprom()
    }

    /// Its three timers.
    pub fn timers(&self) -> [TimerLook; 3] {
        let hertz = self.clock.frequency().0.get();
        let cycle = self.cpu.cycles;
        self.cpu
            .timers()
            .each_ref()
            .map(|timer: &Timer| timer.look(cycle, hertz))
    }

    /// Its analog converter.
    pub fn converter(&self) -> ConverterLook {
        self.cpu.look_converter()
    }

    /// The instruction at an address in bytes, as avr-objdump writes it, and
    /// the bytes it takes.
    pub fn instruction(&self, at: u16) -> (String, u16) {
        let at = usize::from(at / 2);
        disassemble(self.cpu.word(at), self.cpu.word(at + 1), bytes(at))
    }

    /// Stops the program before each of these instructions, given by their
    /// addresses in bytes, and no longer where it did before. The run then
    /// ends with [`EngineError::Paused`], and the next one goes on from
    /// there. With none, it costs nothing.
    ///
    /// [`EngineError::Paused`]: protobench_contracts::EngineError::Paused
    pub fn stop_at(&mut self, addresses: &[u16]) {
        let words = addresses.iter().map(|at| usize::from(at / 2));
        self.cpu.stop_at(words);
    }

    /// Where it stops, as [`Atmega328p::stop_at`] was told.
    pub fn stops(&self) -> Vec<u16> {
        self.cpu.stops().map(bytes).collect()
    }

    /// Does not stop where the program is now, only when it comes back there.
    pub fn pass_stop(&mut self) {
        self.cpu.pass();
    }
}

/// The address in bytes of a word of the flash.
fn bytes(word: usize) -> u16 {
    // The flash is 16 K words: it fits.
    u16::try_from(word % (16 * 1024) * 2).unwrap_or(0)
}

/// The name the datasheet gives a register of the I/O, by its address among
/// the data.
pub fn register_name(at: u16) -> Option<&'static str> {
    names::register(at).map(|(name, _)| name)
}
