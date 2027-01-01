//! The server over a real socket of this computer, asked as a client asks.

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use serde_json::{Value, json};

use super::*;
use crate::Bundle;
use crate::mcp::tool;

const PAGE: &str = "https://page.example/protobench/";

/// What a server answered.
struct Got {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Got {
    fn header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(header, _)| header == name);
        found.map(|(_, value)| value.as_str())
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
    }

    /// The text a tool answered, and whether it said that something is wrong.
    fn told(&self) -> (String, bool) {
        assert_eq!(self.status, 200, "{}", self.body);
        let result = &self.json()["result"];
        let text = result["content"][0]["text"].as_str().unwrap().to_owned();
        (text, result["isError"] == true)
    }
}

/// A server that listens on a port of this computer, and what it keeps.
struct Running {
    at: SocketAddr,
    state: Arc<State>,
    root: PathBuf,
}

/// Starts a server with what `set` changes in its options: hosted, under a
/// folder of its own, unless that takes it away.
fn start(set: impl FnOnce(&mut Options)) -> Running {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "protobench-http-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = Options::at("127.0.0.1:0");
    options.hosted = Some((root.clone(), PAGE.to_owned()));
    set(&mut options);
    let root = options
        .hosted
        .as_ref()
        .map_or(root, |(root, _)| root.clone());
    let server = Server::bind(options).unwrap();
    let (at, state) = (server.address, server.state.clone());
    std::thread::spawn(move || server.run());
    Running { at, state, root }
}

impl Running {
    /// Sends bytes as they are, and reads the answer until the server ends
    /// the connection.
    fn raw(&self, request: &[u8]) -> Got {
        let mut stream = TcpStream::connect(self.at).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(120)))
            .unwrap();
        stream.write_all(request).unwrap();
        let mut answer = Vec::new();
        // One that was refused before all of it was read may end abruptly.
        let _ = stream.read_to_end(&mut answer);
        let answer = String::from_utf8(answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").expect(&answer);
        let mut lines = head.lines();
        let status = lines.next().unwrap().split(' ').nth(1).unwrap();
        let headers = lines.map(|line| {
            let (name, value) = line.split_once(": ").unwrap();
            (name.to_ascii_lowercase(), value.to_owned())
        });
        Got {
            status: status.parse().unwrap(),
            headers: headers.collect(),
            body: body.to_owned(),
        }
    }

    /// A request with headers of its own after the ones every request has.
    fn ask(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Got {
        let mut request = format!("{method} {path} HTTP/1.1\r\n");
        if !headers.iter().any(|(name, _)| *name == "Host") {
            let _ = write!(request, "Host: {}\r\n", self.at);
        }
        for (name, value) in headers {
            let _ = write!(request, "{name}: {value}\r\n");
        }
        if method == "POST" {
            let _ = write!(request, "Content-Length: {}\r\n", body.len());
        }
        self.raw(format!("{request}\r\n{body}").as_bytes())
    }

    /// A message of the protocol, as a client sends it.
    fn post(&self, session: Option<&str>, more: &[(&str, &str)], message: &Value) -> Got {
        let mut headers = vec![
            ("Content-Type", "application/json"),
            ("Accept", "application/json, text/event-stream"),
        ];
        if let Some(session) = session {
            headers.push(("Mcp-Session-Id", session));
        }
        headers.extend_from_slice(more);
        self.ask("POST", "/mcp", &headers, &message.to_string())
    }

    /// Starts a session and answers its id.
    fn begin(&self) -> String {
        let hello = self.post(None, &[], &request("initialize", &json!({})));
        assert_eq!(hello.status, 200, "{}", hello.body);
        hello.header("mcp-session-id").unwrap().to_owned()
    }

    /// Calls a tool in a session.
    fn call(&self, session: &str, name: &str, args: &Value) -> (String, bool) {
        let asked = request("tools/call", &json!({"name": name, "arguments": args}));
        self.post(Some(session), &[], &asked).told()
    }

    fn hosted(&self) -> &Hosted {
        self.state.hosted.as_ref().unwrap()
    }
}

fn request(method: &str, params: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
}

/// An LED on D13 with its resistor: it builds with no compiler.
fn lamp(path: &str) -> Value {
    json!({
        "path": path,
        "name": "Lamp",
        "parts": [{"id": "R1", "kind": "resistor"}, {"id": "D1", "kind": "led"}],
        "nets": [["D13", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]],
    })
}

