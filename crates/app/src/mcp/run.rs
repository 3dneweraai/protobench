//! Running a project with nobody at the window: what to do, step by step, and
//! what was seen.

use protobench_contracts::Span;
use protobench_project::{Kind, Part, Project, Terminal, build};
use serde_json::{Map, Value, json};
use std::fmt::Write as _;

use super::circuit::{kind_of, settings, tag};
use crate::{
    sim::{Danger, Sim},
    text::quantity,
};

/// The most a call runs, in simulated milliseconds: it takes a tenth of that
/// to do, and somebody is waiting.
const MOST: u64 = 120_000;
/// How often what could go wrong is looked for, in milliseconds.
const LOOK: u64 = 100;
/// Below this, in milliamperes, nothing is going through.
const STILL: f32 = 0.01;

/// Does each step and tells what happened in each stretch of time.
pub(crate) fn run(sim: &mut Sim, steps: &[Value]) -> Result<String, String> {
    let wrong = "a step is {\"ms\": 500}, {\"press\": \"S1\"}, {\"release\": \"S1\"}, \
                 {\"set\": \"R1\", \"turn\": 0.8} or {\"type\": \"a line\"}";
    let mut told = String::new();
    let mut left = MOST;
    for step in steps {
        let Value::Object(step) = step else {
            return Err(wrong.to_owned());
        };
        let named = |key: &str| step.get(key).and_then(Value::as_str);
        if let Some(ms) = step.get("ms") {
            let ms = ms
                .as_u64()
                .filter(|ms| *ms > 0)
                .ok_or("`ms` is a whole number above 0")?;
            if ms > left {
                return Err(format!(
                    "a call runs {MOST} ms at most: run the rest in another"
                ));
            }
            left -= ms;
            told += &stretch(sim, ms);
        } else if let Some(id) = named("press").or_else(|| named("release")) {
            let part = find(&sim.opened.project, id)?;
            if !sim.is_button(part) {
                return Err(format!(
                    "{id} is no button: a `set` step changes other parts"
                ));
            }
            sim.press(part, step.contains_key("press"));
        } else if let Some(id) = named("set") {
            let part = find(&sim.opened.project, id)?;
            let kind = changed(&sim.opened.project, part, step)?;
            sim.set(part, kind);
        } else if let Some(line) = named("type") {
            sim.type_line(line);
        } else {
            return Err(wrong.to_owned());
        }
        if let Some(error) = &sim.error {
            let _ = writeln!(told, "STOPPED at {:.3} s: {error}", sim.seconds());
            break;
        }
    }
    Ok(told)
}

fn find(project: &Project, id: &str) -> Result<usize, String> {
    let found = project.parts.iter().position(|part| part.id == id);
    found.ok_or_else(|| format!("there is no part called {id}"))
}

/// A part with some of its settings changed, when the circuit still makes
/// sense with it.
fn changed(project: &Project, part: usize, step: &Map<String, Value>) -> Result<Kind, String> {
    let made = &project.parts[part];
    let mut whole = settings(made.kind);
    for (key, value) in step.iter().filter(|(key, _)| *key != "set") {
        if !whole.contains_key(key) {
            let all: Vec<&String> = whole.keys().collect();
            return Err(format!(
                "{} has no setting called {key}: it has {all:?}",
                made.id
            ));
        }
        whole.insert(key.clone(), value.clone());
    }
    whole.insert("kind".to_owned(), json!(tag(made.kind)));
    let kind = kind_of(&whole).map_err(|e| format!("{}: {e}", made.id))?;
    let mut with = project.clone();
    with.parts[part].kind = kind;
    build(&with, &[0xCFFF]).map_err(|e| e.to_string())?;
    Ok(kind)
}

