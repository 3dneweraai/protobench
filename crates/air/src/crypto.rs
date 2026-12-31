//! What WPA2 with a password is made of: SHA-1, HMAC, PBKDF2, the function
//! that stretches a key (802.11, 12.7.1.2), AES-128 and the way a key is
//! wrapped in another (RFC 3394).
//!
//! Written for a simulation, where the keys protect nothing: it takes no care
//! to hide them from whoever measures how long it takes.

const BLOCK: usize = 64;

/// SHA-1 of the parts, one after the other (FIPS 180-4).
pub fn sha1(parts: &[&[u8]]) -> [u8; 20] {
    let mut hash = Sha1::START;
    for part in parts {
        hash.add(part);
    }
    hash.end()
}

#[derive(Clone)]
struct Sha1 {
    state: [u32; 5],
    block: [u8; BLOCK],
    length: usize,
}

impl Sha1 {
    const START: Self = Self {
        state: [
            0x6745_2301,
            0xefcd_ab89,
            0x98ba_dcfe,
            0x1032_5476,
            0xc3d2_e1f0,
        ],
        block: [0; BLOCK],
        length: 0,
    };

    fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.block[self.length % BLOCK] = *byte;
            self.length += 1;
            if self.length.is_multiple_of(BLOCK) {
                self.mix();
            }
        }
    }

    fn end(mut self) -> [u8; 20] {
        let bits = self.length as u64 * 8;
        self.add(&[0x80]);
        while self.length % BLOCK != BLOCK - 8 {
            self.add(&[0]);
        }
        self.add(&bits.to_be_bytes());
        let mut out = [0; 20];
        for (bytes, word) in out.as_chunks_mut().0.iter_mut().zip(self.state) {
            *bytes = word.to_be_bytes();
        }
        out
    }

    // The names are those of the standard.
    #[allow(clippy::many_single_char_names)]
    fn mix(&mut self) {
        let mut words = [0_u32; 80];
        for (word, bytes) in words.iter_mut().zip(self.block.as_chunks().0) {
            *word = u32::from_be_bytes(*bytes);
        }
        for n in 16..80 {
            words[n] = (words[n - 3] ^ words[n - 8] ^ words[n - 14] ^ words[n - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = self.state;
        for (n, word) in words.iter().enumerate() {
            let (mixed, constant) = match n / 20 {
                0 => (b & c | !b & d, 0x5a82_7999),
                1 => (b ^ c ^ d, 0x6ed9_eba1),
                2 => (b & c | b & d | c & d, 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6_u32),
            };
            let next = a
                .rotate_left(5)
                .wrapping_add(mixed)
                .wrapping_add(e)
                .wrapping_add(constant)
                .wrapping_add(*word);
            (a, b, c, d, e) = (next, a, b.rotate_left(30), c, d);
        }
        for (kept, add) in self.state.iter_mut().zip([a, b, c, d, e]) {
            *kept = kept.wrapping_add(add);
        }
    }
}

/// A key ready to sign with: the two halves of the work that depend on the
/// key alone.
struct Hmac {
    inner: Sha1,
    outer: Sha1,
}

impl Hmac {
    fn new(key: &[u8]) -> Self {
        let mut block = [0; BLOCK];
        if key.len() > BLOCK {
            block[..20].copy_from_slice(&sha1(&[key]));
        } else {
            block[..key.len()].copy_from_slice(key);
        }
        let start = |with: u8| {
            let mut hash = Sha1::START;
            hash.add(&block.map(|byte| byte ^ with));
            hash
        };
        Self {
            inner: start(0x36),
            outer: start(0x5c),
        }
    }

    fn sign(&self, parts: &[&[u8]]) -> [u8; 20] {
        let mut inner = self.inner.clone();
        for part in parts {
            inner.add(part);
        }
        let mut outer = self.outer.clone();
        outer.add(&inner.end());
        outer.end()
    }
}

/// HMAC-SHA1 of the parts, one after the other (RFC 2104).
pub fn hmac_sha1(key: &[u8], parts: &[&[u8]]) -> [u8; 20] {
    Hmac::new(key).sign(parts)
}

/// The key a password makes on a network of that name: PBKDF2 with HMAC-SHA1
/// and 4096 rounds (802.11, annex J).
pub fn password_key(password: &[u8], network: &[u8]) -> [u8; 32] {
    let mut key = [0; 32];
    pbkdf2_sha1(password, network, 4096, &mut key);
    key
}

/// PBKDF2 with HMAC-SHA1 (RFC 8018), as long as `out`.
pub fn pbkdf2_sha1(password: &[u8], salt: &[u8], rounds: u32, out: &mut [u8]) {
    let hmac = Hmac::new(password);
    for (number, part) in (1_u32..).zip(out.chunks_mut(20)) {
        let mut last = hmac.sign(&[salt, &number.to_be_bytes()]);
        let mut sum = last;
        for _ in 1..rounds {
            last = hmac.sign(&[&last]);
            for (sum, byte) in sum.iter_mut().zip(last) {
                *sum ^= byte;
            }
        }
        part.copy_from_slice(&sum[..part.len()]);
    }
}

/// Stretches a key into as many bytes as `out` has: the pseudorandom function
/// of 802.11, 12.7.1.2.
pub fn stretch(key: &[u8], label: &str, data: &[u8], out: &mut [u8]) {
    let hmac = Hmac::new(key);
    for (number, part) in (0_u8..).zip(out.chunks_mut(20)) {
        let sum = hmac.sign(&[label.as_bytes(), &[0], data, &[number]]);
        part.copy_from_slice(&sum[..part.len()]);
    }
}

/// Twice a number of the field AES counts in.
const fn double(n: u8) -> u8 {
    (n << 1) ^ ((n >> 7) * 0x1b)
}

const fn product(mut a: u8, mut b: u8) -> u8 {
    let mut sum = 0;
    while b != 0 {
        if b & 1 == 1 {
            sum ^= a;
        }
        a = double(a);
        b >>= 1;
    }
    sum
}

/// The table every byte goes through, and the way back.
const BOXES: ([u8; 256], [u8; 256]) = {
    let (mut there, mut back) = ([0; 256], [0; 256]);
    // `p` goes through every number but 0 by threes, `q` through what each
    // of them is the inverse of.
    let (mut p, mut q) = (1_u8, 1_u8);
    loop {
        p = product(p, 3);
        q = product(q, 0xf6);
        let mixed =
            q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4) ^ 0x63;
        there[p as usize] = mixed;
        back[mixed as usize] = p;
        if p == 1 {
            break;
        }
    }
    there[0] = 0x63;
    back[0x63] = 0;
    (there, back)
};

/// AES with a key of 128 bits (FIPS 197).
#[derive(Clone)]
pub struct Aes128 {
    rounds: [[u8; 16]; 11],
}

impl std::fmt::Debug for Aes128 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Aes128")
    }
}