#[test]
fn it_speaks_the_protocol_over_http() {
    // With the files of this computer: no sessions.
    let server = start(|options| options.hosted = None);
    let hello = server.post(
        None,
        &[],
        &request("initialize", &json!({"protocolVersion": "2025-06-18"})),
    );
    assert_eq!(hello.status, 200);
    assert_eq!(hello.header("content-type"), Some("application/json"));
    assert_eq!(hello.header("mcp-session-id"), None);
    assert_eq!(hello.json()["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(hello.json()["result"]["serverInfo"]["name"], "protobench");

    // What only tells is taken, and answered with nothing.
    let told = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    let taken = server.post(None, &[("MCP-Protocol-Version", "2025-06-18")], &told);
    assert_eq!((taken.status, taken.body.as_str()), (202, ""));

    let tools = server.post(None, &[], &request("tools/list", &Value::Null));
    let tools = tools.json()["result"]["tools"].as_array().unwrap().clone();
    let names = tools.iter().map(|tool| tool["name"].as_str().unwrap());
    assert!(names.eq(tool::all().iter().map(|tool| tool.name)));
    // Here a path is a path.
    let build = tools.iter().find(|tool| tool["name"] == "build").unwrap();
    let path = &build["inputSchema"]["properties"]["path"]["description"];
    assert!(path.as_str().unwrap().contains("whole path"), "{path}");
    assert_eq!(
        server
            .post(None, &[], &request("ping", &Value::Null))
            .json()["result"],
        json!({})
    );
    // A method there is not is an answer of the protocol, not of HTTP.
    let none = server.post(None, &[], &request("resources/list", &Value::Null));
    assert_eq!(
        (none.status, &none.json()["error"]["code"]),
        (200, &json!(-32601))
    );

    // There is nothing to listen to, and no session to end.
    let listen = server.ask("GET", "/mcp", &[("Accept", "text/event-stream")], "");
    assert_eq!(listen.status, 405);
    assert!(listen.header("allow").unwrap().contains("POST"));
    assert_eq!(server.ask("DELETE", "/mcp", &[], "").status, 405);
    assert_eq!(server.ask("GET", "/health", &[], "").body, "ok\n");
    assert_eq!(server.ask("GET", "/", &[], "").status, 404);
    assert_eq!(server.ask("GET", "/shared/abc/lamp", &[], "").status, 404);

    // What is no message, or not sent as one.
    let json = [("Content-Type", "application/json")];
    let broken = server.ask("POST", "/mcp", &json, "{nonsense");
    assert_eq!(
        (broken.status, &broken.json()["error"]["code"]),
        (400, &json!(-32700))
    );
    let many = server.ask("POST", "/mcp", &json, "[]");
    assert_eq!(
        (many.status, &many.json()["error"]["code"]),
        (400, &json!(-32600))
    );
    let ping = request("ping", &Value::Null).to_string();
    let form = [("Content-Type", "text/plain")];
    assert_eq!(server.ask("POST", "/mcp", &form, &ping).status, 415);
    assert_eq!(server.ask("POST", "/mcp", &[], &ping).status, 415);
    let stream = [
        ("Content-Type", "application/json"),
        ("Accept", "text/event-stream"),
    ];
    assert_eq!(server.ask("POST", "/mcp", &stream, &ping).status, 406);
    let other = server.post(
        None,
        &[("MCP-Protocol-Version", "1999-01-01")],
        &request("ping", &Value::Null),
    );
    assert_eq!(other.status, 400);
    assert!(other.body.contains("2025-06-18"), "{}", other.body);
    // Every answer ends the connection, and is not kept by anything between.
    assert_eq!(hello.header("connection"), Some("close"));
    assert_eq!(hello.header("cache-control"), Some("no-store"));
}

#[test]
fn the_files_of_this_computer_are_not_given_to_other_computers() {
    let refused = Server::bind(Options::at("0.0.0.0:0")).unwrap_err();
    assert!(refused.contains("--hosted"), "{refused}");
    // Hosted, it says where a page finds it.
    let mut options = Options::at("0.0.0.0:0");
    options.hosted = Some((
        std::env::temp_dir().join("protobench-http-never"),
        PAGE.to_owned(),
    ));
    let refused = Server::bind(options).unwrap_err();
    assert!(refused.contains("--public"), "{refused}");
}

#[test]
fn the_options_are_read_and_checked() {
    let read = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        Options::read(&args, None)
    };
    let hosted = [
        "--http",
        "127.0.0.1:8787",
        "--hosted",
        "--root",
        "/srv/bench",
        "--page",
        PAGE,
        "--public",
        "https://bench.example",
        "--origin",
        "https://App.Example/some/page",
        "--sessions",
        "8",
        "--per-address",
        "2",
        "--address-header",
        "X-Forwarded-For",
        "--idle",
        "600",
        "--projects",
        "4",
        "--at-once",
        "1",
        "--rate",
        "6",
    ];
    let options = read(&hosted).unwrap();
    // The code of a stranger goes to a container, unless it is said to be
    // compiled here.
    assert_eq!(options.compiler, Shut::Container);
    let mut here = hosted.to_vec();
    here.extend(["--compiler", "here"]);
    assert_eq!(read(&here).unwrap().compiler, Shut::Here);
    assert_eq!(options.address, "127.0.0.1:8787");
    assert_eq!(
        options.hosted,
        Some((PathBuf::from("/srv/bench"), PAGE.to_owned()))
    );
    assert_eq!(options.public.as_deref(), Some("https://bench.example"));
    // An origin is the start of an address, as a browser sends it.
    assert_eq!(options.origins, ["https://app.example"]);
    assert_eq!(options.address_header.as_deref(), Some("x-forwarded-for"));
    let limits = &options.limits;
    assert_eq!(limits.per_address, 2);
    assert_eq!(
        (limits.sessions, limits.projects, limits.at_once),
        (8, 4, 1)
    );
    assert_eq!(
        (limits.idle, limits.per_minute),
        (Duration::from_secs(600), 6)
    );

    for (args, said) in [
        (&["--hosted"][..], "--http ADDRESS"),
        (&["--http"], "takes an address"),
        (&["--http", "127.0.0.1:1", "--hosted"], "--root FOLDER"),
        (
            &["--http", "127.0.0.1:1", "--hosted", "--root", "/srv"],
            "--page URL",
        ),
        (
            &["--http", "127.0.0.1:1", "--root", "/srv"],
            "--root goes with --hosted",
        ),
        (&["--http", "127.0.0.1:1", "--sessions", "0"], "1 or more"),
        (
            &["--http", "127.0.0.1:1", "--per-address", "0"],
            "1 or more",
        ),
        (
            &["--http", "127.0.0.1:1", "--address-header", "X Real: IP"],
            "the name of a header",
        ),
        (
            &["--http", "127.0.0.1:1", "--address-header", "X-Real-IP"],
            "goes with --hosted",
        ),
        (
            &["--http", "127.0.0.1:1", "--compiler", "here"],
            "goes with --hosted",
        ),
        (
            &["--http", "127.0.0.1:1", "--compiler", "docker"],
            "takes `container`",
        ),
        (
            &["--http", "127.0.0.1:1", "--port", "1"],
            "no option called --port",
        ),
        (
            &["--http", "127.0.0.1:1", "--origin", "app.example"],
            "an address such as",
        ),
        (
            &["--http", "127.0.0.1:1", "--page", "javascript:alert(1)"],
            "an address such as",
        ),
    ] {
        let refused = read(args).unwrap_err();
        assert!(refused.contains(said), "{args:?}: {refused}");
    }
    let args = ["--http".to_owned(), "127.0.0.1:1".to_owned()];
    let short = Options::read(&args, Some("secret".to_owned())).unwrap_err();
    assert!(short.contains("16 letters or more"), "{short}");
    let long = Options::read(&args, Some("0123456789abcdef0123".to_owned())).unwrap();
    assert_eq!(long.token.as_deref(), Some("0123456789abcdef0123"));
    // Asked how it is used, it tells, and starts nothing.
    assert_eq!(serve(&["--http".to_owned(), "--help".to_owned()]), Ok(()));
    // One that is empty is none.
    assert_eq!(
        Options::read(&args, Some(String::new())).unwrap().token,
        None
    );
}

#[test]
fn a_page_that_was_not_named_is_refused() {
    let server = start(|options| {
        options.hosted = None;
        options.origins = vec!["https://app.example".to_owned()];
    });
    let ping = request("ping", &Value::Null);
    // A page on some site, and one that made the browser take this computer
    // for its own site.
    for origin in ["https://evil.example", "http://evil.example:8787", "null"] {
        let refused = server.post(None, &[("Origin", origin)], &ping);
        assert_eq!(refused.status, 403, "{origin}");
        assert_eq!(refused.header("access-control-allow-origin"), None);
    }
    let refused = server.post(None, &[("Host", "evil.example:8787")], &ping);
    assert_eq!(refused.status, 403);
    // Whether it is up is told by any name: what keeps a container up asks
    // by the name it knows it by.
    let up = server.ask("GET", "/health", &[("Host", "bench:8787")], "");
    assert_eq!((up.status, up.body.as_str()), (200, "ok\n"));
    let other = server.ask("GET", "/mcp", &[("Host", "bench:8787")], "");
    assert_eq!(other.status, 403);
    let json = [("Content-Type", "application/json")];
    let no_host = server.raw(
        b"POST /mcp HTTP/1.0\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}",
    );
    assert_eq!(no_host.status, 403);
    // By the names of this computer it is reached.
    for host in ["localhost:1", "127.0.0.1", "[::1]:8787", "LOCALHOST"] {
        let headers = [json[0], ("Host", host)];
        assert_eq!(
            server
                .ask("POST", "/mcp", &headers, &ping.to_string())
                .status,
            200,
            "{host}"
        );
    }
    // The page that was named is answered, and told that it may read it.
    let named = server.post(None, &[("Origin", "https://app.example")], &ping);
    assert_eq!(named.status, 200);
    assert_eq!(
        named.header("access-control-allow-origin"),
        Some("https://app.example")
    );
    let before = [
        ("Origin", "https://app.example"),
        ("Access-Control-Request-Method", "POST"),
    ];
    let before = server.ask("OPTIONS", "/mcp", &before, "");
    assert_eq!(before.status, 204);
    assert!(
        before
            .header("access-control-allow-headers")
            .unwrap()
            .contains("Mcp-Session-Id")
    );
    // With no page asking, there is nothing to allow.
    assert_eq!(server.ask("OPTIONS", "/mcp", &[], "").status, 405);
}

#[test]
fn what_is_too_large_or_no_request_is_refused() {
    let server = start(|_| {});
    let head = format!(
        "POST /mcp HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n",
        server.at
    );
    // A body that would be too large is refused before any of it comes.
    let large = server.raw(format!("{head}Content-Length: {}\r\n\r\n", BODY + 1).as_bytes());
    assert_eq!(large.status, 413);
    // And one sent whole is refused the same.
    let whole = format!(
        "{head}Content-Length: {}\r\n\r\n{}",
        BODY + 1,
        " ".repeat(BODY + 1)
    );
    assert_eq!(server.raw(whole.as_bytes()).status, 413);
    // The largest that is taken is taken.
    let padded = format!("{}{}", request("ping", &Value::Null), " ".repeat(BODY));
    let padded = &padded[..BODY];
    let session = server.begin();
    let taken = server.ask(
        "POST",
        "/mcp",
        &[
            ("Content-Type", "application/json"),
            ("Mcp-Session-Id", &session),
        ],
        padded,
    );
    assert_eq!(taken.status, 200, "{}", taken.body);

    let long = format!(
        "{head}X-Long: {}\r\nContent-Length: 2\r\n\r\n{{}}",
        "a".repeat(HEAD)
    );
    assert_eq!(server.raw(long.as_bytes()).status, 431);
    let many: Vec<String> = (0..=HEADERS).map(|n| format!("X-{n}: 1\r\n")).collect();
    let many = many.concat();
    assert_eq!(
        server
            .raw(format!("{head}{many}Content-Length: 2\r\n\r\n{{}}").as_bytes())
            .status,
        431
    );
    // A body with no length, one that comes in pieces, and two lengths.
    assert_eq!(server.raw(format!("{head}\r\n").as_bytes()).status, 411);
    let pieces = format!("{head}Transfer-Encoding: chunked\r\n\r\n2\r\n{{}}\r\n0\r\n\r\n");
    assert_eq!(server.raw(pieces.as_bytes()).status, 501);
    let twice = format!("{head}Content-Length: 2\r\nContent-Length: 4\r\n\r\n{{}}");
    assert_eq!(server.raw(twice.as_bytes()).status, 400);
    let minus = format!("{head}Content-Length: -2\r\n\r\n{{}}");
    assert_eq!(server.raw(minus.as_bytes()).status, 400);
    // What is not HTTP at all.
    assert_eq!(server.raw(b"hello\r\n\r\n").status, 400);
    assert_eq!(server.raw(b"GET /mcp HTTP/2.0\r\n\r\n").status, 400);
    assert_eq!(
        server
            .raw(b"GET http://elsewhere.example/ HTTP/1.1\r\n\r\n")
            .status,
        400
    );
    // Every one of them was counted out.
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(server.state.open.load(Ordering::SeqCst), 0);
}

#[test]
fn a_stranger_builds_runs_and_is_given_a_link() {
    let server = start(|_| {});
    let hello = server.post(None, &[], &request("initialize", &json!({})));
    let session = hello.header("mcp-session-id").unwrap().to_owned();
    assert!(session.len() == 64 && session.bytes().all(|b| b.is_ascii_hexdigit()));
    let how = hello.json()["result"]["instructions"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        how.contains("answers a link")
            && how.contains("as an Arduino sketch")
            && !how.contains("window"),
        "{how}"
    );

    // Without its session, nothing is answered.
    let ping = request("ping", &Value::Null);
    assert_eq!(server.post(None, &[], &ping).status, 400);
    assert_eq!(server.post(Some("0000"), &[], &ping).status, 404);
    assert_eq!(server.post(Some(&session), &[], &ping).status, 200);

    // The tools take a name where a path was.
    let tools = server.post(Some(&session), &[], &request("tools/list", &Value::Null));
    let tools = tools.json()["result"]["tools"].as_array().unwrap().clone();
    // What went wrong on this computer is not for a stranger to be told.
    let report = json!({"name": "report", "arguments": {"saw": "it is dark"}});
    let none = server.post(Some(&session), &[], &request("tools/call", &report));
    assert_eq!(none.json()["error"]["code"], -32602);
    // What is plugged into the server is nobody else's to reach.
    for tool in ["ports", "send", "hear"] {
        let asked = request("tools/call", &json!({"name": tool, "arguments": {}}));
        let reply = server.post(Some(&session), &[], &asked).json();
        assert_eq!(reply["error"]["code"], -32602, "{reply}");
    }
    for tool in tool::all() {
        let told = tools.iter().find(|told| told["name"] == tool.name);
        let Some(told) = told else {
            // One that is not told of is not there, or says why it is not.
            let args = json!({"name": tool.name, "arguments": {}});
            let asked = request("tools/call", &args);
            let reply = server.post(Some(&session), &[], &asked).json();
            let is_none = reply["error"]["code"] == -32602;
            let is_refused = reply["result"]["isError"] == true;
            assert!(is_none || is_refused, "{reply}");
            continue;
        };
        // It says that it takes what it takes, and a name where a path was.
        let schema = told["inputSchema"]["properties"].as_object().unwrap();
        assert_eq!(schema.len(), tool.takes.len(), "{told}");
        for takes in tool.takes {
            let about = schema[takes.name]["description"].as_str().unwrap();
            assert!(!about.contains("/home"), "{about}");
            assert!(takes.name != "path" || about.contains("name of the project"));
        }
    }
    let show = tools.iter().find(|tool| tool["name"] == "show").unwrap();
    assert!(show["description"].as_str().unwrap().contains("link"));

    let (told, wrong) = server.call(&session, "build", &lamp("lamp"));
    assert!(!wrong && told.starts_with("Wrote lamp.json."), "{told}");
    // Where it is kept on this computer is not told.
    let root = server.root.canonicalize().unwrap();
    assert!(!told.contains(&root.display().to_string()), "{told}");
    let kept = server.hosted().find(&session).unwrap();
    assert!(kept.folder().starts_with(&root));
    assert!(kept.folder().join("lamp.json").is_file());
    assert!(kept.folder().join("lamp.hex").is_file());

    let (told, wrong) = server.call(
        &session,
        "run",
        &json!({"path": "lamp", "steps": [{"ms": 20}]}),
    );
    assert!(
        !wrong && told.contains("At 0.020 s") && told.contains("D1 led"),
        "{told}"
    );
    let (told, wrong) = server.call(&session, "read", &json!({"path": "lamp.json"}));
    assert!(!wrong && told.contains("\"R1\""), "{told}");
    // The examples are there for everybody.
    let blink = json!({"path": "example:dimmer", "steps": [{"ms": 20}]});
    let (told, wrong) = server.call(&session, "run", &blink);
    assert!(!wrong && told.contains("At 0.020 s"), "{told}");
    let (told, wrong) = server.call(&session, "read", &json!({"path": "example:dimmer"}));
    assert!(!wrong && told.contains("\"code\""), "{told}");
    // And what is not there is told by its name alone.
    let (told, wrong) = server.call(&session, "read", &json!({"path": "nothing"}));
    assert!(wrong && told.starts_with("nothing.json: "), "{told}");

    // No version is kept here, and asking for one says so.
    let told = json!({"path": "lamp", "version": "0"});
    for tool in ["history", "restore"] {
        let reply = server.post(
            Some(&session),
            &[],
            &request("tools/call", &json!({"name": tool, "arguments": told})),
        );
        let reply = reply.json().to_string();
        assert!(reply.contains("not on this server"), "{reply}");
    }

    // No window opens: a link is answered, and the page finds the project at it.
    let (told, wrong) = server.call(&session, "show", &json!({"path": "lamp"}));
    assert!(!wrong, "{told}");
    let link = told
        .lines()
        .find(|line| line.starts_with(PAGE))
        .expect(&told);
    let from = link.strip_prefix(&format!("{PAGE}?from=")).expect(link);
    let path = from
        .strip_prefix(&format!("http://{}", server.at))
        .expect(from);
    assert_eq!(path, format!("/shared/{}/lamp", kept.share()));
    assert!(
        !link.contains(&session),
        "the link proves nothing of the session"
    );
    // The page asks again by itself: nobody is told to open the link twice.
    assert!(told.contains("The page follows by itself"), "{told}");
    assert!(!told.contains("open it again"), "{told}");

    let page = "https://page.example";
    let found = server.ask("GET", path, &[("Origin", page)], "");
    assert_eq!(found.status, 200, "{}", found.body);
    assert_eq!(found.header("access-control-allow-origin"), Some(page));
    let bundle = Bundle::read(&found.body).unwrap();
    assert_eq!(bundle.opened.project.name, "Lamp");
    assert!(bundle.opened.build().is_ok());
    // Asked again by who has it, it says that nothing changed.
    let tag = found.header("etag").unwrap();
    assert_eq!(found.header("cache-control"), Some("private, no-cache"));
    assert_eq!(
        server
            .ask("GET", path, &[("If-None-Match", tag)], "")
            .status,
        304
    );
    let before = server.ask("OPTIONS", path, &[("Origin", page)], "");
    assert_eq!(
        before.header("access-control-allow-private-network"),
        Some("true")
    );
    // A link is only read, and only where there is something.
    assert_eq!(
        server
            .ask("POST", path, &[("Content-Type", "application/json")], "{}")
            .status,
        405
    );
    for path in [
        format!("/shared/{}/other", kept.share()),
        format!("/shared/{}/lamp/more", kept.share()),
        format!("/shared/{}/..", kept.share()),
        format!("/shared/{}/lamp", "0".repeat(32)),
        format!("/shared/{session}/lamp"),
        "/shared/".to_owned(),
    ] {
        assert_eq!(server.ask("GET", &path, &[], "").status, 404, "{path}");
    }

    // Ended, the session and what it kept are gone.
    let end = [("Mcp-Session-Id", session.as_str())];
    assert_eq!(server.ask("DELETE", "/mcp", &end, "").status, 204);
    assert_eq!(server.ask("DELETE", "/mcp", &end, "").status, 404);
    assert_eq!(server.ask("DELETE", "/mcp", &[], "").status, 400);
    assert_eq!(server.post(Some(&session), &[], &ping).status, 404);
    assert_eq!(server.ask("GET", path, &[], "").status, 404);
    assert!(!kept.folder().exists());
}

#[test]
fn a_stranger_tries_a_scenario_and_is_told_of_no_file() {
    let server = start(|_| {});
    let session = server.begin();
    let ask = |args: Value| server.call(&session, "test", &args);
    let text = "steps:\n  - press: S1\n  - wait: 30 ms\n  - expect: { D1: lit }\n";
    let (told, wrong) = ask(json!({"path": "example:blink-with-a-button", "scenario": text}));
    assert!(!wrong && told.contains("1 passed, 0 failed."), "{told}");
    // There is no folder of them for it to look in.
    server.call(&session, "build", &lamp("lamp"));
    let (told, wrong) = ask(json!({"path": "lamp"}));
    assert!(wrong && told.contains("`scenario` is the text"), "{told}");
}

#[test]
fn nothing_leads_out_of_the_folder_of_a_session() {
    let server = start(|_| {});
    let session = server.begin();
    let outside = server.root.join("outside.json");
    std::fs::write(&outside, "kept").unwrap();
    let long = "a".repeat(65);
    for path in [
        "../outside",
        "../outside.json",
        "..",
        ".",
        ".hidden",
        "/etc/passwd",
        "/tmp/lamp.json",
        "~/lamp",
        "~",
        "folder/lamp",
        "folder\\lamp",
        "C:\\lamp",
        "C:lamp",
        "lamp.json/../../outside",
        "lamp/..",
        "lamp.hex",
        "lamp.c",
        "lamp\u{0}",
        "lamp ",
        "lâmpada",
        "nul",
        "COM1",
        "-lamp",
        "",
        long.as_str(),
    ] {
        for (tool, args) in [
            ("build", lamp(path)),
            ("read", json!({"path": path})),
            ("run", json!({"path": path})),
            ("show", json!({"path": path})),
        ] {
            let (told, wrong) = server.call(&session, tool, &args);
            let is_refused = told.contains("the name of a project") || told.contains("`path` is");
            assert!(wrong && is_refused, "{tool} {path:?}: {told}");
        }
    }
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "kept");
    // All there is under the root is the folder of the session, with nothing in it.
    let kept = server.hosted().find(&session).unwrap();
    let under: Vec<_> = std::fs::read_dir(&server.root).unwrap().flatten().collect();
    assert_eq!(under.len(), 2, "{under:?}");
    assert_eq!(std::fs::read_dir(kept.folder()).unwrap().count(), 0);

    // What another session keeps is not there for this one, by any name.
    let (told, wrong) = server.call(&session, "build", &lamp("lamp"));
    assert!(!wrong, "{told}");
    let other = server.begin();
    let (told, wrong) = server.call(&other, "read", &json!({"path": "lamp"}));
    assert!(wrong && told.starts_with("lamp.json: "), "{told}");
    let (told, wrong) = server.call(&other, "build", &json!({"path": "lamp", "name": "Mine"}));
    assert!(wrong && told.contains("`parts` is needed"), "{told}");
    let (told, _) = server.call(&session, "read", &json!({"path": "lamp"}));
    assert!(told.contains("\"Lamp\""), "{told}");

    // A project that names the firmware of somewhere else does not get it.
    let project = kept.folder().join("lamp.json");
    let text = std::fs::read_to_string(&project).unwrap();
    std::fs::write(
        &project,
        text.replace("\"lamp.hex\"", "\"../outside.json\""),
    )
    .unwrap();
    for tool in ["read", "check", "run", "show"] {
        let (told, wrong) = server.call(&session, tool, &json!({"path": "lamp"}));
        assert!(wrong && told.contains("not its own"), "{tool}: {told}");
    }
    let (told, wrong) = server.call(&session, "build", &json!({"path": "lamp", "name": "Other"}));
    assert!(wrong && told.contains("not its own"), "{told}");
    assert_eq!(
        server
            .ask("GET", &format!("/shared/{}/lamp", kept.share()), &[], "")
            .status,
        404
    );
}

