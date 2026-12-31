//! The four messages by which an access point and a station show each other
//! that they know the password without saying it, and agree on the keys
//! (802.11, 12.7.6).

use protobench_contracts::state;

use crate::{
    crypto::{hmac_sha1, stretch, wrap},
    frame::Mac,
};

/// The bits of what a message says of itself.
const VERSION: u16 = 2;
const OF_TWO: u16 = 0x0008;
const INSTALL: u16 = 0x0040;
const ANSWER: u16 = 0x0080;
const SIGNED: u16 = 0x0100;
const SECURE: u16 = 0x0200;
const SEALED: u16 = 0x1000;

/// Where the signature is, and where what comes after it is.
const SIGNATURE: usize = 81;
const DATA: usize = 99;

/// The element that says how a network is protected: WPA2 with a password,
/// everything encrypted with CCMP.
pub(crate) const PROTECTION: [u8; 22] = [
    48, 20, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 2, 0, 0,
];

/// The keys of one station: to sign, to wrap other keys, and to encrypt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Keys {
    pub(crate) signs: [u8; 16],
    pub(crate) wraps: [u8; 16],
    pub(crate) encrypts: [u8; 16],
}
state!(value Keys { signs, wraps, encrypts });

impl Keys {
    /// From the key of the password, both addresses and what each side made
    /// up (802.11, 12.7.1.3).
    pub(crate) fn new(password: &[u8; 32], macs: [Mac; 2], nonces: [[u8; 32]; 2]) -> Self {
        let (mut macs, mut nonces) = (macs, nonces);
        macs.sort_unstable();
        nonces.sort_unstable();
        let both = [macs.as_flattened(), nonces.as_flattened()].concat();
        let mut keys = [[0; 16]; 3];
        stretch(
            password,
            "Pairwise key expansion",
            &both,
            keys.as_flattened_mut(),
        );
        let [signs, wraps, encrypts] = keys;
        Self {
            signs,
            wraps,
            encrypts,
        }
    }
}

/// What a station answered, its signature still to be checked.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Answer<'a> {
    /// The whole message, and nothing after it.
    message: &'a [u8],
    /// The number of the message it answers.
    pub(crate) replay: u64,
    /// What the station made up.
    pub(crate) nonce: [u8; 32],
    /// Whether it is the fourth message, and not the second.
    pub(crate) last: bool,
}

impl<'a> Answer<'a> {
    /// `None` for what is no answer of a station.
    pub(crate) fn read(bytes: &'a [u8]) -> Option<Self> {
        let length = usize::from(u16::from_be_bytes([*bytes.get(2)?, *bytes.get(3)?]));
        // What comes after it in the frame is not signed.
        let message = bytes.get(..4 + length)?;
        if message.len() < DATA || message[1] != 3 {
            return None;
        }
        let about = u16::from_be_bytes([message[5], message[6]]);
        if about & (OF_TWO | SIGNED | ANSWER) != OF_TWO | SIGNED {
            return None;
        }
        Some(Self {
            message,
            replay: u64::from_be_bytes(*message.get(9..)?.first_chunk()?),
            nonce: *message.get(17..)?.first_chunk()?,
            last: about & SECURE != 0,
        })
    }

    /// Whether these keys signed it.
    pub(crate) fn is_signed_with(&self, keys: &Keys) -> bool {
        let (before, rest) = self.message.split_at(SIGNATURE);
        let (signature, after) = rest.split_at(16);
        let sum = hmac_sha1(&keys.signs, &[before, &[0; 16], after]);
        sum[..16] == *signature
    }
}

/// A message of the access point: what it says of itself, its number, what
/// the access point made up, how many packets the key of the group encrypted,
/// and what it carries.
fn message(about: u16, replay: u64, nonce: &[u8; 32], sent: u64, data: &[u8]) -> Vec<u8> {
    let length = |more: usize| u16::try_from(more + data.len()).unwrap_or(u16::MAX);
    let mut out = vec![2, 3];
    out.extend_from_slice(&length(DATA - 4).to_be_bytes());
    out.push(2);
    out.extend_from_slice(&(VERSION | OF_TWO | ANSWER | about).to_be_bytes());
    // The keys of CCMP have 16 bytes.
    out.extend_from_slice(&[0, 16]);
    out.extend_from_slice(&replay.to_be_bytes());
    out.extend_from_slice(nonce);
    out.extend_from_slice(&[0; 16]);
    out.extend_from_slice(&sent.to_le_bytes());
    out.extend_from_slice(&[0; 8 + 16]);
    out.extend_from_slice(&length(0).to_be_bytes());
    out.extend_from_slice(data);
    out
}

/// The first message: what the access point made up.
pub(crate) fn first(replay: u64, nonce: &[u8; 32]) -> Vec<u8> {
    message(0, replay, nonce, 0, &[])
}

/// The third message, signed: how the network is protected, and the key of
/// the group, that of number 1, wrapped.
pub(crate) fn third(
    replay: u64,
    nonce: &[u8; 32],
    keys: &Keys,
    group: &[u8; 16],
    sent: u64,
) -> Vec<u8> {
    let mut data = PROTECTION.to_vec();
    data.extend_from_slice(&[0xdd, 22, 0x00, 0x0f, 0xac, 1, 1, 0]);
    data.extend_from_slice(group);
    // Filled up to whole pieces of 8 bytes.
    data.push(0xdd);
    data.resize(data.len().next_multiple_of(8), 0);
    let wrapped = wrap(&keys.wraps, &data).unwrap_or_default();
    let about = INSTALL | SIGNED | SECURE | SEALED;
    let mut out = message(about, replay, nonce, sent, &wrapped);
    let sum = hmac_sha1(&keys.signs, &[&out]);
    out[SIGNATURE..SIGNATURE + 16].copy_from_slice(&sum[..16]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::tests::hex;

    #[test]
    fn the_keys_of_two_are_those_802_11_says() {
        // 802.11, annex J.
        let array = |text: &str| <[u8; 32]>::try_from(hex(text)).unwrap();
        let keys = Keys::new(
            &array("0dc0d6eb90555ed6419756b9a15ec3e3209b63df707dd508d14581f8982721af"),
            [
                hex("a0a1a1a3a4a5").try_into().unwrap(),
                hex("b0b1b2b3b4b5").try_into().unwrap(),
            ],
            [
                array("c0c1c2c3c4c5c6c7c8c9d0d1d2d3d4d5d6d7d8d9dadbdcdddedfe0e1e2e3e4e5"),
                array("e0e1e2e3e4e5e6e7e8e9f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff000102030405"),
            ],
        );
        assert_eq!(keys.signs.to_vec(), hex("379f9852d0199236b94e407ce4c00ec8"));
        assert_eq!(keys.wraps.to_vec(), hex("47c9edc01c2c6e5b4910caddfb3e51a7"));
        assert_eq!(
            keys.encrypts.to_vec(),
            hex("b2360c79e9710fdd58bea93deaf06599")
        );
    }

    #[test]
    fn an_answer_cut_short_is_none() {
        let mut bytes = first(1, &[7; 32]);
        assert!(Answer::read(&bytes).is_none(), "it is the question");
        bytes[5..7].copy_from_slice(&0x010a_u16.to_be_bytes());
        assert!(Answer::read(&bytes).is_some());
        for end in 0..bytes.len() {
            assert!(Answer::read(&bytes[..end]).is_none(), "{end} bytes");
        }
    }
}
