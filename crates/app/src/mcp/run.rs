//! Running a project with nobody at the window: what to do, step by step, and
//! what was seen.

use protobench_contracts::Span;
use protobench_project::{Keys, Kind, Knob, Part, Project, Terminal, build};
use serde_json::{Map, Value, json};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use super::circuit::{kind_of, no_part, no_setting, settings, settings_of, tag, whole_of};
use crate::{
    explain::LOUD,
    sim::{Danger, Sim},
    text::quantity,
};

/// The most a call runs, in simulated milliseconds. A second of a busy
/// circuit can take as long to simulate, so there is also a limit to how
/// long a call takes: whoever calls gives it.
const MOST: u64 = 120_000;
/// How often what could go wrong is looked for, in milliseconds.
const LOOK: u64 = 100;
/// How long each look at a current is, in milliseconds: what went through in
/// it is compared to what there is at its end.
const FINE: u64 = 1;
/// The last milliseconds of a stretch are run as one: what is lit at the end,
/// and how bright the picture shows it, is an average over them.
const LAST: u64 = 20;
/// Below this, in milliamperes, nothing is going through.
const STILL: f32 = 0.01;
/// More comings and goings than this in a second are too fast to see.
const SEEN: f32 = 40.0;

const SHAPE: &str = "a step is {\"ms\": 500}, {\"press\": \"S1\"}, {\"release\": \"S1\"}, \
                     {\"press\": \"KP1\", \"key\": \"5\"}, {\"set\": \"R1\", \"turn\": 0.8} or \
                     {\"type\": \"a line\"}";
/// What a step can do: one of these names it.
const DOES: [&str; 5] = ["ms", "press", "release", "set", "type"];

/// One thing to do, read and found to make sense.
enum Step {
    Wait(u64),
    Hold(usize, bool),
    /// A key of a keypad, held or let go.
    Key(usize, usize, bool),
    Set(usize, Kind),
    Type(String),
}

/// Does each step and tells what happened in each stretch of time. Every step
/// is checked before the first is done. Past `budget`, on the clock of who
/// waits, it stops and says how far it got.
pub(crate) fn run(sim: &mut Sim, steps: &[Value], budget: Duration) -> Result<String, String> {
    let steps = read(sim, steps)?;
    let until = Instant::now() + budget;
    let mut told = String::new();
    for (n, step) in steps.iter().enumerate() {
        match step {
            Step::Wait(ms) => {
                let (said, done) = stretch(sim, *ms, until);
                told += &said;
                if done < *ms && sim.error.is_none() {
                    let waits = steps[n + 1..].iter().filter_map(|step| match step {
                        Step::Wait(ms) => Some(*ms),
                        _ => None,
                    });
                    let left = ms - done + waits.sum::<u64>();
                    let _ = writeln!(
                        told,
                        "STOPPED at {:.3} s: simulating took {} s, the most a call takes. The {left} \
                         ms that were left are for another call: with \"continue\": true it goes on \
                         from here, with the steps that were left, and without it it starts from \
                         power-on again.",
                        sim.seconds(),
                        budget.as_secs()
                    );
                    break;
                }
            }
            Step::Hold(part, down) => sim.press(*part, *down),
            Step::Key(part, key, down) => sim.press_key(*part, *key, *down),
            Step::Set(part, kind) => sim.set(*part, *kind),
            Step::Type(line) => sim.type_line(line),
        }
        if let Some(error) = &sim.error {
            let _ = writeln!(told, "STOPPED at {:.3} s: {error}", sim.seconds());
            break;
        }
    }
    told += &drawn(sim);
    Ok(told)
}

