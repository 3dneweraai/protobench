//! `protobench mcp --http`: the same answers over HTTP, as the Streamable HTTP
//! transport of the Model Context Protocol tells it (2025-06-18).
//!
//! One address, `/mcp`. A message is sent with POST and answered with JSON: a
//! request with its reply, anything else with 202 and nothing. Nothing is ever
//! sent that was not asked for, so there is no stream to listen to and GET is
//! answered 405. A server that is hosted gives each client a session at
//! `initialize`, named in `Mcp-Session-Id`, and answers 404 for one it forgot.
//!
//! It is plain HTTP/1.1 on the sockets of the standard library, one request a
//! connection and one thread a connection, with a limit on everything a
//! stranger sends: no other program is brought in for it. It does not encrypt:
//! where it is reached from elsewhere, a proxy in front of it does.

use std::fmt::Write as _;
use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use serde_json::Value;

use super::{
    VERSIONS, answer_at, failed,
    hosted::{Hosted, Limits, Place, Refused, address},
    sandbox::Shut,
};

/// Bytes of the first line and the headers of a request.
const HEAD: usize = 8 * 1024;
/// Headers of a request.
const HEADERS: usize = 64;
/// Bytes of the body of a request: a whole project with its firmware in C
/// takes a tenth of it.
const BODY: usize = 256 * 1024;
/// Connections at once.
const CONNECTIONS: usize = 64;
/// How long the head of a request may take to come, then its body, and how
/// long the answer may take to be taken.
const HEAD_TIME: Duration = Duration::from_secs(10);
const BODY_TIME: Duration = Duration::from_secs(20);
const ANSWER_TIME: Duration = Duration::from_secs(30);
/// The least a token is: shorter, it would be guessed.
const TOKEN: usize = 16;

const USAGE: &str = "protobench mcp --http ADDRESS [--origin ORIGIN]... [--token-file FILE] \
    [--hosted --root FOLDER --page URL [--public URL] [--sessions N] [--per-address N] \
    [--address-header NAME] [--idle SECONDS] [--projects N] [--at-once N] [--rate N] \
    [--compiler container|here]]";

/// What a server over HTTP is started with.
#[derive(Debug)]
struct Options {
    /// Where it listens, such as `127.0.0.1:8787`.
    address: String,
    /// The pages that may call it from a browser, each as `https://host`.
    origins: Vec<String>,
    /// What a caller proves itself with, when one is asked for.
    token: Option<String>,
    /// For strangers: the folder the sessions are kept under, and the page
    /// that shows a project.
    hosted: Option<(PathBuf, String)>,
    /// The address it is reached at from elsewhere, when that is not the one
    /// it listens on.
    public: Option<String>,
    /// The header a proxy in front tells the address of a caller in.
    address_header: Option<String>,
    /// Where the code of a stranger is compiled.
    compiler: Shut,
    limits: Limits,
}

impl Options {
    fn at(address: &str) -> Self {
        Self {
            address: address.to_owned(),
            origins: Vec::new(),
            token: None,
            hosted: None,
            public: None,
            address_header: None,
            compiler: Shut::default(),
            limits: Limits::default(),
        }
    }