#[test]
fn what_is_in_the_folder_of_a_session_is_not_lost_either() {
    let server = start(|_| {});
    let session = server.begin();
    let kept = server.hosted().find(&session).unwrap();
    let there = kept.folder().join("lamp.json");
    std::fs::write(&there, "{}").unwrap();
    let (told, wrong) = server.call(&session, "build", &lamp("lamp"));
    assert!(wrong && told.contains("no Protobench project"), "{told}");
    assert_eq!(std::fs::read_to_string(&there).unwrap(), "{}");
    assert_eq!(std::fs::read_dir(kept.folder()).unwrap().count(), 1);
    // Nothing is left beside what was written, under a name of the meantime.
    std::fs::remove_file(there).unwrap();
    let (told, wrong) = server.call(&session, "build", &lamp("lamp"));
    assert!(!wrong, "{told}");
    assert_eq!(std::fs::read_dir(kept.folder()).unwrap().count(), 2);
}

#[cfg(unix)]
#[test]
fn a_link_in_the_folder_of_a_session_is_not_followed() {
    let server = start(|_| {});
    let session = server.begin();
    let kept = server.hosted().find(&session).unwrap();
    let (told, wrong) = server.call(&session, "build", &lamp("lamp"));
    assert!(!wrong, "{told}");
    // Somebody on this computer left links that lead out of the folder.
    let outside = server.root.join("outside.json");
    std::fs::copy(kept.folder().join("lamp.json"), &outside).unwrap();
    let before = std::fs::read_to_string(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, kept.folder().join("out.json")).unwrap();
    std::os::unix::fs::symlink(&outside, kept.folder().join("lamp.c")).unwrap();
    for (tool, args) in [
        ("read", json!({"path": "out"})),
        ("run", json!({"path": "out"})),
        ("show", json!({"path": "out"})),
        ("build", lamp("out")),
        // A link where the source of a project would be written.
        ("read", json!({"path": "lamp"})),
        ("build", lamp("lamp")),
    ] {
        let (told, wrong) = server.call(&session, tool, &args);
        assert!(wrong && told.contains("not a plain file"), "{tool}: {told}");
        assert!(!told.contains(&server.root.display().to_string()), "{told}");
    }
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), before);
    assert_eq!(
        server
            .ask("GET", &format!("/shared/{}/out", kept.share()), &[], "")
            .status,
        404
    );

    // And a folder that became a link to another is no folder of a session.
    let other = server.begin();
    let theirs = server.hosted().find(&other).unwrap();
    std::fs::remove_dir(theirs.folder()).unwrap();
    std::os::unix::fs::symlink(kept.folder(), theirs.folder()).unwrap();
    let (told, wrong) = server.call(&other, "build", &lamp("mine"));
    assert!(wrong && told.contains("no folder any more"), "{told}");
    assert!(!kept.folder().join("mine.json").exists());
}

