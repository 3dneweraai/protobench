//! A web server: a table of pages, a path that answers with what it was sent,
//! and a record of what it was asked for.

use std::{collections::VecDeque, fmt::Write as _};

use protobench_contracts::{Time, state};

use crate::{
    ip::Ip,
    record::record,
    tcp::{Did, Reply, Told},
};

/// The path that answers with what it was sent, or with what comes after the
/// `?` when it was sent nothing.
pub const ECHO: &str = "/echo";

/// The longest that what comes before the content of a request may be, and
/// the longest its content may.
pub(crate) const HEAD: usize = 16 * 1024;
pub(crate) const CONTENT: usize = 256 * 1024;

/// What the server answers with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The number of how it went: 200 for well.
    pub status: u16,
    /// What kind of content it is, as `text/plain`.
    pub kind: String,
    /// The content.
    pub content: Vec<u8>,
}
state!(value Page { status, kind, content });

impl Page {
    /// Plain text, and all went well.
    pub fn text(content: &str) -> Self {
        Self::of("text/plain", content)
    }

    /// JSON, and all went well.
    pub fn json(content: &str) -> Self {
        Self::of("application/json", content)
    }

    fn of(kind: &str, content: &str) -> Self {
        Self {
            status: 200,
            kind: kind.into(),
            content: content.into(),
        }
    }

    fn only(status: u16) -> Self {
        Self {
            status,
            ..Self::text(reason(status))
        }
    }
}

/// Something the server was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// When the last of it came.
    pub at: Time,
    /// Who asked.
    pub from: Ip,
    /// What for: `GET`, `POST`.
    pub method: String,
    /// The path, with what comes after its `?`.
    pub path: String,
    /// The name and the value of each header, as they came.
    pub headers: Vec<(String, String)>,
    /// What it was sent.
    pub content: Vec<u8>,
    /// The number the server answered with.
    pub status: u16,
}
state!(value Request { at, from, method, path, headers, content, status });

impl Request {
    /// The value of a header, by its name in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut all = self.headers.iter();
        all.find(|(one, _)| one.eq_ignore_ascii_case(name))
            .map(|(_, value)| &value[..])
    }

    fn lists(&self, name: &str, word: &str) -> bool {
        let value = self.header(name).unwrap_or_default();
        value
            .split(',')
            .any(|one| one.trim().eq_ignore_ascii_case(word))
    }
}

/// What came of a connection and is not a whole request yet.
#[derive(Debug)]
struct Visitor {
    connection: u64,
    from: Ip,
    came: Vec<u8>,
    /// Whether it was told to go on and send the content.
    told: bool,
}
state!(value Visitor { connection, from, came, told });

/// The web server.
#[derive(Debug, Default)]
pub struct Web {
    pages: Vec<(String, Page)>,
    visitors: Vec<Visitor>,
    requests: VecDeque<Request>,
}
state!(struct Web { pages, visitors, requests });

/// What there is at the start of what came.
enum Read {
    /// Not all of it is there.
    Part {
        /// Whether whoever sends it waits to be told to go on.
        waits: bool,
    },
    /// A request, how many bytes it took, and whether it is of the old
    /// version, that hangs up when nothing is said.
    Whole(Request, usize, bool),
    /// Nothing that can be answered but with this number.
    Bad(u16),
}

impl Web {
    /// Puts a page at a path, in the place of the one there was. A path with
    /// a `?` answers only for what comes after it too.
    pub fn set(&mut self, path: &str, page: Page) {
        self.remove(path);
        self.pages.push((path.into(), page));
    }

    /// Takes the page of a path away: what is asked there is not found.
    pub fn remove(&mut self, path: &str) {
        self.pages.retain(|(one, _)| one != path);
    }

    /// What it was asked for, the last [`RECORDS`](crate::RECORDS).
    pub fn requests(&self) -> &VecDeque<Request> {
        &self.requests
    }