    /// Reads what comes after `protobench mcp`. `token` is the one that was
    /// given some other way than in a file.
    fn read(args: &[String], token: Option<String>) -> Result<Self, String> {
        let mut options = Self::at("");
        options.token = token.filter(|token| !token.is_empty());
        let (mut is_hosted, mut root, mut page) = (false, None, None);
        let mut only_hosted = None;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            if arg == "--hosted" {
                is_hosted = true;
                continue;
            }
            let value = args.next().ok_or_else(|| match arg.as_str() {
                "--http" => "--http takes an address, such as 127.0.0.1:8787".to_owned(),
                _ => format!("{arg} takes a value. {USAGE}"),
            });
            let number = |least: u64| {
                let number = value
                    .clone()
                    .ok()
                    .and_then(|value| value.parse::<u64>().ok());
                number
                    .filter(|n| *n >= least)
                    .ok_or(format!("{arg} takes a number, {least} or more"))
            };
            let count = |least| number(least).map(|n| usize::try_from(n).unwrap_or(usize::MAX));
            match arg.as_str() {
                "--http" => options.address.clone_from(value?),
                "--origin" => options.origins.push(origin_of(value?)?),
                "--token-file" => {
                    let file = value?;
                    let token =
                        std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
                    options.token = Some(token.trim().to_owned());
                }
                "--public" => options.public = Some(address(value?, "--public")?),
                "--root" => root = Some(PathBuf::from(value?)),
                "--page" => page = Some(address(value?, "--page")?),
                "--sessions" => options.limits.sessions = count(1)?,
                "--per-address" => options.limits.per_address = count(1)?,
                "--address-header" => {
                    // One that is empty is none, as with the token.
                    options.address_header = header_name(value?)?;
                }
                "--compiler" => options.compiler = Shut::named(value?)?,
                "--idle" => options.limits.idle = Duration::from_secs(number(1)?),
                "--projects" => options.limits.projects = count(1)?,
                "--at-once" => options.limits.at_once = count(1)?,
                "--rate" => {
                    options.limits.per_minute = u32::try_from(number(1)?).unwrap_or(u32::MAX);
                }
                _ => return Err(format!("no option called {arg}. {USAGE}")),
            }
            if !matches!(
                arg.as_str(),
                "--http" | "--origin" | "--token-file" | "--public"
            ) {
                only_hosted = Some(arg.clone());
            }
        }
        if options.address.is_empty() {
            return Err(format!("over HTTP it takes --http ADDRESS. {USAGE}"));
        }
        if let Some(token) = &options.token
            && (token.len() < TOKEN || !token.bytes().all(|b| b.is_ascii_graphic()))
        {
            return Err(format!(
                "the token is {TOKEN} letters or more, with no space: make one with \
                 `openssl rand -hex 32`"
            ));
        }
        match (is_hosted, root, page, only_hosted) {
            (true, Some(root), Some(page), _) => options.hosted = Some((root, page)),
            (true, ..) => {
                return Err(
                    "--hosted takes --root FOLDER, where the sessions are kept, and --page URL, \
                     the Protobench page that shows a project"
                        .to_owned(),
                );
            }
            (false, _, _, Some(option)) => return Err(format!("{option} goes with --hosted")),
            (false, ..) => {}
        }
        Ok(options)
    }
}

/// The name of a header, in lower case. None when it is empty.
fn header_name(name: &str) -> Result<Option<String>, String> {
    if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err(format!(
            "--address-header takes the name of a header, such as X-Forwarded-For, not {name:?}"
        ));
    }
    Ok(Some(name.to_ascii_lowercase()).filter(|name| !name.is_empty()))
}

/// The start of an address, up to its host and port: what a browser sends as
/// the `Origin` of a page.
fn origin_of(url: &str) -> Result<String, String> {
    let url = address(url, "an origin")?;
    let scheme = url.find("://").map_or(0, |at| at + 3);
    let end = url[scheme..].find('/').map_or(url.len(), |at| scheme + at);
    Ok(url[..end].to_ascii_lowercase())
}

/// The name in a `Host`, or in an address, with no port.
fn host_of(host: &str) -> &str {
    if host.starts_with('[') {
        return host.find(']').map_or(host, |end| &host[..=end]);
    }
    host.rsplit_once(':').map_or(host, |(name, _)| name)
}

/// Whether two texts are the same, in a time that tells nothing of where
/// they differ.
fn same(given: &[u8], kept: &[u8]) -> bool {
    let mut differs = u8::from(given.len() != kept.len());
    for (n, byte) in kept.iter().enumerate() {
        differs |= byte ^ given.get(n).copied().unwrap_or(!byte);
    }
    differs == 0
}

/// Answers requests over HTTP until it is stopped.
pub(super) fn serve(args: &[String]) -> Result<(), String> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{USAGE}\ndocs/mcp-hosting.md tells what each option does.");
        return Ok(());
    }
    let token = std::env::var("PROTOBENCH_MCP_TOKEN").ok();
    let options = Options::read(args, token)?;
    // It does not encrypt: reached by https, something in front of it does.
    let is_behind = options.public.as_deref();
    let is_behind = is_behind.is_some_and(|public| public.starts_with("https://"));
    if options.hosted.is_some() && options.address_header.is_none() && is_behind {
        eprintln!(
            "protobench: behind a proxy every caller has the address of the proxy, and all of them \
             together get {} sessions: name the header it tells theirs in with --address-header",
            options.limits.per_address
        );
    }
    // A compiler that is not shut in here is known now, and not by the first
    // stranger who sends it code.
    if options.hosted.is_some() {
        options.compiler.ready()?;
    }
    let server = Server::bind(options)?;
    let state = &server.state;
    eprintln!(
        "protobench: the bench is at http://{}/mcp{}{}",
        server.address,
        match &state.hosted {
            Some(_) => ", for strangers: no file of this computer is given",
            None => ", with the files of this computer",
        },
        match &state.token {
            Some(_) => ", to who has the token",
            None => "",
        }
    );
    server.run();
    Ok(())
}