#[test]
fn a_session_goes_on_with_its_own_run_and_no_other() {
    let server = start(|_| {});
    let (ada, bob) = (server.begin(), server.begin());
    for session in [&ada, &bob] {
        let (told, wrong) = server.call(session, "build", &lamp("lamp"));
        assert!(!wrong, "{told}");
    }
    let run = |session: &str, goes_on: bool| {
        let asked = json!({"path": "lamp", "steps": [{"ms": 50}], "continue": goes_on});
        server.call(session, "run", &asked)
    };
    let (told, wrong) = run(&ada, false);
    assert!(!wrong && told.contains("At 0.050 s"), "{told}");
    let (told, wrong) = run(&ada, true);
    assert!(!wrong && told.contains("At 0.100 s"), "{told}");
    let (told, wrong) = run(&bob, true);
    assert!(wrong && told.contains("no run of this project"), "{told}");
    // Steps that are wrong leave it where it is, and a start is a start.
    let wrong_steps = json!({"path": "lamp", "steps": [{"press": "X"}], "continue": true});
    let (told, wrong) = server.call(&ada, "run", &wrong_steps);
    assert!(wrong, "{told}");
    let (told, wrong) = run(&ada, true);
    assert!(!wrong && told.contains("At 0.150 s"), "{told}");
    let (told, wrong) = run(&ada, false);
    assert!(!wrong && told.contains("At 0.050 s"), "{told}");
    // Another circuit under the same name is not gone on with.
    let mut other = lamp("lamp");
    other["parts"][0]["ohms"] = json!(470);
    let (told, wrong) = server.call(&ada, "build", &other);
    assert!(!wrong, "{told}");
    let (told, wrong) = run(&ada, true);
    assert!(wrong && told.contains("the project changed"), "{told}");
}

