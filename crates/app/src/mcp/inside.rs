//! Looking inside the program from a `run`: going to a line or a function,
//! on by lines from there, and reading what the chip and the variables hold,
//! told in a few plain lines.

use std::{collections::BTreeSet, fmt::Write as _, sync::Arc, time::Instant};

use protobench_contracts::Span;
use protobench_engine_avr::{AnyAvr, Counts, Wave};
use serde_json::Value;

use super::{circuit::whole_of, hosted::Place, watch::Watch};
use crate::{
    Opened,
    debug::{self, Held, Map, Reading, Space, Unread, chip},
    firmware, monitor,
    sim::Sim,
    text::quantity,
};

/// The steps that look inside.
pub(super) const DOES: [&str; 3] = ["until", "step", "read"];
/// How long the program is waited for, in simulated milliseconds, when the
/// step does not say.
const WAIT: u64 = 1_000;
/// The most steps by a line one step makes.
const TIMES: u64 = 100;
/// The most things read at once.
const NAMES: usize = 32;
/// What is read by a name that stands for a group.
const GROUPS: [&str; 7] = [
    "variables",
    "registers",
    "stack",
    "pins",
    "timers",
    "peripherals",
    "program",
];

/// Where the program is to stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Until {
    /// What it is, for who reads.
    pub(super) what: String,
    stops: Vec<u32>,
}

/// How a program is stepped through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum By {
    Line,
    Into,
    Out,
    Instruction,
}

/// One look inside, read and found to make sense.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Look {
    /// Until it gets there, so many times, for so long at most.
    Until(Until, u64, u64),
    Step(By, u64, u64),
    Read(Vec<String>),
}

/// The source of what runs: its text, and why it cannot be gone by, when it
/// cannot.
#[derive(Debug, Clone, Default)]
pub(super) struct Source {
    text: String,
    why: Option<String>,
}

/// Why the chip of a project cannot be looked into, if it cannot.
fn is_shut(opened: &Opened) -> Result<(), String> {
    let chip = opened.project.board.chip();
    if chip.avr().is_some() {
        return Ok(());
    }
    Err(format!(
        "the inside of an {} is not shown yet: no variables, no registers, and no going line by \
         line. What its pins do, what its parts show and what it prints are, and printing a \
         variable with Serial tells what it holds",
        chip.called()
    ))
}

/// Finds the way back from a program to its source, for the steps that need
/// it: known of what was built here, and of anything else the source is
/// compiled again, and is believed when it makes the same program.
pub(super) fn source(
    place: Place,
    opened: &Opened,
    code: Option<String>,
) -> (Source, Option<Arc<Map>>) {
    if let Err(why) = is_shut(opened) {
        let (text, why) = (code.unwrap_or_default(), Some(why));
        return (Source { text, why }, None);
    }
    let Some(text) = code else {
        let why = "the source of this firmware is not beside it, so it goes by addresses and \
                   instructions: `build` it with its `code` to go by lines, functions and \
                   variables";
        let why = Some(why.to_owned());
        return (
            Source {
                text: String::new(),
                why,
            },
            None,
        );
    };
    let board = opened.project.board;
    let mut way = firmware::way_back(board, &text);
    let mut why = None;
    if way.is_none() {
        why = place.compile(board, &text).err();
        way = firmware::way_back(board, &text);
    }
    match way {
        Some((program, map)) if program == opened.program => {
            (Source { text, why: None }, Some(map))
        }
        Some(_) => {
            let why = "the source beside this firmware makes another program with the compiler \
                       here: `build` it again with its `code` to go by its lines";
            (
                Source {
                    text,
                    why: Some(why.to_owned()),
                },
                None,
            )
        }
        None => {
            let why = why.unwrap_or_else(|| "the compiler left no word of its lines".to_owned());
            let why = format!("the lines of the source are not known: {why}");
            (
                Source {
                    text,
                    why: Some(why),
                },
                None,
            )
        }
    }
}

/// Whether any of the steps looks inside.
pub(super) fn is_asked(steps: &[Value]) -> bool {
    let looks = |step: &Value| DOES.iter().any(|does| step.get(does).is_some());
    steps.iter().any(looks)
}

