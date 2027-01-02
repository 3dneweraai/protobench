//! What a `run` does on the network around the bench, and what it tells of
//! what went on there.

use std::fmt::Write as _;

use protobench_contracts::Time;
use protobench_project::{
    OnAir, Project,
    air::{Air, Event, Ip, Opened, Request, Went},
};
use serde_json::{Map, Value};

use crate::sim::Sim;

/// The steps there are for it: one of these names each.
pub(crate) const DOES: [&str; 3] = ["open", "publish", "wifi"];

/// Of each kind of thing, so many are told in a stretch.
const TOLD: usize = 12;
/// And so many characters of what a page or a message says.
const LONGEST: usize = 1_000;

/// One of these steps, for a project whose board has a radio.
pub(crate) fn read(
    project: &Project,
    does: &str,
    told: &Map<String, Value>,
) -> Result<OnAir, String> {
    if project.wireless().is_none() {
        let board = project.board.called()[0];
        return Err(format!("the {board} has no radio, so there is no network"));
    }
    let more: &[&str] = match does {
        "open" => &["method", "content", "port"],
        "publish" => &["content", "keep"],
        _ => &[],
    };
    let is_odd = |key: &&String| *key != does && !more.contains(&key.as_str());
    if let Some(odd) = told.keys().find(is_odd) {
        return Err(if more.is_empty() {
            format!("`{does}` goes alone in its step, and this one also has `{odd}`")
        } else {
            let more = more.join("`, `");
            format!("beside `{does}` goes `{more}`, and this one has `{odd}`")
        });
    }
    let text = |key: &str, usual: &str| match told.get(key) {
        None => Ok(usual.to_owned()),
        Some(Value::String(text)) => Ok(text.clone()),
        Some(_) => Err(format!("`{key}` is a text")),
    };
    let what = match does {
        "open" => {
            let content = text("content", "")?;
            let usual = if content.is_empty() { "GET" } else { "POST" };
            let port = told.get("port").map_or(Some(80), Value::as_u64);
            let port = port.and_then(|port| u16::try_from(port).ok());
            OnAir::Open {
                method: text("method", usual)?,
                port: port.ok_or("`port` is a whole number up to 65535")?,
                path: text("open", "")?,
                content,
            }
        }
        "publish" => OnAir::Publish {
            topic: text("publish", "")?,
            content: text("content", "")?,
            kept: match told.get("keep") {
                None => false,
                Some(keep) => keep.as_bool().ok_or("`keep` is true or false")?,
            },
        },
        _ => {
            let on = told["wifi"].as_bool();
            OnAir::Switch(on.ok_or("`wifi` is true, for a network that is on, or false")?)
        }
    };
    what.check()?;
    Ok(what)
}

/// What went on in the network since then, a line each. Nothing for a board
/// with no radio, or when nothing did.
pub(crate) fn tell(sim: &Sim, since: Time) -> String {
    let Some(air) = sim.built.air() else {
        return String::new();
    };
    let mut told = String::new();
    come_and_gone(&mut told, air, since);
    let network = air.network();
    let asked = network.web().requests().iter();
    let asked = asked.filter(|one| one.at >= since).map(served);
    list(&mut told, asked);
    let said = network.broker().messages().iter();
    let said = said.filter(|one| one.at >= since).map(|one| {
        let who = match &one.from[..] {
            "" => "the bench",
            who => who,
        };
        let kept = if one.kept { ", kept" } else { "" };
        let content = quoted(&one.content);
        format!("MQTT: {who} published {content} on {}{kept}", one.topic)
    });
    list(&mut told, said);
    let opened = network.opened().iter();
    let opened = opened.filter(|one| one.over.is_none_or(|over| over >= since));
    list(&mut told, opened.map(answered));
    told
}

/// Puts each on a line, up to so many.
fn list(told: &mut String, lines: impl Iterator<Item = String>) {
    let mut lines = lines.peekable();
    for line in lines.by_ref().take(TOLD) {
        let _ = writeln!(told, "  {line}");
    }
    let more = lines.count();
    if more > 0 {
        let _ = writeln!(told, "  and {more} more like the last");
    }
}

fn address(ip: Ip) -> String {
    ip.map(|part| part.to_string()).join(".")
}

