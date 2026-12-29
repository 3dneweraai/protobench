//! `protobench mcp`: the bench as tools for an assistant, by the Model Context
//! Protocol on standard input and output.
//!
//! Five tools make a whole project with nobody at the window: `parts` tells
//! what there is, `build` puts parts in holes, lays the wires and compiles the
//! firmware, `run` plays with it and tells what happened, `read` gives back a
//! project, and `show` opens the window for whoever asked.

mod circuit;
mod firmware;
mod run;

use std::fmt::Write as _;
use std::{
    io::{BufRead, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
};

use protobench_engine_avr::parse_hex;
use protobench_project::Paths;
use serde_json::{Value, json};

use crate::{EXAMPLES, Example, Opened, SOURCES, library, sim::Sim};

/// The versions of the protocol this speaks, the newest first.
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// Bytes of flash a program may take on an Uno: the rest is its bootloader.
const FLASH: usize = 32_256;

const HOW: &str = "Protobench simulates an Arduino Uno with the circuit around it, exactly, and \
    shows it in 3D. To make something for a person: call `parts` once to see what there is; \
    `build` the circuit by naming its parts and what is joined to what (holes and wires are \
    found for you), with its firmware in C; `run` it with steps that wait, press, set and type, \
    and read what happened; fix and `build` again until a `run` shows it doing what was asked; then \
    `show` it, once: the window follows the file, and shows each later `build` by itself. Say \
    that it works only after a `run` showed it.";

/// The windows that were opened from here, by the file each one follows.
static WINDOWS: Mutex<Vec<(PathBuf, Child)>> = Mutex::new(Vec::new());

/// What an assistant should know of a kind that its name and legs do not say.
const NOTES: [(&str, &str); 21] = [
    (
        "lcd",
        "16 x 2 characters (HD44780) behind a PCF8574 at I2C address 0x27: SDA to A4, SCL to \
         A5; it pulls both up itself. `run` tells what it shows",
    ),
    (
        "shift_register",
        "a 74HC595, eight outputs from three pins, by SPI or by hand: DS to D11, SHCP to D13, \
         STCP to any pin; MR to 5V and OE to GND; 35 mA an output at most",
    ),
    ("resistor", "limits a current"),
    (
        "potentiometer",
        "a knob: 1 and 2 are its ends, OUT slides between them by `turn`",
    ),
    ("capacitor", "ceramic, no sides"),
    (
        "electrolytic",
        "stores more; its + goes to the higher voltage",
    ),
    ("diode", "lets current from + to - only"),
    (
        "transistor",
        "NPN 2N2222: a pin on B, through 1 kΩ, switches up to 600 mA from C to E",
    ),
    (
        "button",
        "joins its legs while pressed; read it with the pin's pull-up, other leg to GND",
    ),
    ("switch", "stays `closed` or open"),
    (
        "light_sensor",
        "LDR: 100 kΩ in the dark (`light` 0) to 1 kΩ in the sun (1)",
    ),
    (
        "temperature_sensor",
        "NTC of 10 kΩ at 25 °C, less when warmer; read it in a divider",
    ),
    (
        "distance_sensor",
        "HC-SR04: 10 µs on TRIG, then ECHO stays high 58 µs for each `cm`",
    ),
    (
        "motion_sensor",
        "HC-SR501: OUT is high while something is `moving`",
    ),
    (
        "rgb_led",
        "three LEDs with one negative: a resistor on each color",
    ),
    (
        "seven_segment",
        "a digit; its two - are one negative: a resistor on each segment",
    ),
    ("buzzer", "beeps by itself while it has 5 V, about 30 mA"),
    (
        "servo",
        "SG90: a pulse of 1 to 2 ms every 20 ms on SIG sets its angle, 0 to 180°",
    ),
    (
        "motor",
        "takes 250 mA to start: through a transistor, with a diode across it",
    ),
    (
        "relay",
        "its coil, S1 to S2, takes 70 mA at 5 V: through a transistor, with a diode",
    ),
    (
        "led",
        "about 2 V (3 V blue and white), 30 mA at most: always with a resistor",
    ),
];

const BOARD: &str = "\
Board: an Arduino Uno, an ATmega328P at 16 MHz and 5 V. Pins: D0 to D13, A0 to A5, 5V, GND.
  D0-D7 are PD0-PD7, D8-D13 are PB0-PB5, A0-A5 are PC0-PC5 (ADC0-5). PWM comes out of D6 D5 \
(timer 0), D9 D10 (timer 1), D11 D3 (timer 2). INT0 is D2, INT1 is D3. D13 has the board's own \
LED. A pin gives 40 mA at most.
Breadboard: columns 1 to 30, rows a to j. In a column, a-e are one point and f-j are another; \
nothing crosses the gap between e and f. The rails T+ T- (beside j) and B+ B- (beside a) each \
run from end to end. A hole takes one thing.
An end of a net is a pin (D9, A0, 5V, GND), a leg (R1.1, D1.+, Q1.B) or a hole (c10). Parts \
with no `legs` are put in holes and wired for you; give `legs` and `wires` only to keep things \
where they are.
Firmware: C for avr-gcc with avr-libc (<avr/io.h>, <avr/interrupt.h>, <util/delay.h>), with \
F_CPU already 16000000UL: registers, not Arduino sketches. Simulated: the ports, the analog \
converter, the three timers with PWM, the serial port (D0 RX, D1 TX), I2C as a master (A4 SDA, \
A5 SCL) and SPI as a master (D11 MOSI, D12 MISO, D13 SCK, D10 SS), their interrupts and those \
of pins, and idle sleep. Not yet: the chip as a slave on a bus, deeper sleep; a program that \
touches them stops the run, which says what it was.
Serial: what the program sends, at any rate, `run` tells as text, and a {\"type\": \"on\"} step \
types a line to it, ended by a line feed. Nothing else needs wiring to D0 and D1 for that.";

/// Answers requests until standard input ends.
pub fn serve() -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(message) => answer(&message),
            Err(error) => Some(failed(&Value::Null, -32700, &error.to_string())),
        };
        if let Some(reply) = reply {
            writeln!(out, "{reply}").map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn failed(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The reply to a message, when it asks for one.
fn answer(message: &Value) -> Option<Value> {
    let method = message.get("method")?.as_str()?;
    // What has no id only tells, and is not answered.
    let id = message.get("id")?;
    let params = message.get("params").unwrap_or(&Value::Null);
    let result = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS
                .iter()
                .find(|v| **v == asked)
                .unwrap_or(&VERSIONS[0]);
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "protobench", "version": env!("CARGO_PKG_VERSION")},
                "instructions": HOW,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let args = params.get("arguments").unwrap_or(&Value::Null);
            let done = match name {
                "parts" => Ok(vec![words(&parts())]),
                "read" => read(args).map(|told| vec![words(&told)]),
                "build" => build(args).map(|told| vec![words(&told)]),
                "run" => run(args),
                "show" => show(args).map(|told| vec![words(&told)]),
                _ => return Some(failed(id, -32602, &format!("no tool called {name}"))),
            };
            match done {
                Ok(content) => json!({"content": content, "isError": false}),
                Err(error) => json!({"content": [words(&error)], "isError": true}),
            }
        }
        _ => return Some(failed(id, -32601, &format!("no method called {method}"))),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn words(text: &str) -> Value {
    json!({"type": "text", "text": text.trim_end()})
}

fn tools() -> Value {
    let path = json!({
        "type": "string",
        "description": "The project file, such as /home/me/bench/lamp.json. Its firmware and \
                        the source of it are kept beside it, with the same name.",
    });
    // What changes nothing: a client may let these go with no asking.
    let reads = json!({"readOnlyHint": true, "openWorldHint": false});
    json!([
        {
            "name": "parts",
            "title": "What can go on the bench",
            "annotations": reads,
            "description": "What can go on the bench: every kind of part with its legs and \
                settings, the pins of the board, how a breadboard joins its holes, how firmware \
                is written, and the examples that come with Protobench. Read it once, before \
                the first `build`.",
            "inputSchema": {"type": "object", "properties": {}},
        },
        {
            "name": "read",
            "title": "Read a project",
            "annotations": reads,
            "description": "A project as `build` takes it: its parts with their legs, its \
                wires, the source of its firmware when that is beside it, and what is joined \
                to what. Also reads the examples, which show how circuits and firmware are \
                written here.",
            "inputSchema": {
                "type": "object",
                "properties": {"path": {
                    "type": "string",
                    "description": "A project file, or `example:<name>` with a name `parts` \
                                    lists.",
                }},
                "required": ["path"],
            },
        },
        {
            "name": "build",
            "title": "Build a circuit and its firmware",
            "annotations": {"readOnlyHint": false, "idempotentHint": true, "openWorldHint": false},
            "description": "Makes or replaces a project: the whole of it each time. Name the \
                parts and what is joined (`nets`); parts with no `legs` are put on the \
                breadboard and every wire is laid for you. With `code`, compiles the firmware. \
                Answers where everything went and what ended up joined. When something is \
                wrong it says what, and writes nothing.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": path,
                    "name": {"type": "string", "description": "What the project is called."},
                    "parts": {
                        "type": "array",
                        "description": "Each {\"id\": \"R1\", \"kind\": \"resistor\", \
                            \"ohms\": 220}: an `id` of its own, a `kind` and its settings as \
                            `parts` lists them. `legs`, holes in the order of its legs, only \
                            to keep it where it is.",
                        "items": {"type": "object"},
                    },
                    "nets": {
                        "type": "array",
                        "description": "What is joined: each a list of ends that are one \
                            point, such as [\"D9\", \"R1.1\"] or [\"GND\", \"D1.-\", \"S1.2\"].",
                        "items": {"type": "array", "items": {"type": "string"}},
                    },
                    "wires": {
                        "type": "array",
                        "description": "Wires to keep as they are, each [from, to] or [from, \
                            to, color], as `read` gives them. Leave out to have them all laid \
                            again from `nets`.",
                        "items": {"type": "array", "items": {"type": "string"}},
                    },
                    "code": {
                        "type": "string",
                        "description": "The firmware, in C for avr-gcc. Left out, the project \
                            keeps the firmware it has, or gets one that does nothing.",
                    },
                    "layout": {
                        "type": "string",
                        "enum": ["breadboard", "loose"],
                        "description": "Where parts with no `legs` go: in a breadboard (the \
                            default), or loose on the desk with wires from leg to leg.",
                    },
                    "author": {"type": "string", "description": "Who made it, if they say."},
                    "license": {
                        "type": "string",
                        "description": "An open license, CERN-OHL-P-2.0 when left out.",
                    },
                },
                "required": ["path", "parts"],
            },
        },
        {
            "name": "run",
            "title": "Run a project and tell what happened",
            "annotations": reads,
            "description": "Runs a project from power-on with no window and tells what \
                happened in each stretch of time: the average current and voltage of each \
                part, what pulsed or blinked, what moved, the voltage at the pins, and what a \
                real table would not forgive (a short, a burnt LED, an overloaded pin). It is \
                how to know that a circuit does what was asked.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": path,
                    "steps": {
                        "type": "array",
                        "description": "Done in order: {\"ms\": 500} runs and reports; \
                            {\"press\": \"S1\"} and {\"release\": \"S1\"} hold and let go of a \
                            button; {\"set\": \"R1\", \"turn\": 0.8} changes settings of a \
                            part; {\"type\": \"on\"} types a line to the serial port. Left \
                            out, it runs one second.",
                        "items": {"type": "object"},
                    },
                    "picture": {
                        "type": "boolean",
                        "description": "Also answer a picture of the bench as it ends up.",
                    },
                },
                "required": ["path"],
            },
        },
        {
            "name": "show",
            "title": "Show a project in the window",
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false,
            },
            "description": "Opens a project in the Protobench window, in 3D and running, for \
                the person to look at and touch. Once is enough: the window follows the file, \
                and shows every later `build` by itself.",
            "inputSchema": {"type": "object", "properties": {"path": path}, "required": ["path"]},
        },
    ])
}

