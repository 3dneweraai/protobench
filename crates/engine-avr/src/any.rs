//! Either of the chips, for who is told which one only when it runs: a board
//! names its chip, and the bench holds it.
//!
//! What goes by the chip is here as the larger one has it. An address of the
//! flash is of 32 bits, and past the end of the flash comes its beginning, as
//! for the chip itself.

use protobench_contracts::{
    Descriptor, Engine, EngineError, Hertz, Input, Output, PinId, Stop, Time, Volt,
};

use crate::{
    Atmega328p, Atmega2560, ConverterLook, FlashError, Mark, OutputLook, PinUse, Serial, TimerLook,
    Trail, register_name,
};

/// The bytes of flash of an `ATmega328P`.
const SMALLER: u32 = 32 * 1024;

/// One of the chips of this crate.
// It is one to a bench, and never in a list.
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum AnyAvr {
    /// That of an Arduino Uno or Nano.
    Atmega328p(Atmega328p),
    /// That of an Arduino Mega 2560.
    Atmega2560(Atmega2560),
}

/// Does the same with whichever chip it is.
macro_rules! either {
    ($any:expr, $chip:ident => $does:expr) => {
        match $any {
            AnyAvr::Atmega328p($chip) => $does,
            AnyAvr::Atmega2560($chip) => $does,
        }
    };
}

/// An address as the smaller chip takes it.
fn small(at: u32) -> u16 {
    u16::try_from(at % SMALLER).unwrap_or(0)
}

/// Those that are in the flash of the smaller chip.
fn all_small(addresses: &[u32]) -> Vec<u16> {
    let inside = addresses.iter().filter(|at| **at < SMALLER);
    inside.map(|at| small(*at)).collect()
}

/// What a timer tells, with as many outputs as it has.
fn listed<const N: usize>(look: TimerLook<[OutputLook; N]>) -> TimerLook<Vec<OutputLook>> {
    // Those of 8 bits have two on every chip.
    let has = if matches!(look.number, 0 | 2) { 2 } else { N };
    TimerLook {
        number: look.number,
        wave: look.wave,
        counts: look.counts,
        count: look.count,
        top: look.top,
        rounds: look.rounds,
        outputs: look.outputs.into_iter().take(has).collect(),
        interrupts: look.interrupts,
    }
}

