//! An access point: 802.11 on the side of the air, Ethernet on the side of
//! the wire.

use std::collections::VecDeque;

use protobench_contracts::{Span, Time, state};

use crate::{
    ccmp,
    crypto::{password_key, stretch},
    frame::{
        AGAIN, EAPOL, EVERYBODY, FROM_NETWORK, HEADER, Header, Kind, Leaving, MORE_DATA, Mac,
        PROTECTED, SLEEPS, TO_NETWORK, carried, element, from_ethernet, header, is_group,
    },
    handshake::{Answer, Keys, PROTECTION, first, third},
    record::record,
};

/// How data frames cross between the access point and whoever has the radio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Crossing {
    /// In the clear, laid out as if encrypted: the bit that says so, the
    /// header with the number of the packet, the text as it is and room for
    /// the signature. It is what a chip that encrypts in its hardware has in
    /// its memory on both ways, so its model has nothing left to do.
    ///
    /// The library of Espressif's chips looks at the bit and the header all
    /// the same: a frame for the group whose header does not say the key of
    /// number 1 is dropped without a word.
    #[default]
    Clear,
    /// Encrypted for real, as they go through the air.
    Encrypted,
}

/// How an access point is set up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointSettings {
    /// The name of its network, of 1 to 32 bytes.
    pub name: String,
    /// The password, of 8 to 63 characters, or none for an open network.
    pub password: Option<String>,
    /// Its channel, from 1 to 13.
    pub channel: u8,
    /// Its address, which is that of the network too.
    pub address: Mac,
    /// The two letters of the country whose rules it says it follows.
    pub country: [u8; 2],
    /// What everything it makes up comes from: the same, the same run.
    pub seed: u64,
    /// How data frames cross.
    pub crossing: Crossing,
    /// Whether it keeps the frames for a station that sleeps until it wakes
    /// up or asks for them, as a real one does. Without it they leave at
    /// once, for a radio that hears while its chip sleeps.
    pub keeps_for_sleepers: bool,
}

impl Default for PointSettings {
    fn default() -> Self {
        Self {
            name: "Protobench".into(),
            password: None,
            channel: 6,
            address: [0x02, 0x50, 0x42, 0, 0, 1],
            country: *b"BR",
            seed: 0,
            crossing: Crossing::Clear,
            keeps_for_sleepers: false,
        }
    }
}

/// Why an access point cannot be set up like that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadPoint {
    /// The name is empty, or longer than 32 bytes.
    Name,
    /// The password is not 8 to 63 characters of plain ASCII.
    Password,
    /// There is no such channel.
    Channel,
    /// The address is that of a group.
    Address,
}

impl std::fmt::Display for BadPoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Name => "the name of a network has 1 to 32 bytes",
            Self::Password => "the password of a network has 8 to 63 characters of plain ASCII",
            Self::Channel => "the channel is one of 1 to 13",
            Self::Address => "the address of an access point is not that of a group",
        })
    }
}

impl std::error::Error for BadPoint {}

/// Something that happened to a station.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// It is in the network, but for the password.
    Associated,
    /// It asked to join in a way this network does not have.
    Refused,
    /// It has another password: what it signed is not signed with this one.
    WrongPassword,
    /// It is in the network, and its data goes through.
    Joined,
    /// It never got through the handshake, and was sent away.
    GivenUp,
    /// It left.
    Left,
}
state!(
    enum Event {
        Associated,
        Refused,
        WrongPassword,
        Joined,
        GivenUp,
        Left,
    }
);

/// A line of what an access point keeps of who came and went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visit {
    /// When.
    pub at: Time,
    /// The station.
    pub station: Mac,
    /// What happened to it.
    pub event: Event,
}
state!(value Visit { at, station, event });

/// A network of another name that a station looks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sought {
    /// When it last did.
    pub at: Time,
    /// The station.
    pub station: Mac,
    /// The name it says.
    pub name: String,
}
state!(value Sought { at, station, name });

/// What left an access point.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PointOut {
    /// The 802.11 frames, for the stations.
    pub air: Vec<Leaving>,
    /// The Ethernet frames, for the network.
    pub wire: Vec<Leaving>,
}

/// How far a station is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// It said who it is.
    Known,
    /// The first message of the handshake is out.
    First,
    /// The third is.
    Third,
    /// Its data goes through.
    Joined,
}
state!(
    enum Stage {
        Known,
        First,
        Third,
        Joined,
    }
);