/// What each display of dots shows at the end, drawn: once in a call, for it
/// is long.
fn drawn(sim: &Sim) -> String {
    let mut told = String::new();
    for (part, made) in sim.opened.project.parts.iter().enumerate() {
        let Some(panel) = sim.built.panel(part) else {
            continue;
        };
        let Some([left, top, right, bottom]) = panel.bounds() else {
            continue;
        };
        let _ = writeln!(
            told,
            "{} shows at the end, # for a dot that is lit, from x {left} to {right} and y {top} \
             to {bottom} of its 128 x 64:",
            made.id
        );
        for row in panel.drawn() {
            let _ = writeln!(told, "  |{row}|");
        }
    }
    told
}

/// Every step, checked against the bench as the steps before leave it.
fn read(sim: &Sim, steps: &[Value]) -> Result<Vec<Step>, String> {
    let mut project = sim.opened.project.clone();
    let mut left = MOST;
    let mut all = Vec::new();
    for (n, told) in steps.iter().enumerate() {
        let step = step(sim, &mut project, told, &mut left);
        let wrong = |e| format!("step {} of {}, {told}: {e}", n + 1, steps.len());
        all.push(step.map_err(wrong)?);
    }
    match steps.last() {
        Some(last) if !matches!(all.last(), Some(Step::Wait(_))) => Err(format!(
            "the steps end with {last}, and nothing runs after it to tell what it did: add an \
             `ms` step after it, such as {{\"ms\": 200}}"
        )),
        _ => Ok(all),
    }
}

/// One step, which does one thing.
fn step(sim: &Sim, project: &mut Project, told: &Value, left: &mut u64) -> Result<Step, String> {
    let Value::Object(told) = told else {
        return Err(SHAPE.to_owned());
    };
    let does: Vec<&str> = DOES
        .into_iter()
        .filter(|key| told.contains_key(*key))
        .collect();
    let does = match does[..] {
        [does] => does,
        [] => return Err(SHAPE.to_owned()),
        _ => {
            return Err(format!(
                "a step does one thing, and this one has `{}`: make it {} steps",
                does.join("` and `"),
                does.len()
            ));
        }
    };
    // Only what is set has more to say: the settings.
    let more: Vec<&str> = told
        .keys()
        .map(String::as_str)
        .filter(|key| *key != does)
        .collect();
    // And a key of a keypad is named beside what holds it.
    let names_a_key = matches!(does, "press" | "release") && more == ["key"];
    if does != "set" && !more.is_empty() && !names_a_key {
        return Err(format!(
            "`{does}` goes alone in its step, and this one also has `{}`",
            more.join("`, `")
        ));
    }
    let text = |what: &str| {
        let text = told[does].as_str();
        text.ok_or_else(|| format!("`{does}` is {what}, a text"))
    };
    match does {
        "ms" => {
            let ms = whole_of(&told["ms"]).and_then(|ms| u64::try_from(ms).ok());
            let ms = ms.filter(|ms| *ms > 0);
            let ms = ms.ok_or("`ms` is a whole number above 0")?;
            if ms > *left {
                return Err(format!(
                    "a call runs {MOST} ms at most, all its steps together: another one, with \
                     \"continue\": true, goes on from where it ended"
                ));
            }
            *left -= ms;
            Ok(Step::Wait(ms))
        }
        "press" | "release" => {
            let id = text("the id of a button")?;
            let part = find(project, id)?;
            let named = told.get("key");
            if project.parts[part].kind == Kind::Keypad {
                let key = named.and_then(Value::as_str).and_then(|name| {
                    let mut letters = name.chars();
                    let key = Keys::named(letters.next()?)?;
                    letters.next().is_none().then_some(key)
                });
                let key = key.ok_or_else(|| {
                    let all: String = Keys::NAMES.iter().flat_map(|name| [' ', *name]).collect();
                    format!(
                        "{id} is a keypad: say which key, as {{\"{does}\": \"{id}\", \"key\": \
                         \"5\"}}. Its keys are{all}"
                    )
                })?;
                return Ok(Step::Key(part, key, does == "press"));
            }
            if named.is_some() {
                return Err(format!("{id} has no keys: `key` is for a keypad"));
            }
            if !sim.is_button(part) {
                let made = project.parts[part].kind;
                let set = settings(made);
                let set = match set.iter().next() {
                    None => "nothing on it is set".to_owned(),
                    Some((key, now)) => {
                        // Another than it has, where there are only two.
                        let to = now.as_bool().map_or_else(|| now.clone(), |now| json!(!now));
                        format!(
                            "it is a {}: a `set` step changes its {}, as {{\"set\": \"{id}\", \
                                 \"{key}\": {to}}}",
                            tag(made),
                            settings_of(&set)
                        )
                    }
                };
                return Err(format!("{id} is no button, nor an encoder with one: {set}"));
            }
            Ok(Step::Hold(part, does == "press"))
        }
        "set" => {
            let part = find(project, text("the id of a part")?)?;
            let kind = changed(project, part, told)?;
            project.parts[part].kind = kind;
            Ok(Step::Set(part, kind))
        }
        _ => Ok(Step::Type(text("the line to type")?.to_owned())),
    }
}

