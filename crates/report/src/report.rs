//! What a report says.

use std::fmt;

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
/// How long an address is at most, in letters: a browser and GitHub both take
/// one that long.
const ADDRESS: usize = 6_000;
/// How much of an address what the person wrote takes at most.
const WROTE: usize = 3_000;
/// How long what the person writes is at most, in letters.
pub const SAW: usize = 4_000;
/// How many calls, and how many things done, an issue tells at most.
const TOLD: usize = 15;

/// What starts the part of an issue that is shown letter by letter.
const FENCE: &str = "```text";

/// Where an issue is opened.
const ISSUES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new");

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
    /// Nothing that was caught: the person tells of something they saw.
    Told,
}

impl What {
    fn name(self) -> &'static str {
        match self {
            Self::Stopped => "panic",
            Self::Simulation => "simulation",
            Self::Told => "told",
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
    /// The calls it was in, as [`std::backtrace::Backtrace`] writes them, or
    /// a browser does.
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

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.file)?;
        match self.line {
            Some(line) => write!(f, ":{line}"),
            None => Ok(()),
        }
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

impl Did {
    /// What it was, and how many times when they are more than one.
    fn said(&self) -> String {
        match self.times {
            0 | 1 => self.what.clone(),
            times => format!("{} ({times} times)", self.what),
        }
    }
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
    /// What the person wrote of it, for whoever reads this.
    /// [`crate::Recorder::tell`] puts it here.
    #[serde(default)]
    pub saw: String,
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
            saw: String::new(),
        }
    }

    /// What is the same in every report of the same fault: what kind it is,
    /// in which file, and what was said, whatever the numbers in it.
    pub fn key(&self) -> String {
        let [what, file, message] = self.fingerprint();
        format!("{what}|{file}|{message}")
    }

    fn fingerprint(&self) -> [String; 3] {
        if self.fault.what == What::Told {
            // What two people tell is not the same because neither broke.
            return [
                self.fault.what.name().to_owned(),
                self.id.clone(),
                String::new(),
            ];
        }
        let file = self.fault.place.as_ref().map(|place| place.file.clone());
        let name = self.fault.what.name().to_owned();
        let message = without_numbers(&self.fault.message);
        [name, file.unwrap_or_default(), message]
    }

    /// The report word for word as it is sent: what a person is shown before
    /// agreeing to it.
    pub fn text(&self) -> String {
        serde_json::to_string_pretty(&self.event()).unwrap_or_default()
    }

    /// The address that opens an issue on GitHub with the short of this
    /// already in it, for the person to say the rest and to post or not.
    /// Opening it tells GitHub what is in the address, and nobody else.
    pub fn issue(&self) -> String {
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
        let fault = &self.fault;
        let saw = as_long_as(self.saw.trim(), WROTE);
        let message = match (fault.what, fault.message.as_str()) {
            (What::Told, _) => "",
            (_, "") => "it said nothing",
            (_, message) => message,
        };
        let first = |text: &str| short(text.lines().next().unwrap_or_default(), 80);
        let title = match fault.what {
            What::Stopped => format!("Protobench broke: {}", first(message)),
            What::Simulation => format!("The simulation stopped: {}", first(message)),
            What::Told => first(&saw),
        };
        let asked = if saw.is_empty() {
            "**What I was doing**"
        } else {
            "**What I saw**"
        };
        let mut lines = vec![asked.to_owned(), String::new()];
        // A line to write in, when nothing was written.
        let wrote = if saw.is_empty() { "\n" } else { saw.as_str() };
        lines.extend(wrote.lines().map(str::to_owned));
        lines.extend([
            String::new(),
            "**What Protobench says of it**".to_owned(),
            String::new(),
            FENCE.to_owned(),
        ]);
        lines.extend((!message.is_empty()).then(|| short(message, 400)));
        lines.extend(fault.place.as_ref().map(|place| format!("in {place}")));
        lines.push(format!("protobench {version} {commit}, {on}"));
        for (name, of) in [(system, system_version), (browser, browser_version)] {
            lines.extend((!name.is_empty()).then(|| format!("{name} {of}")));
        }
        // With no window there is none of these.
        if !gpu.is_empty() {
            lines.push(format!("{gpu}, {wide}x{tall}, {language}"));
        }
        if !fault.frames.is_empty() {
            lines.extend([String::new(), "calls, the last one first:".to_owned()]);
            lines.extend(fault.frames.iter().take(TOLD).map(|frame| {
                let place = frame.place.as_ref();
                let place = place.map(|place| format!(" {place}")).unwrap_or_default();
                format!("  {}{place}", short(&frame.function, 120))
            }));
        }
        if !self.did.is_empty() {
            lines.extend([
                String::new(),
                "done before, the last thing last:".to_owned(),
            ]);
            let last = self.did.iter().skip(self.did.len().saturating_sub(TOLD));
            lines.extend(last.map(|did| format!("  {}", did.said())));
        }
        let mut address = format!("{ISSUES}?title={}&body=", in_an_address(&title));
        let end = in_an_address("```\n");
        for line in lines {
            let line = in_an_address(&(line + "\n"));
            if address.len() + line.len() + end.len() > ADDRESS {
                break;
            }
            address.push_str(&line);
        }
        address + &end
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
        let what = self.fault.what;
        let is_over = what == What::Stopped;
        let mut exception = json!({
            "type": what.name(),
            "value": self.fault.message,
            "mechanism": { "type": what.name(), "handled": !is_over },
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
            json!({
                "timestamp": self.made - did.ago,
                "category": "did",
                "message": did.said(),
            })
        });
        let did: Vec<Value> = did.collect();
        let place = self.fault.place.as_ref().map(Place::to_string);
        let commit: String = commit.chars().take(12).collect();
        let release = match commit.as_str() {
            "" => format!("protobench@{version}"),
            commit => format!("protobench@{version}+{commit}"),
        };
        let mut event = json!({
            "event_id": self.id,
            "timestamp": self.made,
            "platform": "other",
            "level": match what {
                What::Stopped => "fatal",
                What::Simulation => "error",
                What::Told => "info",
            },
            "release": release,
            "environment": on,
            "breadcrumbs": { "values": did },
            "contexts": contexts,
            "tags": {
                "window": (*wide > 0).then(|| format!("{wide}x{tall}")),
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
        });
        if what != What::Told {
            event["exception"] = json!({ "values": [exception] });
        }
        if !self.saw.is_empty() || what == What::Told {
            event["logentry"] = json!({ "formatted": self.saw });
        }
        event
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
    let mut frames = if trace.contains(WASM) {
        trace.lines().filter_map(in_a_page).collect()
    } else {
        on_a_desktop(trace)
    };
    let first = frames
        .iter()
        .position(|frame| !carries_a_panic(&frame.function));
    frames.drain(..first.unwrap_or(0));
    frames.truncate(FRAMES);
    frames
}

/// What every browser calls a function of a module, when it has no name.
const WASM: &str = "wasm-function[";

/// A call as a browser writes it in a stack. Chrome has
/// `at protobench.wasm.name (wasm://wasm/protobench.wasm-0a1b:wasm-function[7]:0x1f)`,
/// Firefox `name@http://host/pkg/protobench_bg.wasm:wasm-function[7]:0x1f`, and
/// Safari `<?>.wasm-function[name]@[wasm code]`. The address the page is at
/// is not told.
fn in_a_page(line: &str) -> Option<Frame> {
    let line = line.trim();
    let (name, at) = match line.strip_prefix("at ") {
        Some(call) => call.rsplit_once(" (").unwrap_or(("", call)),
        None => line.split_once('@')?,
    };
    let name = match name.split_once(WASM) {
        Some((_, name)) => name.trim_end_matches(']'),
        None => name.split_once(".wasm.").map_or(name, |(_, name)| name),
    };
    let is_a_name = !name.is_empty() && !name.contains("://");
    let function = if is_a_name {
        plain(name)
    } else {
        // Which one it is, to be looked for in the build.
        at[at.find(WASM)?..].trim_end_matches(')')
    };
    Some(Frame {
        function: short(function, FUNCTION),
        place: None,
    })
}

fn on_a_desktop(trace: &str) -> Vec<Frame> {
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
    frames
}

/// A text as it goes in an address.
fn in_an_address(text: &str) -> String {
    use fmt::Write as _;
    text.bytes().fold(String::new(), |mut out, byte| {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
        out
    })
}

/// As much of a text as takes no more than that many letters of an address.
fn as_long_as(text: &str, most: usize) -> String {
    let mut out = String::new();
    let mut long = 0;
    for letter in text.chars() {
        long += in_an_address(letter.encode_utf8(&mut [0; 4])).len();
        if long > most {
            out.push_str(scrub::GONE);
            break;
        }
        out.push(letter);
    }
    out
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
        "protobench::faults",
        // And on a page.
        "console_error_panic_hook",
        "<console_error_panic_hook",
        "eframe::web::panic_handler",
        "js_sys",
        "<js_sys",
        "web_sys",
        "wasm_bindgen",
        "<wasm_bindgen",
        "imports.wbg",
        "__wbg",
        "__wbindgen",
    ];
    ways.iter().any(|way| function.starts_with(way))
}

