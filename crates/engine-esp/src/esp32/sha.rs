use protobench_contracts::state;

use crate::blocks::{Block, FIRST, sha1, sha256};

/// The hash accelerator of the ESP32 (chapter 24 of its manual): SHA-1 and
/// SHA-256, a block at a time, with the block and the hash in the same words.
/// It is done at once.
#[derive(Debug, Clone, Default)]
pub(super) struct Sha {
    text: [u32; 32],
    /// What each of the two has so far: one may begin while the other is
    /// between two blocks.
    hash: [[u32; 8]; 2],
}

state!(struct Sha { text, hash } leaves {});

/// Of each kind of hash, the first of the four registers that make it start,
/// go on, and put the hash where the block was, and that say it is busy.
const SHA_1: u32 = 0x80;
const SHA_256: u32 = 0x90;

impl Block for Sha {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        Some(match at {
            0..SHA_1 => self.text[at as usize / 4],
            // Never busy.
            0x8c | 0x9c | 0xac | 0xbc => 0,
            _ => return None,
        })
    }

    fn write(&mut self, at: u32, value: u32, _: u64) -> Option<()> {
        if let Some(word) = self.text.get_mut(at as usize / 4) {
            *word = value;
            return Some(());
        }
        let is_long = match at & !0xf {
            SHA_1 => false,
            SHA_256 => true,
            _ => return None,
        };
        if value & 1 == 0 {
            return Some(());
        }
        let hash = &mut self.hash[usize::from(is_long)];
        match at & 0xf {
            does @ (0 | 4) => {
                if does == 0 {
                    *hash = FIRST[if is_long { 2 } else { 0 }];
                }
                let mut text = [0; 16];
                text.copy_from_slice(&self.text[..16]);
                if is_long {
                    sha256(hash, text);
                } else {
                    sha1(hash, text);
                }
            }
            8 => self.text[..8].copy_from_slice(hash),
            _ => {}
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_hashes_abc() {
        let mut sha = Sha::default();
        let kinds = [(SHA_1, 0xa999_3e36), (SHA_256, 0xba78_16bf)];
        for (start, _) in kinds {
            for n in 0..16 {
                let word = [0x6162_6380, 0x18][usize::from(n == 15)];
                let word = if n == 0 || n == 15 { word } else { 0 };
                assert_eq!(sha.write(4 * n, word, 0), Some(()));
            }
            assert_eq!(sha.write(start, 1, 0), Some(()));
        }
        // Each has its own, whichever began last.
        for (start, sum) in kinds {
            assert_eq!(sha.write(start + 8, 1, 0), Some(()));
            assert_eq!(sha.read(0, 0), Some(sum));
        }
    }
}