fn find(project: &Project, id: &str) -> Result<usize, String> {
    let found = project.parts.iter().position(|part| part.id == id);
    found.ok_or_else(|| no_part(project, id))
}

/// A part with some of its settings changed, when the circuit still makes
/// sense with it.
fn changed(project: &Project, part: usize, step: &Map<String, Value>) -> Result<Kind, String> {
    let made = &project.parts[part];
    // As it is set now, and over that what the step sets.
    let mut whole = settings(made.kind);
    let given: Vec<_> = step.iter().filter(|(key, _)| *key != "set").collect();
    if given.is_empty() {
        return Err(format!(
            "a `set` step says what to set, as {{\"set\": \"R1\", \"turn\": 0.8}}: {} has {}",
            made.id,
            settings_of(&whole)
        ));
    }
    for (key, value) in given {
        if !whole.contains_key(key) {
            return Err(no_setting(&made.id, key, &whole));
        }
        whole.insert(key.clone(), value.clone());
    }
    whole.insert("kind".to_owned(), json!(tag(made.kind)));
    let kind = kind_of(&made.id, &whole)?;
    let mut with = project.clone();
    with.parts[part].kind = kind;
    build(&with, &[0xCFFF]).map_err(|e| e.to_string())?;
    Ok(kind)
}

/// The current of something over a short while, in milliamperes.
#[derive(Clone, Copy)]
pub(super) struct Window {
    /// How long it was, in milliseconds.
    pub(super) ms: u64,
    /// The average of all that went through in it, however short each pulse.
    pub(super) mean: f32,
    /// What there was at its end.
    pub(super) end: f32,
}

/// The charge that made the current of each part up to now, and that of the
/// board's own LED last. `None` where not all of it is counted.
fn charges(sim: &Sim) -> Vec<Option<f64>> {
    let parts = sim.opened.project.parts.iter().enumerate();
    let mut all: Vec<Option<f64>> = parts
        .map(|(part, made)| {
            let ways = sim.built.branch_charges(part);
            ways.iter().take(made.kind.taking()).copied().sum()
        })
        .collect();
    let led = sim.built.bench.usage(sim.built.board_led);
    all.push(led.map(|usage| usage.charge.0));
    all
}

/// The current of each now, in the same order. `None` for what stores
/// charge: between two capacitors side by side, what the solver has at an
/// instant swings around what goes through them, so only that is taken.
fn currents(sim: &Sim) -> Vec<Option<f64>> {
    let parts = sim.opened.project.parts.iter().enumerate();
    let stores = |kind| matches!(kind, Kind::Capacitor { .. } | Kind::Electrolytic { .. });
    let now = |(part, made): (usize, &Part)| (!stores(made.kind)).then(|| sim.built.current(part));
    let mut all: Vec<Option<f64>> = parts.map(now).collect();
    let led = sim.built.bench.part_current(sim.built.board_led);
    all.push(Some(led.map_or(0.0, |amps| amps.0)));
    all
}

