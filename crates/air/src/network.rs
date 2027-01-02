//! The network behind an access point: a router that hands out addresses and
//! knows names, a server with the services, and, if the caller wants one, a
//! way outside.

use std::collections::VecDeque;

use protobench_contracts::{Span, Time, state};

use crate::{
    asked::{LeaseQuestion, Names, Question, time},
    broker::{Broker, Message},
    browser::{Asking, Browser, Next, Opened},
    frame::{EVERYBODY, Leaving, Mac, is_group},
    ip::{ARP, ICMP, IPV4, Ip, Packet, TCP, UDP, datagram, read_datagram, sum},
    record::record,
    tcp::{Act, Came, Did, Reply, Service, Tcp, Told},
    web::{Page, Web},
};

/// How a network is set up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkSettings {
    /// The first three numbers of its addresses, that all in it share.
    pub net: [u8; 3],
    /// The address of the card of the router, and of that of the server.
    pub router: Mac,
    /// The address of the card of the server.
    pub server: Mac,
    /// The time of day at the start of the run, in seconds since 1970.
    pub clock: u64,
    /// What everything it makes up comes from: the same, the same run.
    pub seed: u64,
    /// Whether there is something past the router. Without it, a connection
    /// to an address outside is refused.
    pub outside: bool,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            net: [192, 168, 1],
            router: [0x02, 0x50, 0x42, 0, 0, 2],
            server: [0x02, 0x50, 0x42, 0, 0, 3],
            // The start of 2026.
            clock: 1_767_225_600,
            seed: 0,
            outside: false,
        }
    }
}

/// A datagram of UDP that no service took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datagram {
    /// When it came.
    pub at: Time,
    /// The address and the port it came from.
    pub from: (Ip, u16),
    /// The address and the port it is for.
    pub to: (Ip, u16),
    /// What it says.
    pub content: Vec<u8>,
}
state!(value Datagram { at, from, to, content });

/// What the program did with a connection to outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutsideEvent {
    /// It asks for the connection, and waits until it is accepted or broken
    /// off.
    Asked,
    /// It sent bytes.
    Sent,
    /// It sends no more. It still hears.
    Ended,
    /// It broke the connection off, or is there no more.
    Lost,
}
state!(
    enum OutsideEvent {
        Asked,
        Sent,
        Ended,
        Lost,
    }
);

/// Something about a connection to outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outside {
    /// The number of the connection. No other ever has it.
    pub connection: u64,
    /// When.
    pub at: Time,
    /// What happened.
    pub event: OutsideEvent,
    /// The address and the port the connection is to.
    pub to: (Ip, u16),
    /// The bytes it sent, if it did.
    pub bytes: Vec<u8>,
}
state!(value Outside { connection, at, event, to, bytes });

/// The network behind an access point.
///
/// Ethernet frames go in with [`take`](Self::take) and come out of
/// [`run`](Self::run). Each answer leaves a fixed time after what caused it,
/// by the constants of this type.
///
/// | who | address | what |
/// |---|---|---|
/// | router | `.1` | DHCP, DNS, SNTP, echo |
/// | server | `.2` | web on 80, MQTT on 1883, SNTP, echo |
/// | stations | from `.100` | one each, always the same |
#[derive(Debug)]
pub struct Network {
    settings: NetworkSettings,
    /// Whether there is something past the router.
    open: bool,
    now: Time,
    names: Names,
    /// Who has which address, and which one was lent to whom.
    neighbours: Vec<(Ip, Mac)>,
    leases: Vec<(Mac, Ip)>,
    /// The number of the next packet.
    number: u16,
    tcp: Tcp,
    web: Web,
    broker: Broker,
    browser: Browser,
    /// What is still to leave, by when it does.
    waiting: VecDeque<Leaving>,
    questions: VecDeque<Question>,
    datagrams: VecDeque<Datagram>,
    outside: Vec<Outside>,
}
state!(struct Network {
    open, now, names, neighbours, leases, number, tcp, web, broker, browser, waiting, questions,
    datagrams, outside
} leaves { settings });

/// The port of each service.
const DNS_PORT: u16 = 53;
const DHCP_PORT: u16 = 67;
const DHCP_CLIENT: u16 = 68;
const WEB_PORT: u16 = 80;
const SNTP_PORT: u16 = 123;
const MQTT_PORT: u16 = 1883;

