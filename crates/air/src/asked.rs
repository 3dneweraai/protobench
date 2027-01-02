//! The small services that answer one datagram with another: who hands out
//! addresses (DHCP), who knows names (DNS) and who knows the time (SNTP).

use protobench_contracts::{Time, state};

use crate::{frame::Mac, ip::Ip};

/// What starts the options of DHCP.
const COOKIE: [u8; 4] = [99, 130, 83, 99];
/// How long an address is lent for, in seconds: a day.
const LENT: u32 = 86_400;

/// A question of DHCP.
#[derive(Debug)]
pub(crate) struct LeaseQuestion<'a> {
    asked: &'a [u8],
    kind: u8,
    /// Who asks.
    pub(crate) client: Mac,
    /// The address it uses, and the one it wants.
    uses: Ip,
    wants: Option<Ip>,
    server: Option<Ip>,
    /// Whether the answer is to go to everybody, for one that cannot hear
    /// what is sent to an address it does not have yet.
    pub(crate) aloud: bool,
}

/// The value of an option of DHCP.
fn option(mut bytes: &[u8], wanted: u8) -> Option<&[u8]> {
    loop {
        match bytes {
            [0, rest @ ..] => bytes = rest,
            [255, ..] | [] | [_] => return None,
            [kind, length, rest @ ..] => {
                let (value, after) = rest.split_at_checked(usize::from(*length))?;
                if *kind == wanted {
                    return Some(value);
                }
                bytes = after;
            }
        }
    }
}

impl<'a> LeaseQuestion<'a> {
    pub(crate) fn read(asked: &'a [u8]) -> Option<Self> {
        let options = asked.get(236..)?.strip_prefix(&COOKIE)?;
        if asked[..3] != [1, 1, 6] {
            return None;
        }
        let address = |at: usize| asked.get(at..)?.first_chunk().copied();
        let of = |kind| option(options, kind)?.first_chunk::<4>().copied();
        Some(Self {
            asked,
            kind: *option(options, 53)?.first()?,
            client: *asked.get(28..)?.first_chunk()?,
            uses: address(12)?,
            wants: of(50),
            server: of(54),
            aloud: asked[10] & 0x80 != 0,
        })
    }

    /// The answer, for a client whose address is `lent`, and which address
    /// it goes to. `None` when there is nothing to say.
    pub(crate) fn answer(&self, lent: Ip, server: Ip) -> Option<(Vec<u8>, Ip)> {
        const OFFER: u8 = 2;
        const YES: u8 = 5;
        const NO: u8 = 6;
        if self.server.is_some_and(|chosen| chosen != server) {
            return None;
        }
        let used = (self.uses != [0; 4]).then_some(self.uses);
        let kind = match self.kind {
            1 => OFFER,
            3 if self.wants.or(used).is_none_or(|wants| wants == lent) => YES,
            3 => NO,
            // It has an address, and wants to know the rest.
            8 => YES,
            _ => return None,
        };
        let mut out = vec![0; 236];
        out[..3].copy_from_slice(&[2, 1, 6]);
        // The number of the question, and how it is to be answered.
        out[4..8].copy_from_slice(&self.asked[4..8]);
        out[10..12].copy_from_slice(&self.asked[10..12]);
        out[12..16].copy_from_slice(&self.uses);
        if kind != NO && self.kind != 8 {
            out[16..20].copy_from_slice(&lent);
        }
        out[28..34].copy_from_slice(&self.client);
        out.extend_from_slice(&COOKIE);
        out.extend_from_slice(&[53, 1, kind, 54, 4]);
        out.extend_from_slice(&server);
        if kind != NO {
            if self.kind != 8 {
                for (option, time) in [(51, LENT), (58, LENT / 2), (59, LENT / 8 * 7)] {
                    out.extend_from_slice(&[option, 4]);
                    out.extend_from_slice(&time.to_be_bytes());
                }
            }
            out.extend_from_slice(&[1, 4, 255, 255, 255, 0]);
            // Who takes what is for outside, and who knows names: the server.
            for option in [3, 6] {
                out.extend_from_slice(&[option, 4]);
                out.extend_from_slice(&server);
            }
        }
        out.push(255);
        let to = match used {
            Some(used) if kind != NO => used,
            _ if self.aloud || kind == NO => [255; 4],
            _ => lent,
        };
        Some((out, to))
    }
}

/// A name somebody asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// When.
    pub at: Time,
    /// Who.
    pub from: Ip,
    /// The name, in small letters.
    pub name: String,
    /// The address it was told, or `None` when there is no such name.
    pub answer: Option<Ip>,
}
state!(value Question { at, from, name, answer });

/// The names a network knows.
#[derive(Debug, Default)]
pub(crate) struct Names {
    all: Vec<(String, Ip)>,
    /// The address of every name that is not there.
    others: Option<Ip>,
}
state!(struct Names { all, others });

impl Names {
    pub(crate) fn set(&mut self, name: &str, address: Option<Ip>) {
        let name = name.trim_end_matches('.').to_ascii_lowercase();
        self.all.retain(|(one, _)| *one != name);
        self.all.extend(address.map(|address| (name, address)));
    }

    /// Gives every name that is not there an address, or none again.
    pub(crate) const fn set_others(&mut self, address: Option<Ip>) {
        self.others = address;
    }

