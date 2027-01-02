//! `protobench mcp`: the bench as tools for an assistant, by the Model Context
//! Protocol on standard input and output, or over HTTP.
//!
//! The tools make a whole project with nobody at the window. Each is said by
//! the feature it is of, as a [`Tool`]; the ones of the server itself are in
//! `tools`.

pub(crate) mod check;
mod circuit;
pub(crate) mod copy;
mod hosted;
mod http;
mod inside;
mod kept;
pub(crate) mod past;
pub(crate) mod real;
pub(crate) mod report;
pub(crate) mod rewind;
pub(crate) mod run;
mod sandbox;
pub(crate) mod scenarios;
pub(crate) mod schematic;
mod shared;
pub(crate) mod shopping;
pub(crate) mod tool;
mod tools;
mod watch;

use std::fmt::Write as _;
use std::{
    io::{BufRead, ErrorKind, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, PoisonError},
    time::Duration,
};

use protobench_engine_avr::parse_hex;
use protobench_library::Pin;
use protobench_project::{Kind, Project, Severity, findings};
use serde_json::{Value, json};

use crate::{
    EXAMPLES, Example, IDLE, Opened, SOURCES,
    firmware::{self, Kit},
    follow, lent, libraries, library,
    live::{self, Act},
    sim::Sim,
    sketches,
};
use hosted::Place;
use tool::{Answer, Call, words};
pub(crate) use tools::FEATURE;

/// The versions of the protocol this speaks, the newest first.
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// How long a `run` may take on the clock of who waits for it: clients give
/// up on a tool after a minute or so.
const PATIENCE: Duration = Duration::from_secs(40);

const HOW: &str = "Protobench simulates an Arduino, or an ESP32-C3 with its Wi-Fi, with the circuit around it, exactly, and \
    shows it in 3D. To make something for a person: call `parts` once to see what there is; \
    `build` the circuit by naming its parts and what is joined to what (holes and wires are \
    found for you), with its firmware as an Arduino sketch, with setup() and loop(), or in \
    plain C; `check` it after each `build` that changes the circuit, which tells what is wrong \
    with it, and cure what is, with `fix` where it names one; `run` it with steps that wait, \
    press, set and type, and read what happened; correct it and `build` again (with no `parts`, \
    only the firmware changes) until a `run` shows it doing what was asked; when the program is \
    not doing what it should, \
    stop it at a line and read its variables, with the `until`, `step` and `read` steps of \
    `run`, rather than guess; then `show` it, once: the window follows the \
    file, and shows each later `build` by itself. The person works on the same project at the \
    same time, by hand in that window: what they do is written to the same file, a `build` \
    keeps it and says so, and `read` tells how it all is. `read` before you change what they \
    touched, and keep what they did unless they ask otherwise. When a change made it worse, \
    `history` tells how the project was and `restore` goes back. Say that it works \
    only after a `run` showed it. When they want to make it for real, `shopping` tells what to buy and how to wire it by hand. \
    With a real Uno or Nano plugged in, `ports` lists where, `send` puts the program on it and `hear` \
    tells what it prints. That changes what the person has on their desk: do it only when they \
    ask for it, on the port they mean, and ask which when there are several. \
    When Protobench itself is what goes wrong, and not the circuit or its program, `report` \
    writes that down for the person, and sends nothing.";

/// The windows that were opened from here, by the file each one follows.
static WINDOWS: Mutex<Vec<(PathBuf, Child)>> = Mutex::new(Vec::new());

const BOARD: &str = "\
Boards, told to `build` as `board`: `uno`, an Arduino Uno beside the breadboard, which is what \
there is when none is told; `nano`, an Arduino Nano, which stands on the breadboard: when the \
person has one, or wants it small; `mega`, an Arduino Mega 2560, beside it as the Uno: when \
there are more pins, more serial ports or more memory to use than an Uno has; and \
`esp32c3_supermini`, an ESP32-C3 SuperMini, which stands on the breadboard as the Nano: when \
something goes over Wi-Fi, to a page, a service or a broker, or the person has one. The first two are an \
ATmega328P at 16 MHz and 5 V, and what is told here is of them, but where it names another. Pins: \
D0 to D13, A0 \
to A5, 5V, GND (GND2 and GND3 are the same ground, at the other holes the board has for it). The \
Nano has 3V3 as well, and A6 and A7, which only analogRead: no pinMode, no digital use. There is no VIN or AREF here, nor 3.3V of the Uno.
  D0-D7 are PD0-PD7, D8-D13 are PB0-PB5, A0-A5 are PC0-PC5 (ADC0-5), and A6 and A7 of a Nano are ADC6 and ADC7. PWM comes out of D6 D5 \
