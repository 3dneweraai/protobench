use protobench_contracts::state;

use super::Block;

/// The cipher accelerator, a block at a time (chapter 18 of the manual,
/// "typical working mode"): AES with a key of 128 or 256 bits. It is done at
/// once. Taking its blocks from memory by itself is not simulated.
#[derive(Debug, Clone, Default)]
pub(crate) struct Aes {
    key: [u32; 8],
    text: [u32; 4],
    done: [u32; 4],
    mode: u32,
}

state!(struct Aes { key, text, done, mode } leaves {});

const KEY: u32 = 0x00;
const TEXT: u32 = 0x20;
const DONE: u32 = 0x30;
const MODE: u32 = 0x40;
const TRIGGER: u32 = 0x48;
const STATE: u32 = 0x4c;
const FROM_MEMORY: u32 = 0x90;

type Words = [u8; 16];

/// Twice a byte, among the numbers of the cipher.
const fn twice(byte: u8) -> u8 {
    (byte << 1) ^ (0x1b * (byte >> 7))
}

fn times(byte: u8, by: u8) -> u8 {
    let (mut sum, mut power) = (0, byte);
    for n in 0..8 {
        if by >> n & 1 != 0 {
            sum ^= power;
        }
        power = twice(power);
    }
    sum
}

/// What each byte is replaced with, and the way back.
fn boxes() -> ([u8; 256], [u8; 256]) {
    let (mut to, mut back) = ([0x63; 256], [0; 256]);
    // `one` goes through all the numbers but 0, and `other` is its inverse.
    let (mut one, mut other) = (1_u8, 1_u8);
    loop {
        one ^= twice(one);
        other ^= other << 1;
        other ^= other << 2;
        other ^= other << 4;
        if other & 0x80 != 0 {
            other ^= 0x09;
        }
        to[usize::from(one)] = other
            ^ other.rotate_left(1)
            ^ other.rotate_left(2)
            ^ other.rotate_left(3)
            ^ other.rotate_left(4)
            ^ 0x63;
        if one == 1 {
            break;
        }
    }
    for (from, to) in (0..=255).zip(to) {
        back[usize::from(to)] = from;
    }
    (to, back)
}

/// The key of each round, from a key of 16 or 32 bytes.
fn rounds(key: &[u8], table: &[u8; 256]) -> Vec<Words> {
    let words = key.len() / 4;
    let mut all: Vec<[u8; 4]> = key.as_chunks().0.to_vec();
    let mut round = 1;
    for n in words..4 * (words + 7) {
        let mut last = all[n - 1];
        if n % words == 0 {
            last.rotate_left(1);
            last = last.map(|byte| table[usize::from(byte)]);
            last[0] ^= round;
            round = twice(round);
        } else if words > 6 && n % words == 4 {
            last = last.map(|byte| table[usize::from(byte)]);
        }
        let from = all[n - words];
        all.push(std::array::from_fn(|at| from[at] ^ last[at]));
    }
    let all = all.as_chunks::<4>().0;
    all.iter()
        .map(|four| std::array::from_fn(|at| four[at / 4][at % 4]))
        .collect()
}

fn add(block: &mut Words, key: &Words) {
    for (byte, key) in block.iter_mut().zip(key) {
        *byte ^= key;
    }
}

/// Mixes the four bytes of each column.
fn mix(block: &Words, by: [u8; 4]) -> Words {
    std::array::from_fn(|at| {
        let (column, row) = (at / 4 * 4, at % 4);
        (0..4).fold(0, |sum, n| {
            sum ^ times(block[column + n], by[(n + 4 - row) % 4])
        })
    })
}

fn cipher(key: &[u8], mut block: Words, is_back: bool) -> Words {
    let (to, back) = boxes();
    let keys = rounds(key, &to);
    let last = keys.len() - 1;
    if is_back {
        add(&mut block, &keys[last]);
        for round in (0..last).rev() {
            block =
                std::array::from_fn(|at| back[usize::from(block[(at + 16 - 4 * (at % 4)) % 16])]);
            add(&mut block, &keys[round]);
            if round != 0 {
                block = mix(&block, [14, 11, 13, 9]);
            }
        }
    } else {
        add(&mut block, &keys[0]);
        for (round, key) in keys.iter().enumerate().skip(1) {
            block = std::array::from_fn(|at| to[usize::from(block[(at + 4 * (at % 4)) % 16])]);
            if round != last {
                block = mix(&block, [2, 3, 1, 1]);
            }
            add(&mut block, key);
        }
    }
    block
}

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

impl Aes {
    fn work(&mut self) {
        let key = bytes(&self.key[..if self.mode & 2 == 0 { 4 } else { 8 }]);
        let text = bytes(&self.text);
        let text = std::array::from_fn(|at| text[at]);
        let done = cipher(&key, text, self.mode & 4 != 0);
        for (word, bytes) in self.done.iter_mut().zip(done.as_chunks().0) {
            *word = u32::from_le_bytes(*bytes);
        }
    }
}

impl Block for Aes {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        let place = at as usize / 4 % 4;
        Some(match at {
            KEY..TEXT => self.key[at as usize / 4],
            TEXT..DONE => self.text[place],
            DONE..MODE => self.done[place],
            MODE => self.mode,
            STATE | FROM_MEMORY => 0,
            _ => return None,
        })
    }

    fn write(&mut self, at: u32, value: u32, _: u64) -> Option<()> {
        match at {
            KEY..TEXT => self.key[at as usize / 4] = value,
            TEXT..DONE => self.text[at as usize / 4 % 4] = value,
            // Keys of 192 bits are for other chips.
            MODE if value < 8 && value & 1 == 0 => self.mode = value,
            TRIGGER if value & 1 == 0 => {}
            TRIGGER => self.work(),
            FROM_MEMORY if value & 1 == 0 => {}
            _ => return None,
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The examples of appendix C of the standard, FIPS 197.
    #[test]
    fn it_ciphers_as_the_standard_says() {
        let text = std::array::from_fn(|at| 0x11 * at as u8);
        let key: Vec<u8> = (0..32).collect();
        for (len, ciphered) in [
            (16, 0x69c4_e0d8_6a7b_0430_d8cd_b780_70b4_c55a_u128),
            (32, 0x8ea2_b7ca_5167_45bf_eafc_4990_4b49_6089),
        ] {
            assert_eq!(cipher(&key[..len], text, false), ciphered.to_be_bytes());
            assert_eq!(cipher(&key[..len], ciphered.to_be_bytes(), true), text);
        }
    }
}