impl AnyAvr {
    /// The names [`AnyAvr::new`] knows, as avr-gcc has them.
    pub const NAMES: [&'static str; 2] = ["atmega328p", "atmega2560"];

    /// The chip of a name, with `program` in its flash. `None` when it is none
    /// of [`AnyAvr::NAMES`].
    pub fn new(
        name: &str,
        program: &[u16],
        clock: Hertz,
        supply: Volt,
    ) -> Option<Result<Self, FlashError>> {
        Some(match name {
            "atmega328p" => Atmega328p::new(program, clock, supply).map(Self::Atmega328p),
            "atmega2560" => Atmega2560::new(program, clock, supply).map(Self::Atmega2560),
            _ => return None,
        })
    }

    /// Its name, as avr-gcc has it.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Atmega328p(_) => Self::NAMES[0],
            Self::Atmega2560(_) => Self::NAMES[1],
        }
    }

    /// As [`Atmega328p::with_bootloader`].
    #[must_use]
    pub fn with_bootloader(self) -> Self {
        match self {
            Self::Atmega328p(chip) => Self::Atmega328p(chip.with_bootloader()),
            Self::Atmega2560(chip) => Self::Atmega2560(chip.with_bootloader()),
        }
    }

    /// As [`Atmega328p::with_bootloader_of`].
    ///
    /// # Panics
    ///
    /// When no fuse of the chip says so many.
    #[must_use]
    pub fn with_bootloader_of(self, bytes: usize) -> Self {
        match self {
            Self::Atmega328p(chip) => Self::Atmega328p(chip.with_bootloader_of(bytes)),
            Self::Atmega2560(chip) => Self::Atmega2560(chip.with_bootloader_of(bytes)),
        }
    }

    /// As [`Atmega328p::fused_for`].
    ///
    /// # Panics
    ///
    /// When no fuse of the chip says so many.
    pub fn fused_for(&mut self, bytes: usize) {
        either!(self, chip => chip.fused_for(bytes));
    }

    /// How many bytes of flash it has.
    pub fn flash_size(&self) -> u32 {
        match self {
            Self::Atmega328p(_) => SMALLER,
            Self::Atmega2560(_) => 256 * 1024,
        }
    }

    /// Where its RAM ends: the address after its last byte, among the data.
    pub fn data_size(&self) -> u16 {
        match self {
            Self::Atmega328p(_) => 0x900,
            Self::Atmega2560(_) => 0x2200,
        }
    }

    /// A pin, by the letter of its port and its bit there. `None` when the chip
    /// has not that one.
    pub fn pin(&self, port: char, bit: u16) -> Option<PinId> {
        match self {
            Self::Atmega328p(_) => Atmega328p::pin(port, bit),
            Self::Atmega2560(_) => Atmega2560::pin(port, bit),
        }
    }

    /// The name the datasheet gives a register of the I/O, by its address among
    /// the data.
    pub fn register_name(&self, at: u16) -> Option<&'static str> {
        match self {
            Self::Atmega328p(_) => register_name(at),
            Self::Atmega2560(_) => Atmega2560::register_name(at),
        }
    }

    /// As [`Atmega328p::pull_reset`].
    pub fn pull_reset(&mut self) {
        either!(self, chip => chip.pull_reset());
    }

    /// The serial port of the cable of its board, the first.
    pub fn serial(&self) -> Serial {
        either!(self, chip => chip.serial())
    }

    /// All of its serial ports, by their number.
    pub fn serials(&self) -> &[Serial] {
        either!(self, chip => chip.serials())
    }

    /// As [`Atmega328p::program_counter`].
    pub fn program_counter(&self) -> u32 {
        match self {
            Self::Atmega328p(chip) => chip.program_counter().into(),
            Self::Atmega2560(chip) => chip.program_counter(),
        }
    }

    /// As [`Atmega328p::stack_pointer`].
    pub fn stack_pointer(&self) -> u16 {
        either!(self, chip => chip.stack_pointer())
    }

    /// As [`Atmega328p::deepest_stack`].
    pub fn deepest_stack(&self) -> u16 {
        either!(self, chip => chip.deepest_stack())
    }

    /// Cycles since power-on, by the end of the last instruction.
    pub fn cycles(&self) -> u64 {
        either!(self, chip => chip.cycles())
    }

    /// As [`Atmega328p::time`].
    pub fn time(&self) -> Time {
        either!(self, chip => chip.time())
    }

    /// Whether it is asleep, waiting for something to wake it.
    pub fn is_asleep(&self) -> bool {
        either!(self, chip => chip.is_asleep())
    }

    /// As [`Atmega328p::data`].
    pub fn data(&self, at: u16) -> Option<u8> {
        either!(self, chip => chip.data(at))
    }

    /// A byte of the flash.
    pub fn flash(&self, at: u32) -> u8 {
        match self {
            Self::Atmega328p(chip) => chip.flash(small(at)),
            Self::Atmega2560(chip) => chip.flash(at),
        }
    }

    /// The EEPROM.
    pub fn eeprom(&self) -> &[u8] {
        either!(self, chip => chip.eeprom())
    }

    /// Its timers, by their number, each with as many outputs as it has.
    pub fn timers(&self) -> Vec<TimerLook<Vec<OutputLook>>> {
        either!(self, chip => chip.timers().into_iter().map(listed).collect())
    }

    /// Its analog converter.
    pub fn converter(&self) -> ConverterLook {
        either!(self, chip => chip.converter())
    }

    /// As [`Atmega328p::instruction`].
    pub fn instruction(&self, at: u32) -> (String, u16) {
        match self {
            Self::Atmega328p(chip) => chip.instruction(small(at)),
            Self::Atmega2560(chip) => chip.instruction(at),
        }
    }

    /// As [`Atmega328p::stop_at`]. An address the flash has not stops nothing.
    pub fn stop_at(&mut self, addresses: &[u32]) {
        match self {
            Self::Atmega328p(chip) => chip.stop_at(&all_small(addresses)),
            Self::Atmega2560(chip) => chip.stop_at(addresses),
        }
    }

    /// Where it stops, as [`Self::stop_at`] was told.
    pub fn stops(&self) -> Vec<u32> {
        match self {
            Self::Atmega328p(chip) => chip.stops().into_iter().map(Into::into).collect(),
            Self::Atmega2560(chip) => chip.stops(),
        }
    }

    /// As [`Atmega328p::pass_stop`].
    pub fn pass_stop(&mut self) {
        either!(self, chip => chip.pass_stop());
    }

    /// As [`Atmega328p::look_for`].
    pub fn look_for(&mut self, trail: Option<Trail<u32>>) {
        match self {
            Self::Atmega328p(chip) => chip.look_for(trail.map(|trail| match trail {
                Trail::Step => Trail::Step,
                Trail::Write { from, count } => Trail::Write { from, count },
                Trail::Change { from, count } => Trail::Change { from, count },
                Trail::At(addresses) => Trail::At(all_small(&addresses)),
            })),
            Self::Atmega2560(chip) => chip.look_for(trail),
        }
    }

    /// As [`Atmega328p::last_mark`].
    pub fn last_mark(&self) -> Option<Mark<u32>> {
        match self {
            Self::Atmega328p(chip) => chip.last_mark().map(|mark| Mark {
                at: mark.at,
                address: mark.address.into(),
                before: mark.before,
                after: mark.after,
            }),
            Self::Atmega2560(chip) => chip.last_mark(),
        }
    }

    /// What the program does with a pin, since power came on.
    pub fn pin_use(&self, pin: PinId) -> PinUse {
        either!(self, chip => chip.pin_use(pin))
    }
}

impl Engine for AnyAvr {
    fn descriptor(&self) -> &Descriptor {
        either!(self, chip => chip.descriptor())
    }

    fn now(&self) -> Time {
        either!(self, chip => chip.now())
    }

    fn next_event(&self) -> Option<Time> {
        either!(self, chip => chip.next_event())
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        either!(self, chip => chip.advance(deadline, out))
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        either!(self, chip => chip.apply(at, input))
    }

    fn reset(&mut self) {
        either!(self, chip => chip.reset());
    }

    fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), EngineError> {
        either!(self, chip => chip.snapshot(to))
    }

    fn rewind(&mut self, from: &mut &[u8]) -> Result<(), EngineError> {
        either!(self, chip => chip.rewind(from))
    }
}