#[derive(Debug)]
struct Station {
    mac: Mac,
    stage: Stage,
    /// Its number, from 1, by which a beacon says that there is something for
    /// it.
    number: u16,
    asleep: bool,
    /// The Ethernet frames that wait until it wakes up.
    held: VecDeque<Vec<u8>>,
    /// What the access point made up for its handshake, the number of the
    /// last message, how many times it went out and when it goes again.
    nonce: [u8; 32],
    replay: u64,
    tries: u8,
    again: Option<Time>,
    keys: Option<Keys>,
    /// The number of the last packet sent to it, and of the last it sent, for
    /// each priority and for those with none.
    sent: u64,
    heard: [u64; 17],
    /// The place of the last frame it sent, and its priority.
    sequence: Option<(u16, u8)>,
}
state!(value Station {
    mac, stage, number, asleep, held, nonce, replay, tries, again, keys, sent, heard, sequence
});

/// A frame on its way to the air.
#[derive(Debug)]
struct Waiting {
    at: Time,
    frame: Vec<u8>,
    /// Whether it is encrypted, with the key of who it is for.
    sealed: bool,
}
state!(value Waiting { at, frame, sealed });

/// An access point with one network.
///
/// Whoever has the radio gives it the frames it sends on the channel of the
/// network, with [`hear`](Self::hear), and gets those of the access point
/// from [`run`](Self::run). What the stations send to the network comes out
/// of `run` too, as Ethernet frames, and what is for them goes in by
/// [`take`](Self::take). Frames cross without the checksum at their end;
/// where they are in the clear, bytes left there do no harm.
///
/// Each answer leaves a fixed time after what caused it, by the constants of
/// this type; or, when frames of the access point are still leaving, after
/// them, [`SPACING`](Self::SPACING) one from the other.
#[derive(Debug)]
pub struct AccessPoint {
    settings: PointSettings,
    /// What the password makes with the name.
    password: Option<[u8; 32]>,
    on: bool,
    now: Time,
    /// The instant of the next beacon.
    beacon: Time,
    /// The place of the next frame it sends.
    sequence: u16,
    /// From when the air is free for one more.
    free: Time,
    /// How many times it made something up.
    made: u64,
    /// The key of the group, and the number of the last packet with it.
    group: [u8; 16],
    group_sent: u64,
    stations: Vec<Station>,
    /// Frames for the group that wait for the next beacon.
    group_held: VecDeque<Vec<u8>>,
    /// What is still to leave, by when it may, and what left and was not
    /// taken yet.
    waiting: VecDeque<Waiting>,
    air: Vec<Leaving>,
    wire: VecDeque<Leaving>,
    visits: VecDeque<Visit>,
    /// The other networks that are looked for, each once.
    sought: VecDeque<Sought>,
}
state!(struct AccessPoint {
    on, now, beacon, sequence, free, made, group, group_sent, stations, group_held, waiting, air,
    wire, visits, sought
} leaves { settings, password });

/// The kinds of management frame, as the first byte of a frame says them.
const ASSOCIATED: u8 = 0x10;
const PROBED: u8 = 0x50;
const BEACON: u8 = 0x80;
const AUTHENTICATED: u8 = 0xb0;
const SENT_AWAY: u8 = 0xc0;
/// A data frame that carries nothing.
const NOTHING: u8 = 0x48;

/// Why a station is sent away (802.11, 9.4.1.7).
const NOT_ASSOCIATED: u16 = 7;
const NOT_AUTHENTICATED: u16 = 9;
const HANDSHAKE_TIMEOUT: u16 = 15;

/// Why a station is refused (802.11, 9.4.1.9).
const NO_REASON: u16 = 1;
const NO_SUCH_AUTHENTICATION: u16 = 13;
const FULL: u16 = 17;
const BAD_GROUP_CIPHER: u16 = 41;
const BAD_CIPHER: u16 = 42;
const BAD_KEYS: u16 = 43;

/// The longest Ethernet frame, and how many wait for one that sleeps.
const LONGEST: usize = 1514;
const HELD: usize = 64;
/// How many frames wait for the air to be free. What comes after is lost, as in
/// any access point that is asked faster than it can answer.
const LINE: usize = 512;

/// 1, 2, 5.5 and 11 Mbit/s, which all have to know, and 6, 9, 12 and 18; and
/// 24, 36, 48 and 54.
const RATES: [u8; 10] = [1, 8, 0x82, 0x84, 0x8b, 0x96, 0x0c, 0x12, 0x18, 0x24];
const MORE_RATES: [u8; 6] = [50, 4, 0x30, 0x48, 0x60, 0x6c];

