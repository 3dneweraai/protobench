//! Who opens the pages a program serves: a browser on the same network, that
//! asks, hears the whole answer and goes where it is sent.

use std::{collections::VecDeque, fmt::Write as _};

use protobench_contracts::{Time, state};

use crate::{
    ip::Ip,
    record::record,
    tcp::{Did, Reply, Told},
    web::{CONTENT, HEAD, head, pieces},
};

/// How many times in a row it goes where an answer sends it.
const TURNS: u8 = 5;

/// Something to ask a program for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asking {
    /// The port it listens on: 80 for most.
    pub port: u16,
    /// What for: `GET`, `POST`.
    pub method: String,
    /// The path, with what comes after its `?`.
    pub path: String,
    /// What kind of content is sent, as
    /// `application/x-www-form-urlencoded`. Nothing is said of none.
    pub kind: String,
    /// What it is sent.
    pub content: Vec<u8>,
}
state!(value Asking { port, method, path, kind, content });

impl Asking {
    /// A page, as by writing its path in a browser.
    pub fn page(path: &str) -> Self {
        Self {
            port: 80,
            method: "GET".into(),
            path: path.into(),
            kind: String::new(),
            content: Vec::new(),
        }
    }

    fn write(&self, to: Ip) -> Vec<u8> {
        let [a, b, c, d] = to;
        let mut out = format!(
            "{} {} HTTP/1.1\r\nHost: {a}.{b}.{c}.{d}",
            self.method, self.path
        );
        if self.port != 80 {
            let _ = write!(out, ":{}", self.port);
        }
        out += "\r\nUser-Agent: Protobench\r\nAccept: */*\r\nConnection: close\r\n";
        if !self.kind.is_empty() {
            let _ = write!(out, "Content-Type: {}\r\n", self.kind);
        }
        if !self.content.is_empty() || self.method == "POST" {
            let _ = write!(out, "Content-Length: {}\r\n", self.content.len());
        }
        let mut out = (out + "\r\n").into_bytes();
        out.extend_from_slice(&self.content);
        out
    }
}

/// How something that was asked for went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Went {
    /// The program has yet to answer, or to say all of it.
    Waiting,
    /// It answered.
    Answered,
    /// Nobody listens on that port.
    Refused,
    /// Nobody was heard from that address.
    Silent,
    /// The connection ended before the answer did.
    Broken,
    /// What came is no answer of HTTP, or has no end.
    Nonsense,
}
state!(
    enum Went {
        Waiting,
        Answered,
        Refused,
        Silent,
        Broken,
        Nonsense,
    }
);

/// Something a program was asked for, and what it answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    /// Its number. No other ever has it.
    pub number: u64,
    /// The one whose answer sent the browser here, if it was one.
    pub after: Option<u64>,
    /// When it was asked for.
    pub at: Time,
    /// The address of the program.
    pub to: Ip,
    /// What for.
    pub asked: Asking,
    /// How it went.
    pub went: Went,
    /// When that was known.
    pub over: Option<Time>,
    /// The number of the answer: 200 for well, 0 when there is none.
    pub status: u16,
    /// The name and the value of each header of the answer, as they came.
    pub headers: Vec<(String, String)>,
    /// The content of the answer.
    pub content: Vec<u8>,
}
state!(value Opened {
    number, after, at, to, asked, went, over, status, headers, content
});

