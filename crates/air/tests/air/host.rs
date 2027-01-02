//! A program with a card: Ethernet, IPv4, UDP and a TCP that does only what
//! a test asks of it.

use std::collections::VecDeque;

use protobench_air::{Ip, Leaving, Mac, Network};
use protobench_contracts::{Span, Time};

/// The card of the program.
pub(crate) const CARD: Mac = [0x60, 0x55, 0xf9, 0, 0x11, 0x22];

/// What takes Ethernet frames to the network and back.
pub(crate) trait Link {
    fn now(&self) -> Time;
    fn send(&mut self, ethernet: Vec<u8>);
    /// The next frame that comes before `until`; without one it is `until`.
    fn receive(&mut self, until: Time) -> Option<Vec<u8>>;
    fn network(&mut self) -> &mut Network;
}

/// A wire right to the network.
pub(crate) struct Wire {
    pub(crate) network: Network,
    pub(crate) now: Time,
    waiting: VecDeque<Leaving>,
}

impl Wire {
    pub(crate) fn new(network: Network) -> Self {
        Self {
            network,
            now: Time::ZERO,
            waiting: VecDeque::new(),
        }
    }
}

impl Link for Wire {
    fn now(&self) -> Time {
        self.now
    }

    fn send(&mut self, ethernet: Vec<u8>) {
        self.now = self.now + Span::from_us(10);
        self.network.take(self.now, &ethernet);
    }

    fn receive(&mut self, until: Time) -> Option<Vec<u8>> {
        while self.waiting.is_empty() {
            let Some(next) = self.network.next().filter(|next| *next <= until) else {
                self.now = self.now.max(until);
                return None;
            };
            // It may have left while the program was still sending.
            self.now = self.now.max(next);
            self.waiting.extend(self.network.run(self.now));
        }
        self.waiting.pop_front().map(|one| {
            assert!(one.at <= self.now);
            one.frame
        })
    }

    fn network(&mut self) -> &mut Network {
        &mut self.network
    }
}

/// The sum of the Internet.
pub(crate) fn sum(bytes: &[u8]) -> u16 {
    let mut total = 0_u32;
    for pair in bytes.chunks(2) {
        let low = pair.get(1).copied().unwrap_or(0);
        total += u32::from(u16::from_be_bytes([pair[0], low]));
        total = (total & 0xffff) + (total >> 16);
    }
    !u16::try_from(total).unwrap()
}

/// Writes the sums of an Ethernet frame anew.
pub(crate) fn sign(frame: &mut [u8]) {
    let Some(first) = frame.get(14) else {
        return;
    };
    let header = usize::from(first & 0xf) * 4;
    let Some(ip) = frame
        .get_mut(14..)
        .filter(|ip| header >= 20 && ip.len() >= header)
    else {
        return;
    };
    ip[10..12].fill(0);
    let whole = sum(&ip[..header]);
    ip[10..12].copy_from_slice(&whole.to_be_bytes());
    let length = usize::from(u16::from_be_bytes([ip[2], ip[3]]));
    let place = match ip[9] {
        1 => 2,
        6 => 16,
        17 => 6,
        _ => return,
    };
    if length < header + place + 2 || ip.len() < length {
        return;
    }
    ip[header + place..header + place + 2].fill(0);
    let mut all = Vec::new();
    if ip[9] != 1 {
        all.extend_from_slice(&ip[12..20]);
        all.extend_from_slice(&[0, ip[9]]);
        all.extend_from_slice(&u16::try_from(length - header).unwrap().to_be_bytes());
    }
    all.extend_from_slice(&ip[header..length]);
    let whole = sum(&all);
    ip[header + place..header + place + 2].copy_from_slice(&whole.to_be_bytes());
}

/// A segment the network sent.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Heard {
    pub(crate) from: (Ip, u16),
    pub(crate) to: u16,
    pub(crate) number: u32,
    pub(crate) flags: u8,
    pub(crate) data: Vec<u8>,
}

pub(crate) const FIN: u8 = 1;
pub(crate) const SYN: u8 = 2;
pub(crate) const RST: u8 = 4;
pub(crate) const ACK: u8 = 0x10;

/// One end of a connection, that of the program.
#[derive(Debug, Clone)]
pub(crate) struct Socket {
    pub(crate) port: u16,
    pub(crate) to: (Ip, u16),
    pub(crate) next: u32,
    pub(crate) heard: u32,
    pub(crate) window: u16,
    pub(crate) got: Vec<u8>,
    pub(crate) ended: bool,
    pub(crate) broken: bool,
}