impl AccessPoint {
    /// From one beacon to the next: 100 of the units of 1.024 ms that 802.11
    /// counts in.
    pub const BEACONS: Span = Span::from_us(102_400);
    /// Between two frames of the access point, from start to start. It is
    /// about what a full frame, its answer and the pauses take at 54 Mbit/s.
    pub const SPACING: Span = Span::from_us(400);
    /// To answer who looks for a network.
    pub const PROBE: Span = Span::from_ms(1);
    /// To answer who joins, and to give a frame to who asks for it.
    pub const ANSWER: Span = Span::from_us(300);
    /// From the answer to who joins to the first message of the handshake.
    /// The station has that long to turn from joining to listening for it.
    pub const HANDSHAKE: Span = Span::from_ms(30);
    /// To answer a message of the handshake.
    pub const KEYS: Span = Span::from_ms(2);
    /// Until a message of the handshake goes out again.
    pub const HANDSHAKE_WAIT: Span = Span::from_ms(1000);
    /// How many times it goes out before the station is sent away.
    pub const HANDSHAKE_TRIES: u8 = 4;
    /// From one side to the other of the access point.
    pub const THROUGH: Span = Span::from_us(50);
    /// How many stations there is room for.
    pub const STATIONS: usize = 16;

    /// An access point that is on from the start.
    pub fn new(settings: PointSettings) -> Result<Self, BadPoint> {
        let name = settings.name.as_bytes();
        if !(1..=32).contains(&name.len()) {
            return Err(BadPoint::Name);
        }
        let plain = |c: u8| (b' '..=b'~').contains(&c);
        let password = match settings.password.as_deref().map(str::as_bytes) {
            None => None,
            Some(text) if (8..=63).contains(&text.len()) && text.iter().all(|c| plain(*c)) => {
                Some(password_key(text, name))
            }
            Some(_) => return Err(BadPoint::Password),
        };
        if !(1..=13).contains(&settings.channel) {
            return Err(BadPoint::Channel);
        }
        if is_group(settings.address) {
            return Err(BadPoint::Address);
        }
        let mut point = Self {
            settings,
            password,
            on: true,
            now: Time::ZERO,
            beacon: Time::ZERO + Self::BEACONS,
            sequence: 0,
            free: Time::ZERO,
            made: 0,
            group: [0; 16],
            group_sent: 0,
            stations: Vec::new(),
            group_held: VecDeque::new(),
            waiting: VecDeque::new(),
            air: Vec::new(),
            wire: VecDeque::new(),
            visits: VecDeque::new(),
            sought: VecDeque::new(),
        };
        let [group, _] = point.make_up();
        point.group = group;
        Ok(point)
    }

    /// How it is set up.
    pub fn settings(&self) -> &PointSettings {
        &self.settings
    }

    /// Whether it is on.
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// The stations whose data goes through.
    pub fn joined(&self) -> impl Iterator<Item = Mac> {
        let all = self.stations.iter();
        all.filter(|station| station.stage == Stage::Joined)
            .map(|station| station.mac)
    }

    /// Who came and went, the last [`RECORDS`](crate::RECORDS).
    pub fn visits(&self) -> &VecDeque<Visit> {
        &self.visits
    }

    /// The networks of other names that stations look for, each once, by when
    /// they last did. A program that waits for one of them never joins this.
    pub fn sought(&self) -> &VecDeque<Sought> {
        &self.sought
    }

    /// Turns it on or off at an instant. Off, it says nothing and forgets
    /// who was there, as one with its plug out: the stations find out by
    /// themselves.
    pub fn switch(&mut self, at: Time, on: bool) {
        self.advance(at);
        if self.on == on {
            return;
        }
        self.on = on;
        self.stations.clear();
        self.group_held.clear();
        self.waiting.clear();
        let every = Self::BEACONS.as_ps();
        let beacons = self.now.as_ps() / every + 1;
        self.beacon = Time::from_ps(beacons.saturating_mul(every));
    }

    /// Sends a station away at an instant, for one of the reasons 802.11 has
    /// a number for. It is free to come back.
    pub fn send_away(&mut self, at: Time, station: Mac, reason: u16) {
        self.advance(at);
        if self.place(station).is_some() {
            self.forget(station, Event::Left);
            self.refuse(station, reason);
        }
    }