/// What went through each branch of each part up to now, the voltage across
/// each added up, and when.
struct Count {
    parts: Vec<(Vec<Option<f64>>, f64)>,
    at: f64,
}

impl Count {
    fn now(sim: &Sim) -> Self {
        let parts = 0..sim.opened.project.parts.len();
        let count = |part| (sim.built.branch_charges(part), sim.built.volt_seconds(part));
        Self {
            parts: parts.map(count).collect(),
            at: sim.seconds(),
        }
    }

    /// The average current of each branch of a part since `before`, and the
    /// average voltage across it.
    fn since(&self, before: &Self, sim: &Sim, part: usize) -> (Vec<f64>, f64) {
        let seconds = (self.at - before.at).max(1e-12);
        let (was, now) = (&before.parts[part], &self.parts[part]);
        let instant = sim.built.currents(part);
        // What nobody counts, the base of a transistor, is as it is now.
        let amps = was
            .0
            .iter()
            .zip(&now.0)
            .zip(instant.iter().chain(std::iter::repeat(&0.0)));
        let amps = amps.map(|((was, now), instant)| match (was, now) {
            (Some(was), Some(now)) => (now - was) / seconds,
            _ => *instant,
        });
        (amps.collect(), (now.1 - was.1) / seconds)
    }
}

/// Runs for a while and tells what each part did in it, and how many of the
/// milliseconds asked for were run: fewer when time ran out at `until`.
fn stretch(sim: &mut Sim, ms: u64, until: Instant) -> (String, u64) {
    let parts = sim.opened.project.parts.len();
    let before = Count::now(sim);
    // What the board says from here on comes after this line, which is typed
    // to nobody: it tells what is new, also when older lines are let go of.
    sim.heard.typed("");
    let mut windows: Vec<Vec<Window>> = vec![Vec::new(); parts + 1];
    let mut charge = charges(sim);
    let mut dangers: Vec<Danger> = Vec::new();
    let last = (ms / 2).clamp(1, LAST);
    let mut end = Count::now(sim);
    let (mut asked, mut done) = (ms, 0);
    while done < asked && sim.error.is_none() {
        let is_last = asked - done <= last;
        let now = if is_last { asked - done } else { FINE };
        if is_last {
            end = Count::now(sim);
        }
        let start = sim.seconds();
        sim.run_for(Span::from_ms(now));
        done += now;
        let seconds = sim.seconds() - start;
        if seconds > 0.0 {
            let after = charges(sim);
            let ends = currents(sim);
            for (n, kept) in windows.iter_mut().enumerate() {
                // What is not all counted is taken as it is at the end, and
                // what is not to be read at the end as what went through.
                let mean = match (charge[n], after[n]) {
                    (Some(before), Some(after)) => Some((after - before) / seconds),
                    _ => None,
                };
                let mean = mean.or(ends[n]).unwrap_or(0.0);
                #[allow(clippy::cast_possible_truncation)]
                kept.push(Window {
                    ms: now,
                    mean: (mean * 1e3) as f32,
                    end: (ends[n].unwrap_or(mean) * 1e3) as f32,
                });
            }
            charge = after;
        }
        if (done.is_multiple_of(LOOK) || done >= asked)
            && let Some(danger) = sim.danger()
        {
            worst(&mut dangers, danger);
        }
        if asked - done > last && Instant::now() >= until {
            // Out of time: it ends as any stretch does, and goes no further.
            asked = done + last;
        }
    }
    let after = Count::now(sim);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let ran = ((after.at - before.at) * 1e3).round() as u64;
    let of = if ran < ms {
        format!(" of the {ms} asked for")
    } else {
        String::new()
    };
    let mut told = format!("At {:.3} s, after {ran} ms{of}:\n", after.at);
    if after.at <= before.at {
        return (told, ran);
    }
    for (part, made) in sim.opened.project.parts.iter().enumerate() {
        let (amps, volts) = after.since(&before, sim, part);
        let counted = Counted {
            amps: &amps,
            last: &after.since(&end, sim, part).0,
            volts,
            windows: &windows[part],
        };
        let _ = writeln!(told, "  {}", seen(sim, part, made, &counted));
        if let Some(screen) = sim.built.screen(part) {
            let lit = if screen.is_lit() { "lit" } else { "dark" };
            let [first, second] = screen.lines();
            let _ = writeln!(told, "    it shows, {lit}: |{first}| |{second}|");
        }
    }
    // The LED of the board has no part to be told with: only when it was on.
    let led = &windows[parts];
    if led
        .iter()
        .any(|window| window.mean.abs().max(window.end.abs()) >= STILL)
    {
        #[allow(clippy::cast_precision_loss)]
        let mean = led.iter().map(|w| f64::from(w.mean.abs()) * w.ms as f64);
        #[allow(clippy::cast_precision_loss)]
        let mean = mean.sum::<f64>() / led.iter().map(|w| w.ms).sum::<u64>().max(1) as f64;
        let is_on = led.last().is_some_and(|window| window.mean.abs() >= STILL);
        let _ = writeln!(
            told,
            "  the board's own LED, on D13: {}, {} at the end{}",
            quantity(mean / 1e3, "A"),
            if is_on { "on" } else { "off" },
            pulse(led)
        );
    }
    let (said, is_whole) = said(sim);
    if !said.trim().is_empty() {
        let said = Value::from(said.trim_start_matches('\n'));
        let lost = if is_whole {
            ""
        } else {
            " (more than is kept: its start is lost)"
        };
        let _ = writeln!(told, "  serial said{lost}: {said}");
    }
    let pins = pins(sim);
    if !pins.is_empty() {
        let _ = writeln!(told, "  pins now: {}", pins.join(", "));
    }
    for danger in dangers {
        let _ = writeln!(told, "  DANGER: {}", warning(sim, danger));
    }
    (told, ran)
}

