//! `capture`: what some points of a circuit did, change by change, and what
//! was said on them.

use std::fmt::Write as _;
use std::time::Instant;

use protobench_contracts::Span;
use protobench_instruments::{
    Capture, Decoder, Level, Limit, Look, MOST_EDGES, Names, Trigger, Want, Way, csv, hertz, rows,
    time, vcd,
};
use protobench_project::{Project, Recording, Terminal};
use serde_json::{Map, Value};

use crate::{
    Opened,
    mcp::tool::{Answer, Call, Done, Effect, Given, PATH_TOO, Takes, Tool, terminal, words},
    sim::Sim,
};

/// How many lines are recorded at most.
const LINES: usize = 16;

pub(super) const TOOLS: &[Tool] = &[Tool::new(
    "capture",
    "Record points of a circuit, as a logic analyzer",
    "Runs a project, or `example:<name>`, from power-on, and records some points of it: every \
     change, at its exact time, for this is a simulation and there is no sampling rate to miss a \
     glitch by. It can wait for something to happen, and begin there. Answers how each line \
     moved, and then either every change, as a table, or what was said on the lines, when \
     `decode` tells how to read them: serial, I2C with the names of the parts, SPI, 1-Wire, a \
     DHT, WS2812 lights, PWM or a servo, with what is wrong with a frame in words. With `vcd` \
     also the file GTKWave and PulseView open.",
    Effect::Reads,
    |call| capture(call),
)
.at(72)
.takes(&[
    PATH_TOO,
    Takes::new(
        "lines",
        Given::Texts,
        "The points to record, 16 at most: pins as \"D9\", legs as \"R1.1\", holes as \"c10\". \
         Those that `decode` names are recorded too.",
    )
    .at_most(LINES),
    Takes::new(
        "decode",
        Given::Objects,
        "How to read the lines: {\"uart\": \"D1\"}, with \"baud\" when it is not found; {\"i2c\": \
         [\"A4\", \"A5\"]}, SDA and then SCL; {\"spi\": [\"D13\", \"D11\"], \"select\": \"D10\", \
         \"mode\": 0, \"first\": \"msb\"}, the clock and then one or two lines of data; \
         {\"one_wire\": \"D2\"}; {\"dht\": \"D2\"}; {\"ws2812\": \"D6\"}; {\"pwm\": \"D9\"}; \
         {\"servo\": \"D9\"}.",
    )
    .at_most(LINES),
    Takes::new(
        "trigger",
        Given::Text,
        "What to wait for, or nothing to begin at once: \"D9 rises\", \"D9 falls\", \"D9 \
         changes\"; \"D2 high, D3 low\" for several at once; \"D9 high < 10 us\" or \"D9 low > 2 \
         ms\" for a pulse; and by the first `decode`, \"frame\" for the first thing said, \
         \"address 0x3C\", \"byte 0x41\", or \"fault\" for the first that is wrong.",
    ),
    Takes::new(
        "ms",
        Given::Whole,
        "How long to record, from the trigger when there is one: 100 when it is left out, and \
         10000 at most.",
    ),
    Takes::new(
        "after_ms",
        Given::Whole,
        "How long to let it run before it is looked at: 0 when it is left out, and 10000 at most.",
    ),
    Takes::new(
        "wait_ms",
        Given::Whole,
        "How long to wait for the trigger: 2000 when it is left out, and 10000 at most.",
    ),
    Takes::new(
        "vcd",
        Given::YesOrNo,
        "Also answer the recording as a VCD file, to be kept with the ending .vcd.",
    ),
])
.for_strangers()
.doing(["recording signals…", "gravando sinais…"])
.did(Done::Said(["recorded signals", "gravou sinais"]))];

/// The longest of each time that is asked for, in milliseconds.
const LONGEST: u64 = 10_000;
/// How many lines of a table are told, and of what was said on each bus.
const TOLD: usize = 200;
/// The longest file that is answered, in characters.
const FILE: usize = 200_000;

