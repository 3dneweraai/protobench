//! What is around the processor of these chips, block by block. Most of it is
//! the same from one chip to the next, at another address.

mod adc;
mod aes;
mod analog;
mod clocks;
mod dma;
mod each;
mod efuse;
mod flash;
pub(crate) mod i2c;
mod interrupts;
mod kept;
pub(crate) mod ledc;
mod moved;
mod pins;
pub(crate) mod rmt;
mod rtc;
mod sha;
mod signals;
pub(crate) mod spi;
mod systimer;
mod timers;
mod uart;
mod usb;
mod uses;
mod watchdog;
pub(crate) mod wifi;

pub(crate) use adc::Adc;
pub(crate) use aes::{Aes, cipher_words};
pub(crate) use analog::Analog;
pub(crate) use clocks::Clocks;
pub(crate) use dma::{AES, Dma, SHA};
pub(crate) use each::Each;
pub(crate) use efuse::Efuse;
pub(crate) use flash::{Changed, Flash};
pub(crate) use i2c::I2c;
pub(crate) use interrupts::Interrupts;
pub(crate) use kept::Kept;
pub(crate) use ledc::Ledc;
pub(crate) use moved::{Bits, Moved, Table};
pub(crate) use pins::{Map, PULL, Pins, STRENGTHS};
pub(crate) use rmt::Rmt;
pub(crate) use rtc::{Cause, Rtc};
pub(crate) use sha::{FIRST, Sha, sha1, sha256};
pub(crate) use signals::Signals;
pub(crate) use spi::Spi;
pub(crate) use systimer::Systimer;
pub(crate) use timers::Timers;
pub(crate) use uart::Uart;
pub(crate) use usb::{MOST, Usb};
pub(crate) use uses::Uses;
pub(crate) use watchdog::{Bite, Watchdog};
pub(crate) use wifi::{Front, Wifi};

use crate::pace::NEVER;

/// Registers at an address, and what they do.
///
/// `None` for a register that is not simulated, or for a setting of it that is
/// not: the run stops there.
pub(crate) trait Block {
    /// Reads the word at an offset, at the tick `now`.
    fn read(&mut self, at: u32, now: u64) -> Option<u32>;

    /// Writes it.
    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()>;

    /// The tick it next does something by itself.
    fn next(&self) -> u64 {
        NEVER
    }

    /// Does what it does by itself at `now`, which is what `next` said.
    fn turn(&mut self, _now: u64) {}

    /// Whether it asks for an interrupt.
    fn asks(&self) -> bool {
        false
    }
}

/// Some bits of a word.
pub(crate) const fn bits(word: u32, from: u32, count: u32) -> u32 {
    word >> from & (((1_u64 << count) - 1) as u32)
}

/// Whether a bit is up.
pub(crate) const fn bit(word: u32, number: u32) -> bool {
    word >> number & 1 != 0
}

/// Raw interrupts, those that are let through, and what clears them.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Flags {
    pub(crate) raw: u32,
    pub(crate) let_through: u32,
}

protobench_contracts::state!(value Flags { raw, let_through });

impl Flags {
    pub(crate) const fn shown(self) -> u32 {
        self.raw & self.let_through
    }
}