/// What something says, as a text when it is one, cut when it is long.
fn quoted(content: &[u8]) -> String {
    let Ok(text) = std::str::from_utf8(content) else {
        return format!("{} bytes that are no text", content.len());
    };
    let cut: String = text.chars().take(LONGEST).collect();
    let left = text.len() - cut.len();
    let cut = Value::from(cut);
    if left == 0 {
        cut.to_string()
    } else {
        format!("{cut} and {left} bytes more")
    }
}

/// Who joined the network, who did not and why.
fn come_and_gone(told: &mut String, air: &Air, since: Time) {
    let (point, network) = (air.point(), air.network());
    let name = &point.settings().name;
    let is_in = point.joined().next().is_some();
    let sought = point.sought().iter().filter(|one| one.at >= since);
    // One that looks for this one and is in it found it.
    let sought = sought.filter(|one| !is_in || one.name != *name);
    list(
        told,
        sought.map(|one| {
            if one.name == *name {
                // What is open is not what a program with a password takes.
                let why = if point.settings().password.is_none() {
                    "the network is open, and a program that has a password does not join one \
                     that is: `network` gives it the one of the program"
                } else {
                    "`network` sets the password, as the program has it"
                };
                return format!(
                    "Wi-Fi: the program looks for {name:?} and is not in it. If it does not get \
                     in, {why}"
                );
            }
            let other = Value::from(&*one.name);
            format!(
                "Wi-Fi: the program looks for a network called {other}, and the one around the \
                 bench is {}: `network` gives it that name",
                Value::from(&**name)
            )
        }),
    );
    let mut last = None;
    for visit in point.visits().iter().filter(|one| one.at >= since) {
        // One that tries over and over is told once.
        if last.replace(visit.event) == Some(visit.event) {
            continue;
        }
        let what = match visit.event {
            Event::Associated => continue,
            Event::Joined => match network.lease(visit.station) {
                Some(ip) => format!("the board joined {name:?}, and is at {}", address(ip)),
                None => format!("the board joined {name:?}, and has no address yet"),
            },
            Event::WrongPassword | Event::GivenUp => format!(
                "the board did not get into {name:?}: its password is another. `network` sets \
                 the one the program has"
            ),
            Event::Refused if point.settings().password.is_none() => format!(
                "the board did not get into {name:?}: the program has a password, and the network \
                 is open. `network` gives it one"
            ),
            Event::Refused => format!(
                "the board did not get into {name:?}: it asked in a way the network does not have"
            ),
            Event::Left => format!("the board left {name:?}"),
        };
        let _ = writeln!(told, "  Wi-Fi: {what}");
    }
}

/// A page the program asked the server of the bench for.
fn served(asked: &Request) -> String {
    let (method, path, status) = (&asked.method, &asked.path, asked.status);
    let host = asked.header("Host").unwrap_or_default();
    let mut line = format!("web: the board asked {method} http://{host}{path}, and got {status}");
    if !asked.content.is_empty() {
        let _ = write!(line, "; it sent {}", quoted(&asked.content));
    }
    if status == 404 {
        line += ". No page is at that path: `network` puts one there";
    }
    line
}

/// A page of the program that was opened, and how that went.
fn answered(one: &Opened) -> String {
    let (method, path) = (&one.asked.method, &one.asked.path);
    let port = match one.asked.port {
        80 => String::new(),
        port => format!(":{port}"),
    };
    let what = format!("opened {method} http://{}{port}{path}", address(one.to));
    match one.went {
        Went::Waiting => format!("{what}: no answer yet"),
        Went::Refused => format!("{what}: refused, the program does not listen on that port"),
        Went::Silent => format!("{what}: nobody answered at that address"),
        Went::Broken => format!("{what}: the connection ended before the answer did"),
        Went::Nonsense => format!("{what}: what came back is no answer of HTTP"),
        Went::Answered => {
            let kind = one.header("Content-Type").unwrap_or("no kind");
            let to = one
                .header("Location")
                .map(|to| format!(", sent on to {to}"));
            let (status, content) = (one.status, quoted(&one.content));
            format!(
                "{what}: {status}{}, {kind}: {content}",
                to.unwrap_or_default()
            )
        }
    }
}