pub(crate) struct Host<L> {
    pub(crate) link: L,
    pub(crate) ip: Ip,
    router: Mac,
    pub(crate) port: u16,
    pub(crate) sockets: Vec<Socket>,
}

impl<L: Link> Host<L> {
    pub(crate) fn new(link: L) -> Self {
        Self {
            link,
            ip: [0; 4],
            router: [0xff; 6],
            port: 50_000,
            sockets: Vec::new(),
        }
    }

    /// The next frame of a kind, in the time there is for it.
    pub(crate) fn wait<T>(
        &mut self,
        time: Span,
        mut wanted: impl FnMut(&[u8]) -> Option<T>,
    ) -> Option<T> {
        let until = self.link.now() + time;
        loop {
            let frame = self.link.receive(until)?;
            let mine = frame[..6] == CARD || frame[..6] == [0xff; 6];
            if let Some(found) = wanted(&frame).filter(|_| mine) {
                return Some(found);
            }
        }
    }

    pub(crate) fn packet(&self, to: Ip, carries: u8, body: &[u8]) -> Vec<u8> {
        let everybody = to == [255; 4];
        let mut frame = if everybody { [0xff; 6] } else { self.router }.to_vec();
        frame.extend_from_slice(&CARD);
        frame.extend_from_slice(&[8, 0, 0x45, 0]);
        let length = u16::try_from(20 + body.len()).unwrap();
        frame.extend_from_slice(&length.to_be_bytes());
        frame.extend_from_slice(&[0, 1, 0, 0, 255, carries, 0, 0]);
        frame.extend_from_slice(&self.ip);
        frame.extend_from_slice(&to);
        frame.extend_from_slice(body);
        sign(&mut frame);
        frame
    }

    pub(crate) fn datagram(&mut self, from: u16, to: (Ip, u16), content: &[u8]) {
        let length = u16::try_from(8 + content.len()).unwrap();
        let mut body = Vec::new();
        for field in [from, to.1, length, 0] {
            body.extend_from_slice(&field.to_be_bytes());
        }
        body.extend_from_slice(content);
        let frame = self.packet(to.0, 17, &body);
        self.link.send(frame);
    }

    /// The next datagram to a port.
    pub(crate) fn hear_datagram(&mut self, port: u16) -> Option<Vec<u8>> {
        self.wait(Span::from_ms(50), |frame| {
            let mine = frame[12..14] == [8, 0] && frame[23] == 17;
            (mine && frame[36..38] == port.to_be_bytes()).then(|| {
                let mut signed = frame.to_vec();
                sign(&mut signed);
                assert_eq!(signed, frame, "the sums are right");
                frame[42..].to_vec()
            })
        })
    }

    pub(crate) fn card_of(&mut self, ip: Ip) -> Option<Mac> {
        let mut asked = [[0xff; 6], CARD].concat();
        asked.extend_from_slice(&[8, 6, 0, 1, 8, 0, 6, 4, 0, 1]);
        asked.extend_from_slice(&CARD);
        asked.extend_from_slice(&self.ip);
        asked.extend_from_slice(&[0; 6]);
        asked.extend_from_slice(&ip);
        self.link.send(asked);
        self.wait(Span::from_ms(10), |frame| {
            let answer = frame[12..14] == [8, 6] && frame[21] == 2 && frame[28..32] == ip;
            answer.then(|| frame[22..28].try_into().unwrap())
        })
    }

    fn lease_question(&mut self, kind: u8, wants: Option<Ip>) -> Vec<u8> {
        let mut asked = vec![0; 236];
        asked[..8].copy_from_slice(&[1, 1, 6, 0, 0xca, 0xfe, 0, kind]);
        asked[28..34].copy_from_slice(&CARD);
        asked.extend_from_slice(&[99, 130, 83, 99, 53, 1, kind]);
        if let Some(wants) = wants {
            asked.extend_from_slice(&[50, 4]);
            asked.extend_from_slice(&wants);
        }
        asked.push(255);
        self.datagram(68, ([255; 4], 67), &asked);
        let answer = self.hear_datagram(68).expect("somebody lends addresses");
        assert_eq!(answer[4..8], [0xca, 0xfe, 0, kind]);
        answer
    }

    /// Gets an address, and makes sure that nobody else has it.
    pub(crate) fn lease(&mut self) -> Ip {
        let offer = self.lease_question(1, None);
        assert_eq!(offer[240..243], [53, 1, 2]);
        let ip = offer[16..20].try_into().unwrap();
        let answer = self.lease_question(3, Some(ip));
        assert_eq!(answer[240..243], [53, 1, 5]);
        assert_eq!(answer[16..20], ip);
        assert_eq!(self.card_of(ip), None, "nobody has it");
        self.ip = ip;
        let router = [ip[0], ip[1], ip[2], 1];
        self.router = self.card_of(router).expect("there is a router");
        ip
    }

