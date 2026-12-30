//! `protobench mcp`: the bench as tools for an assistant, by the Model Context
//! Protocol on standard input and output, or over HTTP.
//!
//! The tools make a whole project with nobody at the window: `parts` tells
//! what there is, `build` puts parts in holes, lays the wires and compiles the
//! firmware, `duplicate` copies some of them, `check` tells what is wrong with
//! the circuit and `fix` does what surely cures it, `run` plays with it and
//! tells what happened, `read` gives back a project, `show` opens the window
//! for whoever asked, `shopping` tells what to buy to make it on a real table,
//! `schematic` draws the circuit, and `history` and `restore` go back on what
//! turned out worse. `ports`, `send` and `hear` are for a real Uno on this
//! computer, and `report` is for when Protobench itself goes wrong.

mod check;
mod circuit;
mod hosted;
mod http;
mod inside;
mod kept;
mod past;
mod real;
mod report;
mod run;
mod sandbox;
mod shared;
mod shopping;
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
use protobench_project::{Part, Project, Severity, findings};
use protobench_view::Scene;
use serde_json::{Map, Value, json};

use crate::{
    EXAMPLES, Example, FLASH, IDLE, Opened, SOURCES,
    copies::Copies,
    firmware, follow, libraries, library,
    live::{self, Act},
    sim::Sim,
    sketches,
};
use hosted::Place;

/// The versions of the protocol this speaks, the newest first.
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// How long a `run` may take on the clock of who waits for it: clients give
/// up on a tool after a minute or so.
const PATIENCE: Duration = Duration::from_secs(40);

const HOW: &str = "Protobench simulates an Arduino Uno with the circuit around it, exactly, and \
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
    With a real Uno plugged in, `ports` lists where, `send` puts the program on it and `hear` \
    tells what it prints. That changes what the person has on their desk: do it only when they \
    ask for it, on the port they mean, and ask which when there are several. \
    When Protobench itself is what goes wrong, and not the circuit or its program, `report` \
    writes that down for the person, and sends nothing.";

/// The windows that were opened from here, by the file each one follows.
static WINDOWS: Mutex<Vec<(PathBuf, Child)>> = Mutex::new(Vec::new());

