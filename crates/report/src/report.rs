//! What a report says.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    Agreed, Attachment,
    scrub::{self, Scrub, short},
};

/// How long the message of a fault is at most, in letters.
const MESSAGE: usize = 800;
/// How long the name of a function is at most.
const FUNCTION: usize = 240;
/// How long a fact is at most.
const FACT: usize = 120;
/// How many calls deep a report goes: Sentry keeps no more.
const FRAMES: usize = 50;

/// What the app is and what it runs on. What is not known is left empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// The version, such as `0.1.0`.
    pub version: String,
    /// The commit it was built from.
    pub commit: String,
    /// `desktop` or `web`.
    pub on: String,
    /// The operating system, and its version.
    pub system: String,
    /// See [`Facts::system`].
    pub system_version: String,
    /// The browser, where there is one, and its version.
    pub browser: String,
    /// See [`Facts::browser`].
    pub browser_version: String,
    /// What draws the bench: the name of the graphics adapter.
    pub gpu: String,
    /// The language the window speaks.
    pub language: String,
    /// The size of the window, in points.
    pub window: [u32; 2],
}

/// What kind of thing broke.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum What {
    /// The app itself: it panicked.
    Stopped,
    /// The simulation, by an error of ours: the app goes on.
    Simulation,
}

impl What {
    fn name(self) -> &'static str {
        match self {
            Self::Stopped => "panic",
            Self::Simulation => "simulation",
        }
    }
}

/// Something that broke, as whoever caught it has it: nothing is taken out
/// of it yet, and it goes nowhere like this.
#[derive(Debug, Clone, Copy)]
pub struct Broke<'a> {
    /// What kind of thing it was.
    pub what: What,
    /// What was said of it.
    pub message: &'a str,
    /// Whether that is written in the code word for word, and not put
    /// together while running: then what it quotes is of the code too.
    pub is_written: bool,
    /// Where: the file of the code, and the line.
    pub place: Option<(&'a str, u32)>,
    /// The calls it was in, as [`std::backtrace::Backtrace`] writes them.
    pub trace: Option<&'a str>,
}

/// A place in the code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// The file, from the root of what it belongs to.
    pub file: String,
    /// The line, from 1.
    pub line: Option<u32>,
}

impl Place {
    fn new(file: &str, line: Option<u32>) -> Option<Self> {
        let file = scrub::source(file)?;
        Some(Self { file, line })
    }

    /// Whether it is in the code of Protobench.
    fn is_ours(&self) -> bool {
        self.file.starts_with("crates/")
    }
}

/// One of the calls something broke in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frame {
    /// The function.
    pub function: String,
    /// Where in it, when that is known.
    pub place: Option<Place>,
}

/// What broke, with nothing of the person's in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fault {
    /// What kind of thing it was.
    pub what: What,
    /// What was said of it.
    pub message: String,
    /// Where it was.
    pub place: Option<Place>,
    /// The calls it was in, the last one first.
    pub frames: Vec<Frame>,
}

/// Something the person did before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Did {
    /// How many seconds before.
    pub ago: f64,
    /// What it was, such as `placed a part: led`.
    pub what: String,
    /// How many times in a row.
    pub times: u32,
}

/// Something that went wrong, as its makers are told of it, once the person
/// agrees. [`crate::Recorder::report`] makes one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// What tells it from any other: 32 digits, drawn at random.
    pub id: String,
    /// When it was made, in seconds since 1970.
    pub made: f64,
    /// What it broke on.
    pub facts: Facts,
    /// What broke.
    pub fault: Fault,
    /// What the person did before, the last thing last.
    pub did: Vec<Did>,
}

impl Report {
    /// Without a scrub, what is private is not known, and nothing that could
    /// hold any of it goes in.
    pub(crate) fn new(
        id: [u8; 16],
        made: f64,
        facts: &Facts,
        scrub: Option<&Scrub>,
        broke: &Broke<'_>,
        did: Vec<Did>,
    ) -> Self {
        let none = Scrub::default();
        let known = scrub.unwrap_or(&none);
        let message = match (scrub, broke.is_written) {
            (None, _) => String::new(),
            (Some(scrub), true) => scrub.written(broke.message),
            (Some(scrub), false) => scrub.made(broke.message),
        };
        let fact = |text: &str| known.line(text, FACT);
        Self {
            id: format!("{:032x}", u128::from_be_bytes(id)),
            made,
            facts: Facts {
                version: fact(&facts.version),
                commit: fact(&facts.commit),
                on: fact(&facts.on),
                system: fact(&facts.system),
                system_version: fact(&facts.system_version),
                browser: fact(&facts.browser),
                browser_version: fact(&facts.browser_version),
                gpu: fact(&facts.gpu),
                language: fact(&facts.language),
                window: facts.window,
            },
            fault: Fault {
                what: broke.what,
                message: short(&message, MESSAGE),
                place: broke
                    .place
                    .and_then(|(file, line)| Place::new(file, Some(line))),
                frames: frames(broke.trace.unwrap_or_default()),
            },
            did,
        }
    }

