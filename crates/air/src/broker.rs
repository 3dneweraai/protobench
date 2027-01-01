//! An MQTT 3.1.1 broker: who publishes what, and who hears it.
//!
//! It takes messages with any quality of service, and gives them with 0 or 1:
//! whoever asks for 2 is told that it gets 1.

use std::collections::VecDeque;

use protobench_contracts::{Span, Time, state};

use crate::{
    record::{RECORDS, record},
    tcp::{Did, Reply, Told},
};

/// The longest packet it takes.
const LONGEST: usize = 256 * 1024;
/// How many messages wait for a client that is away.
const HELD: usize = 100;
/// The most clients that are away it remembers, topics it keeps a message of,
/// and topics a client hears: a program that makes up new ones for ever does
/// not fill the computer. The first there was makes room.
const MANY: usize = 1000;

/// A message on a topic.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    /// When the broker got it.
    pub at: Time,
    /// The name of the client that sent it, or nothing for the bench.
    pub from: String,
    /// Where to.
    pub topic: String,
    /// What it says.
    pub content: Vec<u8>,
    /// 0 for one that is sent once and forgotten, 1 for one that is sent
    /// until it is acknowledged, 2 for one that comes exactly once.
    pub quality: u8,
    /// Whether the broker keeps it for whoever asks for the topic later.
    pub kept: bool,
}
state!(value Message { at, from, topic, content, quality, kept });

/// A client, there or away.
#[derive(Debug)]
struct Client {
    name: String,
    /// Whether it is forgotten as soon as it is gone.
    brief: bool,
    /// Its connection, while there is one.
    connection: Option<u64>,
    /// What is said in its name if it goes without saying goodbye.
    will: Option<Message>,
    /// What it hears, and with which quality at most.
    filters: Vec<(String, u8)>,
    /// The number of the last message that waits for an answer, those that
    /// do, and those of its own that it has yet to let go of.
    number: u16,
    unanswered: Vec<(u16, Message)>,
    taken: Vec<u16>,
}
state!(value Client { name, brief, connection, will, filters, number, unanswered, taken });

/// A connection to the broker.
#[derive(Debug)]
struct Link {
    connection: u64,
    came: Vec<u8>,
    /// The name of the client, once it said who it is.
    client: Option<String>,
    /// How long it may say nothing, and when it said something last.
    silence: Option<Span>,
    last: Time,
}
state!(value Link { connection, came, client, silence, last });

/// The bench as one that hears.
#[derive(Debug)]
struct Listener {
    number: u64,
    filter: String,
    heard: VecDeque<Message>,
}
state!(value Listener { number, filter, heard });

/// The MQTT broker.
#[derive(Debug, Default)]
pub struct Broker {
    /// The name and the password every client has to give, if any.
    login: Option<(String, String)>,
    links: Vec<Link>,
    clients: Vec<Client>,
    kept: Vec<Message>,
    messages: VecDeque<Message>,
    listeners: Vec<Listener>,
    /// How many names and listeners it gave a number.
    given: u64,
    /// What the bench is to publish, by when.
    plans: VecDeque<Message>,
}
state!(struct Broker { login, links, clients, kept, messages, listeners, given, plans });

/// What is wrong with what a client sent: its connection ends.
#[derive(Debug)]
struct Wrong;

/// The kinds of packet.
const CONNECT: u8 = 1;
const CONNACK: u8 = 2;
const PUBLISH: u8 = 3;
const PUBACK: u8 = 4;
const PUBREC: u8 = 5;
const PUBREL: u8 = 6;
const PUBCOMP: u8 = 7;
const SUBSCRIBE: u8 = 8;
const SUBACK: u8 = 9;
const UNSUBSCRIBE: u8 = 10;
const UNSUBACK: u8 = 11;
const PINGREQ: u8 = 12;
const PINGRESP: u8 = 13;
const DISCONNECT: u8 = 14;

impl Broker {
    /// The name and the password every client has to give from here on, or
    /// `None` to let everybody in.
    pub fn set_login(&mut self, login: Option<(String, String)>) {
        self.login = login;
    }