impl Opened {
    /// The value of a header of the answer, by its name in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut all = self.headers.iter();
        all.find(|(one, _)| one.eq_ignore_ascii_case(name))
            .map(|(_, value)| &value[..])
    }

    /// Where the answer sends the browser, when it is to the same program.
    fn sends_to(&self) -> Option<Asking> {
        if !matches!(self.status, 301 | 302 | 303 | 307 | 308) {
            return None;
        }
        let [a, b, c, d] = self.to;
        let place = self.header("location")?;
        let path = match place.split_once("://") {
            None => place,
            Some((_, rest)) => {
                let end = rest.find('/').unwrap_or(rest.len());
                let (host, path) = rest.split_at(end);
                let (name, port) = host.split_once(':').unwrap_or((host, "80"));
                let same =
                    name == format!("{a}.{b}.{c}.{d}") && port == self.asked.port.to_string();
                same.then_some(path)?
            }
        };
        let path = match path.chars().next() {
            Some('/') => path.to_owned(),
            None => "/".to_owned(),
            // From the folder of the page it was in.
            Some(_) => {
                let was = self.asked.path.split('?').next().unwrap_or_default();
                let folder = was.rfind('/').map_or("/", |at| &was[..=at]);
                format!("{folder}{path}")
            }
        };
        // Only these two ask for the same again; the others for a page.
        if matches!(self.status, 307 | 308) {
            return Some(Asking {
                path,
                ..self.asked.clone()
            });
        }
        Some(Asking {
            port: self.asked.port,
            ..Asking::page(&path)
        })
    }
}

/// What came of a connection that is open.
#[derive(Debug)]
struct Hearing {
    connection: u64,
    number: u64,
    came: Vec<u8>,
    turns: u8,
}
state!(value Hearing { connection, number, came, turns });

/// Something that is to be asked for once there is a connection for it.
pub(crate) struct Next {
    pub(crate) to: Ip,
    pub(crate) asked: Asking,
    after: Option<u64>,
    turns: u8,
}

impl Next {
    pub(crate) const fn new(to: Ip, asked: Asking) -> Self {
        Self {
            to,
            asked,
            after: None,
            turns: 0,
        }
    }
}

/// The browser.
#[derive(Debug, Default)]
pub(crate) struct Browser {
    hearing: Vec<Hearing>,
    opened: VecDeque<Opened>,
    count: u64,
}
state!(struct Browser { hearing, opened, count });

/// How far what came goes.
enum Heard {
    /// There is more to come.
    Part,
    /// The number, the headers and the content.
    Whole(u16, Vec<(String, String)>, Vec<u8>),
    Nonsense,
}

impl Browser {
    pub(crate) const fn opened(&self) -> &VecDeque<Opened> {
        &self.opened
    }

    /// Asks for something by a connection that is on its way to be open.
    pub(crate) fn ask(&mut self, at: Time, connection: u64, next: Next) -> u64 {
        self.count += 1;
        self.hearing.push(Hearing {
            connection,
            number: self.count,
            came: Vec::new(),
            turns: next.turns,
        });
        let one = Opened {
            number: self.count,
            after: next.after,
            at,
            to: next.to,
            asked: next.asked,
            went: Went::Waiting,
            over: None,
            status: 0,
            headers: Vec::new(),
            content: Vec::new(),
        };
        record(&mut self.opened, one);
        self.count
    }

    fn is(&self, number: u64) -> Option<usize> {
        self.opened.iter().position(|one| one.number == number)
    }

    /// The program did something with a connection: what to do with it, and
    /// where to go next.
    pub(crate) fn told(&mut self, at: Time, told: &Told) -> (Vec<Reply>, Option<Next>) {
        let connection = told.connection;
        let mut all = self.hearing.iter();
        let Some(place) = all.position(|one| one.connection == connection) else {
            return (Vec::new(), None);
        };
        let Some(opened) = self.is(self.hearing[place].number) else {
            // A thousand others were asked for since.
            self.hearing.remove(place);
            return (vec![Reply::end(connection)], None);
        };
        let is_last = match told.did {
            Did::Ask => {
                let one = &self.opened[opened];
                let asked = one.asked.write(one.to);
                return (vec![Reply::send(connection, asked)], None);
            }
            Did::Send => {
                self.hearing[place].came.extend_from_slice(&told.bytes);
                false
            }
            Did::Refuse => return (Vec::new(), self.over(at, place, opened, Went::Refused)),
            Did::Miss => return (Vec::new(), self.over(at, place, opened, Went::Silent)),
            Did::End | Did::Lose => true,
        };
        let only_head = self.opened[opened].asked.method == "HEAD";
        let went = match hear(&self.hearing[place].came, is_last, only_head) {
            Heard::Part if !is_last => return (Vec::new(), None),
            Heard::Part => Went::Broken,
            Heard::Nonsense => Went::Nonsense,
            Heard::Whole(status, headers, content) => {
                let one = &mut self.opened[opened];
                (one.status, one.headers, one.content) = (status, headers, content);
                Went::Answered
            }
        };
        let next = self.over(at, place, opened, went);
        (vec![Reply::end(connection)], next)
    }

