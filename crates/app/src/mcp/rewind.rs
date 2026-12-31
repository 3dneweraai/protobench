//! Going back in the last run of a project: to an instant of it, or to what
//! happened last to a pin, a variable or a part, with what the program was at.

use std::{
    fmt::Write as _,
    time::{Duration, Instant},
};

use protobench_contracts::{Span, Time};
use protobench_engine_avr::Trail;
use protobench_project::{Found, Look, Sought, Terminal};
use serde_json::Value;

use super::{
    PATIENCE, circuit,
    inside::{self, Source},
    of_run,
    tool::{Call, Effect, Given, PATH_TOO, Takes, Tool, say},
};
use crate::{
    debug::{Image, Reading, place_of},
    sim::Sim,
};

/// What going back adds to the server.
pub(crate) const TOOLS: &[Tool] = &[Tool::new(
    "rewind",
    "Go back in the last run of a project",
    "Goes back in the last `run` of this project, to find out why something happened: to the \
     last time a pin, a part, a variable or a register changed, to when something first took more \
     than it takes, or to an instant. Tells when it was, what it was before and after, and which \
     line or instruction did it, and reads variables, registers and memory as they were then. \
     Nothing is simulated otherwise than it was: it is the same run. Asked again, it goes on back \
     from there, and `run` with `continue` goes on forward from there, which drops what came \
     after.",
    Effect::Reads,
    |call| say(rewind(call)),
)
.at(71)
.takes(&[
    PATH_TOO,
    Takes::new(
        "before",
        Given::Text,
        "What to go back to the last change of, before where the run is now: a point, as \"D9\", \
         \"R1.1\" or \"c10\", that goes high or low or is let go of; a part, as \"S1\", for any of \
         its legs; a variable or a register, as \"count\", \"hits[2]\" or \"PORTB\"; \
         \"instruction\" for the last one, whatever it was; or \"danger\", for the first time \
         something took more than it takes.",
    ),
    Takes::new(
        "times",
        Given::Whole,
        "How many changes to go back, 100 at most. Left out, one.",
    ),
    Takes::new(
        "to",
        Given::Number,
        "In place of `before`, the instant to go to, in seconds since power-on, before or after \
         where the run is now.",
    ),
    Takes::new(
        "read",
        Given::Texts,
        "What to read there, by the names a `read` step of `run` takes: variables, registers, \
         \"0x100:16\", or a group such as \"variables\", \"stack\" or \"pins\".",
    ),
])];

/// The most changes one call goes back by.
const TIMES: u64 = 100;

fn rewind(call: &mut Call) -> Result<String, String> {
    let (place, args) = (call.place, call.args);
    let (opened, code) = super::open(place, args)?;
    let of = of_run(place, args)?;
    let (source, map) = inside::source(place, &opened, code);
    let _turn = place.turn()?;
    let runs = place.runs();
    let mut sim = runs.take(place.who(), &of, &opened).map_err(|_| {
        "there is no run of this project, as it is now, to go back in: only the last `run` is \
         kept. `run` it first"
            .to_owned()
    })?;
    sim.debug.map = map;
    let told = go(&mut sim, &source, args, PATIENCE);
    // Whatever came of it, the run is still there.
    runs.keep(place.who(), of, opened, sim);
    told
}

/// What is looked for.
enum Wanted {
    Points(Vec<Terminal>),
    Name(String, u16, u16),
    Instruction,
    Danger,
}

fn wanted(sim: &Sim, source: &Source, what: &str) -> Result<Wanted, String> {
    match what {
        "instruction" => return Ok(Wanted::Instruction),
        "danger" => return Ok(Wanted::Danger),
        _ => {}
    }
    let project = &sim.opened.project;
    if let Some(part) = project.parts.iter().find(|part| part.id == what) {
        return Ok(Wanted::Points(part.legs.clone()));
    }
    let point = circuit::terminal(project, what);
    if let Ok(at) = point {
        return Ok(Wanted::Points(vec![at]));
    }
    let map = sim.debug.map.as_deref();
    let place = sim.chip().and_then(|chip| place_of(what, chip, map));
    if let Some((from, count)) = place {
        return Ok(Wanted::Name(what.to_owned(), from, count));
    }
    let named = inside::names(sim, source, &Value::from(what));
    Err(match named {
        Ok(_) => format!("`{what}` is nothing the program writes to: read it with `read`"),
        Err(why) => {
            format!("`before` is a point, a part, a name, \"instruction\" or \"danger\", and {why}")
        }
    })
}

/// Goes where it is asked to and tells what is there.
fn go(sim: &mut Sim, source: &Source, args: &Value, budget: Duration) -> Result<String, String> {
    let until = Instant::now() + budget;
    let names = match &args["read"] {
        Value::Null => Vec::new(),
        names => inside::names(sim, source, names)?,
    };
    let times = args["times"].as_u64().unwrap_or(1);
    if !(1..=TIMES).contains(&times) {
        return Err(format!("`times` is from 1 to {TIMES}"));
    }
    let past = sim
        .past()
        .ok_or("nothing of the last run was recorded: `run` it again")?;
    let mut told = match (args["to"].as_f64(), args["before"].as_str()) {
        (Some(to), None) => {
            if args["times"].is_u64() {
                return Err("`times` goes with `before`".to_owned());
            }
            sim.go_to(instant(to));
            let mut told = format!("At {:.6} s", sim.seconds());
            if instant(to) > past.to {
                told += ", the end of the run";
            } else if instant(to) < past.from {
                told += ", the first instant that is still kept";
            }
            told + ": "
        }
        (None, Some(what)) => {
            let what = wanted(sim, source, what.trim())?;
            back(sim, &what, times, until)?
        }
        _ => {
            return Err(
                "say where to go: `before`, with what changed, such as \"D9\" or \"count\", or \
                 `to`, with the instant in seconds"
                    .to_owned(),
            );
        }
    };
    if let Some(error) = &sim.error {
        return Err(format!("the run could not be done again: {error}"));
    }
    let (at, text) = inside::here(sim, source);
    let _ = writeln!(told, "the program is at {at}");
    told += &text;
    for name in &names {
        told += &inside::read(sim, name);
    }
    if sim.is_back() {
        let _ = writeln!(
            told,
            "The run ended at {:.6} s, and all of it is still there: `to` goes anywhere in it.",
            (past.to - Time::ZERO).as_secs_f64()
        );
    }
    Ok(told)
}