/// A server that listens, before it answers.
#[derive(Debug)]
struct Server {
    listener: TcpListener,
    address: SocketAddr,
    state: Arc<State>,
}

/// What every connection is answered with.
#[derive(Debug)]
struct State {
    origins: Vec<String>,
    token: Option<String>,
    /// The name it is reached by from elsewhere, besides those of this
    /// computer.
    name: Option<String>,
    /// The page that reads what a link answers.
    page: Option<String>,
    hosted: Option<Hosted>,
    /// The header that tells the address of a caller, in lower case.
    address_header: Option<String>,
    /// Connections that are open.
    open: AtomicUsize,
}

impl Server {
    fn bind(options: Options) -> Result<Self, String> {
        let listener =
            TcpListener::bind(&options.address).map_err(|e| format!("{}: {e}", options.address))?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        let is_here = address.ip().is_loopback();
        if options.hosted.is_none() && !is_here {
            return Err(format!(
                "{address} is reached from other computers, and without --hosted this gives \
                 the files of this one: listen on 127.0.0.1, or host it with --hosted"
            ));
        }
        let public = match (&options.public, is_here) {
            (Some(public), _) => public.clone(),
            (None, true) => format!("http://{address}"),
            (None, false) => {
                return Err(format!(
                    "{address} is not an address a page finds this server at: name the one \
                     that is with --public, such as --public https://bench.example.org"
                ));
            }
        };
        let (mut page, mut hosted) = (None, None);
        if let Some((root, shows)) = &options.hosted {
            page = Some(origin_of(shows)?);
            let host = Hosted::new(root, shows, &public, options.limits)?;
            hosted = Some(host.compiling(options.compiler));
        }
        let name = origin_of(&public)?;
        let name = name.split_once("://").map_or("", |(_, host)| host);
        Ok(Self {
            listener,
            address,
            state: Arc::new(State {
                origins: options.origins,
                token: options.token,
                name: Some(host_of(name).to_owned()),
                page,
                hosted,
                address_header: options.address_header,
                open: AtomicUsize::new(0),
            }),
        })
    }

    /// Answers every connection, each on a thread of its own, for as long as
    /// the program runs.
    fn run(self) {
        if self.state.hosted.is_some() {
            let state = self.state.clone();
            std::thread::spawn(move || {
                while let Some(hosted) = &state.hosted {
                    std::thread::sleep(hosted.sweeps_every());
                    hosted.sweep();
                }
            });
        }
        for stream in self.listener.incoming() {
            let Ok(mut stream) = stream else {
                // Out of something, such as files: not in a tight loop.
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            let state = self.state.clone();
            if state.open.fetch_add(1, Ordering::SeqCst) >= CONNECTIONS {
                state.open.fetch_sub(1, Ordering::SeqCst);
                let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                let busy = Reply::text(503, "too many connections: try again in a moment")
                    .with("Retry-After", "5");
                let _ = busy.write(&mut stream);
                continue;
            }
            let open = Open(state);
            let spawned = std::thread::Builder::new()
                .name("protobench-http".to_owned())
                .spawn(move || {
                    handle(&mut stream, &open.0);
                });
            // With no thread to give it, the connection is dropped, and counted out.
            drop(spawned);
        }
    }
}

/// A connection that is open, counted out when it is dropped.
struct Open(Arc<State>);

impl Drop for Open {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A request, as it came.
#[derive(Debug)]
struct Request {
    /// The address at the other end of the connection.
    from: IpAddr,
    method: String,
    /// Where it is for, with nothing after a `?`.
    path: String,
    /// Each header, its name in lower case.
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(header, _)| header == name);
        found.map(|(_, value)| value.as_str())
    }
}

