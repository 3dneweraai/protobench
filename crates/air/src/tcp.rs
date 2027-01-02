//! TCP, on the side of the services: many connections at once, each with its
//! own window, over a link that neither loses nor mixes up what it takes.
//!
//! The other end can still lose something, when it has nowhere to put it, so
//! what is not acknowledged in time is sent again. There is no control of
//! congestion, and data that comes ahead of its place is left for the other
//! end to send again: between two neighbours neither has anything to do.

use std::collections::VecDeque;

use protobench_contracts::{Span, Time, state};

use crate::ip::{self, Ip, Packet};

/// To answer a segment.
const DELAY: Span = Span::from_us(100);
/// Until what is not acknowledged goes again: twice as long each time, up to
/// 8 times.
const WAIT: Span = Span::from_ms(1000);
/// How many times it goes before the other end is given up.
const TRIES: u32 = 8;
/// How many more times it asks for a connection that nobody answers about.
const CALLS: u32 = 2;
/// How long a connection that ended is remembered, for whoever did not hear
/// that it did.
const LINGER: Span = Span::from_ms(2000);
/// How many connections there may be, those that ended among them.
const CONNECTIONS: usize = 256;
/// The most data of a segment, here and where the other end does not say.
const SEGMENT: u16 = 1460;
const SHORT_SEGMENT: u16 = 536;
/// How much may be on its way here. All of it is read as it comes.
const WINDOW: u16 = u16::MAX;

const FIN: u8 = 0x01;
const SYN: u8 = 0x02;
const RST: u8 = 0x04;
const PSH: u8 = 0x08;
const ACK: u8 = 0x10;

/// Who a connection is with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Service {
    /// The web server.
    Web,
    /// The MQTT broker.
    Broker,
    /// Whoever is outside of the simulation.
    Outside,
    /// The browser, which is the one that calls.
    Browser,
}
state!(
    enum Service {
        Web,
        Broker,
        Outside,
        Browser,
    }
);

/// Both ends of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ends {
    /// The end of the program.
    pub(crate) far: (Ip, u16),
    /// The end of the service.
    pub(crate) near: (Ip, u16),
}
state!(value Ends { far, near });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// This end asked for it, and the program has yet to answer.
    Calling,
    /// Whoever is outside has yet to say whether it answers.
    Asked,
    /// It was answered, and the program has yet to hear it.
    Answered,
    /// Both ends are there.
    Open,
    /// Both ends are done.
    Over,
}
state!(
    enum Stage {
        Calling,
        Asked,
        Answered,
        Open,
        Over,
    }
);

/// What this end of a connection is to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Act {
    /// To ask for the connection.
    Call,
    /// To take the connection.
    Accept,
    /// To send bytes.
    Send,
    /// To send no more.
    End,
    /// To break it off.
    Break,
}
state!(
    enum Act {
        Call,
        Accept,
        Send,
        End,
        Break,
    }
);

/// Something this end is to do at an instant.
#[derive(Debug)]
struct Plan {
    at: Time,
    act: Act,
    bytes: Vec<u8>,
}
state!(value Plan { at, act, bytes });

/// What the program did with a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Did {
    /// Asked for it, or took the one it was asked for.
    Ask,
    /// Sent bytes.
    Send,
    /// Said that it sends no more.
    End,
    /// Broke it off, or is there no more.
    Lose,
    /// Did not take the one it was asked for.
    Refuse,
    /// Said nothing when it was asked for one.
    Miss,
}

/// What a service is told of a connection.
#[derive(Debug)]
pub(crate) struct Told {
    pub(crate) connection: u64,
    pub(crate) service: Service,
    pub(crate) ends: Ends,
    pub(crate) did: Did,
    pub(crate) bytes: Vec<u8>,
}

/// A segment on its way to the program.
#[derive(Debug)]
pub(crate) struct Sent {
    pub(crate) at: Time,
    pub(crate) ends: Ends,
    pub(crate) segment: Vec<u8>,
}

/// What a service does about a connection.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Reply {
    pub(crate) connection: u64,
    pub(crate) act: Act,
    pub(crate) bytes: Vec<u8>,
}

impl Reply {
    pub(crate) fn send(connection: u64, bytes: Vec<u8>) -> Self {
        Self {
            connection,
            act: Act::Send,
            bytes,
        }
    }