    /// A station sent this 802.11 frame at that instant. What is not for the
    /// access point, or makes no sense, is ignored.
    pub fn hear(&mut self, at: Time, frame: &[u8]) {
        self.advance(at);
        let Some(header) = Header::read(frame).filter(|header| !is_group(header.from)) else {
            return;
        };
        let mine = header.to == self.settings.address;
        if !self.on || !mine && !is_group(header.to) {
            return;
        }
        // One sent again is one that was heard already, when it is the last.
        if let Some(n) = self
            .place(header.from)
            .filter(|_| header.kind != Kind::Poll)
        {
            let place = (header.sequence, header.priority.unwrap_or(16));
            let last = self.stations[n].sequence.replace(place);
            if header.has(AGAIN) && last == Some(place) {
                return;
            }
        }
        match header.kind {
            // A protected management frame is of a kind it never agreed to.
            Kind::Management(_) if header.has(PROTECTED) => {}
            Kind::Management(4) => self.probed(&header, &frame[HEADER..]),
            Kind::Management(11) if mine => self.authenticate(header.from, &frame[HEADER..]),
            Kind::Management(0) if mine => self.associate(header.from, frame, HEADER + 4),
            Kind::Management(2) if mine => self.associate(header.from, frame, HEADER + 10),
            Kind::Management(10 | 12) => self.forget(header.from, Event::Left),
            Kind::Poll if mine => self.polled(header.from),
            Kind::Data { empty } if mine && header.has(TO_NETWORK) => {
                self.data(&header, frame, empty);
            }
            // What else there is, actions among them, is not for it.
            Kind::Management(_) | Kind::Poll | Kind::Data { .. } => {}
        }
    }

    /// An Ethernet frame came from the network at that instant. It goes to
    /// the station it is for, or to all of them, and nowhere when that one is
    /// not there.
    pub fn take(&mut self, at: Time, ethernet: &[u8]) {
        self.advance(at);
        self.pass_on(ethernet);
    }

    /// The next instant there is something to do, or something to be taken
    /// with [`run`](Self::run).
    pub fn next(&self) -> Option<Time> {
        let ready = self.air.first().map(|one| one.at);
        let wire = self.wire.front().map(|one| one.at);
        [ready, wire, self.due()].into_iter().flatten().min()
    }

    /// Does what is due until `now`, and gives what left until then.
    pub fn run(&mut self, now: Time) -> PointOut {
        self.advance(now);
        let done = self.wire.partition_point(|one| one.at <= now);
        PointOut {
            air: std::mem::take(&mut self.air),
            wire: self.wire.drain(..done).collect(),
        }
    }

    /// When the first frame that waits leaves.
    fn leaves(&self) -> Option<Time> {
        self.waiting.front().map(|one| one.at.max(self.free))
    }

    /// The next instant it does something by itself.
    fn due(&self) -> Option<Time> {
        if !self.on {
            return None;
        }
        let again = self.stations.iter().filter_map(|station| station.again);
        let all = again.chain(self.leaves()).chain([self.beacon]);
        all.min()
    }

    fn advance(&mut self, to: Time) {
        while let Some(due) = self.due().filter(|due| *due <= to) {
            self.now = self.now.max(due);
            if self.leaves() == Some(due) {
                self.leave(due);
            } else if self.beacon == due {
                self.say_it_is_here();
            } else {
                self.try_again(due);
            }
        }
        self.now = self.now.max(to);
    }

    /// The first frame that waits leaves.
    fn leave(&mut self, at: Time) {
        let Some(Waiting {
            mut frame, sealed, ..
        }) = self.waiting.pop_front()
        else {
            return;
        };
        if sealed {
            let Some(whole) = self.protect(&frame) else {
                return;
            };
            frame = whole;
        }
        frame[HEADER - 2..HEADER].copy_from_slice(&(self.sequence << 4).to_le_bytes());
        self.sequence = (self.sequence + 1) % 4096;
        if matches!(frame[0], BEACON | PROBED) {
            let clock = at.as_ps() / Span::from_us(1).as_ps();
            frame[HEADER..HEADER + 8].copy_from_slice(&clock.to_le_bytes());
        }
        self.free = at + Self::SPACING;
        self.air.push(Leaving { at, frame });
    }

    /// The frame with the next packet of who it is for, or `None` when that
    /// station is there no more.
    fn protect(&mut self, frame: &[u8]) -> Option<Vec<u8>> {
        let to = *frame.get(4..)?.first_chunk()?;
        let (key, packet, number) = if is_group(to) {
            self.group_sent += 1;
            (self.group, self.group_sent, 1)
        } else {
            let place = self.place(to)?;
            let station = &mut self.stations[place];
            station.sent += 1;
            (station.keys.as_ref()?.encrypts, station.sent, 0)
        };
        match self.settings.crossing {
            Crossing::Clear => ccmp::make_room(frame, packet, number),
            Crossing::Encrypted => ccmp::encrypt(&key, packet, number, frame),
        }
    }