impl Aes128 {
    /// Gets the key of each round ready.
    pub fn new(key: &[u8; 16]) -> Self {
        let mut rounds = [*key; 11];
        let mut constant = 1;
        for round in 1..11 {
            let before = rounds[round - 1];
            let mut last = [before[13], before[14], before[15], before[12]]
                .map(|byte| BOXES.0[usize::from(byte)]);
            last[0] ^= constant;
            constant = double(constant);
            for n in 0..16 {
                let left = if n < 4 { last[n] } else { rounds[round][n - 4] };
                rounds[round][n] = before[n] ^ left;
            }
        }
        Self { rounds }
    }

    fn mix_key(&self, block: &mut [u8; 16], round: usize) {
        for (byte, key) in block.iter_mut().zip(self.rounds[round]) {
            *byte ^= key;
        }
    }

    /// Encrypts one block.
    pub fn encrypt(&self, block: &[u8; 16]) -> [u8; 16] {
        let mut now = *block;
        self.mix_key(&mut now, 0);
        for round in 1..11 {
            // Each byte through the table, and each row turned by its number.
            now = std::array::from_fn(|n| BOXES.0[usize::from(now[(n + 4 * (n % 4)) % 16])]);
            if round < 10 {
                now = columns(&now, [2, 3, 1, 1]);
            }
            self.mix_key(&mut now, round);
        }
        now
    }