#[test]
fn a_session_nobody_called_is_forgotten() {
    let server = start(|options| options.limits.idle = Duration::from_millis(1500));
    let session = server.begin();
    let (told, wrong) = server.call(&session, "build", &lamp("lamp"));
    assert!(!wrong, "{told}");
    let kept = server.hosted().find(&session).unwrap();
    let link = format!("/shared/{}/lamp", kept.share());
    assert_eq!(server.ask("GET", &link, &[], "").status, 200);
    assert!(kept.folder().join("lamp.json").is_file());
    // Nobody asks it to: it looks by itself, on a thread that waits for its
    // turn when the machine is busy.
    let asked = std::time::Instant::now();
    while kept.folder().exists() && asked.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!kept.folder().exists());
    assert_eq!(server.hosted().count(), 0);
    let gone = server.post(Some(&session), &[], &request("ping", &Value::Null));
    assert_eq!(gone.status, 404);
    assert!(gone.body.contains("initialize"), "{}", gone.body);
    assert_eq!(server.ask("GET", &link, &[], "").status, 404);
    // It starts another, as the protocol tells a client to.
    let again = server.begin();
    assert_ne!(again, session);
}

#[test]
fn one_client_does_not_take_every_session() {
    // As it comes, from one address: the ones after its share are refused,
    // and most of the server is left for others.
    let server = start(|_| {});
    let hello = request("initialize", &json!({}));
    let answers: Vec<u16> = (0..70)
        .map(|_| server.post(None, &[], &hello).status)
        .collect();
    let taken = answers.iter().filter(|status| **status == 200).count();
    assert_eq!((taken, server.hosted().count()), (8, 8));
    let refused = server.post(None, &[], &hello);
    assert_eq!(refused.status, 429, "{}", refused.body);
    assert_eq!(refused.header("retry-after"), Some("60"));
    assert_eq!(refused.header("mcp-session-id"), None);
    assert!(refused.body.contains("your address has 8 sessions"));
    // What a client says of its address is not believed.
    let claims = [("X-Forwarded-For", "198.51.100.7")];
    assert_eq!(server.post(None, &claims, &hello).status, 429);
}