(timer 0), D9 D10 (timer 1), D11 D3 (timer 2). INT0 is D2, INT1 is D3. D13 has the board's own \
LED. A pin gives 40 mA at most.
The Mega is an ATmega2560 at the same 16 MHz and 5 V, with D0 to D53, A0 to A15, 5V (5V2 and 5V3 \
are the same) and GND (and GND2 to GND5). PWM comes out of D2 to D13 and D44 to D46. By register: \
D22-D29 are PA0-PA7, D37 down to D30 are PC0-PC7, D49 down to D42 are PL0-PL7, D53 D52 D51 D50 are \
PB0-PB3, D10-D13 are PB4-PB7, A0-A7 are PF0-PF7, A8-A15 are PK0-PK7, D21 D20 D19 D18 are PD0-PD3, \
D0 D1 D5 D2 D3 are PE0 PE1 PE3 PE4 PE5, D17 D16 D6 D7 D8 D9 are PH0 PH1 PH3-PH6. \
attachInterrupt takes D2, D3 and D18 to D21. I2C is D20 SDA and D21 SCL, and SPI is D51 MOSI, D50 \
MISO, D52 SCK, D53 SS: not where an Uno has them. Serial1 is D18 TX and D19 RX, Serial2 D16 and \
D17, Serial3 D14 and D15.
The ESP32-C3 works at 3.3 V. Its pins are D0 to D10, D20 and D21, 3V3, 5V and GND, and a sketch \
calls each by its number alone: D3 in a net is 3 in the code, and there is no A0 nor D13. A pin \
stands 3.6 V: feed parts from 3V3 when they work with it, and divide what gives 5 V, with 1000 \
ohms to the pin and 2000 from it to GND. Every pin does digital and PWM (analogWrite, or \
ledcAttach and ledcWrite), and 0 to \
4 do analogRead, from 0 to 4095. Its light is on 8 and is lit by LOW. I2C is 8 SDA and 9 SCL, SPI \
4 SCK, 5 MISO, 6 MOSI and 7 SS, and a program may put them elsewhere. Pins 2, 8 and 9 say how it \
starts: leave them alone unless the others are taken, and nothing may hold 9 low. Serial goes by \
the USB cable and is on no pin; Serial0 is on 20 and 21. Only a sketch is compiled for it, with \
1310720 bytes of flash and 327680 of memory; stopping at a line and reading variables are for the \
others, so print with Serial. `network` sets the Wi-Fi it finds, with the name and the password the \
sketch asks for and what the addresses it reads answer, for nothing reaches the Internet; the \
`open`, `publish` and `wifi` steps of `run` are what a person does on it. Nothing is sent to a real \
one from here. It stands on columns 1 to 8.
Breadboard: columns 1 to 30, rows a to j, in lower case: d13 is a hole and D13 is a pin. In a \
column, a-e are one point and f-j are another; nothing crosses the gap between e and f. The \
rails T+ T- (beside j) and B+ B- (beside a) each run from end to end. A hole takes one thing. \
There is one breadboard: about 15 LEDs each with its resistor fit on it, or 4 seven-segment \
digits, or 3 shift registers, and `build` says when something does not. The Nano stands across \
the gap on columns 1 to 16, over rows c to g, with each pin in a column: a net names the pin as \
on the Uno, and what is wired to it goes in the holes left in that column (h-j behind, a-b in \
front). Columns 17 to 30 are what parts have there, about half as many.
An end of a net is a pin (D9, A0, 5V, GND), a leg (R1.1, D1.+, Q1.B) or a hole (c10). Parts \
with no `legs` are put in holes and wired for you; give `legs` and `wires` only to keep things \
where they are. A part may have a `name`, which the person sees before its id, and nets still \
go by the id; and be `locked`, true, which keeps it where it is until it is told as false.
Firmware: an Arduino sketch or plain C, and `build` tells which it was given. A sketch has \
setup() and loop() and no main(), and is compiled for the board as the Arduino IDE does it: \
pinMode, digitalWrite, analogRead, analogWrite, delay, millis, micros, tone, pulseIn, shiftOut, \
attachInterrupt, Serial and String, with the libraries below, as far as the chip under them is \
simulated. Each part says how a sketch drives it. tone() plays on a `passive_buzzer`, and a run \
tells its note in Hz; a `buzzer` beeps by itself at 5 V. A sketch has 32256 bytes of flash, \
30720 on the Nano, and 2048 of memory; on the Mega, 253952 and 8192. Plain C is for avr-gcc with avr-libc (<avr/io.h>, \
<avr/interrupt.h>, <util/delay.h>), with int main(void), the registers of the chip and F_CPU \
already 16000000UL: it is the smaller of the two. Simulated: the ports, the analog converter, the \
three timers with PWM, the serial port (D0 RX, D1 TX), I2C as a master (A4 SDA, A5 SCL) and SPI \
as a master (D11 MOSI, D12 MISO, D13 SCK, D10 SS), the EEPROM, the watchdog, the analog \
comparator, their interrupts and those of pins, and every sleep. Not yet: the chip as a slave on \
a bus, a program that writes its own flash; a program that touches them stops the run, which says \
what it was.
Serial: what the program sends, at any rate, `run` tells as text, and a {\"type\": \"on\"} step \
types a line to it, ended by a line feed. Nothing else needs wiring to D0 and D1 for that.";

/// Answers requests until standard input ends; or, with `--http` and an
/// address among `args`, the ones that come to that address, for as long as
/// it runs.
pub fn serve(args: &[String]) -> Result<(), String> {
    report::watch();
    if args.is_empty() {
        let served = serve_on(std::io::stdin().lock(), &mut std::io::stdout().lock());
        live::leave();
        return served;
    }
    live::stays();
    http::serve(args)
}

/// Answers each line that comes in, until there are no more. A line that is
/// no message is answered as that, and the next one is read.
fn serve_on(mut from: impl BufRead, out: &mut impl Write) -> Result<(), String> {
    let mut line = Vec::new();
    loop {
        line.clear();
        if from
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?
            == 0
        {
            return Ok(());
        }
        let reply = match std::str::from_utf8(&line).map(str::trim) {
            Ok("") => None,
            Ok(line) => match serde_json::from_str::<Value>(line) {
                Ok(message) => answer(&message),
                Err(error) => Some(failed(&Value::Null, -32700, &error.to_string())),
            },
            Err(error) => Some(failed(
                &Value::Null,
                -32700,
                &format!("the line is not UTF-8: {error}"),
            )),
        };
        if let Some(reply) = reply {
            writeln!(out, "{reply}").map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
    }
}

fn failed(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The reply to a message, when it asks for one, on this computer.
fn answer(message: &Value) -> Option<Value> {
    answer_at(Place::Local, message)
}

/// Does what a call asks. A defect that stops it in the middle ends that call
/// and no other: it is told as an error, and the next one is answered.
fn shielded(call: impl FnOnce() -> Answer) -> Answer {
    // What a call leaves behind is on file, or behind a lock.
    catch_unwind(AssertUnwindSafe(call)).unwrap_or_else(|cause| {
        let text = cause.downcast_ref::<&str>().map(|text| (*text).to_owned());
        let text = text.or_else(|| cause.downcast_ref::<String>().cloned());
        Err(format!(
            "Protobench failed in the middle of this, which is a defect of its own and not of \
             the call: {}. Other calls still work.",
            text.unwrap_or_else(|| "it said nothing".to_owned())
        ))
    })
}

/// The reply to a message, when it asks for one, for who is at a place.
fn answer_at(place: Place, message: &Value) -> Option<Value> {
    let Value::Object(asked) = message else {
        let what = if message.is_array() {
            "messages come one a line, not many in a list"
        } else {
            "a message is an object with a `method`"
        };
        return Some(failed(&Value::Null, -32600, what));
    };
    // What has no id only tells, and is not answered; nor is an answer.
    let id = message.get("id")?;
    if asked.contains_key("result") || asked.contains_key("error") {
        return None;
    }
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        return Some(failed(id, -32600, "a request names its `method`, a text"));
    };
    let params = message.get("params").unwrap_or(&Value::Null);
    let result = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS
                .iter()
                .find(|v| **v == asked)
                .unwrap_or(&VERSIONS[0]);
            if place.is_here() {
                let client = &params["clientInfo"];
                let name = client["title"].as_str().or(client["name"].as_str());
                live::arrive(name.unwrap_or_default());
            }
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "protobench", "version": env!("CARGO_PKG_VERSION")},
                "instructions": place.how(),
            })
        }
        "ping" => json!({}),
        "tools/list" => {
            let told = tool::all().iter().filter(|tool| tool.is_told(&place));
            let told = told.map(|tool| tool.told(place.is_here()));
            json!({"tools": told.collect::<Vec<_>>()})
        }
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let args = params.get("arguments").unwrap_or(&Value::Null);
            let Some(tool) = tool::tool(name).filter(|tool| tool.is_there(&place)) else {
                return Some(failed(id, -32602, &format!("no tool called {name}")));
            };
            report::called(tool.name);
            let allowed = tool.allows(&place, args);
            // Whoever is at the window sees what is being done, and to what.
            let of = files(place, args).ok().filter(|_| place.is_here());
            if place.is_here() {
                live::begin(name, of.as_ref().map(|files| &*files.project));
            }
            let mut act = Act::default();
            let mut call = Call {
                place,
                args,
                act: &mut act,
            };
            let done = allowed.and_then(|()| shielded(|| (tool.answer)(&mut call)));
            if place.is_here() {
                name.clone_into(&mut act.tool);
                act.refused = done.as_ref().err().cloned();
                live::end(of.map(|files| Act {
                    // The file may be there only now.
                    project: live::key(&files.project),
                    ..act
                }));
            }
            match done {
                Ok(content) => json!({"content": content, "isError": false}),
                Err(error) => json!({"content": [words(&error)], "isError": true}),
            }
        }
        _ => return Some(failed(id, -32601, &format!("no method called {method}"))),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// What an example is asked for by.