    /// Puts a frame in line, to leave after `delay`.
    fn send(&mut self, delay: Span, frame: Vec<u8>, sealed: bool) {
        if self.waiting.len() >= LINE {
            return;
        }
        let at = self.now + delay;
        let place = self.waiting.partition_point(|one| one.at <= at);
        self.waiting.insert(place, Waiting { at, frame, sealed });
    }

    fn header(&self, kind: u8, to: Mac) -> Vec<u8> {
        header(kind, 0, to, self.settings.address, self.settings.address)
    }

    /// 32 bytes nobody saw before, out of the seed.
    fn make_up(&mut self) -> [[u8; 16]; 2] {
        self.made += 1;
        let mut out = [[0; 16]; 2];
        let seed = self.settings.seed.to_be_bytes();
        let about = [&self.settings.address[..], &self.made.to_be_bytes()].concat();
        stretch(&seed, "made up", &about, out.as_flattened_mut());
        out
    }

    fn place(&self, mac: Mac) -> Option<usize> {
        self.stations.iter().position(|station| station.mac == mac)
    }

    fn note(&mut self, station: Mac, event: Event) {
        let at = self.now;
        record(&mut self.visits, Visit { at, station, event });
    }

    /// What it can: it is an access point, with or without a password, that
    /// takes the short pauses of 802.11b and g.
    fn abilities(&self) -> [u8; 2] {
        let password = if self.password.is_some() { 0x10 } else { 0 };
        (0x0421_u16 | password).to_le_bytes()
    }

    /// What a beacon says, or the answer to who looks for the network. The
    /// first field, its clock, is written as the frame leaves.
    fn describe(&self, kind: u8, to: Mac) -> Vec<u8> {
        let name = self.settings.name.as_bytes();
        let mut frame = self.header(kind, to);
        frame.extend_from_slice(&[0; 8]);
        frame.extend_from_slice(&100_u16.to_le_bytes());
        frame.extend_from_slice(&self.abilities());
        frame.extend_from_slice(&[0, u8::try_from(name.len()).unwrap_or(32)]);
        frame.extend_from_slice(name);
        frame.extend_from_slice(&RATES);
        frame.extend_from_slice(&[3, 1, self.settings.channel]);
        if kind == BEACON {
            frame.extend_from_slice(&self.who_has_something());
        }
        // Channels 1 to 13, at 20 dBm at most.
        let [a, b] = self.settings.country;
        frame.extend_from_slice(&[7, 6, a, b, b' ', 1, 13, 20]);
        // No station here is too old for 802.11g.
        frame.extend_from_slice(&[42, 1, 0]);
        frame.extend_from_slice(&MORE_RATES);
        if self.password.is_some() {
            frame.extend_from_slice(&PROTECTION);
        }
        frame
    }

    /// The element that says for which stations there is something, one bit
    /// for each number, and whether what is for the group comes next.
    fn who_has_something(&self) -> Vec<u8> {
        let held = self.stations.iter().filter(|one| !one.held.is_empty());
        let bits = held.fold(0_u32, |bits, one| bits | 1 << one.number);
        let long = 1 + bits.checked_ilog2().unwrap_or(0) / 8;
        let group = u8::from(!self.group_held.is_empty());
        let mut out = vec![5, 3, 0, 1, group];
        for byte in bits.to_le_bytes().into_iter().zip(0..long) {
            out.push(byte.0);
            out[1] += 1;
        }
        out
    }

    fn say_it_is_here(&mut self) {
        let beacon = self.describe(BEACON, EVERYBODY);
        self.beacon = self.beacon + Self::BEACONS;
        self.send(Span::default(), beacon, false);
        while let Some(ethernet) = self.group_held.pop_front() {
            let more = !self.group_held.is_empty();
            self.send_data(Span::default(), &ethernet, more);
        }
    }

    fn probed(&mut self, header: &Header, body: &[u8]) {
        let wanted = element(body, 0).unwrap_or_default();
        let here = header.third == self.settings.address || is_group(header.third);
        if !wanted.is_empty() && wanted != self.settings.name.as_bytes() {
            let name = String::from_utf8_lossy(wanted).into_owned();
            self.sought.retain(|one| one.name != name);
            let (at, station) = (self.now, header.from);
            record(&mut self.sought, Sought { at, station, name });
        }
        if here && (wanted.is_empty() || wanted == self.settings.name.as_bytes()) {
            let answer = self.describe(PROBED, header.from);
            self.send(Self::PROBE, answer, false);
        }
    }

