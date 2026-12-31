//! A station: the side of 802.11 that joins, written from the standard.

use std::collections::VecDeque;

use protobench_air::{
    Air, Crossing, Leaving, Mac, Network, ccmp,
    crypto::{hmac_sha1, password_key, stretch, unwrap},
};
use protobench_contracts::{Span, Time};

use crate::host::{CARD, Link};

/// Why it did not join: the number the access point gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Away {
    /// It was refused with this status.
    Refused(u16),
    /// It was sent away for this reason.
    SentAway(u16),
}

pub(crate) const BEACON: u8 = 0x80;
pub(crate) const PROBED: u8 = 0x50;
pub(crate) const DATA: u8 = 0x08;

/// How a station asks for WPA2 with a password.
pub(crate) const PROTECTION: [u8; 22] = [
    48, 20, 1, 0, 0, 15, 172, 4, 1, 0, 0, 15, 172, 4, 1, 0, 0, 15, 172, 2, 0, 0,
];

pub(crate) struct Station {
    pub(crate) air: Air,
    pub(crate) now: Time,
    pub(crate) point: Mac,
    sequence: u16,
    /// The keys with the access point, that of the group, and how many
    /// packets went out.
    keys: Option<[[u8; 16]; 3]>,
    group: [u8; 16],
    packets: u64,
    heard: VecDeque<Leaving>,
    /// All that went in and came out, to do it over.
    pub(crate) said: Vec<Leaving>,
    pub(crate) came: Vec<Leaving>,
}

impl Station {
    pub(crate) fn new(air: Air) -> Self {
        Self {
            point: air.point().settings().address,
            air,
            now: Time::ZERO,
            sequence: 0,
            keys: None,
            group: [0; 16],
            packets: 0,
            heard: VecDeque::new(),
            said: Vec::new(),
            came: Vec::new(),
        }
    }

    pub(crate) fn header(&mut self, kind: u8, flags: u8, third: Mac) -> Vec<u8> {
        self.sequence = (self.sequence + 1) % 4096;
        let mut frame = vec![kind, flags, 0, 0];
        for address in [self.point, CARD, third] {
            frame.extend_from_slice(&address);
        }
        frame.extend_from_slice(&(self.sequence << 4).to_le_bytes());
        frame
    }

    pub(crate) fn say(&mut self, frame: Vec<u8>) {
        self.now = self.now + Span::from_us(20);
        self.air.hear(self.now, &frame);
        let at = self.now;
        self.said.push(Leaving { at, frame });
    }

    /// The next frame before `until`.
    pub(crate) fn hear(&mut self, until: Time) -> Option<Vec<u8>> {
        while self.heard.is_empty() {
            let Some(next) = self.air.next().filter(|next| *next <= until) else {
                self.now = self.now.max(until);
                return None;
            };
            self.now = self.now.max(next);
            let all = self.air.run(self.now);
            self.came.extend(all.iter().cloned());
            self.heard.extend(all);
        }
        self.heard.pop_front().map(|one| one.frame)
    }

    /// The next frame of a kind for this station, within `time`.
    pub(crate) fn wait(&mut self, kind: u8, time: Span) -> Option<Vec<u8>> {
        let until = self.now + time;
        loop {
            let frame = self.hear(until)?;
            if frame[0] == kind && (frame[4..10] == CARD || frame[4] == 0xff) {
                return Some(frame);
            }
        }
    }

    /// Asks who is there, by name or, with none, whoever it is.
    pub(crate) fn look_for(&mut self, name: &str) -> Option<Vec<u8>> {
        let mut asked = self.header(0x40, 0, [0xff; 6]);
        asked[4..10].fill(0xff);
        asked.extend_from_slice(&[0, u8::try_from(name.len()).unwrap()]);
        asked.extend_from_slice(name.as_bytes());
        asked.extend_from_slice(&[1, 4, 2, 4, 11, 22]);
        self.say(asked);
        self.wait(PROBED, Span::from_ms(20))
    }