/// What the board said since the last line typed here, which is the one a
/// stretch starts with; and whether that line is still kept, with all that
/// came after it.
pub(super) fn said(sim: &Sim) -> (String, bool) {
    let lines: Vec<(&str, bool)> = sim.heard.lines().collect();
    let Some(mark) = lines.iter().rposition(|(_, typed)| *typed) else {
        // So much came that the line is gone: all that is kept is new.
        return (sim.heard.said(), false);
    };
    let new: Vec<&str> = lines[mark + 1..].iter().map(|(line, _)| *line).collect();
    (new.join("\n"), true)
}

/// Keeps one danger for each pin and each part: the worst there was.
fn worst(dangers: &mut Vec<Danger>, danger: Danger) {
    let most = |danger: &Danger| match danger {
        Danger::Burns { most, .. } | Danger::Pin { most, .. } => *most,
        Danger::Short | Danger::Reversed { .. } => 0.0,
    };
    let is_same = |known: &Danger| match (known, &danger) {
        (Danger::Short, Danger::Short) => true,
        (Danger::Burns { part: a, .. }, Danger::Burns { part: b, .. })
        | (Danger::Reversed { part: a }, Danger::Reversed { part: b }) => a == b,
        (Danger::Pin { pin: a, .. }, Danger::Pin { pin: b, .. }) => a == b,
        _ => false,
    };
    match dangers.iter_mut().find(|known| is_same(known)) {
        Some(known) if most(&danger) > most(known) => *known = danger,
        Some(_) => {}
        None => dangers.push(danger),
    }
}

/// What was counted of a part in a stretch.
struct Counted<'a> {
    /// The average current of each of its branches, in amperes.
    amps: &'a [f64],
    /// The same over the last milliseconds: how it ends up.
    last: &'a [f64],
    /// The average voltage across it.
    volts: f64,
    /// Its current, one short while after another.
    windows: &'a [Window],
}