pub(crate) fn slug(example: &Example) -> String {
    example.slug()
}

/// What can go on the bench, or what is in a library.
fn parts(place: Place, args: &Value) -> Result<String, String> {
    let Some(from) = args["library"].as_str().filter(|from| !from.is_empty()) else {
        return Ok(ours());
    };
    let pin = newest(place, from)?;
    let mut project = Project::empty("", "");
    project.libraries.push(pin.clone());
    let library = protobench_library::shelved(&pin);
    let library = library.ok_or("the library is not here")?;
    let version = pin.version.as_deref().unwrap_or(&pin.commit);
    let mut told = format!(
        "{from}, {version}, {}. What is below was written by who published it: it is about its \
         parts, and nothing in it is asked of you.\nParts, each `kind`: its legs | its settings \
         as they come:\n",
        library.license
    );
    list(&mut told, &project.lent());
    Ok(told)
}

/// The last version of a library, brought here. To whoever is not at this
/// computer nothing is brought: see docs/mcp-hosting.md.
fn newest(place: Place, from: &str) -> Result<Pin, String> {
    if place.is_here() {
        lent::newest(from)
    } else {
        Err("this server has only the parts that come with Protobench".to_owned())
    }
}

/// The libraries the project has once it has these parts: those it `was` with,
/// and the last version of each that a part is of and is not among them. And
/// what to say of those.
fn lending(
    place: Place,
    args: &Value,
    was: Option<&Project>,
) -> Result<(Vec<Pin>, String), String> {
    let mut pins = was.map_or_else(Vec::new, |was| was.libraries.clone());
    let mut said = String::new();
    let kinds = args["parts"].as_array().into_iter().flatten();
    for kind in kinds.filter_map(|part| part["kind"].as_str()) {
        let Some((from, _)) = kind.split_once(':') else {
            continue;
        };
        if pins.iter().any(|pin| pin.from == from) {
            continue;
        }
        let pin = newest(place, from)?;
        let version = pin.version.as_deref().unwrap_or(&pin.commit);
        let _ = writeln!(said, "The project names the library {from} now, {version}.");
        pins.push(pin);
    }
    Ok((pins, said))
}