/// Runs for a while and tells what each part did in it.
fn stretch(sim: &mut Sim, ms: u64) -> String {
    let parts = sim.opened.project.parts.len();
    let count = |sim: &Sim, part| (sim.built.branch_charges(part), sim.built.volt_seconds(part));
    let before: Vec<_> = (0..parts).map(|part| count(sim, part)).collect();
    let from = sim.seconds();
    let heard = sim.heard.said();
    let mut samples: Vec<Vec<f32>> = vec![Vec::new(); parts];
    let mut dangers: Vec<String> = Vec::new();
    let mut left = ms;
    while left > 0 && sim.error.is_none() {
        let now = left.min(LOOK);
        left -= now;
        let start = sim.seconds();
        sim.run_for(Span::from_ms(now));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let done = ((sim.seconds() - start) * 1e3).round() as usize;
        for (trace, kept) in sim.traces.iter().zip(&mut samples) {
            kept.extend(trace.iter().skip(trace.len().saturating_sub(done)));
        }
        if let Some(danger) = sim.danger().map(|danger| warning(sim, danger))
            && !dangers.contains(&danger)
        {
            dangers.push(danger);
        }
    }
    let seconds = sim.seconds() - from;
    let mut told = format!(
        "At {:.3} s, after {:.0} ms:\n",
        sim.seconds(),
        seconds * 1e3
    );
    if seconds <= 0.0 {
        return told;
    }
    for (part, made) in sim.opened.project.parts.iter().enumerate() {
        let after = count(sim, part);
        let now = sim.built.currents(part);
        let counted = before[part].0.iter().zip(&after.0);
        // What nobody counts, the base of a transistor, is as it is now.
        let amps: Vec<f64> = counted
            .zip(now.iter().chain(std::iter::repeat(&0.0)))
            .map(|((before, after), now)| match (before, after) {
                (Some(before), Some(after)) => (after - before) / seconds,
                _ => *now,
            })
            .collect();
        let volts = (after.1 - before[part].1) / seconds;
        let _ = writeln!(
            told,
            "  {}",
            seen(sim, part, made, &amps, volts, &samples[part])
        );
        if let Some(screen) = sim.built.screen(part) {
            let lit = if screen.is_lit() { "lit" } else { "dark" };
            let [first, second] = screen.lines();
            let _ = writeln!(told, "    it shows, {lit}: |{first}| |{second}|");
        }
    }
    // What the board said meanwhile, without what it had said before.
    let said = sim.heard.said();
    let said = said.strip_prefix(&heard).unwrap_or(&said);
    if !said.trim().is_empty() {
        let said = Value::from(said.trim_start_matches('\n'));
        let _ = writeln!(told, "  serial said: {said}");
    }
    let pins = pins(sim);
    if !pins.is_empty() {
        let _ = writeln!(told, "  pins now: {}", pins.join(", "));
    }
    for danger in dangers {
        let _ = writeln!(told, "  DANGER: {danger}");
    }
    told
}

/// A line about a part: what it is set to, what went through it, what it did.
fn seen(sim: &Sim, part: usize, made: &Part, amps: &[f64], volts: f64, samples: &[f32]) -> String {
    let kind = made.kind;
    let set: Vec<String> = settings(kind)
        .iter()
        .map(|(key, value)| {
            format!(
                " {key}={}",
                value.as_str().map_or(value.to_string(), str::to_owned)
            )
        })
        .collect();
    let mut line = format!("{} {}{}: ", made.id, tag(kind), set.concat());
    let amp = |n: usize| quantity(amps.get(n).copied().unwrap_or(0.0), "A");
    let moves = sim.built.moves(part);
    let lights = kind.lights();
    let more = match kind {
        Kind::RgbLed => format!("R {}, G {}, B {}", amp(0), amp(1), amp(2)),
        Kind::SevenSegment => {
            let lit = "ABCDEFG."
                .chars()
                .zip(amps)
                .filter(|(_, amps)| **amps > 3e-4);
            let lit: String = lit.map(|(segment, _)| segment).collect();
            format!(
                "segments lit: {}",
                if lit.is_empty() { "none" } else { &lit }
            )
        }
        Kind::Transistor => format!(
            "collector {}, base {}, {}",
            amp(0),
            amp(1),
            quantity(volts, "V")
        ),
        _ => {
            let all: f64 = amps.iter().take(lights.max(1)).sum();
            let (all, volts) = crate::explain::metered(kind, all, volts);
            format!("{}, {}", quantity(all, "A"), quantity(volts, "V"))
        }
    };
    line += &more;
    let more = match kind {
        Kind::Button if sim.is_held(part) => ", held".to_owned(),
        Kind::Button => ", not held".to_owned(),
        Kind::Servo => format!(", at {:.0}°", moves.angle),
        Kind::Motor => format!(", turning at {:.0}% of its speed", moves.speed() * 100.0),
        Kind::Relay if moves.is_pulled => ", pulled: COM is on NO".to_owned(),
        Kind::Relay => ", not pulled: COM is on NC".to_owned(),
        _ => String::new(),
    };
    line += &more;
    line + &pulse(samples)
}

