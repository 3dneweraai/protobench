use protobench_contracts::state;

use super::Block;

/// The hash accelerator: SHA-1, SHA-224 and SHA-256, a block at a time
/// (chapter 18 of the manual). It is done at once, and says so.
#[derive(Debug, Clone, Default)]
pub(crate) struct Sha {
    mode: u32,
    hash: [u32; 8],
    text: [u32; 16],
    blocks: u32,
    is_done: bool,
    let_through: u32,
    /// Blocks to be taken from the memory, by the engine that does that.
    waits: Option<u32>,
}

state!(struct Sha { mode, hash, text, blocks, is_done, let_through, waits } leaves {});

const ROUNDS: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// What each hash begins with: SHA-1, SHA-224 and SHA-256.
pub(crate) const FIRST: [[u32; 8]; 3] = [
    [
        0x6745_2301,
        0xefcd_ab89,
        0x98ba_dcfe,
        0x1032_5476,
        0xc3d2_e1f0,
        0,
        0,
        0,
    ],
    [
        0xc105_9ed8,
        0x367c_d507,
        0x3070_dd17,
        0xf70e_5939,
        0xffc0_0b31,
        0x6858_1511,
        0x64f9_8fa7,
        0xbefa_4fa4,
    ],
    [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ],
];

#[allow(clippy::many_single_char_names)] // They are those of the standard.
pub(crate) fn sha1(hash: &mut [u32; 8], text: [u32; 16]) {
    let mut w = [0; 80];
    w[..16].copy_from_slice(&text);
    for t in 16..80 {
        w[t] = (w[t - 3] ^ w[t - 8] ^ w[t - 14] ^ w[t - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e, ..] = *hash;
    for (t, word) in w.into_iter().enumerate() {
        let (f, k) = match t {
            0..20 => (b & c | !b & d, 0x5a82_7999),
            20..40 => (b ^ c ^ d, 0x6ed9_eba1),
            40..60 => (b & c | b & d | c & d, 0x8f1b_bcdc),
            _ => (b ^ c ^ d, 0xca62_c1d6_u32),
        };
        let next = a
            .rotate_left(5)
            .wrapping_add(f)
            .wrapping_add(e)
            .wrapping_add(k)
            .wrapping_add(word);
        (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
    }
    for (word, add) in hash.iter_mut().zip([a, b, c, d, e]) {
        *word = word.wrapping_add(add);
    }
}

#[allow(clippy::many_single_char_names)]
pub(crate) fn sha256(hash: &mut [u32; 8], text: [u32; 16]) {
    let mut w = [0_u32; 64];
    w[..16].copy_from_slice(&text);
    for t in 16..64 {
        let (x, y) = (w[t - 15], w[t - 2]);
        let x = x.rotate_right(7) ^ x.rotate_right(18) ^ x >> 3;
        let y = y.rotate_right(17) ^ y.rotate_right(19) ^ y >> 10;
        w[t] = w[t - 16]
            .wrapping_add(x)
            .wrapping_add(w[t - 7])
            .wrapping_add(y);
    }
    let mut s = *hash;
    for (word, round) in w.into_iter().zip(ROUNDS) {
        let [a, b, c, d, e, f, g, h] = s;
        let x = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let x = h
            .wrapping_add(x)
            .wrapping_add(e & f ^ !e & g)
            .wrapping_add(round)
            .wrapping_add(word);
        let y = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let y = y.wrapping_add(a & b ^ a & c ^ b & c);
        s = [x.wrapping_add(y), a, b, c, d.wrapping_add(x), e, f, g];
    }
    for (word, add) in hash.iter_mut().zip(s) {
        *word = word.wrapping_add(add);
    }
}

impl Sha {
    /// Takes the next block, whose words are in the order the memory has them.
    pub(crate) fn take(&mut self, text: [u32; 16], is_first: bool) {
        let mode = self.mode as usize & 3;
        if is_first {
            self.hash = FIRST[mode.min(2)].map(u32::swap_bytes);
        }
        let mut hash = self.hash.map(u32::swap_bytes);
        let text = text.map(u32::swap_bytes);
        if mode == 0 {
            sha1(&mut hash, text);
        } else {
            sha256(&mut hash, text);
        }
        self.hash = hash.map(u32::swap_bytes);
        self.is_done = true;
    }

    /// How many blocks it waits for from the memory, and whether the first is
    /// the first of a message, once.
    pub(crate) fn waits(&mut self) -> Option<(u32, bool)> {
        let waits = self.waits.take()?;
        Some((self.blocks, waits != 0))
    }
}

impl Block for Sha {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        Some(match at {
            0x00 => self.mode,
            0x0c => self.blocks,
            0x18 => 0,
            0x28 => self.let_through,
            0x2c => 0x2019_0402,
            0x40..0x60 => self.hash[(at as usize - 0x40) / 4],
            0x80..0xc0 => self.text[(at as usize - 0x80) / 4],
            _ => return None,
        })
    }

    fn write(&mut self, at: u32, value: u32, _: u64) -> Option<()> {
        match at {
            0x00 => {
                if value > 2 {
                    return None;
                }
                self.mode = value;
            }
            0x0c => self.blocks = value,
            0x10 => self.take(self.text, true),
            0x14 => self.take(self.text, false),
            0x1c => self.waits = Some(1),
            0x20 => self.waits = Some(0),
            0x24 => self.is_done = false,
            0x28 => self.let_through = value & 1,
            0x40..0x60 => self.hash[(at as usize - 0x40) / 4] = value,
            0x80..0xc0 => self.text[(at as usize - 0x80) / 4] = value,
            _ => return None,
        }
        Some(())
    }

    fn asks(&self) -> bool {
        self.is_done && self.let_through != 0
    }
}