    pub(crate) fn end(connection: u64) -> Self {
        Self {
            connection,
            act: Act::End,
            bytes: Vec::new(),
        }
    }
}

/// What came of something: segments, and what the services are told.
#[derive(Debug, Default)]
pub(crate) struct Came {
    pub(crate) sent: Vec<Sent>,
    pub(crate) told: Vec<Told>,
}

#[derive(Debug)]
struct Connection {
    id: u64,
    service: Service,
    ends: Ends,
    stage: Stage,
    /// The number of the first byte the program did not acknowledge, of the
    /// next to be sent, and of the one after the last that ever was.
    acknowledged: u32,
    next: u32,
    top: u32,
    /// How much the program has room for, and the most it takes at once.
    window: u32,
    segment: u16,
    /// What is not acknowledged, from the first of those.
    out: VecDeque<u8>,
    /// Whether there is nothing after it, and whether the program knows.
    ending: bool,
    ended: bool,
    /// The number of the next byte of the program, and whether there is none.
    heard: u32,
    far_ended: bool,
    /// When what is not acknowledged goes again, or the connection is
    /// forgotten; how many times it went; and how many times in a row the
    /// program said it waits for the same byte.
    again: Option<Time>,
    tries: u32,
    repeated: u32,
    plans: VecDeque<Plan>,
}
state!(value Connection {
    id, service, ends, stage, acknowledged, next, top, window, segment, out, ending, ended, heard,
    far_ended, again, tries, repeated, plans
});

/// What a segment says.
#[derive(Debug, Clone, Copy)]
struct Segment<'a> {
    number: u32,
    acknowledges: u32,
    flags: u8,
    window: u16,
    /// The most data its sender takes in one.
    most: Option<u16>,
    data: &'a [u8],
}

impl<'a> Segment<'a> {
    /// The ports, and the segment.
    fn read(bytes: &'a [u8]) -> Option<(u16, u16, Self)> {
        let first: &[u8; 20] = bytes.first_chunk()?;
        let two = |at: usize| u16::from_be_bytes([first[at], first[at + 1]]);
        let four = |at: usize| u32::from(two(at)) << 16 | u32::from(two(at + 2));
        let header = usize::from(first[12] >> 4) * 4;
        let data = bytes.get(header..)?;
        let mut options = bytes.get(20..header)?;
        let mut most = None;
        loop {
            options = match options {
                [2, 4, high, low, rest @ ..] => {
                    most = Some(u16::from_be_bytes([*high, *low]));
                    rest
                }
                [1, rest @ ..] => rest,
                [kind, length @ 2..=255, ..] if *kind != 0 => {
                    options.get(usize::from(*length)..).unwrap_or_default()
                }
                _ => break,
            };
        }
        let segment = Self {
            number: four(4),
            acknowledges: four(8),
            flags: first[13],
            window: two(14),
            most,
            data,
        };
        Some((two(0), two(2), segment))
    }

    fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }

    /// How many numbers it takes: one for each byte, and for the start and
    /// the end.
    fn length(&self) -> u32 {
        let marks = u32::from(self.has(SYN)) + u32::from(self.has(FIN));
        marks + small(self.data.len())
    }

    fn write(&self, ends: Ends) -> Vec<u8> {
        let mut out = Vec::with_capacity(24 + self.data.len());
        out.extend_from_slice(&ends.near.1.to_be_bytes());
        out.extend_from_slice(&ends.far.1.to_be_bytes());
        out.extend_from_slice(&self.number.to_be_bytes());
        out.extend_from_slice(&self.acknowledges.to_be_bytes());
        out.push(if self.most.is_some() { 0x60 } else { 0x50 });
        out.push(self.flags);
        out.extend_from_slice(&self.window.to_be_bytes());
        out.extend_from_slice(&[0; 4]);
        if let Some(most) = self.most {
            out.extend_from_slice(&[2, 4]);
            out.extend_from_slice(&most.to_be_bytes());
        }
        out.extend_from_slice(self.data);
        let packet = Packet {
            from: ends.near.0,
            to: ends.far.0,
            carries: ip::TCP,
            body: &out,
        };
        let sum = packet.sum();
        out[16..18].copy_from_slice(&sum.to_be_bytes());
        out
    }
}