/// The same text for any numbers in it, those with letters of an address too.
fn without_numbers(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text.chars().peekable();
    while let Some(letter) = rest.next() {
        if !letter.is_ascii_digit() {
            out.push(letter);
            continue;
        }
        let is_address = letter == '0' && rest.next_if_eq(&'x').is_some();
        let is_of_it =
            |letter: &char| letter.is_ascii_digit() || is_address && letter.is_ascii_hexdigit();
        while rest.next_if(is_of_it).is_some() {}
        out.push('0');
    }
    out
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
    fn the_calls_of_a_page_are_told_whatever_the_browser_and_never_where_it_is() {
        let ours = "protobench::carry::<impl protobench::app::App>::remove";
        let chrome = format!(
            "Error
    at imports.wbg.__wbg_new_0a1b (http://ada.example/pkg/protobench.js:3:1)
    at protobench.wasm.js_sys::Error::new::h0123456789abcdef (wasm://wasm/protobench.wasm-0a1b:wasm-function[9]:0x1f)
    at protobench.wasm.{ours}::h0123456789abcdef (wasm://wasm/protobench.wasm-0a1b:wasm-function[7]:0x2f)
    at wasm://wasm/0a1b:wasm-function[8]:0x3f
    at frame (http://ada.example/pkg/protobench.js:4:1)"
        );
        let firefox = format!(
            "__wbg_new_0a1b@http://ada.example/pkg/protobench.js:3:1
{ours}::h0123456789abcdef@http://ada.example/pkg/protobench_bg.wasm:wasm-function[7]:0x2f
@http://ada.example/pkg/protobench_bg.wasm:wasm-function[8]:0x3f
frame@http://ada.example/pkg/protobench.js:4:1"
        );
        let safari = format!(
            "__wbg_new_0a1b@http://ada.example/pkg/protobench.js:3:1
<?>.wasm-function[{ours}]@[wasm code]
<?>.wasm-function[8]@[wasm code]
frame@http://ada.example/pkg/protobench.js:4:1"
        );
        for (trace, unnamed) in [
            (chrome, "wasm-function[8]:0x3f"),
            (firefox, "wasm-function[8]:0x3f"),
            (safari, "8"),
        ] {
            let broke = Broke {
                trace: Some(&trace),
                ..broke("no")
            };
            let report = recorder().report([7; 16], &broke);
            let calls = report.fault.frames.iter();
            let calls: Vec<&str> = calls.map(|frame| frame.function.as_str()).collect();
            assert_eq!(calls, [ours, unnamed, "frame"]);
            assert!(!report.text().contains("ada.example"));
        }
    }

    /// What an address says, read back.
    fn from_an_address(text: &str) -> String {
        let mut bytes = Vec::new();
        let mut rest = text;
        while let Some(letter) = rest.chars().next() {
            let long = if letter == '%' { 3 } else { letter.len_utf8() };
            let (one, after) = rest.split_at(long);
            match one.strip_prefix('%') {
                Some(code) => bytes.push(u8::from_str_radix(code, 16).unwrap()),
                None => bytes.extend(one.bytes()),
            }
            rest = after;
        }
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn an_issue_starts_with_the_short_of_the_report_and_is_an_address() {
        let recorder = recorder();
        recorder.note("placed a part", "led");
        let report = recorder.report([7; 16], &broke("the len is 3 & the index is 7, não é?"));
        let issue = report.issue();
        let start = "https://github.com/3dneweraai/protobench/issues/new?title=";
        let (title, body) = issue
            .strip_prefix(start)
            .and_then(|rest| rest.split_once("&body="))
            .unwrap();
        assert_eq!(
            from_an_address(title),
            "Protobench broke: the len is 3 & the index is 7, não é?"
        );
        let body = from_an_address(body);
        for told in [
            "**What I was doing**",
            "in crates/app/src/carry.rs:312",
            "protobench 0.1.0 0123456789abcdef",
            "Ubuntu 24.04",
            "llvmpipe, 1360x860, pt",
            "  protobench::carry::<impl protobench::app::App>::remove crates/app/src/carry.rs:312",
            "  placed a part: led",
        ] {
            assert!(body.contains(told), "{told} is not in {body}");
        }
        assert!(body.ends_with("```\n"), "{body}");
        // However much there is to tell, it is an address a browser takes.
        let deep = (0..FRAMES).map(|n| format!("{n}: protobench::{}", "é".repeat(200)));
        let deep = deep.collect::<Vec<_>>().join("\n");
        let long = "é".repeat(900);
        let broke = Broke {
            trace: Some(&deep),
            ..broke(&long)
        };
        let issue = recorder.report([7; 16], &broke).issue();
        assert!(issue.len() <= ADDRESS, "{}", issue.len());
        assert!(issue.is_ascii());
        assert!(from_an_address(&issue).ends_with("```\n"));
    }

    #[test]
    fn what_a_person_tells_goes_in_their_words_and_is_no_fault() {
        let recorder = recorder();
        let told = Broke {
            what: What::Told,
            message: "",
            is_written: true,
            place: None,
            trace: None,
        };
        let wrote = "The red LED is dark.\n\nIt \"should\" shine at 5 V, não é?";
        let mut report = recorder.report([7; 16], &told);
        recorder.tell(&mut report, wrote);
        let event = report.event();
        assert_eq!(event["logentry"]["formatted"], wrote);
        assert_eq!(event["level"], "info");
        assert!(event["exception"].is_null());
        // Two of them are two, even when they say the same.
        let mut other = recorder.report([8; 16], &told);
        recorder.tell(&mut other, wrote);
        assert_ne!(event["fingerprint"], other.event()["fingerprint"]);

        let issue = from_an_address(&report.issue());
        assert!(issue.contains("?title=The red LED is dark.&body=**What I saw**"));
        assert!(issue.contains(wrote) && issue.contains("llvmpipe, 1360x860, pt"));
        assert!(!issue.contains("said nothing"));
        // However long it is, the rest fits after it.
        recorder.tell(&mut report, &"é".repeat(SAW * 2));
        assert_eq!(report.saw.chars().count(), SAW);
        let issue = report.issue();
        assert!(issue.len() <= ADDRESS, "{}", issue.len());
        let issue = from_an_address(&issue);
        assert!(issue.contains("llvmpipe") && issue.ends_with("```\n"));
        // Of something that did break, both are told.
        let mut report = recorder.report([7; 16], &broke("no"));
        recorder.tell(&mut report, "it was dark");
        let event = report.event();
        assert_eq!(event["logentry"]["formatted"], "it was dark");
        assert_eq!(event["exception"]["values"][0]["value"], "no");
    }

    #[test]
    fn the_same_fault_is_known_again_whatever_its_numbers() {
        let recorder = recorder();
        let key = |message: &str| recorder.report([1; 16], &broke(message)).key();
        let one = key("the len is 3 but the index is 7");
        assert_eq!(one, key("the len is 12 but the index is 40"));
        assert_ne!(one, key("attempt to divide by zero"));
        let one = key("not simulated: SLEEP, at 0x01ab");
        assert_eq!(one, key("not simulated: SLEEP, at 0x1cd0"));
        assert_ne!(one, key("not simulated: BREAK, at 0x01ab"));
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