/// The names the server answers to: its own, and those programs ask the time
/// of.
const NAMES: [&str; 12] = [
    "web.test",
    "mqtt.test",
    "time.test",
    "pool.ntp.org",
    "0.pool.ntp.org",
    "1.pool.ntp.org",
    "2.pool.ntp.org",
    "3.pool.ntp.org",
    "time.nist.gov",
    "time.google.com",
    "time.cloudflare.com",
    "time.windows.com",
];

impl Network {
    /// To answer a question about an address, or an echo.
    pub const ECHO: Span = Span::from_us(200);
    /// To hand out an address, tell what a name is, or tell the time.
    pub const ASKED: Span = Span::from_ms(1);
    /// To answer a request to the web server.
    pub const WEB: Span = Span::from_ms(5);
    /// To pass a message on, or answer one, in the broker.
    pub const BROKER: Span = Span::from_ms(1);

    /// A network with its services, and nobody in it.
    pub fn new(settings: NetworkSettings) -> Self {
        let mut names = Names::default();
        let mut web = Web::default();
        web.set("/", Page::text("Protobench"));
        for name in NAMES {
            names.set(name, Some(host(&settings, 2)));
        }
        Self {
            open: settings.outside,
            now: Time::ZERO,
            names,
            neighbours: Vec::new(),
            leases: Vec::new(),
            number: 0,
            tcp: Tcp::new(settings.seed),
            web,
            broker: Broker::default(),
            browser: Browser::default(),
            waiting: VecDeque::new(),
            questions: VecDeque::new(),
            datagrams: VecDeque::new(),
            outside: Vec::new(),
            settings,
        }
    }

    /// How it was set up.
    pub fn settings(&self) -> &NetworkSettings {
        &self.settings
    }

    /// The address of the router.
    pub fn router(&self) -> Ip {
        host(&self.settings, 1)
    }

    /// The address of the server.
    pub fn server(&self) -> Ip {
        host(&self.settings, 2)
    }

    /// The address lent to a station, once it asked for one.
    pub fn lease(&self, station: Mac) -> Option<Ip> {
        let mut all = self.leases.iter();
        all.find(|(mac, _)| *mac == station).map(|(_, ip)| *ip)
    }

    /// Gives a name an address, or takes the name away.
    pub fn set_name(&mut self, name: &str, address: Option<Ip>) {
        self.names.set(name, address);
    }

    /// Gives every name the network does not know this address, as if all the
    /// Internet were one server; or none, and then there is no such name.
    pub fn set_other_names(&mut self, address: Option<Ip>) {
        self.names.set_others(address);
    }

    /// The names that were asked for, the last [`RECORDS`](crate::RECORDS).
    pub fn questions(&self) -> &VecDeque<Question> {
        &self.questions
    }

    /// The web server.
    pub fn web(&self) -> &Web {
        &self.web
    }

    /// The web server, to change its pages.
    pub fn web_mut(&mut self) -> &mut Web {
        &mut self.web
    }

    /// The MQTT broker.
    pub fn broker(&self) -> &Broker {
        &self.broker
    }

    /// The MQTT broker, to hear what goes by or to ask for a password.
    pub fn broker_mut(&mut self) -> &mut Broker {
        &mut self.broker
    }

    /// The bench publishes a message on the broker, at the instant in it. Who
    /// it is from is not taken from it, and neither is a quality over 1.
    pub fn publish(&mut self, mut message: Message) {
        message.at = message.at.max(self.now);
        self.broker.plan(message);
    }

    /// A browser on this network asks a program for something, at an instant.
    /// Gives its number in [`opened`](Self::opened), or nothing when no
    /// program ever asked for an address.
    ///
    /// The browser has the address of the server, and goes where an answer
    /// sends it when that is the same program.
    pub fn open(&mut self, at: Time, asking: Asking) -> Option<u64> {
        let (_, to) = *self.leases.last()?;
        let at = at.max(self.now);
        Some(self.ask(at, Next::new(to, asking)))
    }

    fn ask(&mut self, at: Time, next: Next) -> u64 {
        let connection = self.tcp.call(at, self.server(), (next.to, next.asked.port));
        self.browser.ask(at, connection, next)
    }

