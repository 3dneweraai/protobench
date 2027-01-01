use std::fmt;

use protobench_air::Air;
use protobench_contracts::{Engine, PinId, PinUse, Time, Volt};

use crate::RomError;

/// Why a chip could not be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChipError {
    /// The ROM is no ROM of this chip.
    Rom(RomError),
    /// The image is longer than the flash.
    TooLong {
        /// Its bytes.
        bytes: usize,
    },
}

impl fmt::Display for ChipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rom(why) => why.fmt(f),
            Self::TooLong { bytes } => {
                write!(f, "an image of {bytes} bytes does not fit in {FLASH}")
            }
        }
    }
}

impl std::error::Error for ChipError {}

/// A chip of the family, with its flash beside it.
pub trait Chip: Engine + Sized {
    /// The ROM of the chip, as Espressif publishes it.
    const ROM: &[u8];

    /// The pins of the serial port its ROM talks on, and programs too: the one
    /// it sends on, and the one it hears on.
    const TALKS: [PinId; 2];

    /// A chip with `image` in its flash from address 0, and the ROM of the
    /// file Espressif publishes, supplied with `supply`.
    fn new(rom: &[u8], image: &[u8], supply: Volt) -> Result<Self, ChipError>;

    /// Puts something in the air around its antenna. Without it the chip
    /// sends and nobody hears.
    fn set_air(&mut self, air: Air);

    /// What is in the air around it.
    fn air(&self) -> Option<&Air>;

    /// Changes something in the air.
    ///
    /// `at` is the instant of the bench: a chip that sleeps may not have been
    /// taken so far.
    fn change_air<T>(&mut self, at: Time, how: impl FnOnce(&mut Air) -> T) -> Option<T>;

    /// How many frames came with no room for them in the program's memory.
    fn frames_lost(&self) -> u32;

    /// What the program does with a pin, since power came on.
    fn pin_use(&self, pin: PinId) -> PinUse;
}

/// Bytes of the flash beside a chip, as on nearly every board.
pub(crate) const FLASH: usize = 4 << 20;

/// The flash with an image in it, and nothing after it.
pub(crate) fn flash(image: &[u8]) -> Result<Vec<u8>, ChipError> {
    if image.len() > FLASH {
        return Err(ChipError::TooLong { bytes: image.len() });
    }
    let mut flash = image.to_vec();
    flash.resize(FLASH, 0xff);
    Ok(flash)
}
