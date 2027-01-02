//! Running a project with nobody at the window: what to do, step by step, and
//! what was seen.

use protobench_contracts::{Span, Time};
use protobench_project::{
    Did, Finding, Harm, Hurt, Keys, Kind, OnAir, Part, Project, Steps, Suffers, Tally, Terminal,
    build, date, guide::Now,
};
use serde_json::{Map, Value, json};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use super::circuit::{kind_of, no_part, no_setting, settings, settings_of, tag, whole_of};
use super::hosted::{STEPS, WATCHED};
use super::inside::{self, Look, Source};
use super::tool::{Call, Done, Effect, Given, PATH_TOO, Takes, Tool};
use super::watch::Watch;
use crate::{
    Opened,
    explain::{outputs, turned_to},
    live::Act,
    sim::Sim,
    text::{quantity, tr},
    wifi,
};

/// What a run adds to the server.
pub(crate) const TOOLS: &[Tool] = &[Tool::new(
    "run",
    "Run a project and tell what happened",
    "Runs a project, or `example:<name>`, with no window and tells \
                what happened in each stretch of time: the average current and voltage of each \
                part, what pulsed or blinked, what moved, the voltage at the pins, and what a \
                real table would not forgive (a short, a burnt LED, an overloaded pin), and how \
                near an overloaded part is to being lost. It is \
                how to know that a circuit does what was asked. A call starts from power-on, \
                unless it says `continue`, and runs two minutes of the circuit's time at most, \
                and 40 seconds of the clock: a busy circuit stops before that, and says where.",
    Effect::Reads,
    |call| super::run(call.place, call.args, call.act),
)
.at(70)
.takes(&[
    PATH_TOO,
    Takes::new(
        "steps",
        Given::Objects,
        "Done in order, each doing one thing: {\"ms\": 500} \
                            runs and reports; {\"press\": \"S1\"} and {\"release\": \"S1\"} \
                            hold and let go of a button, and with \"key\": \"5\" of a key of \
                            a keypad; {\"set\": \"R1\", \"turn\": 0.8} \
                            changes settings of a part; {\"type\": \"on\"} types a line to \
                            the serial port. On a board with Wi-Fi, {\"open\": \
                            \"/led/on\"} opens a page the program serves, with \"content\" \
                            for a form that is sent; {\"publish\": \"home/light\", \
                            \"content\": \"on\"} says something on the MQTT broker; \
                            {\"wifi\": false} turns the network off. To find out why a program misbehaves, look \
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
    )
    .at_most(STEPS),
    Takes::new(
        "watch",
        Given::TextsOrObjects,
        "Points to measure in each stretch, as an oscilloscope \
                            would: \"D9\", \"R1.1\" or \"c10\" tells its edges, frequency, \
                            duty, and shortest and longest pulse. Or a bus, and what it said: \
                            {\"uart\": \"D1\"}, with \"baud\" when it is not found; {\"i2c\": \
                            [\"A4\", \"A5\"]}; {\"spi\": [\"D13\", \"D11\"], \"select\": \
                            \"D10\", \"mode\": 0}.",
    )
    .at_most(WATCHED),
    Takes::new(
        "picture",
        Given::YesOrNo,
        "Also answer a picture of the bench as it ends up, \
                            960 by 600.",
    ),
    Takes::new(
        "continue",
        Given::YesOrNo,
        "Go on from where the last `run` of this project ended, \
                            or was stopped, with its time, its knobs and its program as they \
                            were. Only the last run is kept, and only while the project stays \
                            as it was.",
    ),
])
.for_strangers()
.doing(["trying it…", "testando…"])
.did(Done::By(tried))];

/// What the window says of a run.
fn tried(act: &Act) -> (String, bool) {
    // Two minutes at most: a float holds it.
    #[allow(clippy::cast_precision_loss)]
    let seconds = act.ran.unwrap_or(0) as f64 / 1e3;
    let ran = format!("{} {seconds:.1} s", tr("tried it for", "testou por"));
    if act.danger {
        let burns = tr("something would burn", "algo queimaria");
        return (format!("{ran}: {burns}"), true);
    }
    (ran, false)
}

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
/// Below this, in amperes, nothing is going through.
const STILL: f64 = 1e-5;
/// More comings and goings than this in a second are too fast to see.
const SEEN: f64 = 40.0;
/// A peak this many times the average is worth telling.
const SURGE: f64 = 1.3;