    pub(crate) fn told(&mut self, at: Time, told: &Told) -> Vec<Reply> {
        let connection = told.connection;
        match told.did {
            Did::Ask => self.visitors.push(Visitor {
                connection,
                from: told.ends.far.0,
                came: Vec::new(),
                told: false,
            }),
            Did::Lose => self.visitors.retain(|one| one.connection != connection),
            Did::End => {
                self.visitors.retain(|one| one.connection != connection);
                return vec![Reply::end(connection)];
            }
            Did::Send => return self.came(at, connection, &told.bytes),
            // Only of those it asked for, and it asks for none.
            Did::Refuse | Did::Miss => {}
        }
        Vec::new()
    }

    fn came(&mut self, at: Time, connection: u64, bytes: &[u8]) -> Vec<Reply> {
        let mut all = self.visitors.iter();
        let Some(place) = all.position(|one| one.connection == connection) else {
            return Vec::new();
        };
        self.visitors[place].came.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            let visitor = &mut self.visitors[place];
            if visitor.came.is_empty() {
                break;
            }
            match read(&visitor.came, at, visitor.from) {
                Read::Part { waits } => {
                    if waits && !visitor.told {
                        visitor.told = true;
                        let go_on = b"HTTP/1.1 100 Continue\r\n\r\n";
                        out.push(Reply::send(connection, go_on.to_vec()));
                    }
                    break;
                }
                Read::Whole(mut request, took, old) => {
                    visitor.came.drain(..took);
                    visitor.told = false;
                    let page = self.answer(&request);
                    request.status = page.status;
                    let last = if old {
                        !request.lists("connection", "keep-alive")
                    } else {
                        request.lists("connection", "close")
                    };
                    let only_head = request.method == "HEAD";
                    record(&mut self.requests, request);
                    out.push(Reply::send(connection, write(&page, last, only_head)));
                    if last {
                        self.visitors.remove(place);
                        out.push(Reply::end(connection));
                        break;
                    }
                }
                Read::Bad(status) => {
                    let page = write(&Page::only(status), true, false);
                    out.push(Reply::send(connection, page));
                    self.visitors.remove(place);
                    out.push(Reply::end(connection));
                    break;
                }
            }
        }
        out
    }

    fn answer(&self, request: &Request) -> Page {
        let (path, asked) = request.path.split_once('?').unwrap_or((&request.path, ""));
        let at = |path: &str| self.pages.iter().find(|(one, _)| one == path);
        if let Some((_, page)) = at(&request.path).or_else(|| at(path)) {
            return page.clone();
        }
        if path != ECHO {
            return Page::only(404);
        }
        let mut page = Page::text(asked);
        if !request.content.is_empty() {
            page.content.clone_from(&request.content);
            if let Some(kind) = request.header("content-type") {
                page.kind = kind.into();
            }
        }
        page
    }
}

/// How what went that way is called.
fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Content Too Large",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

fn write(page: &Page, last: bool, only_head: bool) -> Vec<u8> {
    let mut head = String::new();
    let length = page.content.len();
    let way = if last { "close" } else { "keep-alive" };
    let _ = write!(
        head,
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {length}\r\nConnection: {way}\r\n\r\n",
        page.status,
        reason(page.status),
        page.kind,
    );
    let mut out = head.into_bytes();
    if !only_head {
        out.extend_from_slice(&page.content);
    }
    out
}

/// The first line of `bytes`, without its end, and how many it took.
fn line(bytes: &[u8]) -> Option<(&[u8], usize)> {
    let end = bytes.iter().position(|byte| *byte == b'\n')?;
    let line = &bytes[..end];
    Some((line.strip_suffix(b"\r").unwrap_or(line), end + 1))
}

/// The lines of a message before its content, and how many bytes they took, or
/// `None` when there is more of them to come.
pub(crate) fn head(bytes: &[u8]) -> Result<Option<(Vec<String>, usize)>, u16> {
    let mut taken = 0;
    let mut lines = Vec::new();
    loop {
        let Some((line, took)) = line(&bytes[taken..]) else {
            return if bytes.len() > HEAD {
                Err(431)
            } else {
                Ok(None)
            };
        };
        taken += took;
        if taken > HEAD {
            return Err(431);
        }
        if !line.is_empty() {
            lines.push(String::from_utf8_lossy(line).into_owned());
        } else if !lines.is_empty() {
            return Ok(Some((lines, taken)));
        }
    }
}