/// The lines a program can stop at, in short: `3, 5-9, 12`.
fn lines_of(map: &Map) -> String {
    let lines: BTreeSet<u32> = map
        .runs
        .iter()
        .filter(|run| run.stop.is_some())
        .map(|run| run.line)
        .collect();
    let mut spans: Vec<(u32, u32)> = Vec::new();
    for line in lines {
        match spans.last_mut() {
            Some((_, to)) if *to + 1 == line => *to = line,
            _ => spans.push((line, line)),
        }
    }
    let told = spans.iter().map(|(from, to)| {
        if from == to {
            from.to_string()
        } else {
            format!("{from}-{to}")
        }
    });
    told.collect::<Vec<_>>().join(", ")
}

/// Reads a step that looks inside. `left` is what is left of the time a call
/// runs, in milliseconds.
pub(super) fn step(
    sim: &Sim,
    source: &Source,
    does: &str,
    told: &serde_json::Map<String, Value>,
    left: &mut u64,
) -> Result<Look, String> {
    is_shut(&sim.opened)?;
    let whole = |key: &str, usual: u64| match told.get(key) {
        None => Ok(usual),
        Some(value) => {
            let value = whole_of(value).and_then(|n| u64::try_from(n).ok());
            let value = value.filter(|n| *n > 0);
            value.ok_or_else(|| format!("`{key}` is a whole number above 0"))
        }
    };
    let allowed: &[&str] = if does == "read" {
        &[]
    } else {
        &["ms", "times"]
    };
    let more = told.keys().map(String::as_str);
    if let Some(other) = more
        .into_iter()
        .find(|key| *key != does && !allowed.contains(key))
    {
        return Err(format!("`{does}` has no `{other}`"));
    }
    if does == "read" {
        return names(sim, source, &told[does]).map(Look::Read);
    }
    let (ms, times) = (whole("ms", WAIT)?, whole("times", 1)?);
    if ms > *left {
        return Err(format!(
            "a call has {left} ms left at this step, and it asks for {ms}: another one, with \
             \"continue\": true, goes on from where it ended"
        ));
    }
    *left -= ms;
    if does == "until" {
        return Ok(Look::Until(until(sim, source, &told[does])?, times, ms));
    }
    if times > TIMES {
        return Err(format!("`times` is {TIMES} at most here"));
    }
    let by = match told[does].as_str() {
        Some("line") => By::Line,
        Some("into") => By::Into,
        Some("out") => By::Out,
        Some("instruction") => By::Instruction,
        _ => {
            return Err(
                "`step` is \"line\" (over what the line calls), \"into\" (the function it \
                 calls), \"out\" (of the function) or \"instruction\""
                    .to_owned(),
            );
        }
    };
    if by != By::Instruction && sim.debug.map.is_none() {
        let why = source.why.as_deref().unwrap_or("there are no lines");
        return Err(format!("{why}. `\"step\": \"instruction\"` works"));
    }
    Ok(Look::Step(by, times, ms))
}

/// Where `until` says: a line, a function or an address.
fn until(sim: &Sim, source: &Source, told: &Value) -> Result<Until, String> {
    let text = match told {
        Value::Number(n) => n.to_string(),
        Value::String(text) => text.trim().trim_end_matches("()").to_owned(),
        _ => String::new(),
    };
    if let Some(at) = text.strip_prefix("0x") {
        let end = sim.opened.project.board.chip().flash();
        let at = u32::from_str_radix(at, 16).ok().filter(|at| *at < end);
        let at = at.ok_or_else(|| {
            format!("an address is of an instruction, in bytes, below {end:#06x}")
        })?;
        return Ok(Until {
            what: format!("{at:#06x}"),
            stops: vec![at & !1],
        });
    }
    if text.is_empty() {
        return Err(
            "`until` is a line of the source, as 24, the name of a function, as \
                    \"loop\", or the address of an instruction, as \"0x1a4\""
                .to_owned(),
        );
    }
    let why = || source.why.as_deref().unwrap_or("there are no lines");
    let map = sim.debug.map.as_deref().ok_or_else(|| why().to_owned())?;
    if let Ok(asked) = text.parse::<u32>() {
        let found = map.stops_of(asked);
        let (line, stops) = found.ok_or_else(|| {
            format!(
                "nothing from line {asked} on is in the program. It can stop at the lines {}",
                lines_of(map)
            )
        })?;
        let what = if line == asked {
            format!("line {line}")
        } else {
            format!("line {line}, the first after {asked} with something to do")
        };
        return Ok(Until { what, stops });
    }
    let stops = map.stops_of_function(&text);
    if stops.is_empty() {
        return Err(format!(
            "the program has no function `{text}`{}. Those of the source: {}",
            if source.text.contains(&format!("{text}(")) {
                ", for the compiler put it inside others or left it out"
            } else {
                ""
            },
            map.functions().join(", ")
        ));
    }
    Ok(Until {
        what: format!("{text}()"),
        stops,
    })
}

