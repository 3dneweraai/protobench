use protobench_contracts::state;

use crate::blocks::{Block, cipher_words};

/// The cipher accelerator of the ESP32 (chapter 22 of its manual): AES, a
/// block at a time. It is done at once.
#[derive(Debug, Clone, Default)]
pub(super) struct Aes {
    mode: u32,
    key: [u32; 8],
    text: [u32; 4],
}

state!(struct Aes { mode, key, text } leaves {});

/// The bytes are in the order of the memory, in and out: how it is after a
/// reset, and how Espressif's library has it.
const ORDER: u32 = 0x3f;

impl Block for Aes {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        Some(match at {
            0x00 => 0,
            // It is never at work.
            0x04 => 1,
            0x08 => self.mode,
            0x10..0x30 => self.key[at as usize / 4 - 4],
            0x30..0x40 => self.text[at as usize / 4 - 12],
            0x40 => ORDER,
            _ => return None,
        })
    }

    fn write(&mut self, at: u32, value: u32, _: u64) -> Option<()> {
        match at {
            0x00 if value & 1 != 0 => {
                let key = match self.mode & 3 {
                    0 => 4,
                    1 => 6,
                    2 => 8,
                    _ => return None,
                };
                self.text = cipher_words(&self.key[..key], self.text, self.mode & 4 != 0);
            }
            0x00 | 0x04 => {}
            0x08 => self.mode = value & 7,
            0x10..0x30 => self.key[at as usize / 4 - 4] = value,
            0x30..0x40 => self.text[at as usize / 4 - 12] = value,
            0x40 if value & ORDER == ORDER => {}
            _ => return None,
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The examples of FIPS 197, appendix C.
    #[test]
    fn it_ciphers_and_back() {
        let bytes = |from: u8| u32::from_le_bytes([from, from + 1, from + 2, from + 3]);
        let sums = [
            (0, 0xd8e0_c469_u32, 0x5ac5_b470_u32),
            (1, 0xa47c_a9dd, 0x9171_0dec),
            (2, 0xcab7_a28e, 0x8960_494b),
        ];
        for (mode, first, last) in sums {
            let mut aes = Aes::default();
            for n in 0..8 {
                assert_eq!(aes.write(0x10 + 4 * n, bytes(4 * n as u8), 0), Some(()));
            }
            let text = [0x3322_1100, 0x7766_5544, 0xbbaa_9988, 0xffee_ddcc];
            for (n, word) in (0..).zip(text) {
                assert_eq!(aes.write(0x30 + 4 * n, word, 0), Some(()));
            }
            assert_eq!(aes.write(8, mode, 0), Some(()));
            assert_eq!(aes.write(0, 1, 0), Some(()));
            assert_eq!((aes.text[0], aes.text[3]), (first, last));
            assert_eq!(aes.write(8, 4 + mode, 0), Some(()));
            assert_eq!(aes.write(0, 1, 0), Some(()));
            assert_eq!(aes.text, text);
        }
    }
}
