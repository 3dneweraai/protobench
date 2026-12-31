//! CCMP, the encryption of WPA2 (802.11, 12.5.3): AES in CCM, with the number
//! of each packet in a header of 8 bytes before what is encrypted and a
//! signature of 8 bytes after it.
//!
//! A chip does it in its hardware, in place: its program lays down the header
//! and the text, and leaves room for the signature. [`seal`] and [`open`] do
//! that to a frame as it lies in the memory of the chip; [`encrypt`] and
//! [`decrypt`] put the header and the room in, and take them out.

use crate::{
    crypto::Aes128,
    frame::{AGAIN, Header, Kind, MORE_DATA, PROTECTED, SLEEPS},
};

/// The bytes of the header with the number of the packet.
pub const HEADER: usize = 8;
/// The bytes of the signature.
pub const SIGNATURE: usize = 8;

/// Puts in a frame in the clear what the hardware of a chip works on: the bit
/// that says it is protected, the header with the number of the packet and of
/// the key, and room for the signature. The text stays in the clear.
///
/// `None` for what is no data frame.
pub fn make_room(frame: &[u8], packet: u64, key: u8) -> Option<Vec<u8>> {
    let header = Header::read(frame).filter(is_data)?;
    let (head, text) = frame.split_at(header.length);
    let mut out = head.to_vec();
    out[1] |= PROTECTED;
    let [p0, p1, p2, p3, p4, p5, ..] = packet.to_le_bytes();
    out.extend_from_slice(&[p0, p1, 0, 0x20 | key << 6, p2, p3, p4, p5]);
    out.extend_from_slice(text);
    out.extend_from_slice(&[0; SIGNATURE]);
    Some(out)
}

/// Takes out what [`make_room`] put in: the number of the packet, and the
/// frame in the clear.
pub fn take_room(frame: &[u8]) -> Option<(u64, Vec<u8>)> {
    let (header, packet) = protected(frame)?;
    let mut out = frame[..header.length].to_vec();
    out[1] &= !PROTECTED;
    out.extend_from_slice(&frame[header.length + HEADER..frame.len() - SIGNATURE]);
    Some((packet, out))
}

/// Encrypts in place a frame with its header and its room, and signs it.
/// `false`, and nothing done, for one without them.
pub fn seal(key: &[u8; 16], frame: &mut [u8]) -> bool {
    let Some((header, packet)) = protected(frame) else {
        return false;
    };
    let aes = Aes128::new(key);
    let (nonce, about) = signed_with(frame, &header, packet);
    let (_, rest) = frame.split_at_mut(header.length + HEADER);
    let (text, signature) = rest.split_at_mut(rest.len() - SIGNATURE);
    let sum = sign(&aes, nonce, &about, text);
    signature.copy_from_slice(&sum);
    stream(&aes, nonce, text, signature);
    true
}

/// Decrypts in place a frame that [`seal`] encrypted. `false` when the
/// signature is not of this key and this frame; what is in it is then of no
/// use.
pub fn open(key: &[u8; 16], frame: &mut [u8]) -> bool {
    let Some((header, packet)) = protected(frame) else {
        return false;
    };
    let aes = Aes128::new(key);
    let (nonce, about) = signed_with(frame, &header, packet);
    let (_, rest) = frame.split_at_mut(header.length + HEADER);
    let (text, signature) = rest.split_at_mut(rest.len() - SIGNATURE);
    stream(&aes, nonce, text, signature);
    sign(&aes, nonce, &about, text) == signature
}

/// Encrypts a data frame in the clear, as the packet of that number under the
/// key of that number (0 for the one of two, 1 to 3 for one of a group).
pub fn encrypt(key: &[u8; 16], packet: u64, number: u8, frame: &[u8]) -> Option<Vec<u8>> {
    let mut frame = make_room(frame, packet, number)?;
    seal(key, &mut frame).then_some(frame)
}

/// Decrypts a data frame: the number of the packet, and the frame in the
/// clear. `None` when it is not signed with this key.
pub fn decrypt(key: &[u8; 16], frame: &[u8]) -> Option<(u64, Vec<u8>)> {
    let mut frame = frame.to_vec();
    open(key, &mut frame).then(|| take_room(&frame)).flatten()
}

fn is_data(header: &Header) -> bool {
    matches!(header.kind, Kind::Data { empty: false })
}

/// The header of a protected data frame, and the number of the packet.
fn protected(frame: &[u8]) -> Option<(Header, u64)> {
    let header = Header::read(frame).filter(|header| is_data(header) && header.has(PROTECTED))?;
    let [p0, p1, _, key, p2, p3, p4, p5] = *frame.get(header.length..)?.first_chunk()?;
    let long = frame.len() >= header.length + HEADER + SIGNATURE;
    let packet = u64::from_le_bytes([p0, p1, p2, p3, p4, p5, 0, 0]);
    // The bit that says that the header is one of 8 bytes.
    (long && key & 0x20 != 0).then_some((header, packet))
}