const SHAPE: &str = "a step is {\"ms\": 500}, {\"press\": \"S1\"}, {\"release\": \"S1\"}, \
                     {\"press\": \"KP1\", \"key\": \"5\"}, {\"set\": \"R1\", \"turn\": 0.8}, \
                     {\"type\": \"a line\"}, {\"open\": \"/\"}, {\"publish\": \"home/light\", \
                     \"content\": \"on\"}, {\"wifi\": false}, {\"until\": 24}, {\"step\": \"line\"} or \
                     {\"read\": \"count\"}";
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
    /// On the network around the bench.
    Air(OnAir),
    /// Into the program that runs.
    Look(Look),
}

/// Does each step and tells what happened in each stretch of time. Every step
/// is checked before the first is done. Past `budget`, on the clock of who
/// waits, it stops and says how far it got.
pub(super) fn run(
    sim: &mut Sim,
    steps: &[Value],
    source: &Source,
    watch: &Value,
    budget: Duration,
) -> Result<String, String> {
    let steps = read(sim, source, steps)?;
    let mut watch = Watch::new(sim, watch)?;
    let until = Instant::now() + budget;
    let mut told = String::new();
    for (n, step) in steps.iter().enumerate() {
        match step {
            Step::Wait(ms) => {
                let (said, done) = stretch(sim, *ms, until, &mut watch);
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
            Step::Set(part, kind) => {
                sim.set(*part, *kind);
            }
            Step::Type(line) => sim.type_line(line),
            Step::Air(what) => {
                sim.on_air(what.clone());
            }
            Step::Look(look) => told += &inside::look(sim, source, look, until, &mut watch),
        }
        if let Some(error) = &sim.error {
            let _ = writeln!(told, "STOPPED at {:.3} s: {error}", sim.seconds());
            break;
        }
    }
    told += &drawn(sim);
    Ok(told)
}

/// A project that ran from power-on with that done to it, for a tool that looks
/// at how it ended. The steps are those of `run` but for the ones that look
/// inside the program.
pub(crate) fn after(call: &mut Call, opened: Opened, steps: &[Value]) -> Result<Sim, String> {
    if inside::is_asked(steps) {
        return Err(
            "a step here is `ms`, `press`, `release`, `set`, `type`, `open`, `publish` or `wifi`: \
             `run` looks inside the \
             program"
                .to_owned(),
        );
    }
    let _turn = call.place.turn()?;
    let mut sim = Sim::new(opened)?;
    let source = Source::default();
    run(&mut sim, steps, &source, &Value::Null, super::PATIENCE)?;
    // Never less than nothing, and two minutes at most.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let ran = (sim.seconds().max(0.0) * 1e3).round() as u64;
    call.act.ran = Some(ran);
    call.act.danger = sim.danger().is_some();
    Ok(sim)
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
fn read(sim: &Sim, source: &Source, steps: &[Value]) -> Result<Vec<Step>, String> {
    let mut project = sim.opened.project.clone();
    let mut left = MOST;
    let mut all = Vec::new();
    for (n, told) in steps.iter().enumerate() {
        let step = step(sim, source, &mut project, told, &mut left);
        let wrong = |e| format!("step {} of {}, {told}: {e}", n + 1, steps.len());
        all.push(step.map_err(wrong)?);
    }
    match steps.last() {
        Some(last) if !matches!(all.last(), Some(Step::Wait(_) | Step::Look(_))) => Err(format!(
            "the steps end with {last}, and nothing runs after it to tell what it did: add an \
             `ms` step after it, such as {{\"ms\": 200}}"
        )),
        _ => Ok(all),
    }
}

/// One step, which does one thing.
fn step(
    sim: &Sim,
    source: &Source,
    project: &mut Project,
    told: &Value,
    left: &mut u64,
) -> Result<Step, String> {
    let Value::Object(told) = told else {
        return Err(SHAPE.to_owned());
    };
    let looks = inside::DOES
        .into_iter()
        .find(|does| told.contains_key(*does));
    if let Some(does) = looks {
        return inside::step(sim, source, does, told, left).map(Step::Look);
    }
    let does: Vec<&str> = DOES
        .into_iter()
        .chain(wifi::DOES)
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
    if wifi::DOES.contains(&does) {
        return wifi::read(project, does, told).map(Step::Air);
    }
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
            if sim.is_keypad(part) {
                let keys = &project.parts[part].kind.package().keys;
                let key = named.and_then(Value::as_str);
                let key = key.and_then(|name| keys.named(name));
                let key = key.ok_or_else(|| {
                    let all = keys.names.join(" ");
                    let any = keys.any();
                    format!(
                        "{id} has keys: say which one, as {{\"{does}\": \"{id}\", \"key\": \
                         \"{any}\"}}. Its keys are {all}"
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
    let kind = kind_of(&made.id, &whole, &project.lent())?;
    let mut with = project.clone();
    with.parts[part].kind = kind;
    build(&with, &[0xCFFF]).map_err(|e| e.to_string())?;
    Ok(kind)
}

/// The current of something over a short while.
#[derive(Clone, Copy)]
struct Window {
    /// How long it was, in milliseconds.
    ms: u64,
    /// The average of all that went through in it, in amperes, however short
    /// each pulse.
    mean: f64,
}

/// The charge that made the current of each part up to now.
fn charges(sim: &Sim) -> Vec<f64> {
    let parts = sim.opened.project.parts.iter().enumerate();
    let charge = |(part, made): (usize, &Part)| {
        let ways = sim.built.branch_charges(part);
        ways.iter().take(made.kind.taking()).flatten().sum()
    };
    parts.map(charge).collect()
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
fn stretch(sim: &mut Sim, ms: u64, until: Instant, watch: &mut Watch) -> (String, u64) {
    let parts = sim.opened.project.parts.len();
    let before = Count::now(sim);
    let from = sim.built.bench.now().as_ps();
    Watch::begin(sim);
    // What the board says from here on comes after this line, which is typed
    // to nobody: it tells what is new, also when older lines are let go of.
    sim.heard.typed("");
    let mut windows: Vec<Vec<Window>> = vec![Vec::new(); parts];
    let mut charge = charges(sim);
    sim.did = Did::default();
    let mut dangers: Vec<Finding> = Vec::new();
    let mut harms: Vec<Harm> = Vec::new();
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
            for (n, kept) in windows.iter_mut().enumerate() {
                let mean = (after[n] - charge[n]) / seconds;
                kept.push(Window { ms: now, mean });
            }
            charge = after;
        }
        if done.is_multiple_of(LOOK) || done >= asked {
            for danger in sim.dangers() {
                worst(&mut dangers, danger);
            }
            for harm in sim.harms() {
                hottest(&mut harms, harm);
            }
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
            did: &sim.did.parts[part].all,
        };
        let _ = writeln!(told, "  {}", seen(sim, part, made, &counted));
        if let Some(screen) = sim.built.screen(part) {
            let lit = if screen.is_lit() { "lit" } else { "dark" };
            let [first, second] = screen.lines();
            let _ = writeln!(told, "    it shows, {lit}: |{first}| |{second}|");
        }
    }
    // The LED of the board has no part to be told with: only when it was on.
    let led = &sim.did.led;
    if led.most >= STILL {
        // Said once is enough.
        let ends = if led.is_on {
            ", on at the end"
        } else {
            ", off at the end"
        };
        let _ = writeln!(
            told,
            "  the board's own LED, on D13: {}, {} at the end{}",
            quantity(led.sum / led.span.as_secs_f64(), "A"),
            if led.is_on { "on" } else { "off" },
            pulse(led).replace(ends, "")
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
    told += &wifi::tell(sim, Time::ZERO + Span::from_ps(from));
    let pins = pins(sim);
    if !pins.is_empty() {
        let _ = writeln!(told, "  pins now: {}", pins.join(", "));
    }
    told += &watch.tell(sim, from);
    for danger in &dangers {
        let _ = writeln!(told, "  {}", warning(&sim.opened.project, danger));
    }
    for harm in &harms {
        let _ = writeln!(told, "  {}", hot(&sim.opened.project, harm));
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

/// Keeps each thing that is wrong once: at the worst there was of it.
pub(super) fn worst(dangers: &mut Vec<Finding>, danger: &Finding) {
    match dangers.iter_mut().find(|known| known.is_same(danger)) {
        Some(known) if danger.trouble.most() > known.trouble.most() => *known = danger.clone(),
        Some(_) => {}
        None => dangers.push(danger.clone()),
    }
}

/// What a real table would not forgive, in words.
pub(super) fn warning(project: &Project, danger: &Finding) -> String {
    let words = danger.words(project, |english, _| english, |part| &part.id);
    format!("DANGER: {} {}", words.what, words.cure)
}

/// Keeps each thing that is hot once: at the hottest it was.
fn hottest(harms: &mut Vec<Harm>, harm: Harm) {
    match harms.iter_mut().find(|known| known.what == harm.what) {
        Some(known) if harm.heat > known.heat => *known = harm,
        Some(_) => {}
        None => harms.push(harm),
    }
}

/// What got hot for taking too much, and how far that went.
fn hot(project: &Project, harm: &Harm) -> String {
    let what = match harm.what {
        Suffers::Part(part) => project.parts[part].id.clone(),
        Suffers::Wire(wire) => {
            let wire = &project.wires[wire];
            format!("the wire from {} to {}", wire.from, wire.to)
        }
        Suffers::Pin(pin) => format!("pin {pin}"),
    };
    let does = match harm.hurt {
        Hurt::Glares => "glares",
        Hurt::Chars => "chars",
        Hurt::Swells => "swells",
        // How long a real one would stand it is not known.
        Hurt::Glows => return format!("HOT: {what} glows"),
    };
    if harm.heat >= 1.0 {
        return format!("HOT: {what} {does}, and a real one would be lost by now");
    }
    let share = harm.heat * 100.0;
    format!("HOT: {what} {does}, {share:.0}% of the way to a real one being lost")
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
    /// All that its current did.
    did: &'a Tally,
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
    let all: f64 = amps.iter().take(kind.lights().max(1)).sum();
    let reads = &kind.package().guide.now;
    line += &measured(kind, all, counted);
    for read in reads {
        line += &did(sim, part, read, all, counted);
    }
    // What fills a capacitor comes and goes with no pulse to speak of.
    if reads.contains(&Now::Stored) {
        return line;
    }
    line + &pulse(counted.did)
}

/// What went through a part and across it, as its guide has it told.
fn measured(kind: Kind, all: f64, counted: &Counted) -> String {
    let package = kind.package();
    let amps = |n: usize| counted.amps.get(n).copied().unwrap_or(0.0);
    let volts = counted.volts;
    let mut each: Vec<(usize, &str)> = Vec::new();
    let mut has_volts = false;
    for read in &package.guide.now {
        match read {
            Now::Amps { branch, brief, .. } => each.push((branch - 1, brief)),
            Now::Volts { .. } => has_volts = true,
            Now::Segments => {
                // As it ends up: a digit that changed is not all it ever showed.
                let lights = package.ends.iter().take(package.lights).zip(counted.last);
                let lit = lights.filter(|(_, amps)| **amps > 3e-4);
                let lit: String = lit
                    .map(|(ends, _)| segment(package.names[ends.0]))
                    .collect();
                let lit = if lit.is_empty() { "none" } else { &lit };
                return format!("segments lit at the end: {lit}");
            }
            _ => {}
        }
    }
    if each.is_empty() {
        let (all, volts) = crate::explain::metered(kind, all, volts);
        return format!("{}, {}", quantity(all, "A"), quantity(volts, "V"));
    }
    each.sort_unstable();
    let each = each.iter();
    let mut told: Vec<String> = each
        .map(|(n, name)| format!("{name} {}", quantity(amps(*n), "A")))
        .collect();
    if has_volts {
        told.push(quantity(volts, "V"));
    }
    told.join(", ")
}

/// A segment of a digit, by the name of its leg: that of the point is `DP`.
fn segment(leg: &'static str) -> &'static str {
    if leg == "DP" { "." } else { leg }
}

/// What a part did, in the words of one of the lines of its guide.
fn did(sim: &Sim, part: usize, read: &Now, all: f64, counted: &Counted) -> String {
    let moves = sim.built.moves(part);
    match read {
        Now::Pressed if sim.is_held(part) => ", held".to_owned(),
        Now::Pressed => ", not held".to_owned(),
        Now::Clicks => turned(sim, part),
        Now::Keys => keyed(sim, part),
        Now::Angle => pointed(moves.angle, sim.built.steps(part).unwrap_or_default()),
        Now::Speed => format!(", turning at {:.0}% of its speed", moves.speed() * 100.0),
        Now::Pull { brief, .. } => format!(", {}", brief[usize::from(moves.is_pulled)]),
        Now::Lit if counted.volts < -1.0 && all.abs() < 1e-5 => {
            ", the wrong way around: its - is on the higher voltage, and nothing goes through it"
                .to_owned()
        }
        Now::Sounds => sound(counted.windows, sim.opened.project.parts[part].kind),
        Now::Note => match sim.voice(part) {
            Some(voice) => format!(", sounding at {:.0} Hz", voice.hertz),
            None => ", silent: it sounds while its voltage goes up and down".to_owned(),
        },
        Now::Outputs { let_go_by } => match outputs(sim, part, let_go_by) {
            Some(bits) => format!(", Q7 to Q0: {bits}"),
            None => format!(", its outputs let go by {let_go_by}"),
        },
        Now::Dots => shining(sim, part),
        Now::Picture => pictured(sim, part),
        Now::Time => keeping(sim, part),
        Now::Pixels => colored(sim, part),
        Now::Answers { after } => answered(sim, part, after),
        Now::Lit
        | Now::Set
        | Now::Lines
        | Now::Segments
        | Now::Stored
        | Now::Amps { .. }
        | Now::Volts { .. } => String::new(),
    }
}

/// The time a clock shows, and how often it was read.
fn keeping(sim: &Sim, part: usize) -> String {
    let Some(clock) = sim.built.clock(part) else {
        return String::new();
    };
    let shown = clock.shown().map_or_else(
        || ", it stands still".to_owned(),
        |at| format!(", it shows {}", date::written(at)),
    );
    format!("{shown}, read {} times", clock.asked().answered())
}

/// Where it points, and what kept it from going where it was told.
fn pointed(angle: f64, steps: Steps) -> String {
    let mut told = format!(", at {angle:.0}°");
    if steps.lost.abs() >= 1.0 {
        let _ = write!(
            told,
            ", {:.0} steps behind what it was told: it was stepped faster than it can go",
            steps.lost.abs()
        );
    }
    if steps.is_clashing {
        told += "; coils that undo each other are on together, so its pins are not in the order \
                 the library wants: IN1, IN3, IN2, IN4";
    }
    told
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
    let printed = &sim.opened.project.parts[part].kind.package().keys;
    let names = |keys: Keys| {
        let all = keys.held().filter_map(|key| printed.names.get(key));
        all.map(String::as_str).collect::<Vec<_>>().join(" ")
    };
    if keys == Keys::default() {
        return ", no key held".to_owned();
    }
    let mut told = format!(", holding {}", names(keys));
    if !printed.is_heard && keys.read() != keys {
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
fn turned(sim: &Sim, part: usize) -> String {
    let position = turned_to(sim.opened.project.parts[part].kind);
    let knob = sim.built.knob(part);
    let at = knob.map_or(position, |knob| knob.click());
    let mut told = if knob.is_some_and(|knob| knob.is_turning()) {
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
/// answered, and how often it was asked in a way it does not answer to. `needs`
/// is the shortest question it hears.
fn answered(sim: &Sim, part: usize, needs: &str) -> String {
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

/// What a display in colours shows, in a few words: how it looks is for a
/// picture of the bench to tell.
fn pictured(sim: &Sim, part: usize) -> String {
    let Some(picture) = sim.built.picture(part) else {
        return String::new();
    };
    if !picture.is_lit() {
        return ", no light behind its glass".to_owned();
    }
    if !picture.is_on() {
        return ", its glass is white: no program turned it on".to_owned();
    }
    let [red, green, blue] = picture.ground();
    let ground = format!(
        ", its glass is on, {} x {} dots, most of them #{red:02x}{green:02x}{blue:02x}",
        picture.across(),
        picture.down()
    );
    match picture.drawn() {
        None => format!("{ground} and no other"),
        Some((count, [left, top, right, bottom])) => format!(
            "{ground}, {count} of other colours, from x {left} to {right} and y {top} to {bottom}"
        ),
    }
}

/// Whether a buzzer is heard: while enough goes through it, as in the window.
fn sound(windows: &[Window], kind: Kind) -> String {
    let least = kind.package().sounds_from().unwrap_or(f64::INFINITY);
    let is_loud = |window: &Window| window.mean.abs() > least;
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

/// So many seconds in milliseconds, as a run is asked for.
fn lasting(seconds: f64) -> String {
    let ms = seconds * 1e3;
    if ms < 10.0 {
        return quantity(seconds, "s");
    }
    format!("{ms:.0} ms")
}

/// What a current that comes and goes did, by every change of it.
pub(super) fn pulse(did: &Tally) -> String {
    let all = did.span.as_secs_f64();
    if did.most < STILL || all <= 0.0 {
        return String::new();
    }
    let share = did.on.as_secs_f64() / all * 100.0;
    let peak = quantity(did.most, "A");
    let on = did.on.as_secs_f64();
    let changes = did.rises + did.falls;
    if changes <= 2 && on > 0.0 {
        // With more at the start than later, the most is told too.
        let mean = did.sum / on;
        let surge = if did.most > mean * SURGE {
            format!(", peak {peak}")
        } else {
            String::new()
        };
        // On since the program began is on all the while.
        if changes == 0 || (did.falls == 0 && share > 98.0) {
            return if surge.is_empty() {
                surge
            } else {
                format!(" — on all the time{surge}")
            };
        }
        let ends = if did.is_on { "on" } else { "off" };
        return format!(
            " — on for {} of the {}, {ends} at the end, {} while on{surge}",
            lasting(on),
            lasting(all),
            quantity(mean, "A")
        );
    }
    if changes == 0 {
        return String::new();
    }
    if f64::from(did.rises) / all > SEEN {
        // Faster than an eye can follow.
        return format!(" — pulsed too fast to see, on about {share:.0}% of the time, peak {peak}");
    }
    let times = if did.rises == 1 { "time" } else { "times" };
    format!(
        " — came on {} {times}, on {share:.0}% of the time, peak {peak}",
        did.rises
    )
}

/// The voltage at each pin of the board something is plugged into.
fn pins(sim: &Sim) -> Vec<String> {
    let is_pin = |end: &Terminal| matches!(end, Terminal::Digital(_) | Terminal::Analog(_));
    let netlist = protobench_project::Netlist::of(&sim.opened.project, &sim.paths);
    let pins = netlist
        .nets()
        .iter()
        .flat_map(|net| net.pins.iter().copied());
    let mut all: Vec<Terminal> = pins.filter(is_pin).collect();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anybody_may_run_a_project() {
        use super::super::tool::tests::has;
        has("run", true);
    }

    /// What the first project says of a run with that for its resistor.
    fn with(ohms: f64, ms: u64) -> String {
        let mut opened = Opened::blink().unwrap();
        opened.project.parts[0].kind = Kind::ours("resistor").with("ohms", ohms);
        let mut sim = Sim::new(opened).unwrap();
        let steps = [json!({"ms": ms})];
        let source = Source::default();
        run(
            &mut sim,
            &steps,
            &source,
            &Value::Null,
            Duration::from_secs(40),
        )
        .unwrap()
    }

    #[test]
    fn what_takes_too_much_says_how_near_it_is_to_being_lost() {
        let told = with(22.0, 1_000);
        assert!(told.contains("HOT: D1 glares, "), "{told}");
        assert!(told.contains("% of the way to a real one being lost"));
        assert!(told.contains("HOT: pin D8 glows\n"), "{told}");
        let told = with(22.0, 8_000);
        let lost = "HOT: D1 glares, and a real one would be lost by now";
        assert!(told.contains(lost), "{told}");
        assert!(!with(220.0, 2_000).contains("HOT"));
    }
}