/// What is answered.
#[derive(Debug)]
struct Reply {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn empty(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    fn text(status: u16, text: &str) -> Self {
        Self {
            status,
            headers: vec![("Content-Type", "text/plain; charset=utf-8".to_owned())],
            body: format!("{text}\n").into_bytes(),
        }
    }

    fn json(status: u16, value: &Value) -> Self {
        Self {
            status,
            headers: vec![("Content-Type", "application/json".to_owned())],
            body: value.to_string().into_bytes(),
        }
    }

    /// An error of the protocol, for a message that had no id to answer to.
    fn refused(status: u16, message: &str) -> Self {
        Self::json(status, &failed(&Value::Null, -32600, message))
    }

    fn with(mut self, name: &'static str, value: &str) -> Self {
        self.headers.push((name, value.to_owned()));
        self
    }

    fn write(&self, to: &mut impl Write) -> std::io::Result<()> {
        let reason = match self.status {
            200 => "OK",
            202 => "Accepted",
            204 => "No Content",
            304 => "Not Modified",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            406 => "Not Acceptable",
            408 => "Request Timeout",
            411 => "Length Required",
            413 => "Content Too Large",
            415 => "Unsupported Media Type",
            429 => "Too Many Requests",
            431 => "Request Header Fields Too Large",
            500 => "Internal Server Error",
            501 => "Not Implemented",
            503 => "Service Unavailable",
            _ => "Unknown",
        };
        let mut head = format!("HTTP/1.1 {} {reason}\r\n", self.status);
        for (name, value) in &self.headers {
            let _ = write!(head, "{name}: {value}\r\n");
        }
        // A status that has no body has no length either.
        if !matches!(self.status, 204 | 304) {
            let _ = write!(head, "Content-Length: {}\r\n", self.body.len());
        }
        // Nothing between here and who asked keeps an answer, unless the
        // answer says how.
        if !self
            .headers
            .iter()
            .any(|(name, _)| *name == "Cache-Control")
        {
            head += "Cache-Control: no-store\r\n";
        }
        head += "Connection: close\r\nX-Content-Type-Options: nosniff\r\n\r\n";
        to.write_all(head.as_bytes())?;
        to.write_all(&self.body)?;
        to.flush()
    }
}

/// Answers the one request of a connection, and ends it.
fn handle(stream: &mut TcpStream, state: &State) {
    let (reply, is_read) = match read(stream) {
        Ok(Some(request)) => {
            // Whatever goes wrong in answering one ends that one only.
            let answered = catch_unwind(AssertUnwindSafe(|| respond(state, &request)));
            let reply = answered.unwrap_or_else(|_| {
                let failed = failed(&Value::Null, -32603, "the bench failed on this request");
                Reply::json(500, &failed)
            });
            (reply, true)
        }
        Ok(None) => return,
        Err(refused) => (refused, false),
    };
    let _ = stream.set_write_timeout(Some(ANSWER_TIME));
    if reply.write(stream).is_err() || is_read {
        return;
    }
    // Of one that was refused before it all came, what is still on its way
    // is taken for a moment: closing on it would take the answer back from
    // who sent it.
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let until = Instant::now() + Duration::from_secs(2);
    let mut rest = [0; 16 * 1024];
    while Instant::now() < until && matches!(stream.read(&mut rest), Ok(n) if n > 0) {}
}

/// Reads up to `most` bytes more into `buffer`, before `until`. Answers how
/// many came: none when the other side is done.
fn more(
    stream: &mut TcpStream,
    buffer: &mut Vec<u8>,
    most: usize,
    until: Instant,
) -> Result<usize, Reply> {
    let late = || Reply::text(408, "the request took too long to come");
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(late());
    }
    let _ = stream.set_read_timeout(Some(left));
    let mut chunk = [0; 4096];
    let most = most.min(chunk.len());
    match stream.read(&mut chunk[..most]) {
        Ok(n) => {
            buffer.extend_from_slice(&chunk[..n]);
            Ok(n)
        }
        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => Ok(usize::MAX),
        Err(_) => Err(late()),
    }
}