    /// The messages it got, the last [`RECORDS`]: those of the clients, those
    /// of the bench and the last wills.
    pub fn messages(&self) -> &VecDeque<Message> {
        &self.messages
    }

    /// The names of the clients that are connected.
    pub fn clients(&self) -> impl Iterator<Item = &str> {
        let all = self.clients.iter();
        all.filter(|client| client.connection.is_some())
            .map(|client| &client.name[..])
    }

    /// What the clients that are connected hear, as they asked for it.
    pub fn heard_by(&self, client: &str) -> impl Iterator<Item = &str> {
        let all = self.clients.iter().filter(move |one| one.name == client);
        all.flat_map(|one| one.filters.iter().map(|(filter, _)| &filter[..]))
    }

    /// The message it keeps on a topic.
    pub fn kept(&self, topic: &str) -> Option<&Message> {
        self.kept.iter().find(|one| one.topic == topic)
    }

    /// The bench hears what goes by on the topics of a filter from here on,
    /// and what is kept on them. Gives the number to ask for it by.
    pub fn listen(&mut self, filter: &str) -> u64 {
        self.given += 1;
        let kept = self.kept.iter().filter(|one| matches(filter, &one.topic));
        self.listeners.push(Listener {
            number: self.given,
            filter: filter.into(),
            heard: kept.cloned().collect(),
        });
        self.given
    }

    /// What the bench heard since the last time, by the number of who
    /// listens: the last [`RECORDS`].
    pub fn heard(&mut self, number: u64) -> Vec<Message> {
        let mut all = self.listeners.iter_mut();
        let one = all.find(|one| one.number == number);
        one.map(|one| one.heard.drain(..).collect())
            .unwrap_or_default()
    }

    /// The bench hears no more by that number.
    pub fn stop_listening(&mut self, number: u64) {
        self.listeners.retain(|one| one.number != number);
    }

    /// The bench is to publish a message, at the instant in it.
    pub(crate) fn plan(&mut self, mut message: Message) {
        message.from.clear();
        message.quality = message.quality.min(1);
        let place = self.plans.partition_point(|one| one.at <= message.at);
        self.plans.insert(place, message);
    }

    /// The next instant it does something by itself.
    pub(crate) fn next(&self) -> Option<Time> {
        let silent = self.links.iter().filter_map(Link::ends);
        silent.chain(self.plans.front().map(|one| one.at)).min()
    }

    /// Does the first thing that is due at `at`.
    pub(crate) fn run(&mut self, at: Time) -> Vec<Reply> {
        let mut out = Vec::new();
        let silent = |link: &&Link| link.ends().is_some_and(|ends| ends <= at);
        if self.plans.front().is_some_and(|one| one.at <= at) {
            if let Some(message) = self.plans.pop_front() {
                self.publish(message, &mut out);
            }
        } else if let Some(connection) = self.links.iter().find(silent).map(|one| one.connection) {
            out.push(Reply::end(connection));
            self.leaves(at, connection, false, &mut out);
        }
        out
    }

    pub(crate) fn told(&mut self, at: Time, told: &Told) -> Vec<Reply> {
        let connection = told.connection;
        let mut out = Vec::new();
        match told.did {
            Did::Ask => self.links.push(Link {
                connection,
                came: Vec::new(),
                client: None,
                silence: None,
                last: at,
            }),
            Did::Lose => self.leaves(at, connection, false, &mut out),
            Did::End => {
                out.push(Reply::end(connection));
                self.leaves(at, connection, false, &mut out);
            }
            Did::Send => {
                if let Some(link) = self.link(connection) {
                    link.last = at;
                    link.came.extend_from_slice(&told.bytes);
                }
                // Until there is no whole packet, or no connection any more.
                while let Some(link) = self.link(connection) {
                    // Who does not start by saying who it is speaks something
                    // else.
                    let stranger = link.client.is_none()
                        && link.came.first().is_some_and(|one| *one != CONNECT << 4);
                    let next = if stranger {
                        Err(Wrong)
                    } else {
                        packet(&mut link.came)
                    };
                    let (first, body) = match next {
                        Ok(Some(packet)) => packet,
                        Ok(None) => break,
                        Err(Wrong) => {
                            self.hang_up(at, connection, false, &mut out);
                            break;
                        }
                    };
                    if self.packet(at, connection, first, &body, &mut out).is_err() {
                        self.hang_up(at, connection, false, &mut out);
                    }
                }
            }
            // It asks for none: who comes to it does.
            Did::Refuse | Did::Miss => {}
        }
        out
    }

