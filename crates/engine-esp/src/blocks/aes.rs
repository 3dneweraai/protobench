use protobench_contracts::state;

use super::Block;

/// The cipher accelerator (chapter 18 of the manual): AES with a key of 128 or
/// 256 bits, a block at a time or as many as the DMA brings, joined in any of
/// the ways the chip has. It is done at once.
#[derive(Debug, Clone, Default)]
pub(crate) struct Aes {
    key: [u32; 8],
    text: [u32; 4],
    done: [u32; 4],
    mode: u32,
    /// What the next block is joined with, as the memory has it.
    joined: [u32; 4],
    /// Whether the DMA brings the blocks, how many, and how they are joined.
    brought: u32,
    blocks: u32,
    how: u32,
    wide: u32,
    /// Blocks are to be brought now.
    waits: bool,
    /// They were, and nobody said yet that this was seen.
    is_through: bool,
    is_done: bool,
    let_through: u32,
}

state!(struct Aes {
    key, text, done, mode, joined, brought, blocks, how, wide, waits, is_through, is_done,
    let_through,
} leaves {});

const KEY: u32 = 0x00;
const TEXT: u32 = 0x20;
const DONE: u32 = 0x30;
const MODE: u32 = 0x40;
const TRIGGER: u32 = 0x48;
const STATE: u32 = 0x4c;
const JOINED: u32 = 0x50;
const BROUGHT: u32 = 0x90;
const HOW: u32 = 0x94;
const BLOCKS: u32 = 0x98;
const WIDE: u32 = 0x9c;
const CLEAR: u32 = 0xac;
const LET_THROUGH: u32 = 0xb0;
const LEAVE: u32 = 0xb8;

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

/// A key, made ready for its blocks.
struct Ready {
    to: [u8; 256],
    back: [u8; 256],
    keys: Vec<Words>,
}

fn ready(key: &[u8]) -> Ready {
    let (to, back) = boxes();
    let keys = rounds(key, &to);
    Ready { to, back, keys }
}