    /// Says who it is, in one of the ways there are; gives the status.
    pub(crate) fn authenticate(&mut self, way: u8) -> u16 {
        let mut asked = self.header(0xb0, 0, self.point);
        asked.extend_from_slice(&[way, 0, 1, 0, 0, 0]);
        self.say(asked);
        let answer = self.wait(0xb0, Span::from_ms(20)).expect("an answer");
        assert_eq!(answer[24..28], [way, 0, 2, 0]);
        u16::from_le_bytes([answer[28], answer[29]])
    }

    /// Asks to join; gives the status, or the reason it was sent away for.
    pub(crate) fn associate(&mut self, name: &str, protection: &[u8]) -> Result<(), Away> {
        let mut asked = self.header(0, 0, self.point);
        asked.extend_from_slice(&[0x31, 4, 3, 0, 0, u8::try_from(name.len()).unwrap()]);
        asked.extend_from_slice(name.as_bytes());
        asked.extend_from_slice(&[1, 4, 0x82, 0x84, 0x8b, 0x96]);
        asked.extend_from_slice(protection);
        self.say(asked);
        let until = self.now + Span::from_ms(20);
        loop {
            let answer = self.hear(until).expect("an answer");
            let field = |at: usize| u16::from_le_bytes([answer[at], answer[at + 1]]);
            match answer[0] {
                0x10 if field(26) == 0 => {
                    assert_eq!(field(28), 0xc001, "the first station");
                    return Ok(());
                }
                0x10 => return Err(Away::Refused(field(26))),
                0xc0 => return Err(Away::SentAway(field(24))),
                _ => {}
            }
        }
    }

    pub(crate) fn join(&mut self, name: &str, password: Option<&str>) -> Result<(), Away> {
        self.keys = None;
        let found = self.look_for(name).expect("the network is there");
        let protected = found.windows(22).any(|part| part == PROTECTION);
        assert_eq!(protected, password.is_some());
        assert_eq!(found[34] & 0x10 != 0, password.is_some());
        assert_eq!(self.authenticate(0), 0);
        let Some(password) = password else {
            return self.associate(name, &[]);
        };
        self.associate(name, &PROTECTION)?;
        self.agree(&password_key(password.as_bytes(), name.as_bytes()))
    }

    /// The four messages of the handshake.
    fn agree(&mut self, password: &[u8; 32]) -> Result<(), Away> {
        let mine = [0x5a; 32];
        loop {
            let until = self.now + Span::from_ms(3000);
            let frame = self.hear(until).expect("a message or a goodbye");
            if frame[0] == 0xc0 {
                return Err(Away::SentAway(u16::from_le_bytes([frame[24], frame[25]])));
            }
            if frame[0] != DATA || frame[4..10] != CARD {
                continue;
            }
            assert_eq!(frame[24..32], [0xaa, 0xaa, 3, 0, 0, 0, 0x88, 0x8e]);
            let message = &frame[32..];
            let about = u16::from_be_bytes([message[5], message[6]]);
            let theirs: [u8; 32] = message[17..49].try_into().unwrap();
            if about == 0x008a {
                let macs = [CARD.min(self.point), CARD.max(self.point)].concat();
                let nonces = [mine.min(theirs), mine.max(theirs)].concat();
                let data = [macs, nonces].concat();
                let mut keys = [[0; 16]; 3];
                let label = "Pairwise key expansion";
                stretch(password, label, &data, keys.as_flattened_mut());
                self.keys = Some(keys);
                self.answer(0x010a, &message[9..17], &mine, &PROTECTION);
                continue;
            }
            assert_eq!(about, 0x13ca);
            let [signs, wraps, _] = self.keys.unwrap();
            let mut blank = message.to_vec();
            blank[81..97].fill(0);
            assert_eq!(hmac_sha1(&signs, &[&blank])[..16], message[81..97]);
            let data = unwrap(&wraps, &message[99..]).expect("it is for this station");
            assert_eq!(data[..22], PROTECTION);
            assert_eq!(data[22..30], [0xdd, 22, 0, 15, 172, 1, 1, 0]);
            self.group.copy_from_slice(&data[30..46]);
            self.answer(0x030a, &message[9..17], &[0; 32], &[]);
            // From here on its keys are in place.
            self.packets = 1;
            return Ok(());
        }
    }