    /// Decrypts one block.
    pub fn decrypt(&self, block: &[u8; 16]) -> [u8; 16] {
        let mut now = *block;
        for round in (1..11).rev() {
            self.mix_key(&mut now, round);
            if round < 10 {
                now = columns(&now, [14, 11, 13, 9]);
            }
            now = std::array::from_fn(|n| BOXES.1[usize::from(now[(n + 12 * (n % 4)) % 16])]);
        }
        self.mix_key(&mut now, 0);
        now
    }
}

/// Each column of the block by the matrix whose first row is `row`.
fn columns(block: &[u8; 16], row: [u8; 4]) -> [u8; 16] {
    std::array::from_fn(|n| {
        let column = &block[n / 4 * 4..][..4];
        (0..4).fold(0, |sum, k| {
            sum ^ product(column[k], row[(k + 4 - n % 4) % 4])
        })
    })
}

/// What a wrapped key starts with before it is wrapped.
const WHOLE: [u8; 8] = [0xa6; 8];

/// Wraps `plain` in a key (RFC 3394). `None` when it is not two or more
/// pieces of 8 bytes.
pub fn wrap(key: &[u8; 16], plain: &[u8]) -> Option<Vec<u8>> {
    let (pieces, []) = plain.as_chunks::<8>() else {
        return None;
    };
    if pieces.len() < 2 {
        return None;
    }
    let aes = Aes128::new(key);
    let mut pieces = pieces.to_vec();
    let mut first = WHOLE;
    let mut step = 0_u64;
    for _ in 0..6 {
        for piece in &mut pieces {
            step += 1;
            let (left, right) = halves(aes.encrypt(&joined(first, *piece)));
            first = (u64::from_be_bytes(left) ^ step).to_be_bytes();
            *piece = right;
        }
    }
    let mut out = first.to_vec();
    out.extend_from_slice(pieces.as_flattened());
    Some(out)
}

/// Takes what [`wrap`] wrapped back out. `None` when it was not wrapped in
/// this key.
pub fn unwrap(key: &[u8; 16], wrapped: &[u8]) -> Option<Vec<u8>> {
    let ([first, pieces @ ..], []) = wrapped.as_chunks::<8>() else {
        return None;
    };
    if pieces.len() < 2 {
        return None;
    }
    let aes = Aes128::new(key);
    let mut pieces = pieces.to_vec();
    let mut first = *first;
    let mut step = pieces.len() as u64 * 6;
    for _ in 0..6 {
        for piece in pieces.iter_mut().rev() {
            let before = (u64::from_be_bytes(first) ^ step).to_be_bytes();
            step -= 1;
            (first, *piece) = halves(aes.decrypt(&joined(before, *piece)));
        }
    }
    (first == WHOLE).then(|| pieces.as_flattened().to_vec())
}

fn joined(left: [u8; 8], right: [u8; 8]) -> [u8; 16] {
    std::array::from_fn(|n| if n < 8 { left[n] } else { right[n - 8] })
}

