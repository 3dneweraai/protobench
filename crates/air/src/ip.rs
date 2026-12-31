//! IPv4 and what goes right on top of it: how a packet is written, and how
//! one is read out of an Ethernet frame.

use crate::frame::Mac;

/// An address of IPv4.
pub type Ip = [u8; 4];

/// The kinds of Ethernet frame.
pub(crate) const IPV4: [u8; 2] = [8, 0];
pub(crate) const ARP: [u8; 2] = [8, 6];

/// What a packet carries.
pub(crate) const ICMP: u8 = 1;
pub(crate) const TCP: u8 = 6;
pub(crate) const UDP: u8 = 17;

/// A packet between two addresses.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Packet<'a> {
    pub(crate) from: Ip,
    pub(crate) to: Ip,
    pub(crate) carries: u8,
    pub(crate) body: &'a [u8],
}

impl<'a> Packet<'a> {
    /// Out of what comes after the header of Ethernet. `None` for one with a
    /// wrong sum, for a piece of one, and for what is not IPv4.
    pub(crate) fn read(bytes: &'a [u8]) -> Option<Self> {
        let first: &[u8; 20] = bytes.first_chunk()?;
        let header = usize::from(first[0] & 0xf) * 4;
        // The frame may be longer than the packet.
        let length = usize::from(u16::from_be_bytes([first[2], first[3]]));
        let packet = bytes.get(..length)?;
        if first[0] >> 4 != 4 || header < 20 || length < header || sum(&[&packet[..header]]) != 0 {
            return None;
        }
        // More pieces to come, or not the first.
        if first[6] & 0x3f != 0 || first[7] != 0 {
            return None;
        }
        Some(Self {
            from: [first[12], first[13], first[14], first[15]],
            to: [first[16], first[17], first[18], first[19]],
            carries: first[9],
            body: &packet[header..],
        })
    }

    /// The sum of what it carries, with the addresses, as TCP and UDP count
    /// it: 0 in one that came whole.
    pub(crate) fn sum(&self) -> u16 {
        let length = u16::try_from(self.body.len()).unwrap_or(u16::MAX);
        let tail = [&[0, self.carries][..], &length.to_be_bytes()].concat();
        sum(&[&self.from, &self.to, &tail, self.body])
    }

    /// As an Ethernet frame, the packet of that number.
    pub(crate) fn write(&self, from: Mac, to: Mac, number: u16) -> Vec<u8> {
        let mut out = [&to[..], &from, &IPV4].concat();
        let length = u16::try_from(20 + self.body.len()).unwrap_or(u16::MAX);
        let mut header = [0; 20];
        header[0] = 0x45;
        header[2..4].copy_from_slice(&length.to_be_bytes());
        header[4..6].copy_from_slice(&number.to_be_bytes());
        // Not to be cut in pieces.
        header[6] = 0x40;
        header[8] = 64;
        header[9] = self.carries;
        header[12..16].copy_from_slice(&self.from);
        header[16..].copy_from_slice(&self.to);
        let sum = sum(&[&header]);
        header[10..12].copy_from_slice(&sum.to_be_bytes());
        out.extend_from_slice(&header);
        out.extend_from_slice(self.body);
        out
    }
}

/// The sum of the Internet (RFC 1071) over the parts, each but the last with
/// an even count of bytes.
pub(crate) fn sum(parts: &[&[u8]]) -> u16 {
    let mut total = 0_u64;
    for part in parts {
        let (pairs, last) = part.as_chunks::<2>();
        for pair in pairs {
            total += u64::from(u16::from_be_bytes(*pair));
        }
        if let [last] = last {
            total += u64::from(*last) << 8;
        }
    }
    while total > 0xffff {
        total = (total & 0xffff) + (total >> 16);
    }
    !u16::try_from(total).unwrap_or(0)
}

/// A datagram of UDP: from which port to which, and what it says.
pub(crate) fn datagram(from: (Ip, u16), to: (Ip, u16), data: &[u8]) -> Vec<u8> {
    let length = u16::try_from(8 + data.len()).unwrap_or(u16::MAX);
    let mut body = Vec::with_capacity(8 + data.len());
    for field in [from.1, to.1, length, 0] {
        body.extend_from_slice(&field.to_be_bytes());
    }
    body.extend_from_slice(data);
    let packet = Packet {
        from: from.0,
        to: to.0,
        carries: UDP,
        body: &body,
    };
    // A sum of 0 says that there is none.
    let sum = match packet.sum() {
        0 => 0xffff,
        sum => sum,
    };
    body[6..8].copy_from_slice(&sum.to_be_bytes());
    body
}

/// The ports and what a datagram says, or `None` for one that did not come
/// whole.
pub(crate) fn read_datagram<'a>(packet: &Packet<'a>) -> Option<(u16, u16, &'a [u8])> {
    let [f0, f1, t0, t1, l0, l1, s0, s1, ..] = *packet.body else {
        return None;
    };
    let length = usize::from(u16::from_be_bytes([l0, l1]));
    let data = packet.body.get(8..length)?;
    let whole = Packet {
        body: &packet.body[..length],
        ..*packet
    };
    if [s0, s1] != [0, 0] && whole.sum() != 0 {
        return None;
    }
    Some((
        u16::from_be_bytes([f0, f1]),
        u16::from_be_bytes([t0, t1]),
        data,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_datagram_comes_back_and_a_spoiled_one_does_not() {
        let body = datagram(([10, 0, 0, 1], 5), ([10, 0, 0, 2], 53), b"odd");
        let packet = Packet {
            from: [10, 0, 0, 1],
            to: [10, 0, 0, 2],
            carries: UDP,
            body: &body,
        };
        let mut frame = packet.write([1; 6], [2; 6], 9);
        // What the radio leaves after the packet is not of it.
        frame.extend_from_slice(&[0xee; 4]);
        let read = Packet::read(&frame[14..]).unwrap();
        assert_eq!(read_datagram(&read), Some((5, 53, &b"odd"[..])));
        frame[14 + 20 + 9] ^= 1;
        let read = Packet::read(&frame[14..]).unwrap();
        assert_eq!(read_datagram(&read), None);
        frame[14 + 12] ^= 1;
        assert!(Packet::read(&frame[14..]).is_none());
    }

    #[test]
    fn a_sum_is_the_one_rfc_1071_works_out() {
        let bytes = [0x00, 0x01, 0xf2, 0x03, 0xf4, 0xf5, 0xf6, 0xf7];
        assert_eq!(sum(&[&bytes]), !0xddf2);
    }
}