    /// What the browser asked for and what came of it, the last
    /// [`RECORDS`](crate::RECORDS).
    pub fn opened(&self) -> &VecDeque<Opened> {
        self.browser.opened()
    }

    /// The datagrams no service took, wherever they were for: the last
    /// [`RECORDS`](crate::RECORDS). Nobody answers them, but for the caller.
    pub fn datagrams(&self) -> &VecDeque<Datagram> {
        &self.datagrams
    }

    /// Sends a datagram at the instant in it. It goes nowhere when nobody
    /// ever used the address it is for.
    pub fn send_datagram(&mut self, one: &Datagram) {
        let body = datagram(one.from, one.to, &one.content);
        let at = one.at.max(self.now);
        self.send(at, one.from.0, one.to.0, UDP, &body);
    }

    /// Puts the way outside there, or takes it away. The connections there
    /// are stay.
    pub fn set_outside(&mut self, outside: bool) {
        self.open = outside;
    }

    /// What the program did with its connections to outside since the last
    /// time this was asked, in order.
    pub fn take_outside(&mut self) -> Vec<Outside> {
        std::mem::take(&mut self.outside)
    }

    /// Outside takes a connection the program asked for, at an instant.
    ///
    /// This and what follows it happen in the order they were asked for: none
    /// before the one asked before it, and none before now.
    pub fn accept(&mut self, connection: u64, at: Time) {
        self.plan(connection, at, Act::Accept, Vec::new());
    }

    /// Bytes come from outside for the program, at an instant.
    pub fn send_from_outside(&mut self, connection: u64, at: Time, bytes: &[u8]) {
        self.plan(connection, at, Act::Send, bytes.to_vec());
    }

    /// Outside sends no more, from an instant on. It still hears.
    pub fn end_from_outside(&mut self, connection: u64, at: Time) {
        self.plan(connection, at, Act::End, Vec::new());
    }

    /// Outside breaks a connection off, or refuses one the program asked for,
    /// at an instant.
    pub fn break_off(&mut self, connection: u64, at: Time) {
        self.plan(connection, at, Act::Break, Vec::new());
    }

    fn plan(&mut self, connection: u64, at: Time, act: Act, bytes: Vec<u8>) {
        self.tcp.plan(connection, at.max(self.now), act, bytes);
    }

    /// How many connections of TCP are open, or about to be.
    pub fn connections(&self) -> usize {
        self.tcp.open()
    }

    /// The next instant there is something to do, or a frame leaves.
    pub fn next(&self) -> Option<Time> {
        let leaves = self.waiting.front().map(|one| one.at);
        [leaves, self.due()].into_iter().flatten().min()
    }

    /// Does what is due until `now`, and gives the frames that left until
    /// then.
    pub fn run(&mut self, now: Time) -> Vec<Leaving> {
        self.advance(now);
        let done = self.waiting.partition_point(|one| one.at <= now);
        self.waiting.drain(..done).collect()
    }

    /// An Ethernet frame came at that instant. One that makes no sense, or is
    /// for somebody else, is ignored.
    pub fn take(&mut self, at: Time, ethernet: &[u8]) {
        self.advance(at);
        let Some((head, body)) = ethernet.split_first_chunk::<14>() else {
            return;
        };
        let to: Mac = std::array::from_fn(|n| head[n]);
        let from: Mac = std::array::from_fn(|n| head[n + 6]);
        let mine = to == self.settings.router || to == self.settings.server;
        if is_group(from) || !mine && !is_group(to) {
            return;
        }
        match [head[12], head[13]] {
            ARP => self.asked_for_card(from, body),
            IPV4 => {
                if let Some(packet) = Packet::read(body) {
                    self.packet(from, &packet);
                }
            }
            _ => {}
        }
    }

    /// The next instant a service does something by itself.
    fn due(&self) -> Option<Time> {
        let all = [self.tcp.next(), self.broker.next()];
        all.into_iter().flatten().min()
    }

    fn advance(&mut self, to: Time) {
        while let Some(due) = self.due().filter(|due| *due <= to) {
            self.now = self.now.max(due);
            if self.tcp.next() == Some(due) {
                let came = self.tcp.run(due);
                self.came(came);
            } else {
                let replies = self.broker.run(due);
                self.reply(Self::BROKER, replies);
            }
        }
        self.now = self.now.max(to);
    }