    /// What is the same in every report of the same fault: what kind it is,
    /// in which file, and what was said, whatever the numbers in it.
    pub fn key(&self) -> String {
        let [what, file, message] = self.fingerprint();
        format!("{what}|{file}|{message}")
    }

    fn fingerprint(&self) -> [String; 3] {
        let file = self.fault.place.as_ref().map(|place| place.file.clone());
        let mut message = String::new();
        for letter in self.fault.message.chars() {
            let letter = if letter.is_ascii_digit() { '0' } else { letter };
            if letter != '0' || !message.ends_with('0') {
                message.push(letter);
            }
        }
        let name = self.fault.what.name().to_owned();
        [name, file.unwrap_or_default(), message]
    }

    /// The report word for word as it is sent: what a person is shown before
    /// agreeing to it.
    pub fn text(&self) -> String {
        serde_json::to_string_pretty(&self.event()).unwrap_or_default()
    }

    /// The person agrees that it is sent, and these with it. Only whoever
    /// asked them may say so.
    pub fn agreed(self, with: Vec<Attachment>) -> Agreed {
        Agreed::new(self, with)
    }

    /// The report as an event of Sentry.
    fn event(&self) -> Value {
        let Facts {
            version,
            commit,
            on,
            system,
            system_version,
            browser,
            browser_version,
            gpu,
            language,
            window: [wide, tall],
        } = &self.facts;
        let mut contexts = json!({ "app": { "app_version": version, "app_build": commit } });
        for (key, name, of) in [
            ("os", system, system_version),
            ("browser", browser, browser_version),
        ] {
            if !name.is_empty() {
                contexts[key] = json!({ "name": name, "version": of });
            }
        }
        if !gpu.is_empty() {
            contexts["gpu"] = json!({ "name": gpu });
        }
        if !language.is_empty() {
            contexts["culture"] = json!({ "locale": language });
        }
        let is_over = self.fault.what == What::Stopped;
        let mut exception = json!({
            "type": self.fault.what.name(),
            "value": self.fault.message,
            "mechanism": { "type": self.fault.what.name(), "handled": !is_over },
        });
        // The last call goes last there.
        let frames: Vec<Value> = self.fault.frames.iter().rev().map(written).collect();
        if !frames.is_empty() {
            exception["stacktrace"] = json!({ "frames": frames });
        } else if let Some(place) = &self.fault.place {
            // Not to lose where it was.
            let only = Frame {
                function: String::new(),
                place: Some(place.clone()),
            };
            exception["stacktrace"] = json!({ "frames": [written(&only)] });
        }
        let did = self.did.iter().map(|did| {
            let times = match did.times {
                0 | 1 => String::new(),
                times => format!(" ({times} times)"),
            };
            json!({
                "timestamp": self.made - did.ago,
                "category": "did",
                "message": format!("{}{times}", did.what),
            })
        });
        let did: Vec<Value> = did.collect();
        let place = self.fault.place.as_ref().map(|place| match place.line {
            Some(line) => format!("{}:{line}", place.file),
            None => place.file.clone(),
        });
        let commit: String = commit.chars().take(12).collect();
        let release = match commit.as_str() {
            "" => format!("protobench@{version}"),
            commit => format!("protobench@{version}+{commit}"),
        };
        json!({
            "event_id": self.id,
            "timestamp": self.made,
            "platform": "other",
            "level": if is_over { "fatal" } else { "error" },
            "release": release,
            "environment": on,
            "exception": { "values": [exception] },
            "breadcrumbs": { "values": did },
            "contexts": contexts,
            "tags": {
                "window": format!("{wide}x{tall}"),
                "language": language,
                "place": place,
            },
            "fingerprint": self.fingerprint(),
            // Sentry is not to keep the address it came from.
            "sdk": {
                "name": "protobench.report",
                "version": env!("CARGO_PKG_VERSION"),
                "settings": { "infer_ip": "never" },
            },
        })
    }
}