/// A time that was asked for, in milliseconds.
pub(crate) fn ms(args: &Value, key: &str, usual: u64, least: u64) -> Result<u64, String> {
    let given = args[key].as_u64().unwrap_or(usual);
    if (least..=LONGEST).contains(&given) {
        Ok(given)
    } else {
        Err(format!("`{key}` is from {least} to {LONGEST}, not {given}"))
    }
}

/// Lets a circuit run for so many milliseconds, or until `until` on the clock,
/// a millisecond at a time. `each` looks after each of them, and says whether
/// to go on. Answers whether time was left.
pub(crate) fn run(
    sim: &mut Sim,
    ms: u64,
    until: Instant,
    mut each: impl FnMut(&mut Sim) -> bool,
) -> Result<bool, String> {
    for _ in 0..ms {
        sim.run_for(Span::from_ms(1));
        let goes_on = each(sim);
        if let Some(error) = &sim.error {
            return Err(format!("it stopped at {:.3} s: {error}", sim.seconds()));
        }
        if !goes_on {
            break;
        }
        if Instant::now() > until {
            return Ok(false);
        }
    }
    Ok(true)
}

/// What is said when simulating took longer than who asked waits.
pub(crate) fn too_long(sim: &Sim) -> String {
    format!(
        "simulating took as long as a call may take, and it got to {:.3} s: ask for less time",
        sim.seconds()
    )
}

/// The lines to record, and how to read them.
#[derive(Debug, Default)]
struct Asked {
    lines: Vec<(String, Terminal)>,
    decoders: Vec<(String, Decoder)>,
}

const SHAPE: &str = "a `decode` is {\"uart\": \"D1\"}, {\"i2c\": [\"A4\", \"A5\"]}, {\"spi\": \
                     [\"D13\", \"D11\"], \"select\": \"D10\"}, {\"one_wire\": \"D2\"}, {\"dht\": \
                     \"D2\"}, {\"ws2812\": \"D6\"}, {\"pwm\": \"D9\"} or {\"servo\": \"D9\"}";

impl Asked {
    fn read(project: &Project, args: &Value) -> Result<Self, String> {
        let mut asked = Self::default();
        for name in args["lines"].as_array().into_iter().flatten() {
            let name = name.as_str().ok_or("`lines` is a list of points")?;
            asked.line(project, name)?;
        }
        for told in args["decode"].as_array().into_iter().flatten() {
            let told = told.as_object().ok_or(SHAPE)?;
            asked.decoder(project, told)?;
        }
        match asked.lines.len() {
            0 => Err("say which points to record, in `lines` or in `decode`".to_owned()),
            1..=LINES => Ok(asked),
            many => Err(format!(
                "there are {many} points to record, and {LINES} is the most"
            )),
        }
    }

    /// The place of a point among the lines, where it is put when it is not
    /// there.
    fn line(&mut self, project: &Project, name: &str) -> Result<usize, String> {
        let at = terminal(project, name)?;
        let known = self.lines.iter().position(|(_, line)| *line == at);
        Ok(known.unwrap_or_else(|| {
            self.lines.push((name.to_owned(), at));
            self.lines.len() - 1
        }))
    }