#[test]
fn an_address_is_the_one_the_named_header_tells() {
    let server = start(|options| {
        options.address_header = Some("x-forwarded-for".to_owned());
        options.limits.per_address = 1;
    });
    let hello = request("initialize", &json!({}));
    let from = |told: &str| {
        let status = server
            .post(None, &[("X-Forwarded-For", told)], &hello)
            .status;
        assert!(matches!(status, 200 | 429), "{told}: {status}");
        status == 200
    };
    assert!(from("198.51.100.7"));
    assert!(!from("198.51.100.7"));
    assert!(!from("198.51.100.7:4711"));
    assert!(!from("::ffff:198.51.100.7"));
    // The proxy adds the address it saw at the end: what is before it was
    // sent by the client.
    assert!(!from("203.0.113.9, 198.51.100.7"));
    assert!(from("198.51.100.7, 203.0.113.9"));
    // Of IPv6, one person has a whole network.
    assert!(from("2001:db8:1:2::1"));
    assert!(!from("2001:db8:1:2:aaaa::9"));
    assert!(from("2001:db8:1:3::1"));
    // With none that reads, it is the one at the other end.
    assert!(from("unknown"));
    assert!(!from("nobody"));
    assert_eq!(server.post(None, &[], &hello).status, 429);
}

#[test]
fn a_session_that_built_nothing_is_forgotten_soon() {
    let server = start(|options| options.limits.unbuilt = Duration::from_millis(1500));
    let (empty, kept) = (server.begin(), server.begin());
    let (told, wrong) = server.call(&kept, "build", &lamp("lamp"));
    assert!(!wrong, "{told}");
    std::thread::sleep(Duration::from_millis(3000));
    let ping = request("ping", &Value::Null);
    assert_eq!(server.post(Some(&empty), &[], &ping).status, 404);
    assert_eq!(server.post(Some(&kept), &[], &ping).status, 200);
}