/// Reads a request, within its limits. None when nothing was asked.
fn read(stream: &mut TcpStream) -> Result<Option<Request>, Reply> {
    let bad = |what: &str| Reply::text(400, what);
    let until = Instant::now() + HEAD_TIME;
    let mut buffer = Vec::new();
    let end = loop {
        if let Some(end) = buffer.windows(4).position(|four| four == b"\r\n\r\n") {
            break end;
        }
        if buffer.len() >= HEAD {
            return Err(Reply::text(431, "the headers are too long"));
        }
        let room = HEAD - buffer.len();
        match more(stream, &mut buffer, room, until)? {
            0 if buffer.is_empty() => return Ok(None),
            0 => return Err(bad("the request ended before its headers")),
            _ => {}
        }
    };
    let head = std::str::from_utf8(&buffer[..end]).map_err(|_| bad("the headers are not text"))?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (method, target, version) = (first.next(), first.next(), first.next());
    let (Some(method), Some(target), Some("HTTP/1.1" | "HTTP/1.0"), None) =
        (method, target, version, first.next())
    else {
        return Err(bad("this is not HTTP/1.1"));
    };
    let is_word = !method.is_empty() && method.bytes().all(|b| b.is_ascii_uppercase());
    if !is_word || !target.starts_with('/') || target.bytes().any(|b| !b.is_ascii_graphic()) {
        return Err(bad("the first line asks for nothing that is here"));
    }
    let mut headers = Vec::new();
    for line in lines {
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| bad("a header has no colon"))?;
        let is_name = !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
        if !is_name || value.bytes().any(|b| b.is_ascii_control() && b != b'\t') {
            return Err(bad("a header is not well written"));
        }
        if headers.len() == HEADERS {
            return Err(Reply::text(431, "there are too many headers"));
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_owned()));
    }
    let from = stream.peer_addr().map(|peer| peer.ip());
    let mut request = Request {
        from: from.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
        method: method.to_owned(),
        path: target.split('?').next().unwrap_or_default().to_owned(),
        headers,
        body: buffer.split_off(end + 4),
    };
    let count = |name: &str| request.headers.iter().filter(|(n, _)| n == name).count();
    if count("content-length") > 1 || count("host") > 1 {
        return Err(bad("a header that comes once came twice"));
    }
    // A body with no length told ahead is not taken: nothing here needs one.
    if request.header("transfer-encoding").is_some() {
        return Err(Reply::text(501, "send the body with its Content-Length"));
    }
    let length = match request.header("content-length") {
        Some(length) if !length.is_empty() && length.bytes().all(|b| b.is_ascii_digit()) => {
            length.parse::<usize>().unwrap_or(usize::MAX)
        }
        Some(_) => return Err(bad("Content-Length is a number")),
        None if request.method == "POST" => {
            return Err(Reply::text(411, "send the body with its Content-Length"));
        }
        None => 0,
    };
    if length > BODY {
        return Err(Reply::text(
            413,
            &format!("the body is {length} bytes, and {BODY} is the most that is taken"),
        ));
    }
    let waits = request.header("expect");
    if waits.is_some_and(|expect| expect.eq_ignore_ascii_case("100-continue"))
        && request.body.len() < length
    {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
    }
    let until = Instant::now() + BODY_TIME;
    while request.body.len() < length {
        let left = length - request.body.len();
        if more(stream, &mut request.body, left, until)? == 0 {
            return Err(bad("the request ended before its body"));
        }
    }
    request.body.truncate(length);
    Ok(Some(request))
}

impl State {
    /// Whether a request names this server as one of its own names. A page
    /// that made a browser take this computer for its own site names its
    /// site, and is refused.
    fn is_called(&self, host: Option<&str>) -> bool {
        let Some(host) = host.map(|host| host_of(host).to_ascii_lowercase()) else {
            return false;
        };
        let is_here = host == "localhost"
            || host == "[::1]"
            || host
                .parse::<std::net::Ipv4Addr>()
                .is_ok_and(|ip| ip.is_loopback());
        is_here || self.name.as_deref() == Some(host.as_str())
    }

    /// The address of who asks: the one at the other end, or the one the
    /// proxy there tells, when it was said in which header it does. A proxy
    /// adds what it saw after what it was sent, so the last one is its own,
    /// and the ones before it are only what somebody claims.
    fn caller(&self, request: &Request) -> IpAddr {
        let told = self.address_header.as_ref().and_then(|name| {
            let mut all = request.headers.iter().filter(|(header, _)| header == name);
            let last = all.next_back()?.1.rsplit(',').next()?.trim();
            let with_port = || last.parse::<SocketAddr>().ok().map(|at| at.ip());
            last.parse().ok().or_else(with_port)
        });
        told.unwrap_or(request.from)
    }