/// A line about a part: what it is set to, what went through it, what it did.
fn seen(sim: &Sim, part: usize, made: &Part, counted: &Counted) -> String {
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
    let amps = counted.amps;
    let amp = |n: usize| quantity(amps.get(n).copied().unwrap_or(0.0), "A");
    let moves = sim.built.moves(part);
    let all: f64 = amps.iter().take(kind.lights().max(1)).sum();
    let more = match kind {
        Kind::RgbLed => format!("R {}, G {}, B {}", amp(0), amp(1), amp(2)),
        Kind::SevenSegment => {
            // As it ends up: a digit that changed is not all it ever showed.
            let lit = "ABCDEFG."
                .chars()
                .zip(counted.last)
                .filter(|(_, amps)| **amps > 3e-4);
            let lit: String = lit.map(|(segment, _)| segment).collect();
            format!(
                "segments lit at the end: {}",
                if lit.is_empty() { "none" } else { &lit }
            )
        }
        Kind::Transistor => format!(
            "collector {}, base {}, {}",
            amp(0),
            amp(1),
            quantity(counted.volts, "V")
        ),
        _ => {
            let (all, volts) = crate::explain::metered(kind, all, counted.volts);
            format!("{}, {}", quantity(all, "A"), quantity(volts, "V"))
        }
    };
    line += &more;
    let more = match kind {
        Kind::Button if sim.is_held(part) => ", held".to_owned(),
        Kind::Button => ", not held".to_owned(),
        Kind::Encoder { position } => turned(sim, part, position),
        Kind::Keypad => keyed(sim, part),
        Kind::Servo => format!(", at {:.0}°", moves.angle),
        Kind::Motor => format!(", turning at {:.0}% of its speed", moves.speed() * 100.0),
        Kind::Relay if moves.is_pulled => ", pulled: COM is on NO".to_owned(),
        Kind::Relay => ", not pulled: COM is on NC".to_owned(),
        Kind::Led { .. } if counted.volts < -1.0 && all.abs() < 1e-5 => {
            ", the wrong way around: its - is on the higher voltage, and nothing goes through it"
                .to_owned()
        }
        Kind::Buzzer => sound(counted.windows),
        Kind::PassiveBuzzer => match sim.voice(part) {
            Some(voice) => format!(", sounding at {:.0} Hz", voice.hertz),
            None => ", silent: it sounds while its voltage goes up and down".to_owned(),
        },
        Kind::ShiftRegister => shifted(sim, made),
        Kind::Oled => shining(sim, part),
        Kind::Ws2812 => colored(sim, part),
        Kind::Dht11 { .. } | Kind::Dht22 { .. } => answered(sim, part),
        _ => String::new(),
    };
    line += &more;
    line + &pulse(counted.windows)
}

/// What each light of a strip shows, and what reached it that was no bit.
fn colored(sim: &Sim, part: usize) -> String {
    let Some(pixels) = sim.built.pixels(part) else {
        return String::new();
    };
    let mut told = if pixels.shows() == 0 {
        ", dark: it was never told to show".to_owned()
    } else {
        let colors = pixels
            .colors()
            .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"));
        format!(
            ", showing {} from its first light, told to show {} times",
            colors.join(" "),
            pixels.shows()
        )
    };
    if let Some(high) = pixels.stray() {
        #[allow(clippy::cast_precision_loss)]
        let us = high.as_ps() as f64 / 1e6;
        let long = if us < 1e3 {
            format!("{us:.2} µs")
        } else {
            format!("{:.1} ms", us / 1e3)
        };
        let many = match pixels.strays() {
            1 => "1 pulse was".to_owned(),
            many => format!("{many} pulses were"),
        };
        let _ = write!(
            told,
            "; {many} neither a 0, high for 0.25 to 0.55 µs, nor a 1, high for 0.65 to 0.95 \
             µs: the last was high for {long}, and a short one counts as 0 and a long one as 1"
        );
    }
    told
}