/// What `read` names, each found to be something.
pub(super) fn names(sim: &Sim, source: &Source, told: &Value) -> Result<Vec<String>, String> {
    is_shut(&sim.opened)?;
    let named: Option<Vec<String>> = match told {
        Value::String(name) => Some(vec![name.trim().to_owned()]),
        Value::Array(names) => {
            let names = names
                .iter()
                .map(|name| Some(name.as_str()?.trim().to_owned()));
            names.collect()
        }
        _ => None,
    };
    let named = named.filter(|names| !names.is_empty()).ok_or_else(|| {
        format!(
            "`read` is a name or a list of them: a variable (\"count\", \"where.x\", \
             \"hits[2]\", \"twice::calls\"), a register (\"PORTB\", \"TCNT1\", \"r24\", \"SP\"), \
             bytes (\"0x100:16\", \"eeprom:0:8\", \"flash:0:32\"), or one of {}",
            GROUPS.join(", ")
        )
    })?;
    if named.len() > NAMES {
        return Err(format!("`read` takes {NAMES} names at most"));
    }
    let map = sim.debug.map.as_deref();
    for name in &named {
        let Some(avr) = sim.chip().filter(|_| !GROUPS.contains(&name.as_str())) else {
            continue;
        };
        match Reading::of(name, avr, map) {
            Ok(_) => {}
            Err(Unread::Gone) => {
                return Err(format!(
                    "`{name}` has no place in the memory: the compiler keeps it in registers or \
                     did without it. To read it, make it `volatile` and global in the `code`, or \
                     read what it is worked out from"
                ));
            }
            Err(Unread::NoPart) => {
                return Err(format!("`{name}` is outside of what is there"));
            }
            Err(Unread::Unknown) => {
                let mine = map.map_or(&[][..], |map| &map.variables);
                let mine = mine.iter().filter(|v| v.mine).map(full);
                let mine: Vec<String> = mine.collect();
                let known = match (&source.why, mine.is_empty()) {
                    (Some(why), _) => why.clone(),
                    (None, true) => "no variable of the source stays in the memory".to_owned(),
                    (None, false) => format!("the variables of the source: {}", mine.join(", ")),
                };
                return Err(format!("nothing is called `{name}`. {known}"));
            }
        }
    }
    Ok(named)
}

/// The name of a variable, with the function it is in.
fn full(variable: &debug::Variable) -> String {
    match &variable.of {
        Some(of) => format!("{of}::{}", variable.name),
        None => variable.name.clone(),
    }
}

/// How long goes by until the program stops, for `ms` at most. Answers
/// whether it did.
fn wait(sim: &mut Sim, ms: u64, until: Instant) -> bool {
    let end = sim.seconds() + Span::from_ms(ms).as_secs_f64();
    while sim.running && sim.error.is_none() && sim.seconds() < end && Instant::now() < until {
        sim.run_for(Span::from_ms(1));
    }
    !sim.running
}

