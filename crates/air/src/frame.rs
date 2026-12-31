//! What an 802.11 frame says of itself in its first bytes, and how what is in
//! it becomes an Ethernet frame and back.

use protobench_contracts::{Time, state};

/// The address of a network card.
pub type Mac = [u8; 6];

/// The address that is everybody's.
pub const EVERYBODY: Mac = [0xff; 6];

/// Whether an address is that of a group: everybody's, or some of them.
pub(crate) fn is_group(mac: Mac) -> bool {
    mac[0] & 1 == 1
}

/// A frame, and the instant it leaves whoever sends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leaving {
    /// The instant its first bit is out.
    pub at: Time,
    /// Its bytes, without the checksum the hardware puts at the end.
    pub frame: Vec<u8>,
}
state!(value Leaving { at, frame });

/// The bits of the second byte of a frame.
pub(crate) const TO_NETWORK: u8 = 0x01;
pub(crate) const FROM_NETWORK: u8 = 0x02;
const MORE_PIECES: u8 = 0x04;
pub(crate) const AGAIN: u8 = 0x08;
pub(crate) const SLEEPS: u8 = 0x10;
pub(crate) const MORE_DATA: u8 = 0x20;
pub(crate) const PROTECTED: u8 = 0x40;
const ORDER: u8 = 0x80;

/// The bytes of a header with three addresses.
pub(crate) const HEADER: usize = 24;
/// What comes before the type of what a data frame carries (LLC and SNAP).
const SNAP: [u8; 6] = [0xaa, 0xaa, 3, 0, 0, 0];
/// The type of the frames of the key handshake.
pub(crate) const EAPOL: [u8; 2] = [0x88, 0x8e];

/// What kind of frame it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Joins and leaves, by the number of what it is.
    Management(u8),
    /// "I am awake, give me one."
    Poll,
    /// Carries something, or would.
    Data {
        /// Whether it carries nothing, and only says that its sender is
        /// there or goes to sleep.
        empty: bool,
    },
}

/// The header of a frame that came whole: no piece of a longer one.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Header {
    pub(crate) kind: Kind,
    pub(crate) flags: u8,
    pub(crate) to: Mac,
    pub(crate) from: Mac,
    pub(crate) third: Mac,
    /// Its place in what its sender sent, from 0 to 4095.
    pub(crate) sequence: u16,
    /// The priority of one that has one, from 0 to 15.
    pub(crate) priority: Option<u8>,
    /// Where what it carries starts.
    pub(crate) length: usize,
}

/// Six bytes of `bytes`, from `at`.
fn mac(bytes: &[u8], at: usize) -> Option<Mac> {
    bytes.get(at..)?.first_chunk().copied()
}

impl Header {
    /// `None` for what is no frame this crate knows what to do with.
    pub(crate) fn read(frame: &[u8]) -> Option<Self> {
        let [kind, flags, ..] = *frame else {
            return None;
        };
        let (version, family, number) = (kind & 3, kind >> 2 & 3, kind >> 4);
        if version != 0 {
            return None;
        }
        let (to, from) = (mac(frame, 4)?, mac(frame, 10)?);
        if (family, number) == (1, 10) {
            return Some(Self {
                kind: Kind::Poll,
                flags,
                to,
                from,
                third: to,
                sequence: 0,
                priority: None,
                length: 16,
            });
        }
        let third = mac(frame, 16)?;
        let place = u16::from_le_bytes(*frame.get(22..)?.first_chunk()?);
        if flags & MORE_PIECES != 0 || place & 0xf != 0 {
            return None;
        }
        let mut length = HEADER;
        let mut priority = None;
        let kind = match family {
            0 => Kind::Management(number),
            // Between two access points there are four addresses.
            2 if flags & (TO_NETWORK | FROM_NETWORK) != TO_NETWORK | FROM_NETWORK => {
                // It has a priority, and two bytes more for it.
                if number & 8 != 0 {
                    let control = *frame.get(length)?;
                    // Several frames in one: only asked of whoever says they
                    // take it, and nobody here does.
                    if control & 0x80 != 0 {
                        return None;
                    }
                    priority = Some(control & 0xf);
                    length += if flags & ORDER == 0 { 2 } else { 6 };
                }
                // A frame with neither data nor a plain "nothing" has no use.
                if number & 3 != 0 {
                    return None;
                }
                Kind::Data {
                    empty: number & 4 != 0,
                }
            }
            _ => return None,
        };
        (frame.len() >= length).then_some(Self {
            kind,
            flags,
            to,
            from,
            third,
            sequence: place >> 4,
            priority,
            length,
        })
    }

    pub(crate) fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}

/// The start of a frame from the access point `from`. Its place in what is
/// sent is written as it leaves.
pub(crate) fn header(kind: u8, flags: u8, to: Mac, from: Mac, third: Mac) -> Vec<u8> {
    let mut frame = vec![kind, flags, 0, 0];
    for address in [to, from, third] {
        frame.extend_from_slice(&address);
    }
    frame.extend_from_slice(&[0, 0]);
    frame
}

/// A data frame from the network with what an Ethernet frame carries, or
/// `None` for one too short to be one.
pub(crate) fn from_ethernet(access_point: Mac, ethernet: &[u8]) -> Option<Vec<u8>> {
    let (to, from) = (mac(ethernet, 0)?, mac(ethernet, 6)?);
    let carried = ethernet.get(12..).filter(|carried| carried.len() >= 2)?;
    let mut frame = header(0x08, FROM_NETWORK, to, access_point, from);
    frame.extend_from_slice(&SNAP);
    frame.extend_from_slice(carried);
    Some(frame)
}

/// What a data frame carries after its header, from its type on, or `None`
/// for what is not Ethernet inside.
pub(crate) fn carried(body: &[u8]) -> Option<&[u8]> {
    body.strip_prefix(&SNAP).filter(|rest| rest.len() >= 2)
}

/// The elements of a management frame: a number, a length and as many bytes.
/// One that is cut short ends them.
pub(crate) fn elements(mut bytes: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    std::iter::from_fn(move || {
        let [number, length, rest @ ..] = bytes else {
            return None;
        };
        let (value, after) = rest.split_at_checked(usize::from(*length))?;
        bytes = after;
        Some((*number, value))
    })
}

/// The one element of that number.
pub(crate) fn element(bytes: &[u8], number: u8) -> Option<&[u8]> {
    elements(bytes)
        .find(|(one, _)| *one == number)
        .map(|(_, value)| value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_no_whole_frame_is_not_read() {
        let mut frame = header(0x08, TO_NETWORK, [1; 6], [2; 6], [3; 6]);
        assert!(Header::read(&frame).is_some());
        for end in 0..HEADER {
            assert!(Header::read(&frame[..end]).is_none(), "{end} bytes");
        }
        frame[22] = 1;
        assert!(Header::read(&frame).is_none(), "the second piece of one");
        frame[22] = 0;
        frame[1] |= FROM_NETWORK;
        assert!(Header::read(&frame).is_none(), "four addresses");
    }

    #[test]
    fn elements_end_where_one_is_cut() {
        let bytes = [0, 2, b'a', b'b', 1, 0, 3, 9, 1];
        let all: Vec<_> = elements(&bytes).collect();
        assert_eq!(all, [(0, &b"ab"[..]), (1, &[][..])]);
        assert_eq!(element(&bytes, 0), Some(&b"ab"[..]));
        assert_eq!(element(&bytes, 3), None);
    }
}