/// What an example is asked for by.
fn slug(example: &Example) -> String {
    example.name[0].to_lowercase().replace(' ', "-")
}

fn parts() -> String {
    let mut told = format!("{BOARD}\nParts, each `kind`: its legs | its settings as they come:\n");
    let mut seen: Vec<String> = Vec::new();
    let kinds = library::kinds();
    for kind in &kinds {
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
                0 => format!("{key} {value}"),
                _ => format!("{key} {}", sorts.join("/")),
            }
        });
        let settings: Vec<String> = settings.collect();
        let note = NOTES.iter().find(|(kind, _)| *kind == name);
        let _ = writeln!(
            told,
            "  {name}: {} | {}{}",
            circuit::legs_of(*kind),
            if settings.is_empty() {
                "-".to_owned()
            } else {
                settings.join(", ")
            },
            note.map(|(_, note)| format!(" — {note}"))
                .unwrap_or_default(),
        );
        seen.push(name);
    }
    told += "Examples, for `read`:\n";
    for example in &EXAMPLES {
        let _ = writeln!(told, "  example:{} — {}", slug(example), example.about[0]);
    }
    told
}

/// A project file by what was asked, and the files that go with it.
struct Files {
    project: PathBuf,
    firmware: PathBuf,
    source: PathBuf,
}

