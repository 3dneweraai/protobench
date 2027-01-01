use protobench_contracts::state;

use crate::blocks::Block;

/// Ticks they take to be read again: 2 µs, which was not measured. The ROM of
/// this revision looks that it does take a while, and starts again when it does
/// not.
const READING: u64 = 2 * 960;

/// The fast clock inside the chip, as it is written in the fuses: in hundreds
/// of kilohertz. The ROM finds the frequency of the crystal by it.
pub(super) const FAST: u32 = 85;

/// The reference of the converter to digital, as it was measured in the
/// factory: 1.1 V and nothing more or less. The highest bit is the sign of what
/// it is off by.
const REFERENCE: u32 = 1 << 4;

/// What was written once and for all in an ESP32: its address on a network,
/// which revision it is (chapter 20 of its manual). Nothing more can be
/// written to it here.
#[derive(Debug)]
pub(super) struct Efuse {
    words: [u32; 0x80],
    /// They are being read again until then.
    until: u64,
}

state!(struct Efuse { until } leaves { words });

/// The sum of an address, which the chip has beside it and programs check.
fn sum(address: [u8; 6]) -> u32 {
    let sum = address.iter().fold(0, |sum, byte| {
        (0..8).fold(sum ^ byte, |sum, _| {
            sum >> 1 ^ (0x8c & (sum & 1).wrapping_neg())
        })
    });
    sum.into()
}

impl Efuse {
    /// The fuses of an ESP32 of revision 3.0 (an ESP32-D0WD-V3, as in the
    /// modules sold now) at that address.
    pub(super) fn new(address: [u8; 6]) -> Self {
        let mut words = [0; 0x80];
        let whole = address
            .iter()
            .fold(0, |sum, byte| sum << 8 | u64::from(*byte));
        words[1] = whole as u32;
        words[2] = (whole >> 32) as u32 | sum(address) << 16;
        // Package 1, 240 MHz, and the first bit of the revision; then the
        // second. The third is among the settings of the system.
        words[3] = 1 << 15 | 1 << 13 | 1 << 9;
        words[4] = REFERENCE << 8 | FAST;
        words[5] = 1 << 20;
        words[0x1fc / 4] = 0x1604_2600;
        Self { words, until: 0 }
    }

    /// As after a reset: nothing reads them again.
    pub(super) const fn reset(&mut self) {
        self.until = 0;
    }
}

impl Block for Efuse {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        if at == 0x104 {
            return Some((now < self.until).into());
        }
        self.words.get(at as usize / 4).copied()
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        match at {
            // What it is told to do: only to read them all again.
            0x104 if value & 2 != 0 => None,
            0x104 => {
                if value & 1 != 0 {
                    self.until = now + READING;
                }
                Some(())
            }
            // Its clock, its timing, its interrupts.
            0xf8..=0x118 | 0x1fc => Some(()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_takes_a_while_to_read_them_again() {
        let mut fuses = Efuse::new([2, 0, 0, 0, 0, 1]);
        assert_eq!(fuses.read(0x104, 0), Some(0));
        fuses.write(0x104, 1, 100).unwrap();
        assert_eq!(fuses.read(0x104, 101), Some(1));
        assert_eq!(fuses.read(0x104, 100 + READING), Some(0));
        assert_eq!(fuses.write(0x104, 2, 5_000), None);
    }
}