    /// The answer to a question of DNS: the name that was asked for, the
    /// address it has and the bytes to send.
    pub(crate) fn answer(&self, asked: &[u8]) -> Option<(String, Option<Ip>, Vec<u8>)> {
        let head: &[u8; 12] = asked.first_chunk()?;
        // A question, of the plain kind, and only one.
        if head[2] & 0xf8 != 0 || head[4..6] != [0, 1] {
            return None;
        }
        let mut name = Vec::new();
        let mut at = 12;
        loop {
            let length = usize::from(*asked.get(at)?);
            at += 1;
            if length == 0 {
                break;
            }
            let label = asked.get(at..at + length).filter(|_| length < 64)?;
            if !name.is_empty() {
                name.push(b'.');
            }
            name.extend(label.iter().map(u8::to_ascii_lowercase));
            at += length;
        }
        let kind = asked.get(at..at + 4)?;
        let end = at + 4;
        let name = String::from_utf8_lossy(&name).into_owned();
        let mut all = self.all.iter();
        let known = all.find(|(one, _)| *one == name);
        let known = known.map(|(_, address)| *address).or(self.others);
        // An address of IPv4, of the Internet.
        let given = known.filter(|_| kind == [0, 1, 0, 1]);

        let mut out = head[..2].to_vec();
        out.push(0x84 | head[2] & 1);
        // There is no such name; or there is, though perhaps not what was
        // asked of it.
        out.push(0x80 | if known.is_some() { 0 } else { 3 });
        out.extend_from_slice(&[0, 1, 0, u8::from(given.is_some()), 0, 0, 0, 0]);
        out.extend_from_slice(&asked[12..end]);
        if let Some(address) = given {
            // The name is the one at byte 12; the answer holds for a minute.
            out.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);
            out.extend_from_slice(&address);
        }
        Some((name, known, out))
    }
}

/// The seconds from the start of 1900, where the clock of the network
/// counts from, to that of 1970.
const FROM_1900: u64 = 2_208_988_800;

/// The answer to who asks for the time, that came at `came` and leaves at
/// `leaves`, on a network that started `start` seconds after 1970.
pub(crate) fn time(asked: &[u8], start: u64, came: Time, leaves: Time) -> Option<Vec<u8>> {
    const SECOND: u64 = 1_000_000_000_000;
    let asked: &[u8; 48] = asked.first_chunk()?;
    if asked[0] & 7 != 3 {
        return None;
    }
    let stamp = |at: Time| {
        let seconds = start.wrapping_add(FROM_1900 + at.as_ps() / SECOND);
        let part = (u128::from(at.as_ps() % SECOND) << 32) / u128::from(SECOND);
        let part = u64::try_from(part).unwrap_or(0);
        // Only the last 32 bits of the seconds go.
        (seconds << 32 | part).to_be_bytes()
    };
    let mut out = vec![0; 48];
    // Of the version that was asked for, from a server that has the time at
    // hand, good to a microsecond.
    out[..4].copy_from_slice(&[asked[0] & 0x38 | 4, 1, asked[2], 0xec]);
    out[12..16].copy_from_slice(b"SIMU");
    out[16..24].copy_from_slice(&stamp(came));
    out[24..32].copy_from_slice(&asked[40..48]);
    out[32..40].copy_from_slice(&stamp(came));
    out[40..48].copy_from_slice(&stamp(leaves));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(name: &str, kind: u8) -> Vec<u8> {
        let mut out = vec![7, 8, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for label in name.split('.') {
            out.push(u8::try_from(label.len()).unwrap());
            out.extend_from_slice(label.as_bytes());
        }
        out.extend_from_slice(&[0, 0, kind, 0, 1]);
        out
    }

    #[test]
    fn a_name_has_an_address_or_there_is_none() {
        let mut names = Names::default();
        names.set("Web.Test.", Some([1, 2, 3, 4]));
        let (name, address, out) = names.answer(&question("WEB.test", 1)).unwrap();
        assert_eq!((&name[..], address), ("web.test", Some([1, 2, 3, 4])));
        assert_eq!(out[..8], [7, 8, 0x85, 0x80, 0, 1, 0, 1]);
        assert!(out.ends_with(&[0, 4, 1, 2, 3, 4]));
        // It has none of IPv6, which is not the same as not being there.
        let (_, _, out) = names.answer(&question("web.test", 28)).unwrap();
        assert_eq!(out[3..8], [0x80, 0, 1, 0, 0]);
        names.set("web.test", None);
        let (_, address, out) = names.answer(&question("web.test", 1)).unwrap();
        assert_eq!((address, out[3]), (None, 0x83));
    }

    #[test]
    fn the_time_is_that_of_the_start_and_what_went_by() {
        let mut asked = [0; 48];
        asked[0] = 0x1b;
        asked[40..48].copy_from_slice(b"whenever");
        let half = Time::from_ps(3_500_000_000_000);
        let out = time(&asked, 1_767_225_600, half, half).unwrap();
        assert_eq!(out[0], 0x1c);
        assert_eq!(out[24..32], *b"whenever");
        let seconds = u32::from_be_bytes(*out[40..].first_chunk().unwrap());
        assert_eq!(u64::from(seconds), 1_767_225_603 + FROM_1900);
        assert_eq!(out[44..48], [0x80, 0, 0, 0]);
        asked[0] = 0x1c;
        assert_eq!(time(&asked, 0, half, half), None);
    }
}