fn halves(block: [u8; 16]) -> ([u8; 8], [u8; 8]) {
    (
        std::array::from_fn(|n| block[n]),
        std::array::from_fn(|n| block[n + 8]),
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn hex(text: &str) -> Vec<u8> {
        let digits: Vec<u8> = text
            .chars()
            .filter_map(|c| c.to_digit(16))
            .map(|digit| u8::try_from(digit).unwrap())
            .collect();
        digits
            .chunks(2)
            .map(|pair| pair[0] << 4 | pair[1])
            .collect()
    }

    fn key(text: &str) -> [u8; 16] {
        hex(text).try_into().unwrap()
    }

    #[test]
    fn sha1_gives_what_the_standard_says() {
        let long = "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        for (text, sum) in [
            ("", "da39a3ee5e6b4b0d3255bfef95601890afd80709"),
            ("abc", "a9993e364706816aba3e25717850c26c9cd0d89d"),
            (long, "84983e441c3bd26ebaae4aa1f95129e5e54670f1"),
        ] {
            assert_eq!(sha1(&[text.as_bytes()]).to_vec(), hex(sum), "{text}");
        }
        assert_eq!(sha1(&[b"a", b"", b"bc"]), sha1(&[b"abc"]));
    }

    #[test]
    fn hmac_gives_what_rfc_2202_says() {
        let sum = hmac_sha1(&[0x0b; 20], &[b"Hi There"]);
        assert_eq!(
            sum.to_vec(),
            hex("b617318655057264e28bc0b6fb378c8ef146be00")
        );
        let sum = hmac_sha1(b"Jefe", &[b"what do ya want ", b"for nothing?"]);
        assert_eq!(
            sum.to_vec(),
            hex("effcdf6ae5eb2fa2d27416d5f184df9c259a7c79")
        );
        let text = b"Test Using Larger Than Block-Size Key - Hash Key First";
        let sum = hmac_sha1(&[0xaa; 80], &[text]);
        assert_eq!(
            sum.to_vec(),
            hex("aa4ae5e15272d00e95705637ce8a3b55ed402112")
        );
    }

    #[test]
    fn a_password_makes_the_key_the_standards_say() {
        let mut out = [0; 20];
        pbkdf2_sha1(b"password", b"salt", 2, &mut out);
        assert_eq!(
            out.to_vec(),
            hex("ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957")
        );
        // 802.11, annex J.
        assert_eq!(
            password_key(b"password", b"IEEE").to_vec(),
            hex("f42c6fc52df0ebef9ebb4b90b38a5f902e83fe1b135a70e23aed762e9710a12e")
        );
    }

    #[test]
    fn a_key_is_stretched_as_802_11_says() {
        // 802.11, annex J.
        let mut out = [0; 64];
        stretch(&[0x0b; 20], "prefix", b"Hi There", &mut out);
        let whole = "bcd4c650b30b9684951829e0d75f9d54b862175ed9f00606e17d8da35402ffee\
                     75df78c3d31e0f889f012120c0862beb67753e7439ae242edb8373698356cf5a";
        assert_eq!(out.to_vec(), hex(whole));
    }

    #[test]
    fn aes_goes_there_and_back_as_the_standard_says() {
        let aes = Aes128::new(&key("000102030405060708090a0b0c0d0e0f"));
        let plain = key("00112233445566778899aabbccddeeff");
        let sealed = key("69c4e0d86a7b0430d8cdb78070b4c55a");
        assert_eq!(aes.encrypt(&plain), sealed);
        assert_eq!(aes.decrypt(&sealed), plain);
    }

    #[test]
    fn a_key_is_wrapped_as_rfc_3394_says() {
        let kek = key("000102030405060708090a0b0c0d0e0f");
        let plain = hex("00112233445566778899aabbccddeeff");
        let wrapped = wrap(&kek, &plain).unwrap();
        let known = "1fa68b0a8112b447aef34bd8fb5a7b829d3e862371d2cfe5";
        assert_eq!(wrapped, hex(known));
        assert_eq!(unwrap(&kek, &wrapped), Some(plain));
        assert_eq!(unwrap(&[7; 16], &wrapped), None);
        assert_eq!(wrap(&kek, &[0; 15]), None);
        assert_eq!(wrap(&kek, &[0; 8]), None);
        assert_eq!(unwrap(&kek, &wrapped[..16]), None);
    }
}