fn read(bytes: &[u8], at: Time, from: Ip) -> Read {
    let (lines, taken) = match head(bytes) {
        Ok(Some(head)) => head,
        Ok(None) => return Read::Part { waits: false },
        Err(status) => return Read::Bad(status),
    };
    let mut words = lines[0].split(' ');
    let (Some(method), Some(path), Some(version), None) =
        (words.next(), words.next(), words.next(), words.next())
    else {
        return Read::Bad(400);
    };
    if method.is_empty() || path.is_empty() || !version.starts_with("HTTP/1.") {
        return Read::Bad(400);
    }
    // Who asks a proxy says the whole address.
    let path = match path.strip_prefix("http://") {
        Some(rest) => rest.find('/').map_or("/", |at| &rest[at..]),
        None => path,
    };
    let mut headers = Vec::new();
    for line in &lines[1..] {
        let Some((name, value)) = line.split_once(':') else {
            return Read::Bad(400);
        };
        headers.push((name.trim().to_owned(), value.trim().to_owned()));
    }
    let old = version == "HTTP/1.0";
    let mut request = Request {
        at,
        from,
        method: method.into(),
        path: path.into(),
        headers,
        content: Vec::new(),
        status: 0,
    };
    let body = &bytes[taken..];
    let waits = request.lists("expect", "100-continue") && body.is_empty();
    if request.lists("transfer-encoding", "chunked") {
        return match pieces(body) {
            Ok(Some((content, took))) => {
                request.content = content;
                Read::Whole(request, taken + took, old)
            }
            Ok(None) => Read::Part { waits },
            Err(status) => Read::Bad(status),
        };
    }
    let length = match request.header("content-length").map(str::parse::<usize>) {
        None => 0,
        Some(Ok(length)) if length <= CONTENT => length,
        Some(Ok(_)) => return Read::Bad(413),
        Some(Err(_)) => return Read::Bad(400),
    };
    let Some(content) = body.get(..length) else {
        return Read::Part { waits };
    };
    request.content = content.to_vec();
    Read::Whole(request, taken + length, old)
}