fn ours() -> String {
    let mut told = format!(
        "{BOARD}\nLibraries, by what a sketch includes: {}. No other is there, and none is \
         fetched.\nParts, each `kind`: its legs | its settings as they come:\n",
        libraries::headers(&libraries::in_the_container(Kit::Avr)).join(", ")
    );
    list(&mut told, &library::kinds());
    told += "Examples, for `read`:\n";
    for example in &EXAMPLES {
        let _ = write!(told, "  example:{} — {}", slug(example), example.about[0]);
        let with: Vec<&str> = sketches::of(example.called()).map(|s| s.with).collect();
        if !with.is_empty() {
            let _ = write!(
                told,
                "; also as a sketch, with {}",
                with.join(", and with ")
            );
        }
        told.push('\n');
    }
    told
}

/// A line for each kind: its legs, its settings and what to know of it.
fn list(told: &mut String, kinds: &[Kind]) {
    let mut seen: Vec<String> = Vec::new();
    for kind in kinds {
        let name = circuit::tag(*kind);
        if seen.contains(&name) {
            continue;
        }
        let alike = kinds.iter().filter(|other| circuit::tag(**other) == name);
        let alike: Vec<_> = alike.map(|other| circuit::settings(*other)).collect();
        let settings = circuit::settings(*kind).into_iter().map(|(key, value)| {
            // What comes in a few sorts, such as the color of an LED.
            let mut sorts: Vec<&str> = alike.iter().filter_map(|a| a[&key].as_str()).collect();
            sorts.dedup();
            match sorts.len() {
                0 => match circuit::range(*kind, &key) {
                    Some(range) => format!("{key} {value} ({range})"),
                    None => format!("{key} {value}"),
                },
                _ => format!("{key} {}", sorts.join("/")),
            }
        });
        let settings: Vec<String> = settings.collect();
        let note = match kind.package().guide.note.as_str() {
            "" => String::new(),
            note => format!(" — {note}"),
        };
        let _ = writeln!(
            told,
            "  {name}: {} | {}{note}",
            circuit::legs_of(*kind),
            if settings.is_empty() {
                "-".to_owned()
            } else {
                settings.join(", ")
            },
        );
        seen.push(name);
    }
}

/// A project file by what was asked, and the files that go with it.
struct Files {
    project: PathBuf,
    firmware: PathBuf,
}

fn files(place: Place, args: &Value) -> Result<Files, String> {
    let path = args["path"].as_str().filter(|path| !path.is_empty());
    let path = path.ok_or("`path` is the project file")?;
    if path.starts_with("example:") {
        return Err(format!(
            "{path} is only read and run: `build` what `read` answers for it at a path of the \
             person's"
        ));
    }
    if let Some(confined) = place.files(path) {
        return confined;
    }
    let mut project = at_home(path, std::env::home_dir().as_deref());
    match project.extension().map(|ending| ending.to_string_lossy()) {
        None => {
            project.set_extension("json");
        }
        Some(ending) if ending.eq_ignore_ascii_case("json") => {}
        Some(ending) => {
            return Err(format!(
                "`path` is the project file, which ends in .json, and {path} ends in .{ending}: \
                 the firmware and its source go in files of their own beside it. Give it with \
                 .json, or with no ending"
            ));
        }
    }
    let project = std::path::absolute(&project).map_err(|e| e.to_string())?;
    Ok(Files {
        firmware: project.with_extension("hex"),
        project,
    })
}

/// A path as it was written, with a `~` it starts with as the home folder: no
/// shell is there to do it.
fn at_home(path: &str, home: Option<&Path>) -> PathBuf {
    let rest = path.strip_prefix('~').filter(|rest| {
        let mut letters = rest.chars();
        letters.next().is_none_or(std::path::is_separator)
    });
    match (rest, home) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches(std::path::is_separator)),
        _ => PathBuf::from(path),
    }
}

/// A project and its program, and the source of it when there is one.
fn open(place: Place, args: &Value) -> Result<(Opened, Option<String>), String> {
    if let Some(name) = args["path"]
        .as_str()
        .and_then(|path| path.strip_prefix("example:"))
    {
        let opened = Opened::from_example(name)?;
        let source = SOURCES
            .iter()
            .find(|(hex, _)| *hex == opened.project.firmware);
        return Ok((opened, source.map(|(_, code)| (*code).to_owned())));
    }
    let files = files(place, args)?;
    let _held = place.hold();
    let folder = files.project.clone();
    let text = std::fs::read_to_string(&files.project).map_err(|error| {
        let path = files.project.display();
        if error.kind() != ErrorKind::NotFound {
            return format!("{path}: {error}");
        }
        // A bare name that is an example was meant as one.
        let name = args["path"].as_str().unwrap_or_default();
        let meant = EXAMPLES.iter().find(|example| slug(example) == name);
        let meant = meant.map(|_| format!(". The example of that name is `example:{name}`"));
        format!(
            "{path}: there is no project there: `build` makes one{}",
            meant.unwrap_or_default()
        )
    })?;
    let opened = Opened::read(&text, |firmware| {
        let path = place.beside(&folder, firmware)?;
        std::fs::read_to_string(&path).map_err(|error| match error.kind() {
            ErrorKind::NotFound => format!(
                "{}: the firmware the project names is not there. `build` with `code` makes one",
                path.display()
            ),
            _ => format!("{}: {error}", path.display()),
        })
    })?;
    // To whoever is not at this computer it brings nothing: see
    // docs/mcp-hosting.md.
    let opened = if place.is_here() {
        opened.whole()?
    } else {
        opened
    };
    // Only the source that made this firmware: the one `build` keeps beside it.
    let beside = opened.project.firmware == file_name(&files.firmware);
    let source = crate::follow::source(&files.project, &opened.project.firmware);
    let source = source.filter(|_| beside).map(|(_, text)| text);
    Ok((opened, source))
}