/// A call as Sentry has it.
fn written(frame: &Frame) -> Value {
    let mut call = json!({
        "in_app": frame.place.as_ref().is_some_and(Place::is_ours)
            || frame.function.contains("protobench"),
    });
    if !frame.function.is_empty() {
        call["function"] = json!(frame.function);
    }
    if let Some(place) = &frame.place {
        call["filename"] = json!(place.file);
        if let Some(line) = place.line {
            call["lineno"] = json!(line);
        }
    }
    call
}

/// The calls in a backtrace, the last one first, without those that only
/// carry a panic to whoever catches it.
fn frames(trace: &str) -> Vec<Frame> {
    let mut frames: Vec<Frame> = Vec::new();
    for line in trace.lines().map(str::trim) {
        if let Some(at) = line.strip_prefix("at ") {
            if let Some(last) = frames.last_mut() {
                let (file, line) = scrub::place(at);
                last.place = Place::new(file, line);
            }
        } else if let Some((number, function)) = line.split_once(": ")
            && number.parse::<u32>().is_ok()
        {
            frames.push(Frame {
                function: short(plain(function.trim()), FUNCTION),
                place: None,
            });
        }
    }
    let first = frames
        .iter()
        .position(|frame| !carries_a_panic(&frame.function));
    frames.drain(..first.unwrap_or(0));
    frames.truncate(FRAMES);
    frames
}

/// The name of a function without the number a build gives it.
fn plain(function: &str) -> &str {
    match function.rsplit_once("::h") {
        Some((name, hash))
            if hash.len() == 16 && hash.chars().all(|letter| letter.is_ascii_hexdigit()) =>
        {
            name
        }
        _ => function,
    }
}