    fn over(&mut self, at: Time, place: usize, opened: usize, went: Went) -> Option<Next> {
        let hearing = self.hearing.remove(place);
        let one = &mut self.opened[opened];
        (one.went, one.over) = (went, Some(at));
        let asked = one.sends_to().filter(|_| hearing.turns < TURNS)?;
        Some(Next {
            to: one.to,
            asked,
            after: Some(one.number),
            turns: hearing.turns + 1,
        })
    }
}

/// Reads an answer. `is_last` says that nothing more comes, which is how some
/// programs say that the content ended.
fn hear(mut bytes: &[u8], is_last: bool, only_head: bool) -> Heard {
    loop {
        let (lines, taken) = match head(bytes) {
            Ok(Some(head)) => head,
            Ok(None) => return Heard::Part,
            Err(_) => return Heard::Nonsense,
        };
        let mut words = lines[0].splitn(3, ' ');
        let version = words.next().unwrap_or_default();
        let status = words.next().and_then(|word| word.parse::<u16>().ok());
        let Some(status) = status.filter(|_| version.starts_with("HTTP/1.")) else {
            return Heard::Nonsense;
        };
        bytes = &bytes[taken..];
        if status / 100 == 1 {
            // It says to wait for the answer.
            continue;
        }
        let split = |line: &String| {
            let (name, value) = line.split_once(':').unwrap_or((line, ""));
            (name.trim().to_owned(), value.trim().to_owned())
        };
        let headers: Vec<(String, String)> = lines[1..].iter().map(split).collect();
        let header = |name: &str| {
            let mut all = headers.iter();
            all.find(|(one, _)| one.eq_ignore_ascii_case(name))
                .map(|(_, value)| value.to_ascii_lowercase())
        };
        if only_head || matches!(status, 204 | 304) {
            return Heard::Whole(status, headers, Vec::new());
        }
        if header("transfer-encoding").is_some_and(|how| how.contains("chunked")) {
            return match pieces(bytes) {
                Ok(Some((content, _))) => Heard::Whole(status, headers, content),
                Ok(None) => Heard::Part,
                Err(_) => Heard::Nonsense,
            };
        }
        let length = header("content-length").map(|length| length.parse::<usize>());
        return match length {
            Some(Ok(length)) if length <= CONTENT => match bytes.get(..length) {
                Some(content) => Heard::Whole(status, headers, content.to_vec()),
                None => Heard::Part,
            },
            Some(_) => Heard::Nonsense,
            None if bytes.len() > CONTENT => Heard::Nonsense,
            None if is_last => Heard::Whole(status, headers, bytes.to_vec()),
            None => Heard::Part,
        };
    }
}