/// The keys of a keypad that are held, and what a program that scans it
/// reads when that is more.
fn keyed(sim: &Sim, part: usize) -> String {
    let keys = sim.built.keys(part).unwrap_or_default();
    let names = |keys: Keys| {
        let all: Vec<String> = keys.held().map(|k| Keys::NAMES[k].to_string()).collect();
        all.join(" ")
    };
    if keys == Keys::default() {
        return ", no key held".to_owned();
    }
    let mut told = format!(", holding {}", names(keys));
    if keys.read() != keys {
        let _ = write!(
            told,
            ": a scan reads {}, for keys at three corners of a rectangle join the fourth's \
             row to its column",
            names(keys.read())
        );
    }
    told
}

/// Where the knob of an encoder is, whether a hand is still turning it, and
/// whether its button is held.
fn turned(sim: &Sim, part: usize, position: i32) -> String {
    let knob = sim.built.knob(part);
    let at = knob.map_or(i64::from(position), Knob::click);
    let mut told = if knob.is_some_and(Knob::is_turning) {
        format!(", at click {at} on its way to {position}: a click takes 16 ms")
    } else {
        format!(", at rest at click {at}")
    };
    told += if sim.is_held(part) {
        ", its button held"
    } else {
        ", its button not held"
    };
    told
}

/// How a sensor that is asked got on, since power came: how often it
/// answered, and how often it was asked in a way it does not answer to.
fn answered(sim: &Sim, part: usize) -> String {
    let Some(asked) = sim.built.asked(part) else {
        return String::new();
    };
    let times = |count: u32| if count == 1 { "once" } else { "times" };
    let count = |count: u32| match count {
        1 => "once".to_owned(),
        count => format!("{count} {}", times(count)),
    };
    let mut told = match asked.answered() {
        0 => ", it has not answered yet".to_owned(),
        answers => format!(", it has answered {}", count(answers)),
    };
    if asked.too_soon() > 0 {
        let _ = write!(
            told,
            "; asked {} in its first second, when it does not answer",
            count(asked.too_soon())
        );
    }
    if asked.too_short() > 0 {
        let needs = if matches!(sim.opened.project.parts[part].kind, Kind::Dht11 { .. }) {
            "18 ms"
        } else {
            "0.8 ms"
        };
        let _ = write!(
            told,
            "; DATA was held low {} for less than the {needs} it takes as a question",
            count(asked.too_short())
        );
    }
    told
}

/// What a display of dots shows, in a few words: the picture comes once, at
/// the end of the call.
fn shining(sim: &Sim, part: usize) -> String {
    let Some(panel) = sim.built.panel(part) else {
        return String::new();
    };
    if !panel.is_on() {
        return ", its glass is off".to_owned();
    }
    match panel.bounds() {
        None => ", its glass is on, with no dot lit".to_owned(),
        Some([left, top, right, bottom]) => format!(
            ", its glass is on, {} dots lit, from x {left} to {right} and y {top} to {bottom}",
            panel.count()
        ),
    }
}

/// Whether a buzzer is heard: while enough goes through it, as in the window.
fn sound(windows: &[Window]) -> String {
    #[allow(clippy::cast_possible_truncation)]
    let is_loud = |window: &Window| window.mean.abs() > (LOUD * 1e3) as f32;
    let all: u64 = windows.iter().map(|window| window.ms).sum();
    let loud = windows.iter().filter(|window| is_loud(window));
    let loud: u64 = loud.map(|window| window.ms).sum();
    let ends = if windows.last().is_some_and(is_loud) {
        "sounding"
    } else {
        "silent"
    };
    if loud == 0 || loud == all {
        format!(", {ends}")
    } else {
        format!(", sounded for {loud} ms, {ends} at the end")
    }
}