fn cipher(Ready { to, back, keys }: &Ready, mut block: Words, is_back: bool) -> Words {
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

/// Ciphers whole blocks, or takes the cipher away, with what the first one is
/// joined with, which is left as the next one needs it (NIST SP 800-38A).
fn join(
    key: &Ready,
    how: u32,
    is_back: bool,
    is_wide: bool,
    joined: &mut Words,
    text: &[u8],
) -> Option<Vec<u8>> {
    let mut all = Vec::with_capacity(text.len());
    for block in text.as_chunks::<16>().0 {
        let mut done = *block;
        match how {
            // Each by itself (ECB).
            0 => done = cipher(key, done, is_back),
            // Each with what the last one became (CBC).
            1 if is_back => {
                done = cipher(key, done, true);
                add(&mut done, joined);
                *joined = *block;
            }
            1 => {
                add(&mut done, joined);
                done = cipher(key, done, false);
                *joined = done;
            }
            // With the cipher of the cipher of the start (OFB).
            2 => {
                *joined = cipher(key, *joined, false);
                add(&mut done, joined);
            }
            // With the cipher of a count (CTR), which goes round in 32 bits
            // or in all.
            3 => {
                add(&mut done, &cipher(key, *joined, false));
                let count = u128::from_be_bytes(*joined);
                let next = count.wrapping_add(1);
                let mask = if is_wide { !0 } else { 0xffff_ffff };
                *joined = (count & !mask | next & mask).to_be_bytes();
            }
            // A byte at a time with the cipher of the last 16 (CFB8).
            4 => {
                for (byte, from) in done.iter_mut().zip(block) {
                    *byte ^= cipher(key, *joined, false)[0];
                    joined.rotate_left(1);
                    joined[15] = if is_back { *from } else { *byte };
                }
            }
            // With the cipher of what the last one became (CFB128).
            5 => {
                add(&mut done, &cipher(key, *joined, false));
                *joined = if is_back { *block } else { done };
            }
            _ => return None,
        }
        all.extend(done);
    }
    Some(all)
}

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// One block, ciphered or back, with a key of 4, 6 or 8 words.
pub(crate) fn cipher_words(key: &[u32], text: [u32; 4], is_back: bool) -> [u32; 4] {
    let text = bytes(&text);
    let text = std::array::from_fn(|at| text[at]);
    let done = cipher(&ready(&bytes(key)), text, is_back);
    let words = done.as_chunks().0;
    std::array::from_fn(|at| u32::from_le_bytes(words[at]))
}

impl Aes {
    fn ready(&self) -> Ready {
        ready(&bytes(&self.key[..if self.mode & 2 == 0 { 4 } else { 8 }]))
    }

    /// How many blocks it wants brought now, once.
    pub(crate) fn waits(&mut self) -> Option<u32> {
        std::mem::take(&mut self.waits).then_some(self.blocks)
    }

    /// What the bytes that were brought become.
    pub(crate) fn through(&mut self, text: &[u8]) -> Option<Vec<u8>> {
        let is_back = self.mode & 4 != 0;
        let joined = bytes(&self.joined);
        let mut joined = std::array::from_fn(|at| joined[at]);
        let key = self.ready();
        let done = join(&key, self.how, is_back, self.wide != 0, &mut joined, text)?;
        for (word, bytes) in self.joined.iter_mut().zip(joined.as_chunks().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        (self.is_through, self.is_done) = (true, true);
        Some(done)
    }

    fn work(&mut self) {
        let key = &self.key[..if self.mode & 2 == 0 { 4 } else { 8 }];
        self.done = cipher_words(key, self.text, self.mode & 4 != 0);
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
            STATE => 2 * u32::from(self.is_through),
            JOINED..0x60 => self.joined[place],
            BROUGHT => self.brought,
            HOW => self.how,
            BLOCKS => self.blocks,
            WIDE => self.wide,
            LET_THROUGH => self.let_through,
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
            TRIGGER if self.brought != 0 => self.waits = true,
            TRIGGER => self.work(),
            JOINED..0x60 => self.joined[at as usize / 4 % 4] = value,
            BROUGHT => self.brought = value & 1,
            HOW => self.how = value & 7,
            BLOCKS => self.blocks = value,
            WIDE => self.wide = value & 1,
            CLEAR => self.is_done &= value & 1 == 0,
            LET_THROUGH => self.let_through = value & 1,
            LEAVE => self.is_through = false,
            _ => return None,
        }
        Some(())
    }

    fn asks(&self) -> bool {
        self.is_done && self.let_through != 0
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
            let key = ready(&key[..len]);
            assert_eq!(cipher(&key, text, false), ciphered.to_be_bytes());
            assert_eq!(cipher(&key, ciphered.to_be_bytes(), true), text);
        }
    }

    /// The examples of appendix F of NIST SP 800-38A, with a key of 128 bits:
    /// the first two blocks of each.
    #[test]
    fn blocks_are_joined_as_the_standard_says() {
        let words =
            |all: &[u128]| -> Vec<u8> { all.iter().flat_map(|n| n.to_be_bytes()).collect() };
        let key = ready(&words(&[0x2b7e_1516_28ae_d2a6_abf7_1588_09cf_4f3c]));
        let text = words(&[
            0x6bc1_bee2_2e40_9f96_e93d_7e11_7393_172a,
            0xae2d_8a57_1e03_ac9c_9eb7_6fac_45af_8e51,
        ]);
        let start = 0x0001_0203_0405_0607_0809_0a0b_0c0d_0e0f_u128;
        let count = 0xf0f1_f2f3_f4f5_f6f7_f8f9_fafb_fcfd_feff_u128;
        for (how, start, ciphered) in [
            (
                0,
                start,
                [
                    0x3ad7_7bb4_0d7a_3660_a89e_caf3_2466_ef97,
                    0xf5d3_d585_03b9_699d_e785_895a_96fd_baaf,
                ],
            ),
            (
                1,
                start,
                [
                    0x7649_abac_8119_b246_cee9_8e9b_12e9_197d,
                    0x5086_cb9b_5072_19ee_95db_113a_9176_78b2,
                ],
            ),
            (
                2,
                start,
                [
                    0x3b3f_d92e_b72d_ad20_3334_49f8_e83c_fb4a,
                    0x7789_508d_1691_8f03_f53c_52da_c54e_d825,
                ],
            ),
            (
                3,
                count,
                [
                    0x874d_6191_b620_e326_1bef_6864_990d_b6ce,
                    0x9806_f66b_7970_fdff_8617_187b_b9ff_fdff,
                ],
            ),
            (
                5,
                start,
                [
                    0x3b3f_d92e_b72d_ad20_3334_49f8_e83c_fb4a,
                    0xc8a6_4537_a0b3_a93f_cde3_cdad_9f1c_e58b,
                ],
            ),
        ] {
            let ciphered = words(&ciphered);
            // In one go, and a block at a time.
            for size in [32, 16] {
                let mut joined = [start.to_be_bytes(); 2];
                for (text, ciphered) in text.chunks(size).zip(ciphered.chunks(size)) {
                    let done = join(&key, how, false, false, &mut joined[0], text);
                    assert_eq!(done.as_deref(), Some(ciphered), "{how}");
                    let back = join(&key, how, true, false, &mut joined[1], ciphered);
                    assert_eq!(back.as_deref(), Some(text), "{how}");
                    assert_eq!(joined[0], joined[1]);
                }
            }
        }
        // A byte at a time.
        let mut joined = [start.to_be_bytes(); 2];
        let done = join(&key, 4, false, false, &mut joined[0], &text[..16]).unwrap();
        assert_eq!(done[..8], [0x3b, 0x79, 0x42, 0x4c, 0x9c, 0x0d, 0xd4, 0x36]);
        let back = join(&key, 4, true, false, &mut joined[1], &done).unwrap();
        assert_eq!(back, text[..16]);
    }

    #[test]
    fn a_count_goes_round_in_as_many_bits_as_it_is_told() {
        let key = ready(&[0; 16]);
        for (is_wide, next) in [(false, 5 << 32), (true, 6 << 32)] {
            let mut joined = (5_u128 << 32 | 0xffff_ffff).to_be_bytes();
            join(&key, 3, false, is_wide, &mut joined, &[0; 16]).unwrap();
            assert_eq!(u128::from_be_bytes(joined), next);
        }
    }
}