    pub(crate) fn refused_lease(&mut self, wants: Ip) -> bool {
        self.lease_question(3, Some(wants))[242] == 6
    }

    pub(crate) fn resolve(&mut self, name: &str) -> Option<Ip> {
        let mut asked = vec![1, 2, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for label in name.split('.') {
            asked.push(u8::try_from(label.len()).unwrap());
            asked.extend_from_slice(label.as_bytes());
        }
        asked.extend_from_slice(&[0, 0, 1, 0, 1]);
        let router = [self.ip[0], self.ip[1], self.ip[2], 1];
        self.datagram(40_000, (router, 53), &asked);
        let answer = self.hear_datagram(40_000).expect("somebody knows names");
        assert_eq!(answer[..2], [1, 2]);
        match answer[3] & 0xf {
            0 => Some(*answer.last_chunk().unwrap()),
            3 => None,
            other => panic!("an answer of {other}"),
        }
    }

    pub(crate) fn segment(&mut self, socket: usize, flags: u8, data: &[u8]) {
        let one = &self.sockets[socket];
        let mut body = Vec::new();
        body.extend_from_slice(&one.port.to_be_bytes());
        body.extend_from_slice(&one.to.1.to_be_bytes());
        body.extend_from_slice(&one.next.to_be_bytes());
        body.extend_from_slice(&one.heard.to_be_bytes());
        let options: &[u8] = if flags & SYN == 0 {
            &[]
        } else {
            // 1000 bytes at once at most, after something to be skipped.
            &[1, 3, 3, 0, 2, 4, 0x03, 0xe8]
        };
        body.push(u8::try_from((20 + options.len()) * 4).unwrap());
        body.push(flags);
        body.extend_from_slice(&one.window.to_be_bytes());
        body.extend_from_slice(&[0; 4]);
        body.extend_from_slice(options);
        body.extend_from_slice(data);
        let frame = self.packet(one.to.0, 6, &body);
        self.link.send(frame);
    }

    /// The next segment that comes, whoever it is for.
    pub(crate) fn hear_segment(&mut self, time: Span) -> Option<Heard> {
        self.wait(time, |frame| {
            let mine = frame[12..14] == [8, 0] && frame[23] == 6;
            mine.then(|| {
                let mut signed = frame.to_vec();
                sign(&mut signed);
                assert_eq!(signed, frame, "the sums are right");
                let start = 34 + usize::from(frame[46] >> 4) * 4;
                Heard {
                    from: (
                        frame[26..30].try_into().unwrap(),
                        u16::from_be_bytes([frame[34], frame[35]]),
                    ),
                    to: u16::from_be_bytes([frame[36], frame[37]]),
                    number: u32::from_be_bytes(frame[38..42].try_into().unwrap()),
                    flags: frame[47],
                    data: frame[start..].to_vec(),
                }
            })
        })
    }

    /// Asks for a connection, and says what came of it.
    pub(crate) fn call(&mut self, to: Ip, port: u16) -> (usize, Option<Heard>) {
        self.port += 1;
        self.sockets.push(Socket {
            port: self.port,
            to: (to, port),
            next: u32::from(self.port) * 77_777,
            heard: 0,
            window: 5760,
            got: Vec::new(),
            ended: false,
            broken: false,
        });
        let socket = self.sockets.len() - 1;
        self.segment(socket, SYN, &[]);
        self.sockets[socket].next += 1;
        (socket, self.hear_segment(Span::from_ms(100)))
    }

    /// A connection that is open.
    pub(crate) fn connect(&mut self, to: Ip, port: u16) -> usize {
        let (socket, heard) = self.call(to, port);
        let heard = heard.expect("somebody answers");
        assert_eq!(heard.flags, SYN | ACK, "it is taken");
        self.sockets[socket].heard = heard.number.wrapping_add(1);
        self.segment(socket, ACK, &[]);
        socket
    }

    /// Takes a connection somebody asks this program for, on a port.
    pub(crate) fn taken(&mut self, port: u16) -> usize {
        let heard = loop {
            let heard = self.hear_segment(Span::from_ms(100)).expect("it calls");
            if heard.flags == SYN {
                break heard;
            }
            // The last words of the one before.
            self.accept(&heard);
        };
        assert_eq!(heard.data, []);
        self.sockets.push(Socket {
            port,
            to: heard.from,
            next: 4_000_000_000,
            heard: heard.number.wrapping_add(1),
            window: 5760,
            got: Vec::new(),
            ended: false,
            broken: false,
        });
        assert_eq!(heard.to, port);
        let socket = self.sockets.len() - 1;
        self.segment(socket, SYN | ACK, &[]);
        self.sockets[socket].next += 1;
        let heard = self.hear_segment(Span::from_ms(100)).unwrap();
        assert_eq!((heard.flags, heard.data.len()), (ACK, 0));
        socket
    }

    /// Sends bytes, in pieces of 1000.
    pub(crate) fn say(&mut self, socket: usize, data: &[u8]) {
        for piece in data.chunks(1000) {
            self.segment(socket, ACK, piece);
            let next = &mut self.sockets[socket].next;
            *next = next.wrapping_add(u32::try_from(piece.len()).unwrap());
        }
    }

    pub(crate) fn hang_up(&mut self, socket: usize) {
        self.segment(socket, ACK | FIN, &[]);
        let one = &mut self.sockets[socket];
        one.next = one.next.wrapping_add(1);
    }

    /// Takes a segment to the end it is for, and acknowledges it.
    pub(crate) fn accept(&mut self, heard: &Heard) {
        let mut all = self.sockets.iter_mut();
        let mine = |one: &Socket| one.port == heard.to && one.to == heard.from;
        let Some(place) = all.position(|one| mine(one)) else {
            panic!("a segment for nobody: {heard:?}");
        };
        let one = &mut self.sockets[place];
        if heard.flags & RST != 0 {
            one.broken = true;
            return;
        }
        let end = heard.flags & FIN != 0;
        if heard.data.is_empty() && !end {
            return;
        }
        if heard.number == one.heard {
            one.got.extend_from_slice(&heard.data);
            let took = u32::try_from(heard.data.len()).unwrap() + u32::from(end);
            one.heard = one.heard.wrapping_add(took);
            one.ended |= end;
        }
        self.segment(place, ACK, &[]);
    }

    /// Hears what comes for as long as `time`.
    pub(crate) fn listen(&mut self, time: Span) {
        let until = self.link.now() + time;
        while self.link.now() < until {
            if let Some(heard) = self.hear_segment(until - self.link.now()) {
                self.accept(&heard);
            }
        }
    }

    /// What came on a connection, once it is at least so long.
    pub(crate) fn read(&mut self, socket: usize, length: usize) -> Vec<u8> {
        let until = self.link.now() + Span::from_ms(60_000);
        while self.sockets[socket].got.len() < length {
            let left = until - self.link.now();
            let heard = self.hear_segment(left).expect("the rest comes");
            self.accept(&heard);
        }
        std::mem::take(&mut self.sockets[socket].got)
    }

    /// Asks a web server for something and hangs up.
    pub(crate) fn get(&mut self, to: Ip, asked: &str) -> String {
        let socket = self.connect(to, 80);
        self.say(socket, asked.as_bytes());
        let mut text = String::new();
        loop {
            let more = self.read(socket, 1);
            text.push_str(std::str::from_utf8(&more).unwrap());
            let Some((head, content)) = text.split_once("\r\n\r\n") else {
                continue;
            };
            let (_, length) = head.split_once("Content-Length: ").unwrap();
            let length: usize = length.lines().next().unwrap().parse().unwrap();
            if content.len() >= length {
                break;
            }
        }
        self.hang_up(socket);
        self.listen(Span::from_ms(20));
        assert!(self.sockets[socket].ended, "the server hangs up too");
        text
    }
}

/// A packet of MQTT.
pub(crate) fn mqtt(first: u8, parts: &[&[u8]]) -> Vec<u8> {
    let body = parts.concat();
    assert!(body.len() < 128);
    let mut out = vec![first, u8::try_from(body.len()).unwrap()];
    out.extend_from_slice(&body);
    out
}

/// A text of MQTT, with its length before it.
pub(crate) fn text(text: &str) -> Vec<u8> {
    let length = u16::try_from(text.len()).unwrap();
    [&length.to_be_bytes(), text.as_bytes()].concat()
}

/// Who somebody is, for how many seconds it may say nothing, and whether it
/// is forgotten as it goes.
pub(crate) fn hello(name: &str, silence: u8, brief: bool) -> Vec<u8> {
    let flags = if brief { 2 } else { 0 };
    mqtt(0x10, &[&text("MQTT"), &[4, flags, 0, silence], &text(name)])
}