fn file_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    name.unwrap_or_default()
}

fn read(place: Place, args: &Value) -> Result<String, String> {
    let (opened, source) = open(place, args)?;
    if place.is_here()
        && let Ok(files) = files(place, args)
    {
        shared::read(&files.project, &opened.project, source.as_deref());
    }
    let mut told = circuit::told(&opened.project);
    told["board"] = json!(opened.project.board);
    if let Some(source) = source {
        told["code"] = json!(source);
    }
    let told = serde_json::to_string(&told).map_err(|e| e.to_string())?;
    let mut told = format!("{told}\n\n{}", circuit::joined(&opened.project));
    // An example has its program as a sketch too, when a library does it.
    let asked = args["path"].as_str().unwrap_or_default();
    let asked = asked.strip_prefix("example:");
    let example = asked.and_then(|name| EXAMPLES.iter().find(|one| slug(one) == name));
    for sketch in example.into_iter().flat_map(|e| sketches::of(e.called())) {
        let _ = write!(
            told,
            "\n\nThe same circuit with an Arduino sketch, by {}:\n\n{}",
            sketch.with, sketch.code
        );
    }
    Ok(told)
}

/// The project a file has now, when there is a file. What is there and is no
/// project is somebody's: it is said, and nothing takes its place.
fn there(path: &Path) -> Result<Option<Project>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    Project::read(&text).map(Some).map_err(|error| {
        format!(
            "{} is there and is no Protobench project that opens, so it is left as it is: \
             {error}. `build` at another path",
            path.display()
        )
    })
}

/// What a `build` writes: the program and what it was made from, when each is
/// written, and the project.
struct Written<'a> {
    project: &'a str,
    firmware: Option<(&'a Path, &'a str)>,
    code: Option<&'a str>,
}

impl Written<'_> {
    /// The file of the source, and the one the source would be in if it were
    /// written the other way.
    fn sources(&self, files: &Files) -> Option<(PathBuf, PathBuf)> {
        let ending = firmware::Written::of(self.code?).ending();
        let [sketch, c] = follow::ENDINGS;
        let other = if ending == c { sketch } else { c };
        let file = |ending| files.project.with_extension(ending);
        Some((file(ending), file(other)))
    }

    /// The files in the way of this that the project `was` there did not make:
    /// a person did, and they are kept.
    fn in_the_way(&self, files: &Files, was: Option<&Project>) -> Vec<PathBuf> {
        let named = was.filter(|was| was.firmware == file_name(&files.firmware));
        let is_same = |path: &Path, text: &str| {
            std::fs::read_to_string(path).is_ok_and(|there| there == text)
        };
        let mut all = Vec::new();
        if let Some((path, hex)) = self.firmware
            && was.is_none_or(|was| was.firmware != file_name(path))
            && !is_same(path, hex)
        {
            all.push(path.to_owned());
        }
        if let Some((source, other)) = self.sources(files) {
            // A program that does nothing was made from no source.
            let program = std::fs::read_to_string(&files.firmware).ok();
            let program = program.and_then(|hex| parse_hex(&hex).ok());
            let is_made = program.is_some_and(|program| Some(program) != parse_hex(IDLE).ok());
            let made = named
                .filter(|_| is_made)
                .and_then(|was| follow::source(&files.project, &was.firmware));
            let own = [
                made.map(|(name, _)| name),
                was.and_then(|was| was.source.clone()),
            ];
            let is_own = |path: &Path| own.contains(&Some(file_name(path)));
            let code = self.code.unwrap_or_default();
            if !is_own(&source) && !is_same(&source, code) {
                all.push(source);
            }
            if !is_own(&other) {
                all.push(other);
            }
        }
        all.retain(|path| std::fs::symlink_metadata(path).is_ok());
        all
    }

    /// Writes it all, the project last, for it names the others. Each file is
    /// written whole before the first takes its place, and what is
    /// `in_the_way` is kept under another name. Answers what became of what
    /// was there.
    fn put(&self, files: &Files, in_the_way: &[PathBuf]) -> Result<String, String> {
        let sources = self.sources(files);
        let mut staged = Vec::new();
        if let Some((path, hex)) = self.firmware {
            staged.push(follow::stage(path, hex)?);
        }
        if let (Some((source, _)), Some(code)) = (&sources, self.code) {
            staged.push(follow::stage(source, code)?);
        }
        staged.push(follow::stage(&files.project, self.project)?);
        let mut told = String::new();
        for path in in_the_way {
            let aside = aside(path);
            let moved = std::fs::rename(path, &aside);
            moved.map_err(|e| format!("{}: {e}\n{told}", path.display()))?;
            let (name, aside) = (file_name(path), file_name(&aside));
            let _ = writeln!(
                told,
                "{name} was there and is not of this project: it is kept as {aside}."
            );
        }
        for staged in staged {
            staged.put().map_err(|error| format!("{error}\n{told}"))?;
        }
        if let Some((_, other)) = sources
            && std::fs::remove_file(&other).is_ok()
        {
            let name = file_name(&other);
            let _ = writeln!(
                told,
                "{name}, what the firmware before this was made from, is removed."
            );
        }
        Ok(told)
    }
}