    /// Who it is: any station may say so, as long as it is not one of the
    /// ways of showing a password at this point.
    fn authenticate(&mut self, from: Mac, body: &[u8]) {
        let [a0, a1, s0, s1, ..] = *body else {
            return;
        };
        let (way, step) = (u16::from_le_bytes([a0, a1]), u16::from_le_bytes([s0, s1]));
        let status = if way != 0 {
            NO_SUCH_AUTHENTICATION
        } else if step != 1 {
            return;
        } else {
            let left = self.stations.len();
            self.stations.retain(|station| station.mac != from);
            if self.stations.len() < left {
                self.note(from, Event::Left);
            }
            self.welcome(from)
        };
        if status != 0 {
            self.note(from, Event::Refused);
        }
        let mut answer = self.header(AUTHENTICATED, from);
        for field in [way, step.wrapping_add(1), status] {
            answer.extend_from_slice(&field.to_le_bytes());
        }
        self.send(Self::ANSWER, answer, false);
    }

    /// Makes room for one more, and says whether there was.
    fn welcome(&mut self, mac: Mac) -> u16 {
        let taken = |number: u16| self.stations.iter().any(|one| one.number == number);
        let numbers = 1..=u16::try_from(Self::STATIONS).unwrap_or(u16::MAX);
        let Some(number) = numbers.into_iter().find(|number| !taken(*number)) else {
            return FULL;
        };
        self.stations.push(Station {
            mac,
            stage: Stage::Known,
            number,
            asleep: false,
            held: VecDeque::new(),
            nonce: [0; 32],
            replay: 0,
            tries: 0,
            again: None,
            keys: None,
            sent: 0,
            heard: [0; 17],
            sequence: None,
        });
        0
    }

    /// What is wrong with what a station asks for, or 0.
    fn wrong_with(&self, elements: &[u8]) -> u16 {
        if element(elements, 0) != Some(self.settings.name.as_bytes()) {
            return NO_REASON;
        }
        if self.password.is_none() {
            return 0;
        }
        // The version, the cipher of the group, and two lists: of ciphers,
        // and of ways to agree on the keys.
        let Some([_, _, g0, g1, g2, g3, rest @ ..]) = element(elements, 48) else {
            return NO_REASON;
        };
        if [*g0, *g1, *g2, *g3] != PROTECTION[4..8] {
            return BAD_GROUP_CIPHER;
        }
        let list = |bytes: &[u8]| {
            let (count, rest) = bytes.split_first_chunk().unwrap_or((&[0; 2], &[]));
            let end = 4 * usize::from(u16::from_le_bytes(*count));
            let (list, rest) = rest.split_at(end.min(rest.len()));
            (list.as_chunks::<4>().0.to_vec(), rest.to_vec())
        };
        let (ciphers, rest) = list(rest);
        if !ciphers.iter().any(|one| *one == PROTECTION[10..14]) {
            return BAD_CIPHER;
        }
        let (ways, _) = list(&rest);
        if !ways.iter().any(|one| *one == PROTECTION[16..20]) {
            return BAD_KEYS;
        }
        0
    }

    fn associate(&mut self, from: Mac, frame: &[u8], start: usize) {
        let Some(elements) = frame.get(start..) else {
            return;
        };
        let Some(place) = self.place(from) else {
            return self.refuse(from, NOT_AUTHENTICATED);
        };
        let status = self.wrong_with(elements);
        let number = match status {
            0 => 0xc000 | self.stations[place].number,
            _ => 0,
        };
        let mut answer = self.header(ASSOCIATED, from);
        answer.extend_from_slice(&self.abilities());
        answer.extend_from_slice(&status.to_le_bytes());
        answer.extend_from_slice(&number.to_le_bytes());
        answer.extend_from_slice(&RATES);
        answer.extend_from_slice(&MORE_RATES);
        self.send(Self::ANSWER, answer, false);

        let nonce = self.make_up();
        let station = &mut self.stations[place];
        station.keys = None;
        station.again = None;
        station.held.clear();
        station.asleep = false;
        if status != 0 {
            station.stage = Stage::Known;
            return self.note(from, Event::Refused);
        }
        if self.password.is_none() {
            station.stage = Stage::Joined;
            return self.note(from, Event::Joined);
        }
        station.stage = Stage::First;
        station.nonce.copy_from_slice(nonce.as_flattened());
        station.replay = 0;
        station.tries = 0;
        station.sent = 0;
        station.heard = [0; 17];
        self.note(from, Event::Associated);
        self.ask(place, Self::HANDSHAKE);
    }