    fn link(&mut self, connection: u64) -> Option<&mut Link> {
        let mut all = self.links.iter_mut();
        all.find(|link| link.connection == connection)
    }

    fn hang_up(&mut self, at: Time, connection: u64, well: bool, out: &mut Vec<Reply>) {
        self.leaves(at, connection, well, out);
        out.push(Reply::end(connection));
    }

    /// A connection is no more. What its client wanted said is said, unless
    /// it went well.
    fn leaves(&mut self, at: Time, connection: u64, well: bool, out: &mut Vec<Reply>) {
        self.links.retain(|link| link.connection != connection);
        let mut all = self.clients.iter();
        let Some(place) = all.position(|one| one.connection == Some(connection)) else {
            return;
        };
        let client = &mut self.clients[place];
        client.connection = None;
        let will = client.will.take().filter(|_| !well);
        if client.brief {
            self.clients.remove(place);
        }
        if let Some(mut will) = will {
            will.at = at;
            self.publish(will, out);
        }
    }

    fn packet(
        &mut self,
        at: Time,
        connection: u64,
        first: u8,
        body: &[u8],
        out: &mut Vec<Reply>,
    ) -> Result<(), Wrong> {
        let kind = first >> 4;
        // All but one kind have the same four bits after it.
        let bits = match kind {
            PUBLISH => first & 0xf,
            PUBREL | SUBSCRIBE | UNSUBSCRIBE => 2,
            _ => 0,
        };
        if first & 0xf != bits {
            return Err(Wrong);
        }
        let name = self.link(connection).and_then(|link| link.client.clone());
        let Some(name) = name else {
            return match kind {
                CONNECT => self.connect(at, connection, body, out),
                _ => Err(Wrong),
            };
        };
        let mut all = self.clients.iter_mut();
        let client = all.find(|one| one.name == name).ok_or(Wrong)?;
        let mut body = Body(body);
        match kind {
            PUBLISH => {
                let quality = first >> 1 & 3;
                let topic = body.text()?;
                if topic.is_empty() || topic.contains(['+', '#']) || quality == 3 {
                    return Err(Wrong);
                }
                let mut again = false;
                if quality > 0 {
                    let number = body.number()?;
                    if quality == 2 {
                        again = client.taken.contains(&number);
                        if !again {
                            client.taken.push(number);
                        }
                    }
                    let kind = if quality == 1 { PUBACK } else { PUBREC };
                    out.push(reply(connection, kind << 4, &number.to_be_bytes()));
                }
                if !again {
                    let message = Message {
                        at,
                        from: name,
                        topic,
                        content: body.0.to_vec(),
                        quality,
                        kept: first & 1 == 1,
                    };
                    self.publish(message, out);
                }
            }
            PUBREL => {
                let number = body.number()?;
                client.taken.retain(|one| *one != number);
                out.push(reply(connection, PUBCOMP << 4, &number.to_be_bytes()));
            }
            PUBACK => {
                let number = body.number()?;
                client.unanswered.retain(|(one, _)| *one != number);
            }
            SUBSCRIBE => {
                let number = body.number()?;
                let mut answer = number.to_be_bytes().to_vec();
                let mut wanted = Vec::new();
                while !body.0.is_empty() {
                    let filter = body.text()?;
                    let quality = body.byte()?;
                    if quality > 2 {
                        return Err(Wrong);
                    }
                    let quality = quality.min(1);
                    if !is_filter(&filter) {
                        answer.push(0x80);
                        continue;
                    }
                    client.filters.retain(|(one, _)| *one != filter);
                    if client.filters.len() >= MANY {
                        answer.push(0x80);
                        continue;
                    }
                    answer.push(quality);
                    client.filters.push((filter.clone(), quality));
                    wanted.push((filter, quality));
                }
                if answer.len() == 2 {
                    return Err(Wrong);
                }
                out.push(reply(connection, SUBACK << 4, &answer));
                for (filter, quality) in wanted {
                    for message in self.kept.iter().filter(|one| matches(&filter, &one.topic)) {
                        client.give(message, quality, true, out);
                    }
                }
            }
            UNSUBSCRIBE => {
                let number = body.number()?;
                if body.0.is_empty() {
                    return Err(Wrong);
                }
                while !body.0.is_empty() {
                    let filter = body.text()?;
                    client.filters.retain(|(one, _)| *one != filter);
                }
                out.push(reply(connection, UNSUBACK << 4, &number.to_be_bytes()));
            }
            PINGREQ => out.push(reply(connection, PINGRESP << 4, &[])),
            DISCONNECT => self.hang_up(at, connection, true, out),
            _ => return Err(Wrong),
        }
        Ok(())
    }