/// What an assistant should know of a kind that its name and legs do not say.
const NOTES: [(&str, &str); 28] = [
    (
        "lcd",
        "16 x 2 characters (HD44780) behind a PCF8574 at I2C address 0x27: SDA to A4, SCL to \
         A5; it pulls both up itself. A byte written to it is the pins of the display: bit 0 \
         RS, 1 RW, 2 E, 3 the backlight, 4 to 7 its data D4 to D7, four bits at a time. In a \
         sketch: LiquidCrystal_I2C lcd(0x27, 16, 2), with lcd.init() and lcd.backlight(). `run` \
         tells what it shows",
    ),
    (
        "oled",
        "128 x 64 dots that shine, an SSD1306 at I2C address 0x3C: SDA to A4, SCL to A5; it \
         pulls both up itself. After the address comes a control byte: 0x00 and commands \
         follow, 0x40 and bytes of the picture follow. A byte is 8 dots down, its lowest bit at \
         the top. It takes what the usual libraries send at the start, and shines once the \
         charge pump (0x8D 0x14) and the glass (0xAF) are on. It scrolls by itself when told \
         to. It has no height but 64: asked for another, the run stops and says so. In a sketch: \
         Adafruit_SSD1306 display(128, 64, &Wire, -1), with \
         begin(SSD1306_SWITCHCAPVCC, 0x3C), which takes half of the memory of the chip; or \
         U8g2, U8G2_SSD1306_128X64_NONAME_1_HW_I2C display(U8G2_R0, U8X8_PIN_NONE), which \
         takes an eighth. `run` tells how many dots are lit, and draws them at the end",
    ),
    (
        "ws2812",
        "a stick of eight WS2812B lights, sold as NeoPixel, of any color each: legs VCC, DIN and \
         GND, DIN to any pin, with 470 Ω in between by good practice. A bit is DIN high and then \
         low, 1.25 µs in all: high for 0.4 µs is a 0, for 0.8 µs a 1, each within 0.15 µs. 24 \
         bits a light, green, red and blue, the top bit first; the first 24 are for the first \
         light, and DIN low for 50 µs shows what was sent. At 16 MHz a bit is 20 ticks of the \
         clock: send with interrupts off and every instruction counted, as example:rainbow does; \
         digitalWrite takes 4 µs and reads as all ones, white. In a sketch: Adafruit_NeoPixel \
         strip(8, 6, NEO_GRB + NEO_KHZ800), or FastLED.addLeds<WS2812B, 6, GRB>(lights, 8); \
         setBrightness(60) of either. A light takes 1 mA dark and 20 mA more for each color at \
         its brightest: all eight white are 0.49 A, so keep them dim. `run` tells the color of \
         each light as #rrggbb from the first, how many times it was told to show, and the pulses \
         that were neither a 0 nor a 1",
    ),
    (
        "shift_register",
        "a 74HC595, eight outputs from three pins, by SPI or by hand: DS to D11, SHCP to D13, \
         STCP to any pin; MR to 5V and OE to GND; 35 mA an output at most. In a sketch: \
         SPI.transfer() or shiftOut(), then STCP high and low",
    ),
    ("resistor", "limits a current"),
    (
        "potentiometer",
        "a knob: 1 and 2 are its ends, and OUT slides from 1 (`turn` 0) to 2 (`turn` 1). Its \
         legs go by these names, not by their place",
    ),
    ("capacitor", "ceramic, no sides"),
    (
        "electrolytic",
        "1 to 1000 µF, with sides: its + goes to the higher voltage, or it bursts",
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
        "keypad",
        "a membrane keypad, 4 x 4, with no chip: a key held joins its row to its column \
         through 100 Ω. Legs R1 to R4, the rows from the top, then C1 to C4, the columns from \
         the left; keys 1 2 3 A, 4 5 6 B, 7 8 9 C, * 0 # D. Scan it: columns as inputs with the \
         pin's pull-up, one row at a time as an output that is low, and the others as inputs, \
         let go, never high, for two keys in a column would short a high row to the low one. \
         A column that reads low is the key. In a sketch: Keypad(makeKeymap(keys), rows, \
         columns, 4, 4) and getKey(). {\"press\": \"KP1\", \"key\": \"5\"} holds a key \
         and {\"release\": \"KP1\", \"key\": \"5\"} lets go of it; three held at the corners of \
         a rectangle read as four, and `run` tells which keys are held and which a scan reads",
    ),
    (
        "encoder",
        "a KY-040: a knob with no end, 20 clicks a turn, with a button. Set `position`, in clicks \
         from where it began, more for clockwise, and a hand takes it there at 16 ms a click, \
         each a whole cycle of its two contacts, 4 ms a step: clockwise CLK goes low, then DT, \
         then CLK high, then DT; the other way DT goes first. At rest both are high, pulled to + \
         by 10 kΩ each on the module, so join + to 5V. Wait for CLK to fall and read DT: high, \
         it went clockwise. `press` and `release` hold its button, which joins SW to GND: read \
         SW with the pin's pull-up. In a sketch: Encoder knob(DT, CLK), its two pins, and \
         knob.read() / 4 is the clicks. Its contacts do not bounce here, as real ones do. `run` \
         tells the click it is at",
    ),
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
        "HC-SR04: 10 µs on TRIG, then ECHO stays high 58 µs for each `cm`. In a sketch: \
         NewPing sonar(TRIG, ECHO, 200), its two pins and how far to wait for, and \
         ping_cm(), 0 for nothing there; or pulseIn(ECHO, HIGH) / 58",
    ),
    (
        "motion_sensor",
        "HC-SR501: OUT is at 3.3 V while something is `moving`, and for 2.5 s after it stops",
    ),
    (
        "dht11",
        "temperature and humidity on one wire. Hold DATA low for 18 ms and let it go: 30 µs \
         later it holds it low for 80 µs and leaves it high for 80 µs, then come 40 bits, each \
         50 µs low and then high for 27 µs (a 0) or 70 µs (a 1), the highest first: humidity, \
         0, degrees, 0, and the sum of those four bytes. DATA needs 10 kΩ to 5V, or the pin's \
         own pull-up. It does not answer in its first second, and measures once a second. \
         Whole numbers, 0 to 50 °C and 20 to 90 %. In a sketch, from DHT.h: \
         DHT sensor(2, DHT11), its pin, with begin(), and readTemperature() and readHumidity() \
         after delay(2000). NC is joined to nothing. `run` tells how \
         often it answered",
    ),
    (
        "dht22",
        "temperature and humidity on one wire, in tenths. Hold DATA low for 1 ms and let it go: \
         30 µs later it holds it low for 80 µs and leaves it high for 80 µs, then come 40 bits, \
         each 50 µs low and then high for 27 µs (a 0) or 70 µs (a 1), the highest first: \
         humidity x 10 and degrees x 10, two bytes each with the high one first and the top bit \
         of the degrees set below zero, then the sum of the four. DATA needs 10 kΩ to 5V, or the \
         pin's own pull-up. -40 to 80 °C and 0 to 100 %. It measures every 2 s: asked sooner, \
         it says the same again. In a sketch, from DHT.h: DHT sensor(2, DHT22)",
    ),
    (
        "rgb_led",
        "three LEDs with one negative: a resistor on each color",
    ),
    (
        "seven_segment",
        "a digit; its two - are one negative: a resistor on each segment",
    ),
    (
        "buzzer",
        "beeps by itself while it has 5 V, about 30 mA; in the window it is heard",
    ),
    (
        "passive_buzzer",
        "a coil of 16 Ω and a plate, with no oscillator: it sounds the note it is given, a \
         voltage that goes up and down, as tone() or a timer makes on a pin, from 20 times a \
         second up; a steady voltage only heats it. Put 100 Ω in line: straight on a pin it takes \
         more than the 40 mA a pin gives. In a sketch: tone(9, 440). `run` tells the note it \
         sounds at the end of a stretch, in Hz",
    ),
    (
        "servo",
        "SG90: a pulse every 20 ms on SIG sets its angle, from 0.5 ms for 0° to 2.5 ms for \
         180°, 1.5 ms for the middle. In a sketch: Servo, with attach(9, 500, 2500), or it \
         goes from 4° to 171° only",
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
Board: an Arduino Uno, an ATmega328P at 16 MHz and 5 V. Pins: D0 to D13, A0 to A5, 5V, GND \
(GND2 and GND3 are the same ground, at the other holes the board has for it). There is no \
3.3V, VIN or AREF here.
  D0-D7 are PD0-PD7, D8-D13 are PB0-PB5, A0-A5 are PC0-PC5 (ADC0-5). PWM comes out of D6 D5 \
(timer 0), D9 D10 (timer 1), D11 D3 (timer 2). INT0 is D2, INT1 is D3. D13 has the board's own \
LED. A pin gives 40 mA at most.
Breadboard: columns 1 to 30, rows a to j, in lower case: d13 is a hole and D13 is a pin. In a \
column, a-e are one point and f-j are another; nothing crosses the gap between e and f. The \
rails T+ T- (beside j) and B+ B- (beside a) each run from end to end. A hole takes one thing. \
There is one breadboard: about 15 LEDs each with its resistor fit on it, or 4 seven-segment \
digits, or 3 shift registers, and `build` says when something does not.
An end of a net is a pin (D9, A0, 5V, GND), a leg (R1.1, D1.+, Q1.B) or a hole (c10). Parts \
with no `legs` are put in holes and wired for you; give `legs` and `wires` only to keep things \
where they are. A part may have a `name`, which the person sees before its id, and nets still \
go by the id; and be `locked`, true, which keeps it where it is until it is told as false.
Firmware: an Arduino sketch or plain C, and `build` tells which it was given. A sketch has \
setup() and loop() and no main(), and is compiled for the Uno as the Arduino IDE does it: \
pinMode, digitalWrite, analogRead, analogWrite, delay, millis, micros, tone, pulseIn, shiftOut, \
attachInterrupt, Serial and String, with the libraries below, as far as the chip under them is \
simulated. Each part says how a sketch drives it. tone() plays on a `passive_buzzer`, and a run \
tells its note in Hz; a `buzzer` beeps by itself at 5 V. A sketch has 32256 bytes of flash and \
2048 of memory; the Uno is the only board. Plain C is for avr-gcc with avr-libc (<avr/io.h>, \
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
fn shielded(call: impl FnOnce() -> Result<Vec<Value>, String>) -> Result<Vec<Value>, String> {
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
        "tools/list" => json!({"tools": place.tools()}),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let args = params.get("arguments").unwrap_or(&Value::Null);
            let known = TAKES.iter().find(|(tool, _)| *tool == name);
            let Some((tool, takes)) = known.filter(|(tool, _)| place.has(tool)) else {
                return Some(failed(id, -32602, &format!("no tool called {name}")));
            };
            report::called(tool);
            let allowed = only(name, args, takes).and_then(|()| place.allows(name, args));
            // Whoever is at the window sees what is being done, and to what.
            let of = files(place, args).ok().filter(|_| place.is_here());
            if place.is_here() {
                live::begin(name, of.as_ref().map(|files| &*files.project));
            }
            let mut act = Act::default();
            let done = allowed.and_then(|()| {
                shielded(|| match name {
                    "parts" => Ok(vec![words(&parts())]),
                    "read" => read(place, args).map(|told| vec![words(&told)]),
                    "build" => build(place, args, &mut act).map(|told| vec![words(&told)]),
                    "duplicate" => duplicate(place, args, &mut act).map(|told| vec![words(&told)]),
                    "check" => check::check(place, args, &mut act).map(|told| vec![words(&told)]),
                    "fix" => check::fix(place, args, &mut act).map(|told| vec![words(&told)]),
                    "run" => run(place, args, &mut act),
                    "schematic" => schematic(place, args),
                    "shopping" => shop(place, args).map(|told| vec![words(&told)]),
                    "ports" => Ok(vec![words(&real::list(&real::Usb))]),
                    "send" => {
                        let (opened, _) = open(place, args)?;
                        let sent = real::send(&real::Usb, &opened.program, args);
                        sent.map(|told| vec![words(&told)])
                    }
                    "hear" => real::hear(&real::Usb, args).map(|told| vec![words(&told)]),
                    "history" => past::history(place, args).map(|told| vec![words(&told)]),
                    "restore" => {
                        past::restore(place, args, &mut act).map(|told| vec![words(&told)])
                    }
                    "report" => report::report(args).map(|told| vec![words(&told)]),
                    _ => show(place, args).map(|told| vec![words(&told)]),
                })
            });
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

/// Each tool, and the arguments it takes.
const TAKES: [(&str, &[&str]); 16] = [
    ("parts", &[]),
    ("read", &["path"]),
    (
        "build",
        &[
            "path", "name", "parts", "nets", "wires", "code", "layout", "author", "license",
        ],
    ),
    ("duplicate", &["path", "parts"]),
    ("check", &["path"]),
    ("fix", &["path", "id"]),
    ("run", &["path", "steps", "watch", "picture", "continue"]),
    ("show", &["path"]),
    ("shopping", &["path"]),
    ("schematic", &["path", "svg"]),
    ("ports", &[]),
    ("send", &["path", "port"]),
    ("hear", &["port", "ms", "baud", "type"]),
    ("report", &["saw"]),
    ("history", &["path", "version", "to"]),
    ("restore", &["path", "version"]),
];

/// Refuses an argument a tool does not have: one that was misspelled would
/// otherwise be left out with no word of it.
fn only(tool: &str, args: &Value, takes: &[&str]) -> Result<(), String> {
    let given = match args {
        Value::Object(given) => given,
        Value::Null => return Ok(()),
        _ => return Err(format!("the arguments of `{tool}` are an object")),
    };
    let takes_told = if takes.is_empty() {
        "none".to_owned()
    } else {
        takes.join(", ")
    };
    match given.keys().find(|key| !takes.contains(&key.as_str())) {
        Some(key) => Err(format!(
            "`{tool}` has no argument called `{key}`: it takes {takes_told}"
        )),
        None => typed(tool, given),
    }
}

/// Refuses an argument of another type than its tool says it takes.
fn typed(tool: &str, given: &Map<String, Value>) -> Result<(), String> {
    let tools = tools();
    let mut tools = tools.as_array().into_iter().flatten();
    let Some(takes) = tools.find(|told| told["name"] == tool) else {
        return Ok(());
    };
    // One that is null is as one left out.
    for (key, value) in given.iter().filter(|(_, value)| !value.is_null()) {
        let kind = &takes["inputSchema"]["properties"][key]["type"];
        let (is_right, is) = match kind.as_str() {
            Some("string") => (value.is_string(), "a text"),
            Some("array") => (value.is_array(), "a list"),
            Some("boolean") => (value.is_boolean(), "true or false"),
            Some("integer") => (value.is_u64(), "a whole number"),
            _ => (true, ""),
        };
        if !is_right {
            let value: String = value.to_string().chars().take(80).collect();
            return Err(format!("`{key}` is {is}, not {value}"));
        }
    }
    Ok(())
}

fn words(text: &str) -> Value {
    json!({"type": "text", "text": text.trim_end()})
}

fn tools() -> Value {
    let path = json!({
        "type": "string",
        "description": "The project file, with its whole path, such as \
                        /home/me/bench/lamp.json or ~/bench/lamp.json. Its firmware and the \
                        source of it are kept beside it, with the same name: lamp.hex, and \
                        lamp.ino for a sketch or lamp.c for plain C.",
    });
    let port = json!({
        "type": "string",
        "description": "The port of the board, as `ports` names it, such as /dev/ttyACM0 or \
                        COM3. No other is touched.",
    });
    // What changes nothing: a client may let these go with no asking.
    let reads = json!({"readOnlyHint": true, "openWorldHint": false});
    let mut tools = json!([
        {
            "name": "parts",
            "title": "What can go on the bench",
            "annotations": reads,
            "description": "What can go on the bench: every kind of part with its legs and \
                settings, the pins of the board, how a breadboard joins its holes, how firmware \
                is written, as an Arduino sketch or in plain C, and the examples that come with \
                Protobench. Read it once, before the first `build`.",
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
            "description": "Makes or replaces a project. Name the parts and what is joined \
                (`nets`), the whole circuit each time; parts with no `legs` are put on the \
                breadboard and every wire is laid for you. With `code`, compiles the firmware, \
                an Arduino sketch or plain C. \
                With no `parts`, the circuit in the file stays as it is and only what is given \
                changes: that is how to change the firmware alone. Answers where everything \
                went and what ended up joined. When something is wrong it says what, and \
                writes nothing.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": path,
                    "name": {"type": "string", "description": "What the project is called. Left out, as it \
                        is, or as the file."},
                    "parts": {
                        "type": "array",
                        "description": "Each {\"id\": \"R1\", \"kind\": \"resistor\", \
                            \"ohms\": 220}: an `id` of its own, a `kind` and its settings as \
                            `parts` lists them. `legs`, holes in the order of its legs, only \
                            to keep it where it is. `quarters`, 0 to 3, only to ask for a \
                            side: 0 as it is seen from the front, 2 from behind. Left out, it \
                            goes on the side it reads best from. `name`, such as \"Red light\", \
                            is what the person sees it called, 40 letters at most, and \"\" \
                            takes it away; `locked`, true or false, whether it stays where it \
                            is. Left out, both stay as they are. A locked part is not moved or \
                            taken away: tell it with \"locked\": false first, only if the \
                            person wants that. With no `parts`, the project keeps the circuit \
                            it has.",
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
                        "description": "The firmware: an Arduino sketch, with setup() and \
                            loop(), or plain C for avr-gcc, with main(). Left out, the project \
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
                        "description": "An open license. Left out, the one the project has, or \
                            CERN-OHL-P-2.0.",
                    },
                },
                "required": ["path"],
            },
        },
        {
            "name": "duplicate",
            "title": "Copy parts of a circuit",
            "annotations": {"readOnlyHint": false, "idempotentHint": false, "openWorldHint": false},
            "description": "Puts a copy of some parts beside them, in the nearest free place of \
                the breadboard or of the desk: with their values, their sides and the wires \
                among them, and joined to nothing else but the rails they were in. Each copy \
                gets an `id` of its own, which the answer tells, and nothing that is there \
                moves. To join the copies to the rest, `read` the project and `build` it with \
                more nets.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": path,
                    "parts": {
                        "type": "array",
                        "description": "The `id` of each part to copy, such as [\"R1\", \"D1\"].",
                        "items": {"type": "string"},
                    },
                },
                "required": ["path", "parts"],
            },
        },
        {
            "name": "check",
            "title": "Look for what is wrong with a circuit",
            "annotations": reads,
            "description": "Everything that is wrong with the circuit of a project, or will not \
                work, the worst first: an LED with no resistor, a part the wrong way around, a \
                short, a leg that is loose, a button with nothing that holds its pin, a pin that \
                gives too much, one the program never touches. It looks at the wiring, and at \
                what 3 seconds of the program do, with nobody touching anything. Answers \
                `problems`, each with its `id`, its `severity` (`breaks`: on a real table \
                something is damaged; `fails`: it does not work; `note`: worth knowing, and it \
                may be meant), `what` is wrong, `why`, the `cure`, and the `parts`, the `wires` \
                and the points, `at`, it is about. `fix` is there when a change surely cures it, \
                and `fix` does it; with none, the cure is yours to `build`. No problems means \
                the circuit looks right, and not that the program does what was asked: `run` \
                shows that.",
            "inputSchema": {"type": "object", "properties": {"path": path}, "required": ["path"]},
        },
        {
            "name": "fix",
            "title": "Cure what is wrong with a circuit",
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "openWorldHint": false},
            "description": "Does what surely cures one problem of a project and writes it: turns \
                a part around, puts 220 Ω in line with an LED, or 10 kΩ that hold the pin of a \
                button. Only for a problem that `check` told with a `fix`. All else stays where \
                it is, but for the wires that have to go to the new part. Answers how the \
                circuit is after it, and what is left.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": path,
                    "id": {
                        "type": "string",
                        "description": "The `id` of the problem, as `check` tells it, such as \
                            \"no-resistor:D1\".",
                    },
                },
                "required": ["path", "id"],
            },
        },
        {
            "name": "run",
            "title": "Run a project and tell what happened",
            "annotations": reads,
            "description": "Runs a project, or `example:<name>`, with no window and tells \
                what happened in each stretch of time: the average current and voltage of each \
                part, what pulsed or blinked, what moved, the voltage at the pins, and what a \
                real table would not forgive (a short, a burnt LED, an overloaded pin). It is \
                how to know that a circuit does what was asked. A call starts from power-on, \
                unless it says `continue`, and runs two minutes of the circuit's time at most, \
                and 40 seconds of the clock: a busy circuit stops before that, and says where.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": path,
                    "steps": {
                        "type": "array",
                        "description": "Done in order, each doing one thing: {\"ms\": 500} \
                            runs and reports; {\"press\": \"S1\"} and {\"release\": \"S1\"} \
                            hold and let go of a button, and with \"key\": \"5\" of a key of \
                            a keypad; {\"set\": \"R1\", \"turn\": 0.8} \
                            changes settings of a part; {\"type\": \"on\"} types a line to \
                            the serial port. To find out why a program misbehaves, look \
                            inside it: {\"until\": 24} runs until it is about to do line 24 \
                            of its source, or a function, \"loop\", or an address, \
                            \"0x1a4\"; with \"times\": 3 for the third time it gets there, \
                            and \"ms\": 5000 to wait more than the usual 1000. \
                            {\"step\": \"line\"} goes on to the next line, over what it \
                            calls; also \"into\", \"out\" and \"instruction\", with \
                            \"times\". {\"read\": [\"count\", \"buf[2]\", \"PORTB\", \
                            \"0x100:16\"]} tells variables, registers and memory as they \
                            are there; also the groups \"variables\", \"registers\", \
                            \"stack\", \"pins\", \"timers\", \"peripherals\" and \
                            \"program\". The last is one of these or an `ms` step, which \
                            tells what the ones before it did. Left out, it runs one second.",
                        "items": {"type": "object"},
                    },
                    "watch": {
                        "type": "array",
                        "description": "Points to measure in each stretch, as an oscilloscope \
                            would: \"D9\", \"R1.1\" or \"c10\" tells its edges, frequency, \
                            duty, and shortest and longest pulse. Or a bus, and what it said: \
                            {\"uart\": \"D1\"}, with \"baud\" when it is not found; {\"i2c\": \
                            [\"A4\", \"A5\"]}; {\"spi\": [\"D13\", \"D11\"], \"select\": \
                            \"D10\", \"mode\": 0}.",
                        "items": {"type": ["string", "object"]},
                    },
                    "picture": {
                        "type": "boolean",
                        "description": "Also answer a picture of the bench as it ends up, \
                            960 by 600.",
                    },
                    "continue": {
                        "type": "boolean",
                        "description": "Go on from where the last `run` of this project ended, \
                            or was stopped, with its time, its knobs and its program as they \
                            were. Only the last run is kept, and only while the project stays \
                            as it was.",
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
        {
            "name": "shopping",
            "title": "What to buy, and how to wire it by hand",
            "annotations": reads,
            "description": "For someone who wants the circuit on a real table: what there is to \
                buy (`buy`: the board, the breadboard, each kind of part with its value and how \
                many, and the jumper wires by their ends and colors), and how it is wired \
                (`wiring`: the hole each leg goes in and what that joins it to, and each wire \
                from end to end). It names no shop: the person has `Where to buy` for that, in the \
                shopping list of the window. Also takes `example:<name>`.",
            "inputSchema": {"type": "object", "properties": {"path": path}, "required": ["path"]},
        },
        {
            "name": "schematic",
            "title": "Draw the schematic of a project",
            "annotations": reads,
            "description": "The circuit of a project as data and as a drawing: first its \
                netlist, in JSON, with every net, the pins of the board and the legs on it, and \
                then its schematic as an SVG, laid out by itself with the symbols of the IEC. \
                The window shows the same drawing with the key S.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "A project file, or `example:<name>` with a name `parts` \
                                        lists.",
                    },
                    "svg": {
                        "type": "boolean",
                        "description": "Give `false` for the netlist alone, which is shorter.",
                    },
                },
                "required": ["path"],
            },
        },
        {
            "name": "ports",
            "title": "See which boards are plugged in",
            "annotations": reads,
            "description": "The USB serial ports of this computer, with what is on each: an \
                Arduino Uno, a clone by its chip, or something else. It opens none of them.",
            "inputSchema": {"type": "object", "properties": {}},
        },
        {
            "name": "send",
            "title": "Send a project's program to a real Uno",
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": true,
                "idempotentHint": true,
                "openWorldHint": false,
            },
            "description": "Puts the program of a project, or of `example:<name>`, on the real \
                Arduino Uno at a port, in place of the one it has, and reads it back to be \
                sure. Only when the person asks for it: the program it had is gone, and the \
                wiring on their desk is not seen from here. `run` the project first.",
            "inputSchema": {
                "type": "object",
                "properties": {"path": path, "port": port},
                "required": ["path", "port"],
            },
        },
        {
            "name": "hear",
            "title": "Hear what a real Uno prints",
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false,
            },
            "description": "Starts the program of the real board at a port over, and tells what \
                it prints on its serial port for a while. The port is given back at the end.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "port": port,
                    "ms": {
                        "type": "integer",
                        "description": "For how long, 30000 at most. Left out, 3000. The \
                            bootloader takes the first second or two.",
                    },
                    "baud": {
                        "type": "integer",
                        "description": "The number the program gives to Serial.begin(). Left \
                            out, 9600.",
                    },
                    "type": {
                        "type": "string",
                        "description": "A line to type to it, 2 seconds after it starts over.",
                    },
                },
                "required": ["port"],
            },
        },
        {
            "name": "report",
            "title": "Write down a fault of Protobench",
            "annotations": reads,
            "description": "For when Protobench itself goes wrong: a part that does not behave \
                as the real one, a call that failed in the middle, a simulation that stopped at \
                something it should do. Not for a circuit or a program that is wrong. Answers a \
                report with what you saw, the version and the system, what broke if something \
                did, and the tools that were called, by name; and a link that opens an issue \
                with it on GitHub. It sends nothing: show both to the person, who decides. Do \
                not open the link or post the report for them.",
            "inputSchema": {
                "type": "object",
                "properties": {"saw": {
                    "type": "string",
                    "description": "What went wrong, what was expected instead, and the \
                                    shortest steps that lead there, in 4000 letters at most. \
                                    Nothing private: anyone may read it.",
                }},
                "required": ["saw"],
            },
        },
    ]);
    if let Some(tools) = tools.as_array_mut() {
        tools.extend(past::tools(&path, &reads));
    }
    tools
}