fn files(args: &Value) -> Result<Files, String> {
    let path = args["path"].as_str().filter(|path| !path.is_empty());
    let mut project = PathBuf::from(path.ok_or("`path` is the project file")?);
    if project.extension().is_none() {
        project.set_extension("json");
    }
    let project = std::path::absolute(&project).map_err(|e| e.to_string())?;
    Ok(Files {
        firmware: project.with_extension("hex"),
        source: project.with_extension("c"),
        project,
    })
}

fn text_of(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// A project and its program, and the source of it when there is one.
fn open(args: &Value) -> Result<(Opened, Option<String>), String> {
    if let Some(name) = args["path"]
        .as_str()
        .and_then(|path| path.strip_prefix("example:"))
    {
        let example = EXAMPLES.iter().find(|example| slug(example) == name);
        let example = example.ok_or_else(|| format!("no example called {name}: see `parts`"))?;
        let opened = Opened::read(example.project, |_| Ok(example.hex.to_owned()))?;
        let source = SOURCES.iter().find(|(hex, _)| *hex == example.firmware);
        return Ok((opened, source.map(|(_, code)| (*code).to_owned())));
    }
    let files = files(args)?;
    let folder = files.project.clone();
    let opened = Opened::read(&text_of(&files.project)?, |firmware| {
        text_of(&folder.with_file_name(firmware))
    })?;
    // Only the source that made this firmware: the one `build` keeps beside it.
    let beside = opened.project.firmware == file_name(&files.firmware);
    let source = std::fs::read_to_string(&files.source)
        .ok()
        .filter(|_| beside);
    Ok((opened, source))
}

fn file_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    name.unwrap_or_default()
}