#[test]
fn what_an_earlier_server_left_is_removed_and_nothing_else() {
    let server = start(|_| {});
    let left = server
        .root
        .join(format!("s-{}", "0123456789abcdef".repeat(2)));
    std::fs::create_dir_all(left.join("more")).unwrap();
    let theirs = [server.root.join("notes"), server.root.join("s-short")];
    for folder in &theirs {
        std::fs::create_dir_all(folder).unwrap();
    }
    let root = server.root.clone();
    let again = start(move |options| options.hosted = Some((root, PAGE.to_owned())));
    assert!(!left.exists());
    assert!(theirs.iter().all(|folder| folder.is_dir()));
    assert_eq!(again.root, server.root);
}

#[test]
fn a_session_keeps_only_so_much_and_asks_only_so_often() {
    let server = start(|options| {
        options.limits.sessions = 2;
        options.limits.projects = 2;
        options.limits.per_minute = 3;
    });
    let session = server.begin();
    for name in ["one", "two", "one"] {
        let (told, wrong) = server.call(&session, "build", &lamp(name));
        assert!(!wrong, "{name}: {told}");
    }
    let (told, wrong) = server.call(&session, "build", &lamp("three"));
    assert!(wrong && told.contains("keeps 2 projects"), "{told}");
    let kept = server.hosted().find(&session).unwrap();
    assert!(!kept.folder().join("three.json").exists());

    // A call that names more than a bench holds does no work at all.
    let part = json!({"id": "R1", "kind": "resistor"});
    let mut many = lamp("one");
    many["parts"] = json!(vec![part; 81]);
    let (told, wrong) = server.call(&session, "build", &many);
    assert!(wrong && told.contains("`parts` has 81"), "{told}");
    let steps = json!({"path": "one", "steps": vec![json!({"ms": 1}); 65]});
    let (told, wrong) = server.call(&session, "run", &steps);
    assert!(wrong && told.contains("`steps` has 65"), "{told}");
    let long = json!({"path": "one", "code": "/".repeat(64 * 1024 + 1)});
    let (told, wrong) = server.call(&session, "build", &long);
    assert!(wrong && told.contains("`code` is 65537 bytes"), "{told}");

    // Three runs in a minute, and the fourth waits.
    let run = json!({"path": "one", "steps": [{"ms": 1}]});
    for _ in 0..3 {
        let (told, wrong) = server.call(&session, "run", &run);
        assert!(!wrong, "{told}");
    }
    let (told, wrong) = server.call(&session, "run", &run);
    assert!(
        wrong && told.contains("3 times in a minute") && told.contains("wait"),
        "{told}"
    );
    // Another session has its own count, and reading is not counted.
    let other = server.begin();
    let (told, wrong) = server.call(
        &other,
        "run",
        &json!({"path": "example:dimmer", "steps": [{"ms": 1}]}),
    );
    assert!(!wrong, "{told}");
    let (told, wrong) = server.call(&session, "read", &json!({"path": "one"}));
    assert!(!wrong, "{told}");

    // And there are only so many sessions.
    let full = server.post(None, &[], &request("initialize", &json!({})));
    assert_eq!(full.status, 503, "{}", full.body);
    assert_eq!(full.header("retry-after"), Some("60"));
    assert_eq!(full.header("mcp-session-id"), None);
}

#[test]
fn a_stranger_changes_a_project_of_their_own_and_waits_for_a_turn_to() {
    let server = start(|options| options.limits.per_minute = 2);
    let session = server.begin();
    let (told, wrong) = server.call(&session, "build", &lamp("lamp"));
    assert!(!wrong, "{told}");
    let asked = json!({"path": "lamp", "way": "direct"});
    let (told, wrong) = server.call(&session, "arrange", &asked);
    assert!(!wrong && told.contains("Now: "), "{told}");
    // There are no versions there to go back to.
    assert!(!told.contains("`restore`"), "{told}");
    let (told, wrong) = server.call(&session, "read", &json!({"path": "lamp"}));
    assert!(!wrong && !told.contains("[\"a"), "{told}");
    let (told, wrong) = server.call(&session, "arrange", &asked);
    assert!(!wrong && told.contains("Nothing was written"), "{told}");
    let (told, wrong) = server.call(&session, "arrange", &asked);
    assert!(wrong && told.contains("2 times in a minute"), "{told}");
}

#[test]
fn a_session_keeps_only_so_many_bytes() {
    let server = start(|options| options.limits.bytes = 6_000);
    let session = server.begin();
    let (told, wrong) = server.call(&session, "build", &lamp("one"));
    assert!(!wrong, "{told}");
    let (told, wrong) = server.call(&session, "build", &lamp("one"));
    assert!(!wrong, "written again, it takes the place it had: {told}");
    let mut found = None;
    for n in 0..20 {
        let (told, wrong) = server.call(&session, "build", &lamp(&format!("more-{n}")));
        if wrong {
            found = Some(told);
            break;
        }
    }
    let told = found.expect("no project was ever one too many");
    assert!(told.contains("6000 is the most"), "{told}");
}

/// What comes from a stranger's repository is code. This server brings none,
/// not even when there is one to be had, and not for a project that names it.
#[test]
fn no_library_of_a_stranger_is_brought_to_who_is_not_at_this_computer() {
    let server = start(|_| ());
    let session = server.begin();
    let refusal = "only the parts that come with Protobench";
    let (told, wrong) = server.call(&session, "parts", &json!({"library": "ivy/lamps"}));
    assert!(wrong && told.contains(refusal), "{told}");
    let asked = json!({
        "path": "lent.json",
        "parts": [{"id": "E1", "kind": "ivy/lamps:lamp"}],
        "nets": [["5V", "E1.1"], ["GND", "E1.2"]],
    });
    let (told, wrong) = server.call(&session, "build", &asked);
    assert!(wrong && told.contains(refusal), "{told}");
    let (told, wrong) = server.call(&session, "read", &json!({"path": "lent.json"}));
    assert!(wrong, "nothing was written: {told}");
}