/// What an example is asked for by.
pub(crate) fn slug(example: &Example) -> String {
    example.name[0].to_lowercase().replace(' ', "-")
}

fn parts() -> String {
    let mut told = format!(
        "{BOARD}\nLibraries, by what a sketch includes: {}. No other is there, and none is \
         fetched.\nParts, each `kind`: its legs | its settings as they come:\n",
        libraries::headers(&libraries::in_the_container()).join(", ")
    );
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
                0 => match circuit::range(&name, &key) {
                    Some(range) => format!("{key} {value} ({range})"),
                    None => format!("{key} {value}"),
                },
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

/// What to buy for a project, and how to wire it by hand.
fn shop(place: Place, args: &Value) -> Result<String, String> {
    let (opened, _) = open(place, args)?;
    serde_json::to_string(&shopping::tables(&opened.project)).map_err(|e| e.to_string())
}

/// The netlist of a project as data, and its schematic as an SVG.
fn schematic(place: Place, args: &Value) -> Result<Vec<Value>, String> {
    let (opened, _) = open(place, args)?;
    let netlist = circuit::netlist(&opened.project);
    let mut told = vec![words(&netlist.to_string())];
    if args["svg"] != json!(false) {
        let drawing = protobench_schematic::Schematic::of(&opened.project);
        told.push(match drawing {
            Some(drawing) => words(&drawing.svg()),
            None => words("There is nothing on the bench to draw."),
        });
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
    let was = there(&files.project)?;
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
    let compiled = code.map(|code| place.compile(code)).transpose()?;
    // That took a while, and the person may have changed the project since:
    // from here to the last file written, nobody else writes them.
    let _alone = place.is_here().then(|| live::hold(&files.project));
    let before = was;
    let was = there(&files.project)?;
    if was != before {
        made = make(place, args, &files, &named, was.as_ref())?;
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
    if bytes > FLASH {
        return Err(format!(
            "the firmware takes {bytes} bytes, and an Uno has {FLASH}"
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
    told += &shared;
    if was_stale {
        told += "The person wrote another program at the window since you read it, and `code` is \
                 as it was before that: theirs is kept. `read` it before you change it.\n";
    }
    if !is_laid {
        told += "The circuit is as it was.\n";
    }
    let more = match code.map(firmware::Written::of) {
        Some(firmware::Written::Sketch) => {
            format!("Firmware compiled, as an Arduino sketch: {bytes} bytes of {FLASH}.\n")
        }
        Some(firmware::Written::C) => {
            format!("Firmware compiled, as plain C: {bytes} bytes of {FLASH}.\n")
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
        told += &circuit::mistaken(args);
    }
    // What the wiring alone shows, before anything runs.
    let found = findings(&project, None);
    let dangers = found.iter().filter(|f| f.severity == Severity::Breaks);
    for danger in dangers {
        let _ = writeln!(told, "{}", run::warning(&project, danger));
    }
    Ok(told)
}

/// Puts copies of some parts of a project beside them. All else, the program
/// too, is as it was.
fn duplicate(place: Place, args: &Value, act: &mut Act) -> Result<String, String> {
    let files = files(place, args)?;
    let asked = args["parts"].as_array().filter(|asked| !asked.is_empty());
    let asked = asked
        .ok_or("`parts` is a list with the `id` of each part to copy, such as [\"R1\", \"D1\"]")?;
    // The person may be changing it: nobody else writes it meanwhile.
    let _alone = place.is_here().then(|| live::hold(&files.project));
    let was = there(&files.project)?.ok_or_else(|| {
        format!(
            "there is no project at {} to copy parts of: `build` it first",
            files.project.display()
        )
    })?;
    let mut parts = Vec::new();
    for id in asked {
        let id = id.as_str().unwrap_or_default();
        let found = was.parts.iter().position(|part| part.id == id);
        parts.push(found.ok_or_else(|| circuit::no_part(&was, id))?);
    }
    parts.sort_unstable();
    parts.dedup();
    let scene = Scene::new(&was);
    let copied = was.copied(&parts, |part| scene.stand(part));
    let laid = copied.and_then(|copied| Copies::new(copied).beside(&was, &scene));
    let laid = laid.ok_or(
        "there is no free place where copies of them fit as they are: `build` the circuit with \
         more parts, and all of it is laid again",
    )?;
    let project = laid.project;
    place.takes(project.parts.len())?;
    project.check()?;
    let text = project.write().map_err(|e| e.to_string())?;
    // What is beside it stays, and counts where room is counted.
    let sources = follow::ENDINGS.map(|ending| files.project.with_extension(ending));
    let beside = sources.iter().chain([&files.firmware]);
    let beside = beside.filter_map(|path| path.metadata().ok());
    let beside: u64 = beside.map(|file| file.len()).sum();
    let _held = place.room(&files, text.len() as u64 + beside)?;
    // As with `build`, how it was and how it is now are versions to go back to.
    past::keep(place, args);
    follow::stage(&files.project, &text)?.put()?;
    past::keep(place, args);
    place.built();
    act.changes = was.changes(&project);
    let mut told = format!("Wrote {}.\n", files.project.display());
    if place.is_here() {
        if let Some(news) = shared::news(&files.project, &was) {
            let _ = writeln!(told, "{news}");
        }
        let new = |n: &usize| project.parts.get(*n).cloned();
        let new: Vec<Part> = laid.parts.iter().filter_map(new).collect();
        let wires = laid.wires.iter().filter_map(|n| project.wires.get(*n));
        shared::added(&files.project, new, wires.cloned().collect());
    }
    for (from, to) in parts.iter().zip(&laid.parts) {
        if let (Some(from), Some(to)) = (was.parts.get(*from), project.parts.get(*to)) {
            let _ = writeln!(told, "{} is a copy of {}.", to.id, from.id);
        }
    }
    told += &circuit::joined(&project);
    Ok(told)
}

fn run(place: Place, args: &Value, act: &mut Act) -> Result<Vec<Value>, String> {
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
    let path = args["path"].as_str().unwrap_or_default();
    let of = match path.strip_prefix("example:") {
        Some(_) => PathBuf::from(path),
        None => files(place, args)?.project,
    };
    let goes_on = args["continue"].as_bool() == Some(true);
    let mut sim = if goes_on {
        place.runs().take(place.who(), &of, &opened)?
    } else {
        Sim::new(opened.clone())?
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
    if sim.error.is_none() {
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