/// What a shift register has on its outputs, as the window tells it.
fn shifted(sim: &Sim, made: &Part) -> String {
    let volts = |name: &str| {
        let leg = made.kind.legs().iter().position(|leg| *leg == name)?;
        let net = sim.built.net(*made.legs.get(leg)?)?;
        Some(sim.built.bench.voltage(net)?.0)
    };
    let at = |name: &str| volts(name).unwrap_or(0.0);
    let half = f64::midpoint(at("GND"), at("VCC"));
    if at("OE") > half {
        return ", its outputs let go by OE".to_owned();
    }
    let bit = |n: u8| {
        if at(&format!("Q{n}")) > half {
            '1'
        } else {
            '0'
        }
    };
    let bits = |from: u8, to: u8| (from..=to).rev().map(bit).collect::<String>();
    format!(", Q7 to Q0: {} {}", bits(4, 7), bits(0, 3))
}

/// What a current that comes and goes did.
///
/// A reading every millisecond cannot tell a pin that flickers a thousand
/// times a second from one that blinks slowly: it sees the same of both. So
/// each millisecond is told by two numbers, what went through in all of it
/// and what there is at its end. They are the same while nothing changes, and
/// apart in each millisecond the current changed in: in a few of them for
/// what blinks, in most for what flickers.
pub(super) fn pulse(windows: &[Window]) -> String {
    let highest = |peak: f32, window: &Window| peak.max(window.mean.abs()).max(window.end.abs());
    let peak = windows.iter().fold(0.0_f32, highest);
    let all: u64 = windows.iter().map(|window| window.ms).sum();
    if peak < STILL || all == 0 {
        return String::new();
    }
    #[allow(clippy::cast_precision_loss)]
    let weigh = |ms: u64| ms as f32;
    let mean = windows.iter().map(|w| w.mean.abs() * weigh(w.ms));
    let mean = mean.sum::<f32>() / weigh(all);
    // Near enough to be the same: less than what a short pulse adds.
    let near = (peak * 0.05).min(mean * 0.5).max(1e-3);
    let fine = windows.iter().filter(|window| window.ms == FINE);
    let changed = |window: &&Window| (window.end.abs() - window.mean.abs()).abs() > near;
    let (fine, mixed) = (fine.clone().count(), fine.filter(changed).count());
    // What only ripples never goes out.
    let goes_out = windows.iter().any(|window| window.end.abs() < peak / 2.0);
    let flickers = mixed >= 3 && mixed * 10 > fine * 3 && goes_out;
    let on: Vec<bool> = windows.iter().map(|w| w.mean.abs() > peak / 2.0).collect();
    let came = on.windows(2).filter(|pair| !pair[0] && pair[1]).count();
    let went = on.windows(2).filter(|pair| pair[0] && !pair[1]).count();
    if !flickers && came + went < 2 {
        return String::new();
    }
    #[allow(clippy::cast_precision_loss)]
    let rate = came as f32 / (weigh(all) / 1e3);
    let peak_told = quantity(f64::from(peak) / 1e3, "A");
    if flickers || rate > SEEN {
        // Faster than an eye can follow: how much of the time, by what went
        // through.
        let share = mean / peak * 100.0;
        return format!(
            " — pulsed too fast to see, on about {share:.0}% of the time, peak {peak_told}"
        );
    }
    let lit = windows.iter().zip(&on).filter(|(_, on)| **on);
    let share = weigh(lit.map(|(window, _)| window.ms).sum()) / weigh(all) * 100.0;
    let times = if came == 1 { "time" } else { "times" };
    format!(" — came on {came} {times}, on {share:.0}% of the time, peak {peak_told}")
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
    let made = |part: usize| &sim.opened.project.parts[part];
    let amps = |amps: f64| quantity(amps, "A");
    match danger {
        Danger::Short => "5V is joined straight to GND: a short circuit".to_owned(),
        // What has no limit of its own took more than the board can give.
        Danger::Burns { part, most, limit } if made(part).kind.limit().is_none() => format!(
            "{} took {}, and the board gives {} at most: a short circuit through it. Put a \
             resistor on the way",
            made(part).id,
            amps(most),
            amps(limit)
        ),
        Danger::Burns { part, most, limit } => format!(
            "{} took {}, and it burns above {}: give it a resistor, or a larger one",
            made(part).id,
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
            made(part).id
        ),
    }
}