fn carries_a_panic(function: &str) -> bool {
    let ways = [
        "std::backtrace",
        "std::panicking",
        "std::sys::backtrace",
        "core::panicking",
        "core::option::",
        "core::result::",
        "rust_begin_unwind",
        "__rust",
        "<alloc::boxed::Box<",
        "<std::backtrace",
    ];
    ways.iter().any(|way| function.starts_with(way))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Recorder;

    const TRACE: &str = "   0: std::backtrace::Backtrace::force_capture
             at /rustc/0123/library/std/src/backtrace.rs:312:9
   1: core::panicking::panic_fmt::h0123456789abcdef
   2: protobench::carry::<impl protobench::app::App>::remove::h0123456789abcdef
             at /home/ada/protobench/crates/app/src/carry.rs:312:21
   3: core::ops::function::FnOnce::call_once
   4: main
             at /home/ada/porch light.txt:3:1
";

    fn recorder() -> Recorder {
        Recorder::new(Facts {
            version: "0.1.0".to_owned(),
            commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            on: "desktop".to_owned(),
            system: "Ubuntu".to_owned(),
            system_version: "24.04".to_owned(),
            gpu: "llvmpipe".to_owned(),
            language: "pt".to_owned(),
            window: [1360, 860],
            ..Facts::default()
        })
    }

    fn broke(message: &str) -> Broke<'_> {
        Broke {
            what: What::Stopped,
            message,
            is_written: false,
            place: Some(("crates/app/src/carry.rs", 312)),
            trace: Some(TRACE),
        }
    }

    #[test]
    fn a_report_says_what_broke_where_on_what_and_after_what() {
        let recorder = recorder();
        recorder.note("placed a part", "led");
        recorder.note("placed a part", "led");
        let report = recorder.report([7; 16], &broke("the len is 3 but the index is 7"));
        let event: Value = serde_json::from_str(&report.text()).unwrap();
        assert_eq!(event["event_id"], "07".repeat(16));
        assert_eq!(event["release"], "protobench@0.1.0+0123456789ab");
        assert_eq!(event["environment"], "desktop");
        assert_eq!(event["level"], "fatal");
        assert_eq!(
            event["contexts"]["os"],
            json!({"name": "Ubuntu", "version": "24.04"})
        );
        assert_eq!(event["contexts"]["gpu"]["name"], "llvmpipe");
        assert_eq!(event["contexts"]["culture"]["locale"], "pt");
        assert!(event["contexts"]["browser"].is_null());
        assert_eq!(event["tags"]["window"], "1360x860");
        assert_eq!(event["tags"]["place"], "crates/app/src/carry.rs:312");
        let broken = &event["exception"]["values"][0];
        assert_eq!(broken["type"], "panic");
        assert_eq!(broken["value"], "the len is 3 but the index is 7");
        let did = &event["breadcrumbs"]["values"];
        assert_eq!(did[0]["message"], "placed a part: led (2 times)");
        assert!(did[0]["timestamp"].as_f64() <= event["timestamp"].as_f64());
        // No user, and Sentry is told not to find out where it came from.
        assert_eq!(event["sdk"]["settings"]["infer_ip"], "never");
        assert!(event["user"].is_null() && event["server_name"].is_null());
    }

    #[test]
    fn the_calls_are_told_from_the_first_to_the_one_that_broke() {
        let report = recorder().report([7; 16], &broke("no"));
        let event = report.event();
        let calls = &event["exception"]["values"][0]["stacktrace"]["frames"];
        let expected = json!([
            { "function": "main", "in_app": false },
            { "function": "core::ops::function::FnOnce::call_once", "in_app": false },
            {
                "function": "protobench::carry::<impl protobench::app::App>::remove",
                "filename": "crates/app/src/carry.rs",
                "lineno": 312,
                "in_app": true,
            },
        ]);
        assert_eq!(*calls, expected);
        // With no backtrace, where it was is not lost.
        let bare = Broke {
            trace: None,
            ..broke("no")
        };
        let event = recorder().report([7; 16], &bare).event();
        let calls = &event["exception"]["values"][0]["stacktrace"]["frames"];
        assert_eq!(calls[0]["filename"], "crates/app/src/carry.rs");
        assert_eq!(calls[0]["lineno"], 312);
    }

    #[test]
    fn the_same_fault_is_known_again_whatever_its_numbers() {
        let recorder = recorder();
        let key = |message: &str| recorder.report([1; 16], &broke(message)).key();
        let one = key("the len is 3 but the index is 7");
        assert_eq!(one, key("the len is 12 but the index is 40"));
        assert_ne!(one, key("attempt to divide by zero"));
        let elsewhere = Broke {
            place: Some(("crates/app/src/app.rs", 1)),
            ..broke("the len is 3 but the index is 7")
        };
        assert_ne!(one, recorder.report([1; 16], &elsewhere).key());
    }

    #[test]
    fn a_report_is_kept_and_read_back_the_same() {
        let recorder = recorder();
        recorder.note("started the run", "");
        let mut report = recorder.report([9; 16], &broke("no"));
        report.made = 1_798_624_696.5;
        let kept = serde_json::to_string(&report).unwrap();
        let read: Report = serde_json::from_str(&kept).unwrap();
        assert_eq!(read, report);
    }

    /// All that is private, everywhere it could come from.
    #[test]
    fn nothing_of_the_person_is_in_a_report_made_from_a_state_full_of_it() {
        let secrets = [
            "ada-lovelace",
            "gho_16C7e42F292c6912E7710c838347Ae178B4a",
            "/home/ada",
            "Porch light",
            "Luz da varanda",
            "varanda.json",
            "varanda.hex",
        ];
        let recorder = recorder();
        recorder.hide(secrets.iter().map(|secret| (*secret).to_owned()).collect());
        recorder.learn(|facts| facts.gpu = "GPU of ada-lovelace".to_owned());
        recorder.note("named a part", "led");
        let typed = "void loop() { my_diary(); }";
        let messages = [
            format!("byte index 3 is not a char boundary; it is inside 'é' of `{typed}`"),
            format!("called `Result::unwrap()` on an `Err` value: Odd {{ text: {typed:?} }}"),
            "PORCH LIGHT has no legs, in Luz da varanda".to_owned(),
            "/home/ada/My Projects/varanda.json: it does not open".to_owned(),
            "C:\\Users\\ada\\My Projects\\varanda.json".to_owned(),
            format!("401 for ada-lovelace with {}", secrets[1]),
            "asked https://github.com/ada-lovelace/luz-da-varanda".to_owned(),
        ];
        let trace = "   0: protobench::main
             at /home/ada/My Projects/varanda.rs:3:1
   1: varanda
             at /home/ada/varanda.json:3:1";
        for message in &messages {
            let broke = Broke {
                what: What::Stopped,
                message,
                is_written: false,
                place: Some(("/home/ada/My Projects/crates/app/src/app.rs", 3)),
                trace: Some(trace),
            };
            let report = recorder.report([3; 16], &broke);
            for told in [report.text(), serde_json::to_string(&report).unwrap()] {
                let told = told.to_lowercase();
                for secret in secrets
                    .iter()
                    .chain(&["my_diary", "My Projects", "github.com"])
                {
                    let secret = secret.to_lowercase();
                    assert!(!told.contains(&secret), "{secret} is in {told}");
                }
                assert!(told.contains("crates/app/src/app.rs"), "{told}");
            }
        }
    }
}