    fn connect(
        &mut self,
        at: Time,
        connection: u64,
        body: &[u8],
        out: &mut Vec<Reply>,
    ) -> Result<(), Wrong> {
        let mut body = Body(body);
        let version = (body.text()?, body.byte()?);
        let flags = body.byte()?;
        let silence = u64::from(body.number()?);
        let refuse = |why: u8| reply(connection, CONNACK << 4, &[0, why]);
        if !matches!((&version.0[..], version.1), ("MQTT", 4) | ("MQIsdp", 3)) {
            out.push(refuse(1));
            return Err(Wrong);
        }
        let brief = flags & 2 != 0;
        let mut name = body.text()?;
        let will_quality = flags >> 3 & 3;
        if flags & 1 != 0 || will_quality == 3 || flags & 4 == 0 && flags & 0x38 != 0 {
            return Err(Wrong);
        }
        let mut will = None;
        if flags & 4 != 0 {
            let topic = body.text()?;
            let content = body.bytes()?.to_vec();
            if topic.is_empty() || topic.contains(['+', '#']) {
                return Err(Wrong);
            }
            will = Some((topic, content));
        }
        let mut field = |bit: u8| match flags & bit {
            0 => Ok(None),
            _ => body.bytes().map(Some),
        };
        let (user, password) = (field(0x80)?, field(0x40)?);
        if name.is_empty() && !brief {
            out.push(refuse(2));
            return Err(Wrong);
        }
        if let Some((right, secret)) = &self.login
            && (user != Some(right.as_bytes()) || password != Some(secret.as_bytes()))
        {
            out.push(refuse(4));
            return Err(Wrong);
        }
        if name.is_empty() {
            self.given += 1;
            name = format!("client-{}", self.given);
        }
        // The one that was there with that name has to go.
        let all = self.clients.iter();
        let other = all
            .filter(|one| one.name == name)
            .find_map(|one| one.connection);
        if let Some(other) = other {
            self.hang_up(at, other, false, out);
        }
        if brief {
            self.clients.retain(|one| one.name != name);
        }
        let place = self.clients.iter().position(|one| one.name == name);
        let known = place.is_some();
        let place = place.unwrap_or_else(|| {
            if self.clients.len() >= MANY
                && let Some(away) = self.clients.iter().position(|one| one.connection.is_none())
            {
                self.clients.remove(away);
            }
            self.clients.push(Client {
                name: name.clone(),
                brief,
                connection: None,
                will: None,
                filters: Vec::new(),
                number: 0,
                unanswered: Vec::new(),
                taken: Vec::new(),
            });
            self.clients.len() - 1
        });
        let client = &mut self.clients[place];
        client.connection = Some(connection);
        client.will = will.map(|(topic, content)| Message {
            at,
            from: name.clone(),
            topic,
            content,
            quality: will_quality,
            kept: flags & 0x20 != 0,
        });
        out.push(reply(connection, CONNACK << 4, &[u8::from(known), 0]));
        // What it did not answer before it went, once more.
        for (number, message) in &client.unanswered {
            out.push(delivery(connection, message, Some(*number), known, false));
        }
        if let Some(link) = self.link(connection) {
            link.client = Some(name);
            // As long as it said and half as long again.
            link.silence = (silence > 0).then(|| Span::from_ms(silence * 1500));
        }
        Ok(())
    }