fn small(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

/// How far `a` is after `b`, when it is: numbers go around.
fn after(a: u32, b: u32) -> Option<u32> {
    let far = a.wrapping_sub(b);
    (far < 1 << 31).then_some(far)
}

/// The answer to what no connection is behind.
fn refusal(at: Time, ends: Ends, to: &Segment<'_>) -> Sent {
    let answered = to.has(ACK);
    let segment = Segment {
        number: if answered { to.acknowledges } else { 0 },
        acknowledges: if answered {
            0
        } else {
            to.number.wrapping_add(to.length())
        },
        flags: if answered { RST } else { RST | ACK },
        window: 0,
        most: None,
        data: &[],
    };
    Sent {
        at: at + DELAY,
        ends,
        segment: segment.write(ends),
    }
}

impl Connection {
    /// One of which nothing was heard yet.
    fn new(id: u64, service: Service, ends: Ends, stage: Stage, start: u32) -> Self {
        Self {
            id,
            service,
            ends,
            stage,
            acknowledged: start,
            next: start.wrapping_add(1),
            top: start.wrapping_add(1),
            window: 0,
            segment: SHORT_SEGMENT,
            out: VecDeque::new(),
            ending: false,
            ended: false,
            heard: 0,
            far_ended: false,
            again: None,
            tries: 0,
            repeated: 0,
            plans: VecDeque::new(),
        }
    }

    fn say(&self, at: Time, flags: u8, number: u32, data: &[u8], came: &mut Came) {
        let segment = Segment {
            number,
            acknowledges: self.heard,
            // Who calls has heard nothing yet.
            flags: if self.stage == Stage::Calling {
                flags
            } else {
                flags | ACK
            },
            window: WINDOW,
            most: (flags & SYN != 0).then_some(SEGMENT),
            data,
        };
        came.sent.push(Sent {
            at: at + DELAY,
            ends: self.ends,
            segment: segment.write(self.ends),
        });
    }

    fn acknowledge(&self, at: Time, came: &mut Came) {
        self.say(at, 0, self.next, &[], came);
    }

    fn tell(&self, did: Did, bytes: &[u8], came: &mut Came) {
        came.told.push(Told {
            connection: self.id,
            service: self.service,
            ends: self.ends,
            did,
            bytes: bytes.to_vec(),
        });
    }

    /// How many numbers are on their way.
    fn flying(&self) -> u32 {
        self.next.wrapping_sub(self.acknowledged)
    }

    /// How many are to be sent and acknowledged yet, the end among them.
    fn left(&self) -> u32 {
        small(self.out.len()) + u32::from(self.ending && !self.ended)
    }

    /// Sends one segment from `from` numbers after the first that was not
    /// acknowledged, with up to `most` bytes, and gives how many it took.
    fn send(&self, at: Time, from: u32, most: u32, came: &mut Came) -> u32 {
        let length = small(self.out.len());
        let start = from.min(length);
        let end = length.min(start.saturating_add(most));
        let data: Vec<u8> = self
            .out
            .range(start as usize..end as usize)
            .copied()
            .collect();
        let last = end == length;
        let done = last && self.ending && !self.ended && from <= length;
        let flags = if last && !data.is_empty() { PSH } else { 0 } | if done { FIN } else { 0 };
        let number = self.acknowledged.wrapping_add(from);
        self.say(at, flags, number, &data, came);
        end - start + u32::from(done)
    }

    /// Sends all there is room for. When that is nothing and the program is
    /// owed an answer, says only how far it was heard.
    fn pump(&mut self, at: Time, mut owes: bool, came: &mut Came) {
        while self.stage == Stage::Open && self.flying() < self.left() {
            let flying = self.flying();
            let bytes = small(self.out.len()).saturating_sub(flying);
            let whole = bytes.min(u32::from(self.segment));
            let room = self.window.saturating_sub(flying).min(whole);
            // A piece smaller than it has to be waits for more room, unless
            // nothing else will bring it.
            if room < whole && (room == 0 || flying > 0) {
                break;
            }
            let took = self.send(at, flying, room, came);
            if took == 0 {
                break;
            }
            self.advance(took);
            owes = false;
        }
        if owes {
            self.acknowledge(at, came);
        }
        if self.stage == Stage::Open {
            let waits = self.flying() > 0 || self.left() > 0;
            self.again = waits.then(|| self.again.unwrap_or_else(|| self.wait(at)));
        }
    }

    fn advance(&mut self, took: u32) {
        self.next = self.next.wrapping_add(took);
        if after(self.next, self.top).is_some() {
            self.top = self.next;
        }
    }

    fn wait(&self, from: Time) -> Time {
        from + Span::from_ps(WAIT.as_ps() << self.tries.min(3))
    }

    /// Nothing was heard in time. Gives whether there is still a connection.
    fn late(&mut self, at: Time, came: &mut Came) -> bool {
        if self.stage == Stage::Over {
            return false;
        }
        // Where there is no room the program may take as long as it wants:
        // it is asked again and again whether there is.
        let asks = self.stage == Stage::Open && self.window == 0;
        if self.stage == Stage::Calling && self.tries >= CALLS {
            self.tell(Did::Miss, &[], came);
            return false;
        }
        if self.tries >= TRIES && !asks {
            self.say(at, RST, self.next, &[], came);
            self.tell(Did::Lose, &[], came);
            return false;
        }
        self.tries += 1;
        self.again = Some(self.wait(at));
        if matches!(self.stage, Stage::Calling | Stage::Answered) {
            self.say(at, SYN, self.acknowledged, &[], came);
            return true;
        }
        // From the first that was not acknowledged, one segment; the others
        // follow when it is.
        self.next = self.acknowledged;
        let most = self.window.clamp(1, u32::from(self.segment));
        let took = self.send(at, 0, most, came);
        self.advance(took);
        true
    }

    /// What the program says it heard, and how much room it has.
    fn acknowledged(&mut self, at: Time, segment: &Segment<'_>, came: &mut Came) {
        let window = u32::from(segment.window);
        let before = std::mem::replace(&mut self.window, window);
        let Some(count) = after(segment.acknowledges, self.acknowledged) else {
            return;
        };
        if count == 0 {
            if before == 0 && window > 0 {
                // What went to ask for room found none.
                self.next = self.acknowledged;
                self.tries = 0;
                self.again = None;
            } else if before == window && segment.length() == 0 && self.flying() > 0 {
                self.repeated += 1;
                if self.repeated == 3 {
                    // It lost one, and heard three after it.
                    let most = window.min(u32::from(self.segment));
                    self.send(at, 0, most, came);
                }
            }
            return;
        }
        if after(self.top, segment.acknowledges).is_none() {
            // It was never sent.
            return self.acknowledge(at, came);
        }
        let bytes = small(self.out.len()).min(count);
        self.out.drain(..bytes as usize);
        self.ended |= count > bytes;
        self.acknowledged = segment.acknowledges;
        if after(self.next, self.acknowledged).is_none() {
            self.next = self.acknowledged;
        }
        self.tries = 0;
        self.repeated = 0;
        self.again = None;
    }

    /// The program sent a segment to who called it. Gives whether there is
    /// still a connection.
    fn answered(&mut self, at: Time, segment: &Segment<'_>, came: &mut Came) -> bool {
        let next = self.acknowledged.wrapping_add(1);
        if !segment.has(ACK) || segment.acknowledges != next {
            return true;
        }
        if segment.has(RST) {
            self.tell(Did::Refuse, &[], came);
            return false;
        }
        if segment.has(SYN) {
            self.stage = Stage::Open;
            (self.acknowledged, self.next, self.top) = (next, next, next);
            self.heard = segment.number.wrapping_add(1);
            self.window = segment.window.into();
            self.segment = segment.most.unwrap_or(SHORT_SEGMENT).clamp(1, SEGMENT);
            self.again = None;
            self.tries = 0;
            self.acknowledge(at, came);
            self.tell(Did::Ask, &[], came);
        }
        true
    }

    /// The program sent a segment. Gives whether there is still a
    /// connection.
    fn take(&mut self, at: Time, segment: &Segment<'_>, came: &mut Came) -> bool {
        if self.stage == Stage::Calling {
            return self.answered(at, segment, came);
        }
        let ahead = after(self.heard, segment.number);
        if segment.has(RST) {
            let near = after(segment.number, self.heard).is_some_and(|n| n < WINDOW.into());
            if near {
                self.tell(Did::Lose, &[], came);
            }
            return !near;
        }
        match self.stage {
            // Still to be answered: that it asks again changes nothing.
            Stage::Calling | Stage::Asked => return true,
            Stage::Answered if segment.has(SYN) => {
                self.say(at, SYN, self.acknowledged, &[], came);
                return true;
            }
            Stage::Answered => {
                let next = self.acknowledged.wrapping_add(1);
                if !segment.has(ACK) || segment.acknowledges != next {
                    came.sent.push(refusal(at, self.ends, segment));
                    return true;
                }
                self.stage = Stage::Open;
                self.acknowledged = next;
                self.next = next;
                self.top = next;
                self.window = segment.window.into();
                self.again = None;
                self.tries = 0;
            }
            Stage::Over => {
                if segment.length() > 0 {
                    self.acknowledge(at, came);
                }
                return true;
            }
            Stage::Open => {
                if !segment.has(ACK) {
                    return true;
                }
                self.acknowledged(at, segment, came);
            }
        }
        // What was heard before is cut off, and what comes ahead of its place
        // is to come again.
        let old = ahead.map(|ahead| ahead as usize);
        if let Some(rest) = old.and_then(|old| segment.data.get(old..))
            && !self.far_ended
        {
            if !rest.is_empty() {
                self.heard = self.heard.wrapping_add(small(rest.len()));
                self.tell(Did::Send, rest, came);
            }
            if segment.has(FIN) {
                self.heard = self.heard.wrapping_add(1);
                self.far_ended = true;
                self.tell(Did::End, &[], came);
            }
        }
        self.pump(at, segment.length() > 0, came);
        self.settle(at);
        true
    }

    /// Both ends are done: it is remembered for a while.
    fn settle(&mut self, at: Time) {
        if self.stage == Stage::Open && self.far_ended && self.ended {
            self.stage = Stage::Over;
            self.again = Some(at + LINGER);
            self.plans.clear();
        }
    }

    /// Does the next thing it was to do. Gives whether there is still a
    /// connection.
    fn act(&mut self, came: &mut Came) -> bool {
        let Some(Plan { at, act, bytes }) = self.plans.pop_front() else {
            return true;
        };
        match act {
            Act::Call => {
                self.say(at, SYN, self.acknowledged, &[], came);
                self.again = Some(self.wait(at));
            }
            Act::Accept if self.stage == Stage::Asked => {
                self.stage = Stage::Answered;
                self.say(at, SYN, self.acknowledged, &[], came);
                self.again = Some(self.wait(at));
            }
            Act::Send if !self.ending => {
                self.out.extend(bytes);
                self.pump(at, false, came);
            }
            // It was taken before, or said that it sends no more.
            Act::Accept | Act::Send => {}
            Act::End => {
                self.ending = true;
                self.pump(at, false, came);
            }
            Act::Break => {
                self.say(at, RST, self.next, &[], came);
                return false;
            }
        }
        true
    }
}

/// All the connections there are.
#[derive(Debug, Default)]
pub(crate) struct Tcp {
    connections: Vec<Connection>,
    /// How many there ever were: the last of them has this number.
    count: u64,
    /// What the numbers of the first bytes come from.
    seed: u64,
}
state!(struct Tcp { connections, count } leaves { seed });

impl Tcp {
    pub(crate) fn new(seed: u64) -> Self {
        Self {
            seed,
            ..Self::default()
        }
    }

    /// The next instant something is to be done.
    pub(crate) fn next(&self) -> Option<Time> {
        let plans = |one: &Connection| one.plans.front().map(|plan| plan.at);
        let all = self.connections.iter();
        all.flat_map(|one| [one.again, plans(one)]).flatten().min()
    }

    /// How many connections are open, or about to be.
    pub(crate) fn open(&self) -> usize {
        let over = |one: &&Connection| one.stage != Stage::Over;
        self.connections.iter().filter(over).count()
    }

    /// Does the first thing that is due at `at`.
    pub(crate) fn run(&mut self, at: Time) -> Came {
        let mut came = Came::default();
        let due = |one: &Connection| one.plans.front().is_some_and(|plan| plan.at <= at);
        let late = |one: &Connection| one.again.is_some_and(|again| again <= at);
        let all = &mut self.connections;
        if let Some(place) = all.iter().position(due) {
            if all[place].act(&mut came) {
                all[place].settle(at);
            } else {
                all.remove(place);
            }
        } else if let Some(place) = all.iter().position(late)
            && !all[place].late(at, &mut came)
        {
            all.remove(place);
        }
        came
    }

    /// Something this end is to do with a connection, at an instant or right
    /// after what it was to do before. For one that is gone it is nothing.
    pub(crate) fn plan(&mut self, connection: u64, at: Time, act: Act, bytes: Vec<u8>) {
        let mut all = self.connections.iter_mut();
        if let Some(one) = all.find(|one| one.id == connection && one.stage != Stage::Over) {
            let last = one.plans.back().map_or(at, |plan| plan.at);
            let at = at.max(last);
            one.plans.push_back(Plan { at, act, bytes });
        }
    }

    /// Asks the program at `far` for a connection with the browser, at an
    /// instant. `near` is the address of the browser. Gives its number.
    pub(crate) fn call(&mut self, at: Time, near: Ip, far: (Ip, u16)) -> u64 {
        // The ports nobody listens on, one after the other, as long as the
        // last with the same number is over.
        const FIRST: u16 = 49_152;
        self.count += 1;
        let port = FIRST + u16::try_from(self.count % u64::from(u16::MAX - FIRST)).unwrap_or(0);
        let ends = Ends {
            far,
            near: (near, port),
        };
        self.connections.retain(|one| one.ends != ends);
        let start = self.start();
        let mut one = Connection::new(self.count, Service::Browser, ends, Stage::Calling, start);
        one.plans.push_back(Plan {
            at,
            act: Act::Call,
            bytes: Vec::new(),
        });
        self.connections.push(one);
        self.count
    }

    /// The number of the first byte of the next connection.
    fn start(&self) -> u32 {
        // The mixing of SplitMix64.
        let mut mixed = (self.seed ^ self.count).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        mixed = (mixed ^ mixed >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        let [a, b, c, d, ..] = mixed.to_be_bytes();
        u32::from_be_bytes([a, b, c, d])
    }

    /// A segment came. `service` says who is at the address and the port it
    /// is for, if anybody.
    pub(crate) fn take(
        &mut self,
        at: Time,
        packet: &Packet<'_>,
        service: impl FnOnce(Ip, u16) -> Option<Service>,
    ) -> Came {
        let mut came = Came::default();
        if packet.sum() != 0 {
            return came;
        }
        let Some((from, to, segment)) = Segment::read(packet.body) else {
            return came;
        };
        let ends = Ends {
            far: (packet.from, from),
            near: (packet.to, to),
        };
        let place = self.connections.iter().position(|one| one.ends == ends);
        if let Some(place) = place {
            let one = &mut self.connections[place];
            // One that starts over is of a chip that was reset in the middle
            // of the last, and does not know of it.
            let fresh = segment.flags & (SYN | ACK | RST) == SYN
                && match one.stage {
                    Stage::Asked | Stage::Answered => one.heard != segment.number.wrapping_add(1),
                    Stage::Open | Stage::Over => true,
                    Stage::Calling => false,
                };
            if !fresh {
                if !one.take(at, &segment, &mut came) {
                    self.connections.remove(place);
                }
                return came;
            }
            if one.stage != Stage::Over {
                one.tell(Did::Lose, &[], &mut came);
            }
            self.connections.remove(place);
        }
        if segment.has(RST) {
            return came;
        }
        // Those that are over make room for a new one.
        let mut full = self.connections.len() >= CONNECTIONS;
        let over = |one: &Connection| one.stage == Stage::Over;
        if full && let Some(place) = self.connections.iter().position(over) {
            self.connections.remove(place);
            full = false;
        }
        let wanted = segment.flags & (SYN | ACK) == SYN && !full;
        let Some(service) = wanted.then(|| service(ends.near.0, ends.near.1)).flatten() else {
            came.sent.push(refusal(at, ends, &segment));
            return came;
        };
        self.count += 1;
        let start = self.start();
        let mut one = Connection {
            window: segment.window.into(),
            segment: segment.most.unwrap_or(SHORT_SEGMENT).clamp(1, SEGMENT),
            heard: segment.number.wrapping_add(1),
            ..Connection::new(self.count, service, ends, Stage::Asked, start)
        };
        one.tell(Did::Ask, &[], &mut came);
        if service != Service::Outside {
            let accept = Plan {
                at,
                act: Act::Accept,
                bytes: Vec::new(),
            };
            one.plans.push_back(accept);
            one.act(&mut came);
        }
        self.connections.push(one);
        came
    }
}
