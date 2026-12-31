use super::Block;

/// What was written once and for all in the chip: which revision it is, its
/// address on a network, its calibration (chapter 4 of the manual). Nothing
/// more can be written to it here.
#[derive(Debug)]
pub(crate) struct Efuse {
    words: [u32; 0x80],
}

/// Where the blocks begin.
const ADDRESS: usize = 0x44 / 4;
const VERSION: usize = 0x50 / 4;
const WAFER: usize = 0x58 / 4;
const CALIBRATION: usize = 0x6c / 4;

impl Efuse {
    /// The fuses of an ESP32-C3 of revision 0.4 with 4 MB of flash inside, at
    /// that address.
    pub(crate) fn new(address: [u8; 6]) -> Self {
        let mut words = [0; 0x80];
        let whole = address
            .iter()
            .fold(0, |sum, byte| sum << 8 | u64::from(*byte));
        words[ADDRESS] = whole as u32;
        words[ADDRESS + 1] = (whole >> 32) as u32;
        // Revision 0.4, package 1 (flash of 4 MB inside), fuses of version 1.3.
        words[VERSION] = 4 << 18 | 1 << 21 | 3 << 24 | 1 << 27;
        words[WAFER] = 0;
        words[CALIBRATION] = 1;
        words[0x1fc / 4] = 0x0200_7200;
        Self { words }
    }
}

impl Block for Efuse {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        self.words.get(at as usize / 4).copied()
    }

    fn write(&mut self, at: u32, value: u32, _: u64) -> Option<()> {
        match at {
            // What it is told to do: only to read them all again.
            0x1d4 if value & 2 != 0 => None,
            // Its clock, its timing, its interrupts.
            0x1c8..=0x1f4 => Some(()),
            // Only to be read. The library of the radio writes there all the same.
            0x30 | 0x34 => Some(()),
            _ => None,
        }
    }
}