    /// Gives a message to whoever hears its topic.
    fn publish(&mut self, message: Message, out: &mut Vec<Reply>) {
        if message.kept {
            self.kept.retain(|one| one.topic != message.topic);
            // One that says nothing only takes away the one there was.
            if !message.content.is_empty() {
                if self.kept.len() >= MANY {
                    self.kept.remove(0);
                }
                self.kept.push(message.clone());
            }
        }
        for client in &mut self.clients {
            let mine = client.filters.iter();
            let quality = mine
                .filter(|(filter, _)| matches(filter, &message.topic))
                .map(|(_, quality)| *quality)
                .max();
            if let Some(quality) = quality {
                client.give(&message, quality, false, out);
            }
        }
        for one in &mut self.listeners {
            if matches(&one.filter, &message.topic) {
                record(&mut one.heard, message.clone());
            }
        }
        record(&mut self.messages, message);
    }
}

impl Link {
    /// When it has been silent for too long.
    fn ends(&self) -> Option<Time> {
        self.silence.map(|silence| self.last + silence)
    }
}

impl Client {
    fn give(&mut self, message: &Message, quality: u8, kept: bool, out: &mut Vec<Reply>) {
        let mut number = None;
        if quality.min(message.quality) > 0 {
            let limit = match self.connection {
                Some(_) => RECORDS,
                None => HELD,
            };
            if self.unanswered.len() >= limit {
                self.unanswered.remove(0);
            }
            // 0 is the number of none.
            self.number = self.number.checked_add(1).unwrap_or(1);
            self.unanswered.push((self.number, message.clone()));
            number = Some(self.number);
        }
        if let Some(connection) = self.connection {
            out.push(delivery(connection, message, number, false, kept));
        }
    }
}

/// The packet that gives a message to a client, with a number when it is to
/// be answered.
fn delivery(
    connection: u64,
    message: &Message,
    number: Option<u16>,
    again: bool,
    kept: bool,
) -> Reply {
    let first = PUBLISH << 4 | u8::from(again) << 3 | u8::from(number.is_some()) << 1;
    let topic = message.topic.as_bytes();
    let length = u16::try_from(topic.len()).unwrap_or(u16::MAX);
    let mut body = length.to_be_bytes().to_vec();
    body.extend_from_slice(topic);
    if let Some(number) = number {
        body.extend_from_slice(&number.to_be_bytes());
    }
    body.extend_from_slice(&message.content);
    reply(connection, first | u8::from(kept), &body)
}

fn reply(connection: u64, first: u8, body: &[u8]) -> Reply {
    let mut out = vec![first];
    let mut left = body.len();
    loop {
        let low = u8::try_from(left % 128).unwrap_or(0);
        left /= 128;
        out.push(if left > 0 { low | 0x80 } else { low });
        if left == 0 {
            break;
        }
    }
    out.extend_from_slice(body);
    Reply::send(connection, out)
}

/// Takes the first packet off what came: its first byte and what it says.
fn packet(came: &mut Vec<u8>) -> Result<Option<(u8, Vec<u8>)>, Wrong> {
    let mut length = 0;
    for place in 0..4 {
        let Some(byte) = came.get(1 + place) else {
            return Ok(None);
        };
        length |= usize::from(byte & 0x7f) << (7 * place);
        if byte & 0x80 == 0 {
            if length > LONGEST {
                return Err(Wrong);
            }
            let start = 2 + place;
            if came.len() < start + length {
                return Ok(None);
            }
            let first = came[0];
            let body = came[start..start + length].to_vec();
            came.drain(..start + length);
            return Ok(Some((first, body)));
        }
    }
    Err(Wrong)
}