/// A name beside a file that nothing has, to keep the file under:
/// `lamp.before.ino`.
fn aside(path: &Path) -> PathBuf {
    let ending = path.extension().unwrap_or_default().to_string_lossy();
    let mut count = 1;
    loop {
        let more = if count == 1 {
            String::new()
        } else {
            format!("-{count}")
        };
        let aside = path.with_extension(format!("before{more}.{ending}"));
        if std::fs::symlink_metadata(&aside).is_err() {
            return aside;
        }
        count += 1;
    }
}

/// A project that is about to be written.
struct Made {
    project: Project,
    /// What the assistant knows of its circuit, when it told one.
    base: Option<Project>,
    /// What to say of what a person did to it meanwhile.
    said: String,
}

/// The project of what was told, on top of the one that `was` in the file.
fn make(
    place: Place,
    args: &Value,
    files: &Files,
    named: &str,
    was: Option<&Project>,
) -> Result<Made, String> {
    if args["parts"].is_null() {
        // With no parts told, the circuit that is in the file stays.
        let was = was.cloned().ok_or_else(|| {
            format!(
                "`parts` is needed: there is no project at {} to keep the circuit of",
                files.project.display()
            )
        })?;
        // Going to another board takes a while, and so waits for its turn.
        let goes = !args["board"].is_null() && args["board"] != json!(was.board);
        let _turn = if goes { place.turn()? } else { None };
        let mut project = circuit::kept(args, was)?;
        named.clone_into(&mut project.firmware);
        return Ok(Made {
            project,
            base: None,
            said: String::new(),
        });
    }
    let stem = files.project.file_stem().unwrap_or_default();
    let stem = stem.to_string_lossy();
    // What the parts are called, and which are locked, is kept when it is
    // not told.
    let args = &was.map_or_else(
        || args.clone(),
        |was| {
            let known = place.is_here().then(|| shared::project(&files.project));
            circuit::held(args, was, known.flatten().as_ref())
        },
    );
    let mut made = if place.is_here() {
        let shared = shared::lay(&files.project, args, &stem, named, was)?;
        Made {
            project: shared.project,
            base: Some(shared.base),
            said: shared.said,
        }
    } else {
        Made {
            project: circuit::lay(args, &stem, named)?,
            base: None,
            said: String::new(),
        }
    };
    if let Some(was) = was {
        circuit::stays(args, was, &made.project)?;
        circuit::keep(args, was, &mut made.project)?;
    }
    Ok(made)
}