    /// Whether who asks has the token, where one is asked for.
    fn is_let_in(&self, request: &Request) -> bool {
        let Some(token) = &self.token else {
            return true;
        };
        let given = request.header("authorization").and_then(|given| {
            let (scheme, given) = given.split_once(' ')?;
            scheme.eq_ignore_ascii_case("bearer").then(|| given.trim())
        });
        given.is_some_and(|given| same(given.as_bytes(), token.as_bytes()))
    }
}

/// The answer to a request.
fn respond(state: &State, request: &Request) -> Reply {
    // Whether it is up is asked by what keeps it up, by whatever name that
    // has for it, and tells nothing.
    if (request.method.as_str(), request.path.as_str()) == ("GET", "/health") {
        return Reply::text(200, "ok");
    }
    if !state.is_called(request.header("host")) {
        return Reply::text(403, "this server is not reached by that name");
    }
    match (request.method.as_str(), request.path.as_str()) {
        (_, "/mcp") => mcp(state, request),
        (method, path) if path.starts_with("/shared/") => match (&state.hosted, &state.page) {
            (Some(hosted), Some(page)) => shared(hosted, page, method, request),
            _ => Reply::text(404, "nothing is here"),
        },
        _ => Reply::text(404, "nothing is here: the bench is at /mcp"),
    }
}

/// The answer at `/mcp`.
fn mcp(state: &State, request: &Request) -> Reply {
    // A browser says which page is asking. One that was not named when this
    // was started is refused, whatever it asks.
    let page = match request.header("origin") {
        Some(origin) if state.origins.iter().any(|allowed| allowed == origin) => Some(origin),
        Some(_) => return Reply::refused(403, "this page is not one that may call this server"),
        None => None,
    };
    let method = request.method.as_str();
    let reply = match (method, page) {
        // What a browser asks before the real thing, with nothing to prove yet.
        ("OPTIONS", Some(_)) => Reply::empty(204)
            .with("Access-Control-Allow-Methods", "POST, DELETE")
            .with(
                "Access-Control-Allow-Headers",
                "Accept, Authorization, Content-Type, Mcp-Session-Id, MCP-Protocol-Version",
            )
            .with("Access-Control-Max-Age", "600"),
        _ if !state.is_let_in(request) => Reply::refused(
            401,
            "this server asks for its token: Authorization: Bearer …",
        )
        .with("WWW-Authenticate", "Bearer realm=\"protobench\""),
        ("POST", _) => post(state, request),
        ("DELETE", _) => match (&state.hosted, request.header("mcp-session-id")) {
            (Some(hosted), Some(id)) if hosted.end(id) => Reply::empty(204),
            (Some(_), Some(_)) => Reply::refused(404, "there is no such session"),
            (Some(_), None) => Reply::refused(400, "Mcp-Session-Id tells which session to end"),
            (None, _) => Reply::text(405, "there are no sessions here").with("Allow", "POST"),
        },
        // GET would listen for what the server tells by itself: it never does.
        _ => Reply::text(405, "messages are sent here with POST").with("Allow", "POST, DELETE"),
    };
    match page {
        Some(page) => reply
            .with("Access-Control-Allow-Origin", page)
            .with("Access-Control-Expose-Headers", "Mcp-Session-Id")
            .with("Vary", "Origin"),
        None => reply,
    }
}