/// What a packet says, read from its start.
struct Body<'a>(&'a [u8]);

impl<'a> Body<'a> {
    fn byte(&mut self) -> Result<u8, Wrong> {
        let (first, rest) = self.0.split_first().ok_or(Wrong)?;
        self.0 = rest;
        Ok(*first)
    }

    fn number(&mut self) -> Result<u16, Wrong> {
        let (first, rest) = self.0.split_first_chunk().ok_or(Wrong)?;
        self.0 = rest;
        Ok(u16::from_be_bytes(*first))
    }

    fn bytes(&mut self) -> Result<&'a [u8], Wrong> {
        let length = usize::from(self.number()?);
        let (first, rest) = self.0.split_at_checked(length).ok_or(Wrong)?;
        self.0 = rest;
        Ok(first)
    }

    fn text(&mut self) -> Result<String, Wrong> {
        let bytes = self.bytes()?.to_vec();
        let text = String::from_utf8(bytes).map_err(|_| Wrong)?;
        if text.contains('\0') {
            Err(Wrong)
        } else {
            Ok(text)
        }
    }
}

/// Whether a filter is written as one: `+` is a whole level, and `#` the
/// whole last one.
fn is_filter(filter: &str) -> bool {
    let last = filter.matches('/').count();
    let level = |(n, level): (usize, &str)| match level {
        "+" => true,
        "#" => n == last,
        _ => !level.contains(['+', '#']),
    };
    !filter.is_empty() && filter.split('/').enumerate().all(level)
}

/// Whether a topic is one of those of a filter.
fn matches(filter: &str, topic: &str) -> bool {
    // Those that start with `$` are of the broker itself.
    if topic.starts_with('$') && filter.starts_with(['+', '#']) {
        return false;
    }
    let mut levels = topic.split('/');
    for wanted in filter.split('/') {
        if wanted == "#" {
            return true;
        }
        match levels.next() {
            Some(level) if wanted == "+" || wanted == level => {}
            _ => return false,
        }
    }
    levels.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filter_takes_the_topics_the_standard_says() {
        for (filter, topic, takes) in [
            ("a/b", "a/b", true),
            ("a/b", "a/B", false),
            ("a/#", "a", true),
            ("a/#", "a/b/c", true),
            ("#", "a/b", true),
            ("#", "$SYS/up", false),
            ("+/up", "$SYS/up", false),
            ("$SYS/#", "$SYS/up", true),
            ("a/+", "a/b", true),
            ("a/+", "a", false),
            ("a/+", "a/b/c", false),
            ("a/+", "a/", true),
            ("+/+", "/a", true),
            ("+", "/a", false),
        ] {
            assert_eq!(matches(filter, topic), takes, "{filter} {topic}");
        }
        for (filter, good) in [
            ("a/+/c", true),
            ("#", true),
            ("a/#/c", false),
            ("a+", false),
            ("a/b#", false),
            ("", false),
        ] {
            assert_eq!(is_filter(filter), good, "{filter}");
        }
    }

    #[test]
    fn a_packet_is_taken_only_when_it_is_whole() {
        let mut long = vec![0x30, 0x80, 0x01];
        long.resize(3 + 128, 7);
        for end in 0..long.len() {
            assert!(matches!(packet(&mut long[..end].to_vec()), Ok(None)));
        }
        long.push(0xc0);
        let (first, body) = packet(&mut long).unwrap().unwrap();
        assert_eq!((first, body.len(), &long[..]), (0x30, 128, &[0xc0][..]));
        assert!(packet(&mut vec![0x30, 0xff, 0xff, 0xff, 0xff, 1]).is_err());
        assert!(packet(&mut vec![0x30, 0xff, 0xff, 0xff, 0x7f]).is_err());
    }
}