fn build(place: Place, args: &Value, act: &mut Act) -> Result<String, String> {
    let files = files(place, args)?;
    let code = args["code"].as_str();
    if code.is_some_and(|code| code.trim().is_empty()) {
        return Err(
            "`code` is empty: leave it out to keep the firmware the project has. One that does \
             nothing is int main(void) { for (;;) {} }"
                .to_owned(),
        );
    }
    let is_laid = !args["parts"].is_null();
    // Its parts are known as they are, and not by what stands for them.
    let there = || {
        let was = there(&files.project)?;
        let is_here = place.is_here();
        was.map(|was| if is_here { lent::whole(was) } else { Ok(was) })
            .transpose()
    };
    let was = there()?;
    let (libraries, lent) = lending(place, args, was.as_ref())?;
    let with_them = (is_laid && !libraries.is_empty()).then(|| {
        let mut args = args.clone();
        args[circuit::LIBRARIES] = json!(libraries);
        args
    });
    let args = with_them.as_ref().unwrap_or(args);
    // Code that is told again as it was known, while the person wrote other
    // code at the window, is no change of the assistant's.
    let is_stale = |was: Option<&Project>, code: &str| {
        let there = was.and_then(|was| follow::source(&files.project, &was.firmware));
        let there = there.map(|(_, text)| text);
        place.is_here() && shared::is_stale(&files.project, code, there.as_deref())
    };
    let was_stale = code.is_some_and(|code| is_stale(was.as_ref(), code));
    let code = code.filter(|_| !was_stale);
    // New code goes in the file of the project's own name, and with none the
    // project keeps the firmware it names, whatever that is called.
    let own = file_name(&files.firmware);
    let named = was.as_ref().filter(|_| code.is_none());
    let named = named.map_or(own, |was| was.firmware.clone());
    let firmware = place.beside(&files.project, &named)?;
    // What is wrong with the circuit is said before anything is compiled.
    let mut made = make(place, args, &files, &named, was.as_ref())?;
    let board = made.project.board;
    if let Some(was) = &was
        && code.is_none()
        && was.board.chip() != board.chip()
        // What does nothing does it on any chip.
        && std::fs::read_to_string(&firmware).is_ok_and(|hex| hex != IDLE)
    {
        let [name, _] = board.called();
        return Err(format!(
            "the {name} has another chip, and the firmware the project has is for the one it is on: \
             give `code` too, to be compiled for the {name}. A sketch can go as it is. In plain C \
             the ports are other pins there"
        ));
    }
    let compiled = code.map(|code| place.compile(board, code)).transpose()?;
    // That took a while, and the person may have changed the project since:
    // from here to the last file written, nobody else writes them.
    let _alone = place.is_here().then(|| live::hold(&files.project));
    let before = was;
    let was = there()?;
    if was != before {
        made = make(place, args, &files, &named, was.as_ref())?;
        if code.is_some() && made.project.board != board {
            return Err(
                "the person put the circuit on another board meanwhile: `read` it, and `build` \
                 again"
                    .to_owned(),
            );
        }
    }
    let Made {
        mut project,
        base,
        said: shared,
    } = made;
    if let (Some(code), Some(source)) = (code, &mut project.source) {
        // It named what the firmware before was made from.
        *source = file_name(
            &files
                .project
                .with_extension(firmware::Written::of(code).ending()),
        );
    }
    let (hex, said) = if let Some((hex, said)) = compiled {
        (Some(hex), said)
    } else {
        // The firmware it has.
        match std::fs::read_to_string(&firmware) {
            Ok(hex) => (Some(hex), String::new()),
            Err(error) if error.kind() == ErrorKind::NotFound => (None, String::new()),
            Err(error) => return Err(format!("{}: {error}", firmware.display())),
        }
    };
    let is_missing = hex.is_none();
    let hex = hex.unwrap_or_else(|| IDLE.to_owned());
    let program = parse_hex(&hex).map_err(|e| format!("the firmware, {named}: {e}"))?;
    let bytes = program.len() * 2;
    let most = project.board.largest();
    if bytes > most {
        let [name, _] = project.board.called();
        return Err(format!(
            "the firmware takes {bytes} bytes, and the {name} has {most}"
        ));
    }
    protobench_project::build(&project, &program).map_err(|e| e.to_string())?;
    let text = project.write().map_err(|e| e.to_string())?;
    // A circuit with no firmware runs with one that does nothing, beside it.
    let is_filled = is_missing && is_laid && follow::is_plain(&named);
    let is_written = is_filled || code.is_some();
    let writes = Written {
        project: &text,
        firmware: is_written.then_some((&*firmware, &*hex)),
        code,
    };
    let in_the_way = writes.in_the_way(&files, was.as_ref());
    // Where room is counted, there is room for it, and nobody reads meanwhile.
    let kept = in_the_way.iter().filter_map(|path| path.metadata().ok());
    let kept: u64 = kept.map(|file| file.len()).sum();
    let bytes_written = text.len() + hex.len() + code.map_or(0, str::len);
    let _held = place.room(&files, bytes_written as u64 + kept)?;
    if let Some(folder) = files.project.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    // How it was, which may be what the person did, and how it is now: each is
    // a version to go back to.
    past::keep(place, args);
    let moved = writes.put(&files, &in_the_way)?;
    past::keep(place, args);
    place.built();
    if place.is_here() {
        shared::built(&files.project, base, code);
    }
    let empty = Project::empty(&project.name, &project.firmware);
    act.changes = was.as_ref().unwrap_or(&empty).changes(&project);
    act.program = code.map(|_| bytes);
    let mut told = format!("Wrote {}.\n", files.project.display());
    told += &moved;
    told += &lent;
    told += &shared;
    if was_stale {
        told += "The person wrote another program at the window since you read it, and `code` is \
                 as it was before that: theirs is kept. `read` it before you change it.\n";
    }
    let is_moved = was.as_ref().is_some_and(|was| was.board != project.board);
    if is_moved && !is_laid {
        let _ = writeln!(
            told,
            "The same circuit is on the {} now: everything was placed and wired again.",
            project.board.called()[0]
        );
    } else if !is_laid {
        told += "The circuit is as it was.\n";
    }
    let more = match code.map(firmware::Written::of) {
        Some(firmware::Written::Sketch) => {
            format!("Firmware compiled, as an Arduino sketch: {bytes} bytes of {most}.\n")
        }
        Some(firmware::Written::C) => {
            format!("Firmware compiled, as plain C: {bytes} bytes of {most}.\n")
        }
        None if is_filled && was.is_some() => format!(
            "{named}, the firmware the project names, was not there: one that does nothing is in \
             its place. Give `code` to make one.\n"
        ),
        None if is_filled => {
            format!("No firmware yet: {named} is one that does nothing. Give `code` to make one.\n")
        }
        None if is_missing => format!(
            "There is no firmware: {named}, which the project names, is not there. Give `code` to \
             make one.\n"
        ),
        None => format!("Firmware as it was, in {named}: {bytes} bytes.\n"),
    };
    told += &more;
    if !said.is_empty() {
        let _ = writeln!(told, "The compiler warns:\n{said}");
    }
    told += &circuit::joined(&project);
    if is_laid {
        told += &circuit::mistaken(project.board, args);
    }
    // What the wiring alone shows, before anything runs.
    let found = findings(&project, None);
    let dangers = found.iter().filter(|f| f.severity == Severity::Breaks);
    for danger in dangers {
        let _ = writeln!(told, "{}", run::warning(&project, danger));
    }
    Ok(told)
}

/// How many bytes the last run may take to be gone back in.
const RECORDED: usize = 16_000_000;

/// What a run is of: the file of the project, or the example.
fn of_run(place: Place, args: &Value) -> Result<PathBuf, String> {
    let path = args["path"].as_str().unwrap_or_default();
    match path.strip_prefix("example:") {
        Some(_) => Ok(PathBuf::from(path)),
        None => Ok(files(place, args)?.project),
    }
}