    /// Answers a message of the handshake.
    fn answer(&mut self, about: u16, replay: &[u8], nonce: &[u8; 32], data: &[u8]) {
        let mut message = vec![1, 3];
        message.extend_from_slice(&u16::try_from(95 + data.len()).unwrap().to_be_bytes());
        message.push(2);
        message.extend_from_slice(&about.to_be_bytes());
        message.extend_from_slice(&[0, 0]);
        message.extend_from_slice(replay);
        message.extend_from_slice(nonce);
        message.extend_from_slice(&[0; 48]);
        message.extend_from_slice(&u16::try_from(data.len()).unwrap().to_be_bytes());
        message.extend_from_slice(data);
        let signs = self.keys.unwrap()[0];
        let sum = hmac_sha1(&signs, &[&message]);
        message[81..97].copy_from_slice(&sum[..16]);
        let mut frame = self.header(DATA, 1, self.point);
        frame.extend_from_slice(&[0xaa, 0xaa, 3, 0, 0, 0, 0x88, 0x8e]);
        frame.extend_from_slice(&message);
        // What the hardware leaves after it is not of the message.
        frame.extend_from_slice(&[0xee; 4]);
        self.say(frame);
    }

    fn real(&self) -> bool {
        self.air.point().settings().crossing == Crossing::Encrypted
    }

    /// Says that it sleeps, or that it woke up.
    pub(crate) fn sleep(&mut self, sleeps: bool) {
        let flags = if sleeps { 0x11 } else { 0x01 };
        let frame = self.header(0x48, flags, self.point);
        self.say(frame);
    }

    /// What a data frame carries, as Ethernet.
    pub(crate) fn unpack(&self, frame: &[u8]) -> Option<Vec<u8>> {
        if frame[0] != DATA || frame[4..10] != CARD && frame[4] != 0xff {
            return None;
        }
        assert_eq!(frame[1] & 3, 2, "from the network");
        assert_eq!(frame[1] & 0x40 != 0, self.keys.is_some());
        let clear = match self.keys {
            None => frame.to_vec(),
            Some(_) if !self.real() => {
                let number = if frame[4] == 0xff { 0x60 } else { 0x20 };
                assert_eq!(frame[27], number, "the key of the one it is for");
                ccmp::take_room(frame).unwrap().1
            }
            Some([.., key]) => {
                let key = if frame[4] == 0xff { self.group } else { key };
                ccmp::decrypt(&key, frame).unwrap().1
            }
        };
        assert_eq!(clear[24..30], [0xaa, 0xaa, 3, 0, 0, 0]);
        Some([&clear[4..10], &clear[16..22], &clear[30..]].concat())
    }
}

impl Link for Station {
    fn now(&self) -> Time {
        self.now
    }

    fn send(&mut self, ethernet: Vec<u8>) {
        // Every other one has a priority, as some have and some do not.
        let quality = self.packets % 2 == 1;
        let kind = if quality { 0x88 } else { DATA };
        let mut frame = self.header(kind, 1, ethernet[..6].try_into().unwrap());
        if quality {
            frame.extend_from_slice(&[0, 0]);
        }
        frame.extend_from_slice(&[0xaa, 0xaa, 3, 0, 0, 0]);
        frame.extend_from_slice(&ethernet[12..]);
        self.packets += 1;
        if let Some([.., key]) = self.keys {
            frame = if self.real() {
                ccmp::encrypt(&key, self.packets, 0, &frame).unwrap()
            } else {
                ccmp::make_room(&frame, self.packets, 0).unwrap()
            };
        }
        self.say(frame);
    }

    fn receive(&mut self, until: Time) -> Option<Vec<u8>> {
        loop {
            let frame = self.hear(until)?;
            if let Some(ethernet) = self.unpack(&frame) {
                return Some(ethernet);
            }
        }
    }

    fn network(&mut self) -> &mut Network {
        self.air.network_mut()
    }
}