/// Does what a step asks, and tells it.
pub(super) fn look(
    sim: &mut Sim,
    source: &Source,
    look: &Look,
    until: Instant,
    watch: &mut Watch,
) -> String {
    // What is watched is told of the way there, as of any stretch.
    let from = sim.built.bench.now().as_ps();
    Watch::begin(sim);
    // What the board says on the way is told with it.
    sim.heard.typed("");
    let mut told = String::new();
    match look {
        Look::Read(names) => {
            let _ = writeln!(told, "At {:.6} s, {}:", sim.seconds(), here(sim, source).0);
            for name in names {
                told += &read(sim, name);
            }
            return told;
        }
        Look::Until(to, times, ms) => {
            let mut came = 0;
            let start = sim.seconds();
            while came < *times {
                let gone = (sim.seconds() - start) * 1e3;
                // Less than the two minutes a call runs.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let left = ms.saturating_sub(gone as u64);
                sim.run_to(&to.stops);
                if left == 0 || !wait(sim, left, until) {
                    break;
                }
                came += 1;
            }
            sim.run_to(&[]);
            let (place, text) = here(sim, source);
            let seconds = sim.seconds();
            if came == *times {
                let _ = writeln!(told, "At {seconds:.6} s, stopped at {}: {place}", to.what);
            } else if sim.error.is_none() {
                let how = if came == 0 {
                    "NOT REACHED".to_owned()
                } else {
                    format!("REACHED {came} of {times} times")
                };
                let late = if Instant::now() >= until {
                    ", which is all a call had time to simulate: with \"continue\": true another \
                     goes on from here"
                } else {
                    ""
                };
                let _ = writeln!(
                    told,
                    "{how}: {}, in {:.0} ms{late}. At {seconds:.6} s it is {place}",
                    to.what,
                    (seconds - start) * 1e3
                );
            }
            told += &text;
        }
        Look::Step(by, times, ms) => {
            for _ in 0..*times {
                match by {
                    By::Line => sim.step_line(false),
                    By::Into => sim.step_line(true),
                    By::Out if sim.can_step_out() => sim.step_out(),
                    By::Out => {
                        told += "There is nothing to go out of: nothing the source has called \
                                 this function\n";
                        break;
                    }
                    By::Instruction => sim.step_instruction(),
                }
                let is_there = wait(sim, *ms, until);
                if sim.error.is_some() {
                    break;
                }
                let (place, text) = here(sim, source);
                if is_there {
                    let _ = writeln!(told, "At {:.6} s, {place}", sim.seconds());
                    told += &text;
                } else {
                    let _ = writeln!(
                        told,
                        "NOT OVER: the step went on for {ms} ms and is still {place}. Give it \
                         more `ms`"
                    );
                    break;
                }
            }
            sim.run_to(&[]);
        }
    }
    let (said, _) = super::run::said(sim);
    if !said.trim().is_empty() {
        let said = Value::from(said.trim_start_matches('\n'));
        let _ = writeln!(told, "  serial said: {said}");
    }
    if sim.built.bench.now().as_ps() > from {
        told += &watch.tell(sim, from);
    }
    told
}

/// Where the program is, and the text of that line under it.
pub(super) fn here(sim: &Sim, source: &Source) -> (String, String) {
    let Some(avr) = sim.chip() else {
        return (String::new(), String::new());
    };
    let pc = avr.program_counter();
    let asleep = if avr.is_asleep() { ", asleep" } else { "" };
    let next = format!("next is {pc:#06x} {}", avr.instruction(pc).0);
    let Some(map) = sim.debug.map.as_deref() else {
        return (format!("{next}{asleep}"), String::new());
    };
    let levels = debug::levels(map, avr);
    let named = |level: &debug::Level| {
        let name = level.function.as_deref().unwrap_or("?");
        match level.line {
            Some(line) => format!("line {line} in {name}()"),
            // What goes before `main`, and between an interrupt and nothing.
            None if name.starts_with("__") => "in what the compiler adds".to_owned(),
            None => format!("{name}()"),
        }
    };
    let mut place = levels.first().map(named).unwrap_or_default();
    for level in levels.iter().skip(1).take(6) {
        let _ = write!(place, ", called from {}", named(level));
    }
    let line = levels.iter().find_map(|level| level.line);
    if levels.first().is_none_or(|level| level.line.is_none()) {
        let _ = write!(place, "; {next}");
    }
    let text = line.and_then(|line| {
        let n = usize::try_from(line).ok()?.checked_sub(1)?;
        Some(format!(
            "  {line}: {}\n",
            source.text.lines().nth(n)?.trim()
        ))
    });
    (place + asleep, text.unwrap_or_default())
}

/// One thing that is read, on a line or a few.
pub(super) fn read(sim: &Sim, name: &str) -> String {
    let Some(avr) = sim.chip() else {
        return String::new();
    };
    let map = sim.debug.map.as_deref();
    match name {
        "variables" => return variables(sim, avr),
        "registers" => return registers(avr),
        "stack" => return stack(sim, avr),
        "pins" => return pins(sim, avr),
        "timers" => return timers(sim, avr),
        "peripherals" => return peripherals(sim, avr),
        "program" => return program(sim, avr),
        _ => {}
    }
    match Reading::of(name, avr, map) {
        Ok(reading) if reading.value.contains('\n') => {
            let value = reading.value.replace('\n', "\n    ");
            format!("  {name}:\n    {value}\n")
        }
        Ok(reading) => {
            let kind = reading.kind.map(|kind| format!(" ({kind})"));
            format!("  {name} = {}{}\n", reading.value, kind.unwrap_or_default())
        }
        Err(_) => format!("  {name} is not there\n"),
    }
}