    fn is_here(&self, ip: Ip) -> bool {
        ip[..3] == self.settings.net
    }

    /// Learns that somebody has an address, when it can have it.
    fn meet(&mut self, ip: Ip, mac: Mac) {
        let mine = ip == self.router() || ip == self.server();
        if !self.is_here(ip) || mine || matches!(ip[3], 0 | 255) {
            return;
        }
        self.neighbours.retain(|(one, _)| *one != ip);
        self.neighbours.push((ip, mac));
    }

    /// Sends a packet at an instant to whoever has the address.
    fn send(&mut self, at: Time, from: Ip, to: Ip, carries: u8, body: &[u8]) {
        let lent = || self.leases.iter().find(|(_, ip)| *ip == to);
        let card = match to {
            [255, 255, 255, 255] | [_, _, _, 255] => Some(EVERYBODY),
            _ => {
                let mut all = self.neighbours.iter();
                let met = all.find(|(ip, _)| *ip == to).map(|(_, mac)| *mac);
                met.or_else(|| lent().map(|(mac, _)| *mac))
            }
        };
        if let Some(card) = card {
            self.send_to(at, card, from, to, carries, body);
        }
    }

    fn send_to(&mut self, at: Time, card: Mac, from: Ip, to: Ip, carries: u8, body: &[u8]) {
        let packet = Packet {
            from,
            to,
            carries,
            body,
        };
        // What comes from outside comes by the router.
        let mine = if from == self.server() {
            self.settings.server
        } else {
            self.settings.router
        };
        self.number = self.number.wrapping_add(1);
        let frame = packet.write(mine, card, self.number);
        self.leave(at, frame);
    }

    fn leave(&mut self, at: Time, frame: Vec<u8>) {
        let place = self.waiting.partition_point(|one| one.at <= at);
        self.waiting.insert(place, Leaving { at, frame });
    }

    /// Somebody asks who has an address, or says that it does.
    fn asked_for_card(&mut self, from: Mac, body: &[u8]) {
        let Some(asked) = body.first_chunk::<28>() else {
            return;
        };
        if asked[..7] != [0, 1, 8, 0, 6, 4, 0] {
            return;
        }
        let who: Ip = std::array::from_fn(|n| asked[14 + n]);
        let wanted: Ip = std::array::from_fn(|n| asked[24 + n]);
        self.meet(who, from);
        // Nobody answers for the address of another: a station asks for its
        // own to be sure that it is the only one with it.
        let card = if wanted == self.router() {
            self.settings.router
        } else if wanted == self.server() {
            self.settings.server
        } else {
            return;
        };
        if asked[7] != 1 {
            return;
        }
        let mut answer = [&from[..], &card, &ARP].concat();
        answer.extend_from_slice(&[0, 1, 8, 0, 6, 4, 0, 2]);
        answer.extend_from_slice(&card);
        answer.extend_from_slice(&wanted);
        answer.extend_from_slice(&asked[8..18]);
        self.leave(self.now + Self::ECHO, answer);
    }

    fn packet(&mut self, card: Mac, packet: &Packet<'_>) {
        self.meet(packet.from, card);
        let mine = packet.to == self.router() || packet.to == self.server();
        match packet.carries {
            // An echo is the same back, but for the first byte and the sum.
            ICMP if mine && packet.body.len() >= 8 => {
                if packet.body[..2] != [8, 0] || sum(&[packet.body]) != 0 {
                    return;
                }
                let mut body = packet.body.to_vec();
                body[..4].fill(0);
                let sum = sum(&[&body]);
                body[2..4].copy_from_slice(&sum.to_be_bytes());
                let at = self.now + Self::ECHO;
                self.send(at, packet.to, packet.from, ICMP, &body);
            }
            UDP => {
                if let Some((from, to, content)) = read_datagram(packet) {
                    let (from, to) = ((packet.from, from), (packet.to, to));
                    self.datagram(from, to, content);
                }
            }
            TCP => {
                let (server, outside) = (self.server(), self.open);
                let net = self.settings.net;
                let came = self.tcp.take(self.now, packet, |ip, port| {
                    if ip == server {
                        match port {
                            WEB_PORT => Some(Service::Web),
                            MQTT_PORT => Some(Service::Broker),
                            _ => None,
                        }
                    } else {
                        // Not the router, nor what is no address of anybody.
                        let there = ip[..3] != net && !matches!(ip[0], 0 | 127 | 224..);
                        (outside && there).then_some(Service::Outside)
                    }
                });
                self.came(came);
            }
            _ => {}
        }
    }