    /// Sends the message of the handshake the station is at, once more.
    fn ask(&mut self, place: usize, delay: Span) {
        let station = &mut self.stations[place];
        station.replay += 1;
        station.tries += 1;
        station.again = Some(self.now + delay + Self::HANDSHAKE_WAIT);
        let message = match (&station.keys, station.stage) {
            (Some(keys), Stage::Third) => third(
                station.replay,
                &station.nonce,
                keys,
                &self.group,
                self.group_sent,
            ),
            _ => first(station.replay, &station.nonce),
        };
        let address = self.settings.address;
        let ethernet = [&station.mac[..], &address, &EAPOL, &message].concat();
        if let Some(frame) = from_ethernet(address, &ethernet) {
            self.send(delay, frame, false);
        }
    }

    /// Nobody answered in time.
    fn try_again(&mut self, due: Time) {
        let late = |station: &Station| station.again == Some(due);
        let Some(place) = self.stations.iter().position(late) else {
            return;
        };
        if self.stations[place].tries < Self::HANDSHAKE_TRIES {
            return self.ask(place, Span::default());
        }
        let mac = self.stations[place].mac;
        self.forget(mac, Event::GivenUp);
        self.refuse(mac, HANDSHAKE_TIMEOUT);
    }

    /// A message of the handshake from the station.
    fn answered(&mut self, place: usize, bytes: &[u8]) {
        let Some(answer) = Answer::read(bytes) else {
            return;
        };
        let Some(password) = self.password else {
            return;
        };
        let station = &mut self.stations[place];
        if answer.replay == 0 || answer.replay > station.replay {
            return;
        }
        match station.stage {
            Stage::First if !answer.last => {
                let keys = Keys::new(
                    &password,
                    [self.settings.address, station.mac],
                    [station.nonce, answer.nonce],
                );
                if !answer.is_signed_with(&keys) {
                    // It is asked again, as if it had said nothing.
                    let mac = station.mac;
                    return self.note(mac, Event::WrongPassword);
                }
                station.keys = Some(keys);
                station.stage = Stage::Third;
                station.tries = 0;
                self.ask(place, Self::KEYS);
            }
            Stage::Third if answer.last => {
                let signed = |keys: &Keys| answer.is_signed_with(keys);
                if station.keys.as_ref().is_some_and(signed) {
                    station.stage = Stage::Joined;
                    station.again = None;
                    let mac = station.mac;
                    self.note(mac, Event::Joined);
                }
            }
            _ => {}
        }
    }

    /// Tells a station that it is not in the network.
    fn refuse(&mut self, station: Mac, reason: u16) {
        let mut frame = self.header(SENT_AWAY, station);
        frame.extend_from_slice(&reason.to_le_bytes());
        self.send(Self::ANSWER, frame, false);
    }

    fn forget(&mut self, mac: Mac, event: Event) {
        if let Some(place) = self.place(mac) {
            self.stations.remove(place);
            self.note(mac, event);
        }
    }

    /// The station asks for one of the frames that wait for it.
    fn polled(&mut self, from: Mac) {
        let Some(place) = self.place(from) else {
            return self.refuse(from, NOT_ASSOCIATED);
        };
        let station = &mut self.stations[place];
        let more = station.held.len() > 1;
        if let Some(ethernet) = station.held.pop_front() {
            self.send_data(Self::ANSWER, &ethernet, more);
        } else {
            let address = self.settings.address;
            let nothing = header(NOTHING, FROM_NETWORK, from, address, address);
            self.send(Self::ANSWER, nothing, false);
        }
    }

    fn data(&mut self, header: &Header, frame: &[u8], empty: bool) {
        let place = self.place(header.from);
        let Some(place) = place.filter(|n| self.stations[*n].stage != Stage::Known) else {
            return self.refuse(header.from, NOT_ASSOCIATED);
        };
        let station = &mut self.stations[place];
        station.asleep = header.has(SLEEPS);
        if !station.asleep {
            for ethernet in std::mem::take(&mut station.held) {
                self.send_data(Self::ANSWER, &ethernet, false);
            }
        }
        if empty {
            return;
        }
        let clear;
        let body = if header.has(PROTECTED) {
            let Some(text) = self.unprotect(place, header, frame) else {
                return;
            };
            clear = text;
            &clear[header.length..]
        } else {
            &frame[header.length..]
        };
        let Some(carried) = carried(body) else {
            return;
        };
        if let Some(message) = carried.strip_prefix(&EAPOL) {
            return self.answered(place, message);
        }
        let protected = header.has(PROTECTED) == self.password.is_some();
        if self.stations[place].stage != Stage::Joined || !protected {
            return;
        }
        let ethernet = [&header.third[..], &header.from, carried].concat();
        if ethernet.len() > LONGEST + 4 {
            return;
        }
        // To another station it goes through the air again, and what is for
        // the group does too, when there is another to hear it.
        let others = self.joined().filter(|mac| *mac != header.from).count();
        let group = is_group(header.third);
        if group && others > 0 || self.place(header.third).is_some() {
            self.pass_on(&ethernet);
        }
        if group || self.place(header.third).is_none() {
            let at = self.now + Self::THROUGH;
            let frame = ethernet;
            self.wire.push_back(Leaving { at, frame });
        }
    }