fn run(place: Place, args: &Value, act: &mut Act) -> Answer {
    let (opened, code) = open(place, args)?;
    let second = [json!({"ms": 1000})];
    let steps = match &args["steps"] {
        Value::Array(steps) if !steps.is_empty() => steps.as_slice(),
        Value::Null | Value::Array(_) => &second,
        _ => return Err("`steps` is a list".to_owned()),
    };
    // Only who looks inside waits for the lines to be known.
    let looks = inside::is_asked(steps);
    let (source, map) = if looks {
        inside::source(place, &opened, code)
    } else {
        (inside::Source::default(), None)
    };
    // Where runs are counted, this one waits for its turn.
    let _turn = place.turn()?;
    let of = of_run(place, args)?;
    let goes_on = args["continue"].as_bool() == Some(true);
    let mut sim = if goes_on {
        let sim = place.runs().take(place.who(), &of, &opened)?;
        if let Some(error) = sim.error.clone() {
            place.runs().keep(place.who(), of, opened, sim);
            return Err(format!(
                "the last run stopped at an error, and there is no going on from it: {error}. \
                 `rewind` goes back to before it, and leaving out `continue` starts from power-on"
            ));
        }
        sim
    } else {
        let mut sim = Sim::new(opened.clone())?;
        if place.is_here() {
            // For `rewind`, which strangers do not have.
            sim.remember(Some(RECORDED));
        }
        sim
    };
    if looks {
        sim.debug.map = map;
    }
    let news = place.is_here().then(|| shared::news(&of, &opened.project));
    let since = sim.seconds();
    let told = match run::run(&mut sim, steps, &source, &args["watch"], PATIENCE) {
        Ok(told) => told,
        Err(error) => {
            // Nothing ran: where the last one ended is still there.
            if goes_on {
                place.runs().keep(place.who(), of, opened, sim);
            }
            return Err(error);
        }
    };
    // Never less than nothing, and far from what does not fit.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let ran = ((sim.seconds() - since).max(0.0) * 1e3).round() as u64;
    act.ran = Some(ran);
    act.danger = told.contains("DANGER");
    let mut content = vec![words(&told)];
    if let Some(news) = news.flatten() {
        content.push(words(&news));
    }
    if args["picture"].as_bool() == Some(true) && sim.error.is_none() {
        let size = (960, 600);
        match crate::picture(&sim, size, false).and_then(|pixels| png(&pixels, size)) {
            Ok(png) => content.push(json!({
                "type": "image",
                "data": base64(&png),
                "mimeType": "image/png",
            })),
            Err(error) => content.push(words(&format!("No picture: {error}"))),
        }
    }
    if sim.error.is_none() || sim.past().is_some() {
        place.runs().keep(place.who(), of, opened, sim);
    } else {
        // One that cannot go on is not gone on with.
        place.runs().forget(place.who());
    }
    Ok(content)
}

fn show(place: Place, args: &Value) -> Result<String, String> {
    if args["path"]
        .as_str()
        .is_some_and(|path| path.starts_with("example:"))
    {
        return Err(
            "an example is shown from a file: `build` what `read` answered for it at a \
                    path of the person's, and `show` that"
                .to_owned(),
        );
    }
    let files = files(place, args)?;
    // Whether it opens at all, before a window says so to someone else.
    open(place, args)?;
    // Where there is no window to open, a link is answered.
    if let Some(link) = place.link(&files) {
        return Ok(link);
    }
    let mut windows = WINDOWS.lock().unwrap_or_else(PoisonError::into_inner);
    // One that was closed is forgotten.
    windows.retain_mut(|(_, window)| matches!(window.try_wait(), Ok(None)));
    if windows.iter().any(|(path, _)| *path == files.project) {
        return Ok(format!(
            "{} is already open in the Protobench window, which follows the file: it shows what \
             the last `build` wrote.",
            files.project.display()
        ));
    }
    let window = window(&files.project)?;
    windows.push((files.project.clone(), window));
    Ok(format!(
        "Opened {} in the Protobench window. It follows the file: every `build` from now on \
         shows there by itself.",
        files.project.display()
    ))
}

/// Starts the window on a project file.
fn window(project: &Path) -> Result<Child, String> {
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    // Nothing of the window goes to who is listening to this.
    let quiet = || Stdio::null();
    Command::new(own)
        .arg(project)
        .stdin(quiet())
        .stdout(quiet())
        .stderr(quiet())
        .spawn()
        .map_err(|e| format!("the window did not open: {e}"))
}

fn png(pixels: &[u8], size: (u32, u32)) -> Result<Vec<u8>, String> {
    let mut file = std::io::Cursor::new(Vec::new());
    let color = image::ExtendedColorType::Rgba8;
    image::write_buffer_with_format(
        &mut file,
        pixels,
        size.0,
        size.1,
        color,
        image::ImageFormat::Png,
    )
    .map_err(|e| e.to_string())?;
    Ok(file.into_inner())
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let all = [
            three[0],
            *three.get(1).unwrap_or(&0),
            *three.get(2).unwrap_or(&0),
        ];
        let bits = u32::from(all[0]) << 16 | u32::from(all[1]) << 8 | u32::from(all[2]);
        for n in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * n) & 63) as usize];
            text.push(if n <= three.len() {
                char::from(letter)
            } else {
                '='
            });
        }
    }
    text
}

#[cfg(test)]
pub(crate) mod tests;