/// What a current that comes and goes did, from one reading a millisecond.
fn pulse(samples: &[f32]) -> String {
    let peak = samples
        .iter()
        .fold(0.0_f32, |peak, now| peak.max(now.abs()));
    if peak < STILL || samples.is_empty() {
        return String::new();
    }
    let on: Vec<bool> = samples.iter().map(|now| now.abs() > peak / 2.0).collect();
    let came = on.windows(2).filter(|pair| !pair[0] && pair[1]).count();
    let went = on.windows(2).filter(|pair| pair[0] && !pair[1]).count();
    if came + went < 2 {
        return String::new();
    }
    #[allow(clippy::cast_precision_loss)]
    let share = on.iter().filter(|on| **on).count() as f32 / on.len() as f32 * 100.0;
    #[allow(clippy::cast_precision_loss)]
    let rate = came as f32 / (samples.len() as f32 / 1e3);
    let peak = quantity(f64::from(peak) / 1e3, "A");
    if rate > 40.0 {
        // Faster than an eye, or a reading a millisecond, can follow.
        return format!(" — pulsed too fast to see, on about {share:.0}% of the time, peak {peak}");
    }
    format!(" — came on {came} times, on {share:.0}% of the time, peak {peak}")
}

/// The voltage at each pin of the board something is plugged into.
fn pins(sim: &Sim) -> Vec<String> {
    let project = &sim.opened.project;
    let ends = project.wires.iter().flat_map(|wire| [wire.from, wire.to]);
    let legs = project
        .parts
        .iter()
        .flat_map(|part| part.legs.iter().copied());
    let is_pin = |end: &Terminal| matches!(end, Terminal::Digital(_) | Terminal::Analog(_));
    let mut all: Vec<Terminal> = ends.chain(legs).filter(is_pin).collect();
    all.sort_unstable();
    all.dedup();
    let volts = |pin: Terminal| {
        sim.built
            .net(pin)
            .and_then(|net| sim.built.bench.voltage(net))
    };
    let told = |pin: Terminal| match volts(pin) {
        Some(volts) => format!("{pin} {}", quantity(volts.0, "V")),
        None => format!("{pin} floats"),
    };
    all.into_iter().map(told).collect()
}

/// What a real table would not forgive, in words.
fn warning(sim: &Sim, danger: Danger) -> String {
    let id = |part: usize| sim.opened.project.parts[part].id.clone();
    let amps = |amps: f64| quantity(amps, "A");
    match danger {
        Danger::Short => "5V is joined straight to GND: a short circuit".to_owned(),
        Danger::Burns { part, most, limit } => format!(
            "{} took {}, and it burns above {}: give it a resistor, or a larger one",
            id(part),
            amps(most),
            amps(limit)
        ),
        Danger::Pin { pin, most } => format!(
            "pin {pin} gave {}, and a pin of the chip gives 40 mA at most: use a resistor, or \
             a transistor for what takes more",
            amps(most)
        ),
        Danger::Reversed { part } => format!(
            "{} is the wrong way around: the + of an electrolytic capacitor goes to the higher \
             voltage",
            id(part)
        ),
    }
}