/// The answer to a message.
fn post(state: &State, request: &Request) -> Reply {
    let kind = request.header("content-type").unwrap_or_default();
    let kind = kind.split(';').next().unwrap_or_default().trim();
    if !kind.eq_ignore_ascii_case("application/json") {
        return Reply::refused(415, "a message is sent as application/json");
    }
    let takes_json = request.header("accept").is_none_or(|accept| {
        let accept = accept.to_ascii_lowercase();
        ["application/json", "application/*", "*/*"]
            .iter()
            .any(|kind| accept.contains(kind))
    });
    if !takes_json {
        return Reply::refused(406, "answers are application/json: say so in Accept");
    }
    if let Some(version) = request.header("mcp-protocol-version")
        && !VERSIONS.contains(&version)
    {
        return Reply::refused(
            400,
            &format!(
                "MCP-Protocol-Version {version:?} is not one this server speaks: {}",
                VERSIONS.join(", ")
            ),
        );
    }
    let message: Value = match serde_json::from_slice(&request.body) {
        Ok(message) => message,
        Err(error) => {
            return Reply::json(400, &failed(&Value::Null, -32700, &error.to_string()));
        }
    };
    let Some(hosted) = &state.hosted else {
        return told(answer_at(Place::Local, &message));
    };
    let session = match request.header("mcp-session-id") {
        Some(id) => match hosted.find(id) {
            Some(session) => session,
            None => {
                return Reply::refused(
                    404,
                    "this session ended, or never was: start another with `initialize`",
                );
            }
        },
        // Only the first message of a client comes with none.
        None if message["method"] == "initialize" && message.get("id").is_some() => {
            match hosted.begin(state.caller(request)) {
                Ok(session) => session,
                Err(refused) => {
                    let (status, why) = match refused {
                        Refused::Address(most) => (
                            429,
                            format!(
                                "your address has {most} sessions here, the most it may: end one, \
                                 or try again later"
                            ),
                        ),
                        Refused::Full(most) => (
                            503,
                            format!("this server has its {most} sessions taken: try again later"),
                        ),
                        Refused::Failed(why) => (503, why),
                    };
                    return Reply::json(status, &failed(&message["id"], -32000, &why))
                        .with("Retry-After", "60");
                }
            }
        }
        None => {
            return Reply::refused(
                400,
                "Mcp-Session-Id is missing: it is answered to `initialize`, and goes in every \
                 request after it",
            );
        }
    };
    let place = Place::Hosted(hosted, &session);
    let mut reply = answer_at(place, &message);
    if let Some(reply) = &mut reply {
        place.tidy(reply);
    }
    let reply = told(reply);
    if message["method"] == "initialize" {
        return reply.with("Mcp-Session-Id", &session.id);
    }
    reply
}

/// A reply of the protocol as an answer over HTTP: what asked for none is
/// only taken, and what was no message at all is a bad request.
fn told(reply: Option<Value>) -> Reply {
    match reply {
        None => Reply::empty(202),
        Some(reply) => {
            let is_bad = matches!(reply["error"]["code"].as_i64(), Some(-32700 | -32600));
            Reply::json(if is_bad { 400 } else { 200 }, &reply)
        }
    }
}

/// The answer at a link `show` gave: a project of a session, for the page.
fn shared(hosted: &Hosted, page: &str, method: &str, request: &Request) -> Reply {
    let reply = match method {
        "OPTIONS" => Reply::empty(204)
            .with("Access-Control-Allow-Methods", "GET")
            .with("Access-Control-Allow-Headers", "If-None-Match")
            // A page on the web asking a server on this computer or network.
            .with("Access-Control-Allow-Private-Network", "true")
            .with("Access-Control-Max-Age", "600"),
        "GET" => {
            let mut names = request.path["/shared/".len()..].split('/');
            let (key, name, None) = (names.next(), names.next(), names.next()) else {
                return Reply::text(404, "nothing is here");
            };
            let found = hosted.shared(key.unwrap_or_default(), name.unwrap_or_default());
            let Some(bundle) = found else {
                return Reply::text(404, "this link ended with its session, or never was")
                    .with("Access-Control-Allow-Origin", page);
            };
            let tag = tag(&bundle);
            if request.header("if-none-match") == Some(tag.as_str()) {
                Reply::empty(304).with("ETag", &tag)
            } else {
                let mut reply = Reply::empty(200)
                    .with("Content-Type", "application/json")
                    .with("ETag", &tag);
                reply.body = bundle.into_bytes();
                reply
            }
        }
        _ => return Reply::text(405, "a link is read with GET").with("Allow", "GET"),
    };
    // The browser of who opened the link may keep it, and asks each time
    // whether it changed.
    reply
        .with("Cache-Control", "private, no-cache")
        .with("Access-Control-Allow-Origin", page)
        .with("Access-Control-Expose-Headers", "ETag")
        .with("Vary", "Origin")
}

/// What names a text, for who asks whether it changed.
fn tag(text: &str) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    format!("\"{:016x}\"", hasher.finish())
}

#[cfg(test)]
mod tests;