/// Content that comes in pieces, each after a line with its length: all of
/// it and how many bytes it took, or `None` when there is more to come.
pub(crate) fn pieces(bytes: &[u8]) -> Result<Option<(Vec<u8>, usize)>, u16> {
    let mut content = Vec::new();
    let mut taken = 0;
    loop {
        let Some((size, took)) = line(&bytes[taken..]) else {
            return Ok(None);
        };
        taken += took;
        let size = size.split(|byte| *byte == b';').next().unwrap_or_default();
        let size = std::str::from_utf8(size).map_err(|_| 400_u16)?;
        let size = usize::from_str_radix(size.trim(), 16).map_err(|_| 400_u16)?;
        if size == 0 {
            // Headers may come after the last piece, and an empty line does.
            loop {
                let Some((line, took)) = line(&bytes[taken..]) else {
                    return Ok(None);
                };
                taken += took;
                if line.is_empty() {
                    return Ok(Some((content, taken)));
                }
            }
        }
        if size > CONTENT - content.len() {
            return Err(413);
        }
        let Some(piece) = bytes.get(taken..taken + size) else {
            return Ok(None);
        };
        content.extend_from_slice(piece);
        taken += size;
        match line(&bytes[taken..]) {
            Some((b"", took)) => taken += took,
            Some(_) => return Err(400),
            None => return Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tcp::{Act, Ends, Service};

    fn told(did: Did, bytes: &[u8]) -> Told {
        Told {
            connection: 1,
            service: Service::Web,
            ends: Ends {
                far: ([1; 4], 1),
                near: ([2; 4], 80),
            },
            did,
            bytes: bytes.to_vec(),
        }
    }

    /// What the server answers to `asked`, that comes in pieces of `size`.
    fn answers(web: &mut Web, asked: &str, size: usize) -> (String, bool) {
        let mut all = web.told(Time::ZERO, &told(Did::Ask, &[]));
        for piece in asked.as_bytes().chunks(size) {
            all.extend(web.told(Time::ZERO, &told(Did::Send, piece)));
        }
        web.told(Time::ZERO, &told(Did::Lose, &[]));
        let ended = all.iter().any(|one| one.act == Act::End);
        let bytes: Vec<u8> = all.into_iter().flat_map(|one| one.bytes).collect();
        (String::from_utf8(bytes).unwrap(), ended)
    }

    #[test]
    fn a_page_is_the_same_however_the_request_comes() {
        let mut web = Web::default();
        web.set("/a", Page::json("{}"));
        let asked = "GET /a?b=1 HTTP/1.1\r\nHost: x\r\n\r\n";
        for size in 1..asked.len() {
            let (text, ended) = answers(&mut web, asked, size);
            assert!(text.starts_with("HTTP/1.1 200 OK\r\n"), "{text}");
            assert!(text.ends_with("Content-Length: 2\r\nConnection: keep-alive\r\n\r\n{}"));
            assert!(!ended);
        }
        let last = web.requests().back().unwrap();
        assert_eq!((&last.path[..], last.header("HOST")), ("/a?b=1", Some("x")));
    }

    #[test]
    fn two_requests_at_once_get_two_answers() {
        let mut web = Web::default();
        let asked = "POST /echo HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n\
                     3\r\nabc\r\n2;x=y\r\nde\r\n0\r\n\r\nGET /none HTTP/1.0\r\n\r\n";
        let (text, ended) = answers(&mut web, asked, asked.len());
        assert!(text.contains("abcdeHTTP/1.1 404 Not Found"), "{text}");
        assert!(ended, "the old version hangs up");
        assert_eq!(web.requests().len(), 2);
        assert_eq!(web.requests()[0].content, b"abcde");
        assert_eq!(web.requests()[1].status, 404);
        assert_eq!(web.requests()[1].headers, []);
    }

    #[test]
    fn who_waits_to_go_on_is_told_to_once() {
        let mut web = Web::default();
        let asked = "POST /echo HTTP/1.1\r\nExpect: 100-continue\r\nContent-Length: 2\r\n\r\n";
        web.told(Time::ZERO, &told(Did::Ask, &[]));
        let first = web.told(Time::ZERO, &told(Did::Send, asked.as_bytes()));
        assert_eq!(first.len(), 1);
        assert!(first[0].bytes.starts_with(b"HTTP/1.1 100 "));
        assert_eq!(web.told(Time::ZERO, &told(Did::Send, b"o")), []);
        let last = web.told(Time::ZERO, &told(Did::Send, b"k"));
        assert!(last[0].bytes.ends_with(b"\r\n\r\nok"));
    }

    #[test]
    fn what_is_no_request_is_said_to_be_none() {
        for (asked, status) in [
            ("hello\r\n\r\n", 400),
            ("GET / HTTP/2\r\n\r\n", 400),
            ("GET / HTTP/1.1\r\nno header\r\n\r\n", 400),
            ("GET / HTTP/1.1\r\nContent-Length: x\r\n\r\n", 400),
            ("GET / HTTP/1.1\r\nContent-Length: 9999999\r\n\r\n", 413),
            (
                "PUT / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\nz\r\n",
                400,
            ),
        ] {
            let (text, ended) = answers(&mut Web::default(), asked, 7);
            assert!(text.starts_with(&format!("HTTP/1.1 {status} ")), "{text}");
            assert!(ended);
        }
        let endless = "a".repeat(HEAD + 1);
        let (text, _) = answers(&mut Web::default(), &endless, 1000);
        assert!(text.starts_with("HTTP/1.1 431 "), "{text}");
    }
}