/// What makes the encryption of every packet different, and what is signed
/// with it and not encrypted: the header, but for what changes on the way.
fn signed_with(frame: &[u8], header: &Header, packet: u64) -> ([u8; 13], Vec<u8>) {
    let priority = header.priority.unwrap_or(0);
    let mut nonce = [0; 13];
    nonce[0] = priority;
    nonce[1..7].copy_from_slice(&header.from);
    nonce[7..].copy_from_slice(&packet.to_be_bytes()[2..]);

    let order = if header.priority.is_some() { 0x80 } else { 0 };
    let mut about = vec![
        frame[0] & 0x8f,
        frame[1] & !(AGAIN | SLEEPS | MORE_DATA | order) | PROTECTED,
    ];
    about.extend_from_slice(&frame[4..22]);
    // The number of the piece stays, and here it is always 0.
    about.extend_from_slice(&[0, 0]);
    if header.priority.is_some() {
        about.extend_from_slice(&[priority, 0]);
    }
    (nonce, about)
}

/// The block CCM starts from, for the signature or for one of the stream.
fn block(flags: u8, nonce: [u8; 13], end: usize) -> [u8; 16] {
    let [high, low] = u16::try_from(end).unwrap_or(u16::MAX).to_be_bytes();
    let mut block = [flags; 16];
    block[1..14].copy_from_slice(&nonce);
    block[14] = high;
    block[15] = low;
    block
}

fn sign(aes: &Aes128, nonce: [u8; 13], about: &[u8], text: &[u8]) -> [u8; SIGNATURE] {
    let mut sum = aes.encrypt(&block(0x59, nonce, text.len()));
    let length = u16::try_from(about.len()).unwrap_or(u16::MAX);
    let mut first = length.to_be_bytes().to_vec();
    first.extend_from_slice(about);
    for piece in first.chunks(16).chain(text.chunks(16)) {
        for (sum, byte) in sum.iter_mut().zip(piece) {
            *sum ^= byte;
        }
        sum = aes.encrypt(&sum);
    }
    std::array::from_fn(|n| sum[n])
}

/// Encrypts or decrypts, which are the same: the signature with the first
/// block of the stream, the text with those after it.
fn stream(aes: &Aes128, nonce: [u8; 13], text: &mut [u8], signature: &mut [u8]) {
    let pieces = std::iter::once(signature).chain(text.chunks_mut(16));
    for (number, piece) in pieces.enumerate() {
        let key = aes.encrypt(&block(1, nonce, number));
        for (byte, key) in piece.iter_mut().zip(key) {
            *byte ^= key;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::tests::hex;

    fn key() -> [u8; 16] {
        hex("c97c1f67ce371185514a8a19f2bdd52f").try_into().unwrap()
    }

    const PACKET: u64 = 0xb503_9776_e70c;
    const HEAD: &str = "c32c0fd2e128a57c5030f1844408abaea5b8fcba8033";
    const TEXT: &str = "f8ba1a55d02f85ae967bb62fb6cda8eb7e78a050";

    #[test]
    fn a_frame_is_encrypted_as_802_11_says() {
        // 802.11, annex J.
        let plain = [hex("0808"), hex(HEAD), hex(TEXT)].concat();
        let sealed = [
            hex("0848"),
            hex(HEAD),
            hex("0ce70020769703b5"),
            hex("f3d0a2fe9a3dbf2342a643e43246e80c3c04d019"),
            hex("7845ce0b16f97623"),
        ]
        .concat();
        assert_eq!(encrypt(&key(), PACKET, 0, &plain), Some(sealed.clone()));
        assert_eq!(decrypt(&key(), &sealed), Some((PACKET, plain)));
    }

    #[test]
    fn a_frame_with_a_priority_comes_back() {
        let mut plain = [hex("8801"), hex(HEAD), hex("0500"), hex(TEXT)].concat();
        plain[22..24].fill(0);
        let sealed = encrypt(&key(), 7, 0, &plain).unwrap();
        assert_eq!(decrypt(&key(), &sealed), Some((7, plain.clone())));
        // Sent again, or by a station about to sleep, it is still the same.
        let mut again = sealed.clone();
        again[1] |= AGAIN | SLEEPS;
        assert!(decrypt(&key(), &again).is_some());
        // With another priority, another text or another key, it is not.
        for (place, bit) in [(24, 1), (30, 1), (40, 1), (sealed.len() - 1, 0x80)] {
            let mut other = sealed.clone();
            other[place] ^= bit;
            assert_eq!(decrypt(&key(), &other), None, "byte {place}");
        }
        assert_eq!(decrypt(&[0; 16], &sealed), None);
    }

    #[test]
    fn what_has_no_room_is_left_alone() {
        let plain = [hex("0801"), hex(HEAD), hex(TEXT)].concat();
        for end in 0..plain.len() {
            assert!(!seal(&key(), &mut plain[..end].to_vec()));
        }
        let mut short = plain[..30].to_vec();
        short[1] |= PROTECTED;
        assert!(!open(&key(), &mut short));
        assert_eq!(take_room(&short), None);
    }
}