    fn datagram(&mut self, from: (Ip, u16), to: (Ip, u16), content: &[u8]) {
        let at = self.now + Self::ASKED;
        let mine = to.0 == self.router() || to.0 == self.server();
        match to.1 {
            DHCP_PORT if to.0 == self.router() || to.0 == [255; 4] => self.lend(content),
            DNS_PORT if to.0 == self.router() => {
                if let Some((name, answer, body)) = self.names.answer(content) {
                    let question = Question {
                        at: self.now,
                        from: from.0,
                        name,
                        answer,
                    };
                    record(&mut self.questions, question);
                    self.send(at, to.0, from.0, UDP, &datagram(to, from, &body));
                }
            }
            SNTP_PORT if mine => {
                if let Some(body) = time(content, self.settings.clock, self.now, at) {
                    self.send(at, to.0, from.0, UDP, &datagram(to, from, &body));
                }
            }
            _ => {
                let one = Datagram {
                    at: self.now,
                    from,
                    to,
                    content: content.to_vec(),
                };
                record(&mut self.datagrams, one);
            }
        }
    }

    /// Somebody asks for an address.
    fn lend(&mut self, content: &[u8]) {
        let Some(question) = LeaseQuestion::read(content) else {
            return;
        };
        let client = question.client;
        let lent = self.lease(client).or_else(|| {
            let number = u8::try_from(self.leases.len()).ok()?;
            let last = number.checked_add(100).filter(|last| *last < 255)?;
            Some(host(&self.settings, last))
        });
        let Some(lent) = lent.filter(|_| !is_group(client)) else {
            return;
        };
        let router = self.router();
        let Some((body, to)) = question.answer(lent, router) else {
            return;
        };
        if self.lease(client).is_none() {
            self.leases.push((client, lent));
        }
        let body = datagram((router, DHCP_PORT), (to, DHCP_CLIENT), &body);
        // It has no address yet, and would not answer to who asks for its
        // card.
        let card = if to == [255; 4] { EVERYBODY } else { client };
        let at = self.now + Self::ASKED;
        self.send_to(at, card, router, to, UDP, &body);
    }

    /// Takes what came of a connection where it goes.
    fn came(&mut self, came: Came) {
        for sent in came.sent {
            let ends = sent.ends;
            self.send(sent.at, ends.near.0, ends.far.0, TCP, &sent.segment);
        }
        for told in came.told {
            match told.service {
                Service::Web => {
                    let replies = self.web.told(self.now, &told);
                    self.reply(Self::WEB, replies);
                }
                Service::Broker => {
                    let replies = self.broker.told(self.now, &told);
                    self.reply(Self::BROKER, replies);
                }
                Service::Outside => self.tell_outside(told),
                Service::Browser => {
                    let (replies, next) = self.browser.told(self.now, &told);
                    self.reply(Span::default(), replies);
                    if let Some(next) = next {
                        self.ask(self.now, next);
                    }
                }
            }
        }
    }

    fn tell_outside(&mut self, told: Told) {
        let event = match told.did {
            Did::Ask => OutsideEvent::Asked,
            Did::Send => OutsideEvent::Sent,
            Did::End => OutsideEvent::Ended,
            Did::Lose | Did::Refuse | Did::Miss => OutsideEvent::Lost,
        };
        self.outside.push(Outside {
            connection: told.connection,
            at: self.now,
            event,
            to: told.ends.near,
            bytes: told.bytes,
        });
    }

    fn reply(&mut self, delay: Span, replies: Vec<Reply>) {
        for one in replies {
            self.tcp
                .plan(one.connection, self.now + delay, one.act, one.bytes);
        }
    }
}

/// The address of that number in a network.
fn host(settings: &NetworkSettings, number: u8) -> Ip {
    let [a, b, c] = settings.net;
    [a, b, c, number]
}