const _: () = assert!(HEAD < CONTENT);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tcp::{Act, Ends, Service};

    const CHIP: Ip = [192, 168, 1, 100];

    fn told(connection: u64, did: Did, bytes: &[u8]) -> Told {
        Told {
            connection,
            service: Service::Browser,
            ends: Ends {
                far: (CHIP, 80),
                near: ([192, 168, 1, 2], 50_000),
            },
            did,
            bytes: bytes.to_vec(),
        }
    }

    fn asked(asking: Asking) -> Browser {
        let mut browser = Browser::default();
        assert_eq!(browser.ask(Time::ZERO, 7, Next::new(CHIP, asking)), 1);
        browser
    }

    /// What is known of the first page when the program said that, and where
    /// the browser goes after it.
    fn answered(said: &[u8], ends: bool) -> (Opened, Option<Next>) {
        let mut browser = asked(Asking::page("/led/on?x=1"));
        let mut next = None;
        // However it is cut, it is the same.
        for byte in said {
            next = browser
                .told(Time::ZERO, &told(7, Did::Send, &[*byte]))
                .1
                .or(next);
        }
        if ends {
            next = browser.told(Time::ZERO, &told(7, Did::End, &[])).1.or(next);
        }
        (browser.opened()[0].clone(), next)
    }

    #[test]
    fn it_asks_as_a_browser_does_and_hears_the_answer() {
        let mut form = Asking::page("/set");
        form.method = "POST".into();
        form.kind = "application/x-www-form-urlencoded".into();
        form.content = b"level=3".to_vec();
        form.port = 8080;
        let mut browser = asked(form);
        let (replies, _) = browser.told(Time::ZERO, &told(7, Did::Ask, &[]));
        let said = String::from_utf8(replies[0].bytes.clone()).unwrap();
        assert!(said.starts_with("POST /set HTTP/1.1\r\nHost: 192.168.1.100:8080\r\n"));
        assert!(
            said.ends_with("\r\nContent-Length: 7\r\n\r\nlevel=3"),
            "{said}"
        );

        let (one, next) = answered(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi", false);
        assert_eq!((one.went, one.status), (Went::Answered, 200));
        assert_eq!((&one.content[..], next.is_none()), (&b"hi"[..], true));
    }

    #[test]
    fn an_answer_ends_in_each_way_there_is() {
        // With no length, the end of the connection is the end of it.
        let bare = b"HTTP/1.1 200 OK\nContent-type:text/html\n\n<h1>on</h1>";
        let (one, _) = answered(bare, true);
        assert_eq!(
            (one.went, &one.content[..]),
            (Went::Answered, &b"<h1>on</h1>"[..])
        );
        assert_eq!(one.header("content-type"), Some("text/html"));
        assert_eq!(answered(bare, false).0.went, Went::Waiting);
        let chunked =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\none\r\n2\r\n, \r\n0\r\n\r\n";
        assert_eq!(answered(chunked, false).0.content, b"one, ");
        // Cut short, or no HTTP at all.
        let (one, _) = answered(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhi", true);
        assert_eq!(one.went, Went::Broken);
        assert_eq!(answered(b"hello\r\n\r\n", false).0.went, Went::Nonsense);
        assert_eq!(answered(b"", true).0.went, Went::Broken);
        for (did, went) in [(Did::Refuse, Went::Refused), (Did::Miss, Went::Silent)] {
            let mut browser = asked(Asking::page("/"));
            browser.told(Time::ZERO, &told(7, did, &[]));
            assert_eq!(browser.opened()[0].went, went);
        }
    }

    #[test]
    fn it_goes_where_it_is_sent_when_that_is_the_same_program() {
        let to = |place: &str| {
            let said =
                format!("HTTP/1.1 303 See Other\r\nLocation: {place}\r\nContent-Length: 0\r\n\r\n");
            let (_, next) = answered(said.as_bytes(), false);
            next.map(|next| next.asked.path)
        };
        assert_eq!(to("/").as_deref(), Some("/"));
        assert_eq!(to("off").as_deref(), Some("/led/off"));
        assert_eq!(to("http://192.168.1.100/a").as_deref(), Some("/a"));
        assert_eq!(to("http://192.168.1.100").as_deref(), Some("/"));
        assert_eq!(to("http://example.com/a"), None);
        // A program that sends it to the same place for ever is left.
        let mut browser = asked(Asking::page("/"));
        let said = b"HTTP/1.1 302 Found\r\nLocation: /\r\nContent-Length: 0\r\n\r\n";
        for connection in 7.. {
            let (replies, next) = browser.told(Time::ZERO, &told(connection, Did::Send, said));
            assert_eq!(replies[0].act, Act::End);
            let Some(next) = next else { break };
            browser.ask(Time::ZERO, connection + 1, next);
        }
        assert_eq!(browser.opened().len(), 1 + usize::from(TURNS));
        assert_eq!(browser.opened()[1].after, Some(1));
    }
}