fn variables(sim: &Sim, avr: &AnyAvr) -> String {
    let mut told = String::new();
    let Some(map) = sim.debug.map.as_deref() else {
        return "  no variables are known without the source\n".to_owned();
    };
    for variable in map.variables.iter().filter(|v| v.mine) {
        let place = match variable.space {
            Space::Ram(at) => format!(" at {at:#06x}"),
            Space::Flash(at) => format!(" at {at:#06x} of the flash"),
            Space::Eeprom(at) => format!(" at {at:#06x} of the EEPROM"),
            Space::Constant(_) => ", a constant".to_owned(),
        };
        let _ = writeln!(
            told,
            "  {} = {} ({}{place})",
            full(variable),
            variable.value(avr),
            variable.kind.name()
        );
    }
    if !map.gone.is_empty() {
        let _ = writeln!(
            told,
            "  only in registers, or left out: {}",
            map.gone.join(", ")
        );
    }
    if told.is_empty() {
        told += "  the source has none that stays in the memory\n";
    }
    told
}

fn registers(avr: &AnyAvr) -> String {
    let data = |at| Held::data(avr, at).unwrap_or(0);
    let mut told = format!(
        "  PC {:#06x}, SP {:#06x}, SREG {} (ITHSVNZC), {} cycles since power-on\n",
        avr.program_counter(),
        avr.stack_pointer(),
        debug::flags(data(0x5f)),
        avr.cycles()
    );
    for from in (0..32_u16).step_by(8) {
        let row: Vec<String> = (from..from + 8)
            .map(|n| format!("{:02x}", data(n)))
            .collect();
        let name = format!("r{from}-r{}", from + 7);
        let _ = writeln!(told, "  {name:<8} {}", row.join(" "));
    }
    let _ = writeln!(
        told,
        "  X {:#06x}, Y {:#06x}, Z {:#06x}",
        avr.word(26),
        avr.word(28),
        avr.word(30)
    );
    told
}

fn stack(sim: &Sim, avr: &AnyAvr) -> String {
    let (now, most) = (
        chip::stack(avr.model(), avr.stack_pointer()),
        chip::stack(avr.model(), avr.deepest_stack()),
    );
    let mut told = format!("  the stack holds {now} bytes, and {most} at most since power-on");
    if let Some(map) = sim.debug.map.as_deref() {
        let end = map.variables_end;
        let first = avr.model().ram().start;
        let taken = end.saturating_sub(first);
        // Down to the first byte of the variables, the program is broken.
        if avr.deepest_stack() < end {
            let _ = write!(
                told,
                "; IT WENT INTO THE VARIABLES, which take the {taken} bytes from {first:#06x}: the RAM \
                 is over"
            );
        } else {
            let _ = write!(
                told,
                "; the variables take {taken}, and {} bytes between the two were never the \
                 stack's",
                avr.deepest_stack() - end
            );
        }
    }
    told.push('\n');
    let deep = avr.stack_pointer().saturating_add(1);
    let bytes = (deep..avr.model().ram().end).take(32);
    let bytes: Vec<(u32, u8)> = bytes
        .filter_map(|at| Some((at.into(), Held::data(avr, at)?)))
        .collect();
    if !bytes.is_empty() {
        let listing = debug::listing(&bytes).replace('\n', "\n    ");
        let _ = writeln!(told, "    {listing}");
    }
    told
}

fn pins(sim: &Sim, avr: &AnyAvr) -> String {
    let mut told = String::new();
    let (mut out, mut pulled, mut plain) = (Vec::new(), Vec::new(), Vec::new());
    let board = sim.opened.project.board;
    let ports = chip::ports(board);
    // In the order of the board: `D0` first.
    for (name, at) in board.pins() {
        let place = avr.model().place(*at);
        let port = place.and_then(|(letter, _)| ports.iter().find(|one| one.letter == letter));
        if let Some(((_, bit), port)) = place.zip(port) {
            let [pin, ddr, port] = port.read(avr);
            let is = |register: u8| register >> bit & 1 != 0;
            let level = if is(pin) { "high" } else { "low" };
            match (is(ddr), is(port)) {
                // What it drives, and what is really there when it is not that.
                (true, high) if high == is(pin) => out.push(format!("{name} {level}")),
                (true, high) => {
                    let wants = if high { "high" } else { "low" };
                    out.push(format!("{name} {wants} but it reads {level}"));
                }
                (false, true) => pulled.push(format!("{name} reads {level}")),
                (false, false) => plain.push(format!("{name} reads {level}")),
            }
        }
    }
    for (what, which) in [
        ("outputs", out),
        ("inputs with their pull-up", pulled),
        ("inputs", plain),
    ] {
        if !which.is_empty() {
            let _ = writeln!(told, "  {what}: {}", which.join(", "));
        }
    }
    for its in &ports {
        let letter = its.letter;
        let [pin, ddr, port] = its.read(avr);
        let _ = writeln!(
            told,
            "  DDR{letter} {ddr:#04x}, PORT{letter} {port:#04x}, PIN{letter} {pin:#04x}"
        );
    }
    told
}