#[test]
fn runs_wait_for_their_turn_and_not_for_long() {
    let server = start(|options| {
        options.limits.at_once = 1;
        options.limits.wait = Duration::from_millis(200);
    });
    let session = server.begin();
    let kept = server.hosted().find(&session).unwrap();
    let hosted = server.hosted();
    // One is going on, for longer than another waits.
    let place = Place::Hosted(hosted, &kept);
    let going = place.turn().unwrap();
    let run = json!({"path": "example:dimmer", "steps": [{"ms": 1}]});
    let (told, wrong) = server.call(&session, "run", &run);
    assert!(wrong && told.contains("this server is busy"), "{told}");
    drop(going);
    let (told, wrong) = server.call(&session, "run", &run);
    assert!(!wrong, "{told}");
}

#[test]
fn a_token_is_asked_for_when_there_is_one() {
    let token = "0123456789abcdef-token";
    let server = start(|options| options.token = Some(token.to_owned()));
    let hello = request("initialize", &json!({}));
    let none = server.post(None, &[], &hello);
    assert_eq!(none.status, 401);
    assert_eq!(
        none.header("www-authenticate"),
        Some("Bearer realm=\"protobench\"")
    );
    assert_eq!(none.header("mcp-session-id"), None);
    for wrong in [
        "Bearer 0123456789abcdef-tokem",
        "Bearer 0123456789abcdef-token2",
        "Bearer",
        "Basic 0123456789abcdef-token",
        "0123456789abcdef-token",
    ] {
        let refused = server.post(None, &[("Authorization", wrong)], &hello);
        assert_eq!(refused.status, 401, "{wrong}");
    }
    assert_eq!(server.hosted().count(), 0);
    let right = format!("bearer {token}");
    let right = [("Authorization", right.as_str())];
    let hello = server.post(None, &right, &hello);
    assert_eq!(hello.status, 200, "{}", hello.body);
    let session = hello.header("mcp-session-id").unwrap().to_owned();
    // The session alone is not enough, and neither is the token alone.
    let ping = request("ping", &Value::Null);
    assert_eq!(server.post(Some(&session), &[], &ping).status, 401);
    assert_eq!(server.post(None, &right, &ping).status, 400);
    assert_eq!(server.post(Some(&session), &right, &ping).status, 200);
    assert_eq!(
        server
            .ask("DELETE", "/mcp", &[("Mcp-Session-Id", &session)], "")
            .status,
        401
    );
    // Whether it is up is told to anyone.
    assert_eq!(server.ask("GET", "/health", &[], "").status, 200);
}

#[test]
fn two_texts_are_compared_whole() {
    assert!(same(b"token", b"token"));
    for other in [&b"tokem"[..], b"toke", b"token2", b"", b"xoken"] {
        assert!(!same(other, b"token"));
        assert!(!same(b"token", other));
    }
}

#[test]
fn many_ask_at_once() {
    let server = Arc::new(start(|options| options.limits.per_address = 16));
    let asking: Vec<_> = (0..16)
        .map(|n| {
            let server = server.clone();
            std::thread::spawn(move || {
                let session = server.begin();
                let name = format!("lamp-{n}");
                let (told, wrong) = server.call(&session, "build", &lamp(&name));
                assert!(!wrong, "{told}");
                let (told, wrong) = server.call(&session, "read", &json!({"path": name}));
                assert!(!wrong && told.contains("\"R1\""), "{told}");
            })
        })
        .collect();
    for thread in asking {
        thread.join().unwrap();
    }
    assert_eq!(server.hosted().count(), 16);
}

#[test]
#[ignore = "needs Docker, and the container of tools/avr-tools"]
fn the_firmware_of_a_stranger_is_compiled_shut_in() {
    let server = start(|_| {});
    let session = server.begin();
    let code = "#include <avr/io.h>\n#include <util/delay.h>\nint main(void) {\n    DDRB = 1 << PB5;\n    \
                for (;;) {\n        PORTB ^= 1 << PB5;\n        _delay_ms(100);\n    }\n}\n";
    let mut asked = lamp("blinks");
    asked["code"] = json!(code);
    let (told, wrong) = server.call(&session, "build", &asked);
    assert!(!wrong && told.contains("Firmware compiled"), "{told}");
    let run = json!({"path": "blinks", "steps": [{"ms": 1000}]});
    let (told, wrong) = server.call(&session, "run", &run);
    assert!(!wrong, "{told}");
    let led = told.lines().find(|line| line.contains("D1 led")).unwrap();
    assert!(
        led.contains("came on 5 times") || led.contains("came on 4 times"),
        "{told}"
    );
    // The source is kept with it, and goes with the link.
    let kept = server.hosted().find(&session).unwrap();
    let found = server.ask("GET", &format!("/shared/{}/blinks", kept.share()), &[], "");
    assert_eq!(
        Bundle::read(&found.body).unwrap().code.as_deref(),
        Some(code)
    );

    // What does not compile says where, as it does at home.
    asked["code"] = json!("int main(void) { return nothing; }");
    let (told, wrong) = server.call(&session, "build", &asked);
    assert!(
        wrong && told.contains("does not compile") && told.contains("main.c:1"),
        "{told}"
    );

    // Shut in: no file of this computer is there to be read into a program,
    // nothing is reached over a network, and nothing is written outside the
    // one place it has.
    let host = std::fs::read_to_string("/etc/hostname").unwrap_or_default();
    asked["code"] = json!("const char name[] =\n#include \"/etc/hostname\"\n;\nint main(void) {}");
    let (told, wrong) = server.call(&session, "build", &asked);
    assert!(wrong, "{told}");
    assert!(
        host.trim().is_empty() || !told.contains(host.trim()),
        "{told}"
    );
    // One that never ends is stopped, and the server goes on.
    asked["code"] = json!("#include \"/dev/zero\"\nint main(void) {}");
    let began = std::time::Instant::now();
    let (told, wrong) = server.call(&session, "build", &asked);
    assert!(wrong && told.contains("the most there is here"), "{told}");
    assert!(began.elapsed() < Duration::from_secs(40), "{told}");
    asked["code"] = json!(code);
    let (told, wrong) = server.call(&session, "build", &asked);
    assert!(!wrong, "{told}");
}