    /// The frame in the clear, or `None` for one that is not of this station
    /// or was heard before.
    fn unprotect(&mut self, place: usize, header: &Header, frame: &[u8]) -> Option<Vec<u8>> {
        let station = &mut self.stations[place];
        let keys = station.keys.as_ref()?;
        if self.settings.crossing == Crossing::Clear {
            return ccmp::take_room(frame).map(|(_, clear)| clear);
        }
        let (packet, clear) = ccmp::decrypt(&keys.encrypts, frame)?;
        let last = &mut station.heard[header.priority.map_or(16, usize::from)];
        let fresh = packet > *last;
        *last = packet.max(*last);
        fresh.then_some(clear)
    }

    fn pass_on(&mut self, ethernet: &[u8]) {
        let Some(to) = ethernet.first_chunk().copied() else {
            return;
        };
        if !self.on || ethernet.len() > LONGEST + 4 {
            return;
        }
        let keeps = self.settings.keeps_for_sleepers;
        if is_group(to) {
            let mut joined = self
                .stations
                .iter()
                .filter(|one| one.stage == Stage::Joined);
            if keeps && joined.clone().any(|one| one.asleep) {
                if self.group_held.len() < HELD {
                    self.group_held.push_back(ethernet.to_vec());
                }
            } else if joined.next().is_some() {
                self.send_data(Self::THROUGH, ethernet, false);
            }
            return;
        }
        let Some(place) = self.place(to) else {
            return;
        };
        let station = &mut self.stations[place];
        if station.stage != Stage::Joined {
            return;
        }
        if !keeps || !station.asleep {
            self.send_data(Self::THROUGH, ethernet, false);
        } else if station.held.len() < HELD {
            station.held.push_back(ethernet.to_vec());
        }
    }

    fn send_data(&mut self, delay: Span, ethernet: &[u8], more: bool) {
        if let Some(mut frame) = from_ethernet(self.settings.address, ethernet) {
            if more {
                frame[1] |= MORE_DATA;
            }
            self.send(delay, frame, self.password.is_some());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_network_that_cannot_be_is_refused() {
        let with = |change: fn(&mut PointSettings)| {
            let mut settings = PointSettings::default();
            change(&mut settings);
            AccessPoint::new(settings).map(|_| ()).err()
        };
        assert_eq!(with(|_| {}), None);
        assert_eq!(with(|s| s.name.clear()), Some(BadPoint::Name));
        assert_eq!(with(|s| s.name = "n".repeat(33)), Some(BadPoint::Name));
        assert_eq!(
            with(|s| s.password = Some("1234567".into())),
            Some(BadPoint::Password)
        );
        assert_eq!(
            with(|s| s.password = Some("não serve".into())),
            Some(BadPoint::Password)
        );
        assert_eq!(with(|s| s.channel = 14), Some(BadPoint::Channel));
        assert_eq!(with(|s| s.address[0] = 1), Some(BadPoint::Address));
    }

    #[test]
    fn beacons_go_out_every_102_4_ms_with_the_clock_in_them() {
        let mut point = AccessPoint::new(PointSettings::default()).unwrap();
        let second = Time::ZERO + Span::from_ms(1000);
        let out = point.run(second);
        assert_eq!(out.air.len(), 9);
        for (n, one) in (1_u64..).zip(&out.air) {
            assert_eq!(one.at, Time::ZERO + Span::from_us(102_400 * n));
            assert_eq!(one.frame[24..32], (102_400 * n).to_le_bytes());
            assert_eq!(one.frame[0], BEACON);
            assert_eq!(element(&one.frame[36..], 0), Some(&b"Protobench"[..]));
            assert_eq!(element(&one.frame[36..], 48), None);
        }
        point.switch(second, false);
        assert_eq!(point.next(), None);
        assert_eq!(point.run(second + Span::from_ms(500)), PointOut::default());
        point.switch(second + Span::from_ms(500), true);
        let next = point.next().unwrap();
        assert_eq!(next, Time::ZERO + Span::from_us(102_400 * 15));
    }
}