    fn decoder(&mut self, project: &Project, told: &Map<String, Value>) -> Result<(), String> {
        let kinds = [
            "uart", "i2c", "spi", "one_wire", "dht", "ws2812", "pwm", "servo",
        ];
        let kind = kinds.into_iter().find(|kind| told.contains_key(*kind));
        let kind = kind.ok_or(SHAPE)?;
        let more: &[&str] = match kind {
            "uart" => &["baud"],
            "spi" => &["select", "mode", "first"],
            _ => &[],
        };
        let is_known = |key: &&String| *key == kind || more.contains(&key.as_str());
        if let Some(key) = told.keys().find(|key| !is_known(key)) {
            return Err(format!("no `{key}` goes with `{kind}`: {SHAPE}"));
        }
        let names: Vec<&str> = match &told[kind] {
            Value::String(name) => vec![name],
            Value::Array(all) => all.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        let is_right = match kind {
            "i2c" => names.len() == 2,
            "spi" => (2..=3).contains(&names.len()),
            _ => names.len() == 1,
        };
        if !is_right {
            return Err(SHAPE.to_owned());
        }
        let mut at = Vec::new();
        for name in &names {
            at.push(self.line(project, name)?);
        }
        let line = at[0];
        let decoder = match kind {
            "uart" => {
                let baud = told.get("baud").filter(|baud| !baud.is_null());
                let is_fine = |baud: &f64| (50.0..=2e6).contains(baud);
                let read = |baud: &Value| baud.as_f64().filter(is_fine);
                let read = baud.map(|baud| read(baud).ok_or("`baud` is from 50 to 2000000"));
                Decoder::uart(line, read.transpose()?)
            }
            "i2c" => Decoder::I2c {
                sda: line,
                scl: at[1],
            },
            "spi" => {
                let select = told.get("select").and_then(Value::as_str);
                let select = select.map(|name| self.line(project, name)).transpose()?;
                let mode = told.get("mode").map_or(Some(0), Value::as_u64);
                let mode = mode.and_then(|mode| u8::try_from(mode).ok());
                Decoder::Spi {
                    clock: line,
                    data: [Some(at[1]), at.get(2).copied()],
                    select,
                    mode: mode.filter(|mode| *mode < 4).ok_or("`mode` is 0 to 3")?,
                    lowest_first: match told.get("first").map(Value::as_str) {
                        None | Some(Some("msb")) => false,
                        Some(Some("lsb")) => true,
                        _ => return Err("`first` is \"msb\" or \"lsb\"".to_owned()),
                    },
                }
            }
            "one_wire" => Decoder::OneWire { line },
            "dht" => Decoder::Dht { line },
            "ws2812" => Decoder::Ws2812 { line },
            "pwm" => Decoder::Pwm { line },
            _ => Decoder::Servo { line },
        };
        self.decoders.push((called(kind, &names), decoder));
        Ok(())
    }

    /// What each address of the bus a decoder reads is.
    fn names(&self, project: &Project, decoder: &Decoder) -> Names {
        match *decoder {
            Decoder::I2c { sda, scl } => project.on_i2c(self.lines[sda].1, self.lines[scl].1),
            _ => Names::new(),
        }
    }

    /// Reads what to wait for.
    fn trigger(&self, text: &str) -> Result<Trigger, String> {
        let wrong = || {
            format!(
                "`trigger` is \"D9 rises\", \"D9 falls\", \"D9 changes\", \"D2 high, D3 low\", \
                 \"D9 high < 10 us\", \"D9 low > 2 ms\", \"frame\", \"address 0x3C\", \"byte \
                 0x41\" or \"fault\", and not {text:?}"
            )
        };
        let line = |name: &str| {
            let known = self.lines.iter().position(|(own, _)| own == name);
            known.ok_or_else(|| format!("`trigger` names {name}, which is not among the `lines`"))
        };
        let level = |word: &str| match word {
            "high" => Some(Level::High),
            "low" => Some(Level::Low),
            _ => None,
        };
        let spaced = text.replace('<', " < ").replace('>', " > ");
        let all: Vec<&str> = spaced.split_whitespace().collect();
        let on_bus = |want| -> Result<Trigger, String> {
            let first = self.decoders.first();
            let (_, decoder) =
                first.ok_or("a frame is waited for by the first `decode`, and there is none")?;
            let decoder = decoder.clone();
            Ok(Trigger::Frame { decoder, want })
        };
        match all[..] {
            ["frame"] => on_bus(Want::Any),
            ["fault"] => on_bus(Want::Broken),
            ["address", value] => {
                let address = number(value).and_then(|value| u8::try_from(value).ok());
                let address = address.filter(|address| *address < 0x80);
                on_bus(Want::Address(
                    address.ok_or("an address of I²C is from 0x00 to 0x7F")?,
                ))
            }
            ["byte", value] => on_bus(Want::Value(number(value).ok_or_else(wrong)?)),
            [name, "rises"] => Ok(Trigger::Edge {
                line: line(name)?,
                way: Way::Up,
            }),
            [name, "falls"] => Ok(Trigger::Edge {
                line: line(name)?,
                way: Way::Down,
            }),
            [name, "changes"] => Ok(Trigger::Edge {
                line: line(name)?,
                way: Way::Either,
            }),
            [name, at, than @ ("<" | ">"), ref length @ ..] => {
                let length = length_of(&length.concat()).ok_or_else(wrong)?;
                Ok(Trigger::Pulse {
                    line: line(name)?,
                    level: level(at).ok_or_else(wrong)?,
                    limit: if than == "<" {
                        Limit::Narrower(length)
                    } else {
                        Limit::Wider(length)
                    },
                })
            }
            _ => {
                let mut levels = Vec::new();
                for one in text.split(',') {
                    let [name, at] = one.split_whitespace().collect::<Vec<_>>()[..] else {
                        return Err(wrong());
                    };
                    levels.push((line(name)?, level(at).ok_or_else(wrong)?));
                }
                Ok(Trigger::Pattern(levels))
            }
        }
    }
}

/// A time as a person writes it with its unit, such as `10 us`, in
/// picoseconds.
fn length_of(text: &str) -> Option<u64> {
    let units = [
        ("ns", 1e3),
        ("us", 1e6),
        ("µs", 1e6),
        ("ms", 1e9),
        ("s", 1e12),
    ];
    let text = text.trim();
    let (value, scale) = units
        .into_iter()
        .find_map(|(unit, scale)| Some((text.strip_suffix(unit)?, scale)))?;
    let value: f64 = value.trim().replace(',', ".").parse().ok()?;
    let length = value * scale;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = length.round() as u64;
    (1e3..=1e13).contains(&length).then_some(whole)
}

/// A number as a program writes it: `0x3C` or `60`.
fn number(text: &str) -> Option<u16> {
    let text = text.trim();
    let hex = text.strip_prefix("0x").or(text.strip_prefix("0X"));
    hex.map_or_else(
        || text.parse().ok(),
        |hex| u16::from_str_radix(hex, 16).ok(),
    )
}

fn called(kind: &str, names: &[&str]) -> String {
    let kind = match kind {
        "uart" => "UART",
        "i2c" => "I²C",
        "spi" => "SPI",
        "one_wire" => "1-Wire",
        "dht" => "DHT",
        "ws2812" => "WS2812",
        "pwm" => "PWM",
        _ => "servo",
    };
    format!("{} as {kind}", names.join(", "))
}

/// What was asked to be recorded, when, and what for.
struct Plan {
    asked: Asked,
    trigger: Option<Trigger>,
    /// For how long, in milliseconds: to record, to let it run before, and to
    /// wait for the trigger.
    long: u64,
    after: u64,
    wait: u64,
}

fn capture(call: &Call) -> Answer {
    let args = call.args;
    let opened = call.opened()?;
    let project = opened.project.clone();
    let asked = Asked::read(&project, args)?;
    let trigger = args["trigger"].as_str().filter(|text| !text.is_empty());
    let trigger = trigger.map(|text| asked.trigger(text)).transpose()?;
    let plan = Plan {
        asked,
        trigger,
        long: ms(args, "ms", 100, 1)?,
        after: ms(args, "after_ms", 0, 0)?,
        wait: ms(args, "wait_ms", 2_000, 1)?,
    };
    let taken = call.in_turn(|until| record(&plan, opened, until))?;
    let (capture, asked) = (&taken.capture, &plan.asked);
    let (from, to) = (taken.from, taken.to);

    let mut told = format!(
        "Recorded {} from {} on, with every change at its exact time.\n",
        time(to - from),
        time(from)
    );
    for short in &taken.short {
        let _ = writeln!(told, "{short}");
    }
    told += &moved(capture, from);
    if asked.decoders.is_empty() {
        told += &changes(capture, from, to);
    }
    for (name, decoder) in &asked.decoders {
        let names = asked.names(&project, decoder);
        told += &said(capture, (name.as_str(), decoder), &names, from, to);
    }
    let mut answer = vec![words(&told)];
    if args["vcd"] == true {
        let file = vcd(capture, from, to);
        answer.push(if file.len() > FILE {
            words(&format!(
                "The VCD would have {} characters, and {FILE} is the most a call answers: ask \
                 for fewer `ms` or fewer `lines`.",
                file.len()
            ))
        } else {
            words(&file)
        });
    }
    Ok(answer)
}

/// What came of recording.
struct Taken {
    capture: Capture,
    /// From when to when it was asked for.
    from: u64,
    to: u64,
    /// What is missing of it, at its beginning or at its end, and why.
    short: Vec<String>,
}

/// Runs a project from power-on, and records it.
fn record(plan: &Plan, opened: Opened, until: Instant) -> Result<Taken, String> {
    let wait = plan.wait;
    let mut sim = Sim::new(opened)?;
    if !run(&mut sim, plan.after, until, |_| true)? {
        return Err(too_long(&sim));
    }
    let recording = Recording::new(&mut sim.built, &plan.asked.lines);
    let mut recording = recording
        .map_err(|at| format!("nothing is plugged in at {at}, so there is nothing to see there"))?;
    let began = sim.built.bench.now().as_ps();
    let mut from = began;
    if let Some(trigger) = &plan.trigger {
        let mut look = Look::From(began);
        let is_in_time = run(&mut sim, wait, until, |sim| {
            recording.collect(&mut sim.built);
            if let Look::From(from) = look {
                look = trigger.look(recording.capture().lines(), from);
            }
            look.found().is_none()
        })?;
        from = look.found().ok_or_else(|| {
            if is_in_time {
                format!(
                    "it did not happen in {wait} ms from {}. What the lines did meanwhile:\n{}",
                    time(began),
                    moved(recording.capture(), began)
                )
            } else {
                too_long(&sim)
            }
        })?;
    }
    let end = from + Span::from_ms(plan.long).as_ps();
    let left = end.saturating_sub(sim.built.bench.now().as_ps());
    let is_whole = run(&mut sim, left.div_ceil(1_000_000_000), until, |sim| {
        recording.collect(&mut sim.built);
        true
    })?;
    let capture = recording.stop(&mut sim.built);
    let (known, last) = capture.range();
    let mut short = Vec::new();
    if known > from {
        short.push(format!(
            "The first {} are GONE: the lines changed more than {MOST_EDGES} times. Ask for fewer \
             `ms` or fewer `lines`.",
            time(known - from)
        ));
        from = known;
    }
    if !is_whole {
        short.push(format!("STOPPED early: {}", too_long(&sim)));
    }
    Ok(Taken {
        from,
        to: end.min(last).max(from),
        short,
        capture,
    })
}

/// How each line moved, a line each.
fn moved(capture: &Capture, from: u64) -> String {
    let mut told = String::new();
    let to = capture.range().1;
    for (name, line) in capture.names().iter().zip(capture.lines()) {
        let measure = line.measure(from, to);
        let _ = match measure.rises + measure.falls {
            0 => {
                let is = match line.level(to) {
                    Level::High => "high all the time",
                    Level::Low => "low all the time",
                    Level::Open => "held by nothing",
                };
                writeln!(told, "  {name}: {is}")
            }
            count => {
                let pace = measure.hertz().map(|pace| format!(", {}", hertz(pace)));
                let high = measure.duty().unwrap_or_default() * 100.0;
                let edges = if count == 1 { "edge" } else { "edges" };
                writeln!(
                    told,
                    "  {name}: {count} {edges}{}, high {high:.1}% of the time",
                    pace.unwrap_or_default()
                )
            }
        };
    }
    told
}

/// Every change, as a table.
fn changes(capture: &Capture, from: u64, to: u64) -> String {
    let table = csv(capture, from, to);
    let count = table.lines().count().saturating_sub(1);
    let mut told = String::new();
    for line in table.lines().take(TOLD + 1) {
        let _ = writeln!(told, "{line}");
    }
    if count > TOLD {
        let _ = writeln!(
            told,
            "and {} more: ask for fewer `ms`, or for the `vcd`",
            count - TOLD
        );
    }
    told
}

/// What was said on some lines, talk by talk: all of each that went on in that
/// time. What is waited for may be in the middle of a talk, or its very first
/// change, so it is read from where the recording begins.
fn said(
    capture: &Capture,
    (name, decoder): (&str, &Decoder),
    names: &Names,
    from: u64,
    to: u64,
) -> String {
    let decoder = decoder.settled(capture.lines());
    let read = decoder.read(capture.lines(), capture.range().0);
    let items = read.items.into_iter().filter(|item| item.from < to);
    let items: Vec<_> = items.collect();
    let mut rows = rows(&items, names);
    rows.retain(|row| row.to >= from);
    let rate = decoder.baud(capture.lines());
    let rate = rate.map(|baud| format!(" at {baud:.0} baud"));
    let mut told = format!("{name}{}:\n", rate.unwrap_or_default());
    if rows.is_empty() {
        told += "  nothing was said\n";
    }
    let has_ways = rows.iter().any(|row| row.lane > 0);
    for row in rows.iter().take(TOLD) {
        let way = match row.lane {
            _ if !has_ways => "",
            0 => "MOSI ",
            _ => "MISO ",
        };
        let _ = writeln!(told, "  {}  {way}{}", exact(row.from), row.text);
        for fault in &row.faults {
            let _ = writeln!(told, "    WRONG: {}", fault.said(names).en);
        }
    }
    if let Some(more) = rows.len().checked_sub(TOLD).filter(|more| *more > 0) {
        let _ = writeln!(told, "  and {more} more");
    }
    told
}

/// An instant in seconds, to the last picosecond that says something.
fn exact(at: u64) -> String {
    const SECOND: u64 = 1_000_000_000_000;
    let told = format!("{}.{:012}", at / SECOND, at % SECOND);
    let told = told.trim_end_matches('0').trim_end_matches('.');
    format!("{told} s")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::mcp::tests::{ask, call};

    #[test]
    fn anybody_may_record() {
        crate::mcp::tool::tests::has("capture", true);
    }

    #[test]
    fn every_change_of_a_pin_is_told_from_where_it_was_waited_for() {
        // A tenth of 5 V, a thousand times a second.
        let args = json!({
            "path": "example:filter", "lines": ["D9"], "trigger": "D9 rises",
            "after_ms": 50, "ms": 2,
        });
        let (told, wrong) = call("capture", &args);
        assert!(!wrong, "{told}");
        assert!(told.starts_with("Recorded 2 ms from 50"), "{told}");
        assert!(told.contains("  D9: ") && told.contains("1 kHz"), "{told}");
        let table = told.split("time_s,D9\n").nth(1).unwrap();
        let read = |line: &str| {
            let (at, level) = line.split_once(',').unwrap();
            (at.parse::<f64>().unwrap(), level.to_owned())
        };
        let all: Vec<(f64, String)> = table.lines().map(read).collect();
        assert_eq!(all[0].1, "1");
        assert!((all[1].0 - all[0].0 - 1e-4).abs() < 1e-9, "{table}");
        assert!((all[2].0 - all[0].0 - 1e-3).abs() < 1e-9, "{table}");
    }

    #[test]
    fn what_is_said_on_a_bus_is_read_with_the_names_of_the_parts() {
        let args = json!({
            "path": "example:thermometer", "decode": [{"i2c": ["A4", "A5"]}],
            "trigger": "address 0x27", "ms": 3,
        });
        let (told, wrong) = call("capture", &args);
        assert!(!wrong, "{told}");
        assert!(told.contains("A4, A5 as I²C:\n"), "{told}");
        assert!(told.contains("0x27"), "{told}");
        assert!(!told.contains("WRONG"), "{told}");

        // The whole line is told, waiting for how it begins or how it ends.
        for trigger in ["frame", "byte 0x0A"] {
            let args = json!({
                "path": "example:talk", "decode": [{"uart": "D1"}], "trigger": trigger, "ms": 40,
            });
            let (told, wrong) = call("capture", &args);
            assert!(!wrong, "{told}");
            assert!(told.contains("D1 as UART at 9600 baud:\n"), "{told}");
            assert!(
                told.contains("\"Hello. Type on, off or knob.\\n\""),
                "{trigger}: {told}"
            );
        }
    }

    #[test]
    fn the_file_of_a_recording_is_a_text_of_its_own() {
        let args = json!({"path": "example:filter", "lines": ["D9"], "ms": 5, "vcd": true});
        let reply = ask("tools/call", &json!({"name": "capture", "arguments": args}));
        let content = reply["result"]["content"].as_array().unwrap();
        let file = content[1]["text"].as_str().unwrap();
        assert!(file.contains("$var wire 1 ! D9 $end"), "{file}");
        assert!(file.contains("$enddefinitions $end"), "{file}");
    }

    #[test]
    fn what_can_not_be_recorded_is_said() {
        let digital = (0..14).map(|n| format!("D{n}"));
        let many: Vec<String> = digital
            .chain(["A0", "A1", "A2"].map(str::to_owned))
            .collect();
        for (mut args, why) in [
            (json!({}), "say which points"),
            (json!({"lines": many}), "there are 17 points"),
            (json!({"lines": ["D99"]}), "is no pin, hole or leg"),
            (json!({"lines": ["j1"]}), "nothing is plugged in at j1"),
            (json!({"lines": ["D9"], "ms": 0}), "`ms` is from 1"),
            (json!({"decode": [{"i2c": ["A4"]}]}), "a `decode` is"),
            (json!({"decode": [{"morse": "D9"}]}), "a `decode` is"),
            (
                json!({"decode": [{"uart": "D1", "speed": 3}]}),
                "no `speed` goes with `uart`",
            ),
            (
                json!({"lines": ["D9"], "trigger": "D8 rises"}),
                "which is not among",
            ),
            (
                json!({"lines": ["D9"], "trigger": "frame"}),
                "there is none",
            ),
            (
                json!({"lines": ["D9"], "trigger": "when it is ready"}),
                "`trigger` is",
            ),
            (
                json!({"lines": ["D9"], "trigger": "D9 high > 9 ms", "wait_ms": 20}),
                "it did not happen in 20 ms",
            ),
        ] {
            args["path"] = json!("example:filter");
            let (told, wrong) = call("capture", &args);
            assert!(wrong && told.contains(why), "{args}: {told}");
        }
    }

    #[test]
    fn what_to_wait_for_is_read_as_a_person_writes_it() {
        let lines = [
            ("D2".to_owned(), Terminal::Digital(2)),
            ("D3".to_owned(), Terminal::Digital(3)),
        ];
        let asked = Asked {
            lines: lines.into(),
            decoders: vec![(String::new(), Decoder::Dht { line: 1 })],
        };
        let pulse = |level, limit| Trigger::Pulse {
            line: 1,
            level,
            limit,
        };
        let frame = |want| Trigger::Frame {
            decoder: Decoder::Dht { line: 1 },
            want,
        };
        for (text, meant) in [
            (
                "D3 falls",
                Trigger::Edge {
                    line: 1,
                    way: Way::Down,
                },
            ),
            (
                "D2 high, D3 low",
                Trigger::Pattern(vec![(0, Level::High), (1, Level::Low)]),
            ),
            ("D2 high", Trigger::Pattern(vec![(0, Level::High)])),
            (
                "D3 high<10us",
                pulse(Level::High, Limit::Narrower(10_000_000)),
            ),
            (
                "D3 low > 1.5 ms",
                pulse(Level::Low, Limit::Wider(1_500_000_000)),
            ),
            ("byte 0x41", frame(Want::Value(65))),
            ("byte 65", frame(Want::Value(65))),
            ("fault", frame(Want::Broken)),
        ] {
            assert_eq!(asked.trigger(text), Ok(meant), "{text}");
        }
        for text in ["", "D3 low > 5", "D3 high < -1 us", "address 0x99", "D3 up"] {
            assert!(asked.trigger(text).is_err(), "{text}");
        }
    }
}