fn read(args: &Value) -> Result<String, String> {
    let (opened, source) = open(args)?;
    let mut told = circuit::told(&opened.project);
    if let Some(source) = source {
        told["code"] = json!(source);
    }
    let told = serde_json::to_string(&told).map_err(|e| e.to_string())?;
    Ok(format!("{told}\n\n{}", circuit::joined(&opened.project)))
}

fn build(args: &Value) -> Result<String, String> {
    let files = files(args)?;
    let stem = files
        .project
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned());
    let stem = stem.unwrap_or_default();
    let project = circuit::lay(args, &stem, &file_name(&files.firmware))?;
    let code = args["code"].as_str().filter(|code| !code.trim().is_empty());
    let (hex, said) = if let Some(code) = code {
        firmware::compile(code)?
    } else {
        // The firmware it has, or one that does nothing.
        let kept = std::fs::read_to_string(&files.firmware);
        let kept = kept.unwrap_or_else(|_| firmware::IDLE.to_owned());
        (kept, String::new())
    };
    let program = parse_hex(&hex).map_err(|e| format!("the firmware: {e}"))?;
    let bytes = program.len() * 2;
    if bytes > FLASH {
        return Err(format!(
            "the firmware takes {bytes} bytes, and an Uno has {FLASH}"
        ));
    }
    protobench_project::build(&project, &program).map_err(|e| e.to_string())?;
    let write = |path: &Path, text: &str| {
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    };
    if let Some(folder) = files.project.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    write(&files.project, &project.write().map_err(|e| e.to_string())?)?;
    write(&files.firmware, &hex)?;
    if let Some(code) = code {
        write(&files.source, code)?;
    }
    let mut told = format!("Wrote {}.\n", files.project.display());
    let more = match code {
        Some(_) => format!("Firmware compiled: {bytes} bytes of {FLASH}.\n"),
        None => format!("Firmware as it was, or none: {bytes} bytes.\n"),
    };
    told += &more;
    if !said.is_empty() {
        let _ = writeln!(told, "The compiler warns:\n{said}");
    }
    told += &circuit::joined(&project);
    if Paths::new(&project).is_shorted() {
        told += "DANGER: 5V is joined straight to GND, a short circuit.\n";
    }
    Ok(told)
}

fn run(args: &Value) -> Result<Vec<Value>, String> {
    let (opened, _) = open(args)?;
    let mut sim = Sim::new(opened)?;
    let second = [json!({"ms": 1000})];
    let steps = match &args["steps"] {
        Value::Array(steps) if !steps.is_empty() => steps.as_slice(),
        Value::Null | Value::Array(_) => &second,
        _ => return Err("`steps` is a list".to_owned()),
    };
    let told = run::run(&mut sim, steps)?;
    let mut content = vec![words(&told)];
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
    Ok(content)
}

fn show(args: &Value) -> Result<String, String> {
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
    let files = files(args)?;
    // Whether it opens at all, before a window says so to someone else.
    open(args)?;
    let mut windows = WINDOWS.lock().map_err(|e| e.to_string())?;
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
mod tests;