fn timers(sim: &Sim, avr: &AnyAvr) -> String {
    let mut told = String::new();
    for (n, look) in avr.timers().iter().enumerate() {
        let number = look.number;
        let wave = match look.wave {
            Wave::Normal => "counts and wraps",
            Wave::Ctc => "CTC",
            Wave::FastPwm => "fast PWM",
            Wave::PhasePwm => "phase-correct PWM",
        };
        let by = match look.counts {
            Counts::Nothing => {
                let _ = writeln!(
                    told,
                    "  timer {number}: stopped, TCNT{number} {}",
                    look.count
                );
                continue;
            }
            Counts::Cycles(by) => format!("clk/{by}"),
            Counts::Edges { rising: true } => "by rising edges of its pin".to_owned(),
            Counts::Edges { rising: false } => "by falling edges of its pin".to_owned(),
        };
        let _ = write!(
            told,
            "  timer {number}: {wave}, {by}, TCNT{number} {} of 0-{}",
            look.count, look.top
        );
        if let Some(rounds) = look.rounds {
            let _ = write!(told, ", around {rounds:.2} times a second");
        }
        let pins = avr.model().outputs(n);
        for (name, (made, pin)) in ['A', 'B', 'C']
            .into_iter()
            .zip(look.outputs.iter().zip(pins))
        {
            let pin = chip::number(sim.opened.project.board, pin);
            let _ = write!(told, "; OCR{number}{name} {}", made.compare);
            if let Some((hertz, duty)) = made.pulses {
                let _ = write!(
                    told,
                    ", {} at {:.1}% on D{pin}",
                    quantity(hertz, "Hz"),
                    duty * 100.0
                );
            }
        }
        let interrupts: Vec<&str> = [
            (1, "overflow"),
            (2, "match A"),
            (4, "match B"),
            (8, "match C"),
            (32, "capture"),
        ]
        .into_iter()
        .filter(|(bit, _)| look.interrupts & bit != 0)
        .map(|(_, name)| name)
        .collect();
        if !interrupts.is_empty() {
            let _ = write!(told, "; interrupts on {}", interrupts.join(", "));
        }
        told.push('\n');
    }
    told
}

fn peripherals(sim: &Sim, avr: &AnyAvr) -> String {
    let look = avr.converter();
    let mut told = if look.on {
        format!(
            "  converter: on{}, reads {} against {}, clk/{}, last result {}\n",
            if look.busy { ", measuring" } else { "" },
            chip::input(look.input),
            chip::reference(look.reference),
            look.divider,
            look.value
        )
    } else {
        "  converter: off\n".to_owned()
    };
    let framing = sim.built.serial.framing();
    let on = |is_on| if is_on { "on" } else { "off" };
    if framing.sends || framing.listens {
        let _ = writeln!(
            told,
            "  serial port: {}, sending {}, receiving {}",
            monitor::setting(&framing),
            on(framing.sends),
            on(framing.listens)
        );
    } else {
        told += "  serial port: off\n";
    }
    let interrupts = Held::data(avr, 0x5f).unwrap_or(0) & 0x80 != 0;
    let interrupts = if interrupts { "on (sei)" } else { "off (cli)" };
    let _ = writeln!(told, "  interrupts: {interrupts}");
    told
}

fn program(sim: &Sim, avr: &AnyAvr) -> String {
    let mut told = String::new();
    // After its end there is nothing, unless it went there.
    let size = u32::try_from(sim.opened.program.len() * 2).unwrap_or(u32::MAX);
    let end = if avr.program_counter() < size {
        size
    } else {
        avr.model().flash()
    };
    let mut at = avr.program_counter();
    for _ in 0..12 {
        let (text, size) = avr.instruction(at);
        let _ = writeln!(told, "  {at:#06x} {text}");
        at += u32::from(size);
        if at >= end {
            break;
        }
    }
    told
}