/// A place in time that was told in seconds, before the first year is out.
fn instant(seconds: f64) -> Time {
    // Never less than nothing, and far from what does not fit.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let ps = (seconds.clamp(0.0, 1e6) * 1e12).round() as u64;
    Time::from_ps(ps)
}

/// Goes back by so many changes, and tells the last of them.
fn back(sim: &mut Sim, what: &Wanted, times: u64, until: Instant) -> Result<String, String> {
    let from = sim.past().map_or(Time::ZERO, |past| past.now);
    if matches!(what, Wanted::Danger) {
        return danger(sim);
    }
    let mut found = None;
    let mut done = 0;
    while done < times {
        let sought = match what {
            Wanted::Points(points) => Sought::Pins(points.clone()),
            Wanted::Name(_, from, count) => Sought::Chip(Trail::Change {
                from: *from,
                count: *count,
            }),
            Wanted::Instruction | Wanted::Danger => Sought::Chip(Trail::Step),
        };
        let mut search = sim.built.search(sought);
        let left = until.saturating_duration_since(Instant::now());
        match sim.look_back(&mut search, left.as_secs_f64()) {
            Some(Look::Found(one)) => found = Some(one),
            Some(Look::Nowhere) => break,
            Some(Look::Further(at)) => {
                sim.go_to(from);
                return Err(format!(
                    "looking back took all the time a call has, and got to {:.6} s with {done} of \
                     {times} found: go `to` there and ask again, and it goes on from there",
                    (at - Time::ZERO).as_secs_f64()
                ));
            }
            None => {
                let error = sim.error.take().unwrap_or_default();
                sim.go_to(from);
                return Err(format!("the run could not be done again: {error}"));
            }
        }
        done += 1;
    }
    let Some(found) = found else {
        sim.go_to(from);
        return Err(
            "it did not change before this in what is kept of the run, which is still where it \
             was"
            .to_owned(),
        );
    };
    let mut told = String::new();
    if done < times {
        let _ = writeln!(
            told,
            "It changed only {done} times before, and this is the first."
        );
    }
    Ok(told + &what_was(sim, what, &found))
}

/// Goes to what was found, and says what it was.
fn what_was(sim: &mut Sim, what: &Wanted, found: &Found) -> String {
    match found {
        Found::Pin {
            pin,
            at,
            before,
            after,
        } => {
            let by = sim.instruction_before();
            sim.go_to(*at);
            let level = |is: Option<bool>| match is {
                Some(true) => "high",
                Some(false) => "low",
                None => "let go of",
            };
            let by = by.and_then(|mark| {
                let text = sim.chip()?.instruction(mark.address).0;
                let place = sim.debug.map.as_ref().map(|map| map.place(mark.address));
                let line = place.and_then(|place| place.line);
                let line = line.map_or_else(String::new, |line| format!(" of line {line}"));
                Some(format!(
                    " The instruction right before was {:#06x} {text}{line}.",
                    mark.address
                ))
            });
            format!(
                "At {:.6} s {pin} was {} and is {}.{} Now ",
                sim.seconds(),
                level(*before),
                level(*after),
                by.unwrap_or_default()
            )
        }
        Found::Chip(mark) => {
            sim.go_to(mark.at);
            let mut told = format!("At {:.6} s", sim.seconds());
            if let (Wanted::Name(name, from, _), Some(chip)) = (what, sim.chip()) {
                let map = sim.debug.map.as_deref();
                let then = Image::of(chip).with(*from, &mark.after);
                let value = |read: Result<Reading, _>| read.map(|read| read.value);
                let before = value(Reading::of(name, chip, map));
                let after = value(Reading::of(name, &then, map));
                if let (Ok(before), Ok(after)) = (before, after) {
                    let _ = write!(told, ", right before {name} went from {before} to {after}");
                }
            }
            told + ": "
        }
    }
}

/// Goes to right before the first of what is dangerous, by now, was so.
fn danger(sim: &mut Sim) -> Result<String, String> {
    let now = sim.built.bench.now();
    let Some((at, finding)) = sim.marks().find(|(at, _)| *at <= now) else {
        return Err("nothing took more than it takes by now in this run".to_owned());
    };
    let project = &sim.opened.project;
    let words = finding.words(project, |english, _| english, |part| &part.id);
    let before = at.as_ps().saturating_sub(Span::from_ms(1).as_ps());
    sim.go_to(Time::from_ps(before));
    Ok(format!(
        "At {:.6} s, right before this was first so: {} Now ",
        sim.seconds(),
        words.what,
    ))
}

#[cfg(test)]
mod tests;
