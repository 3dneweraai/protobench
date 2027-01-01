//! What a person did on the bench, written as a scenario.

use std::fmt::Write as _;

use protobench_library::{Unit, date};
use protobench_project::{Kind, Project};

use crate::{Act, amount::lasting, step::between};

/// A part set again this soon is still being turned, in milliseconds.
const TURNING: u64 = 250;

/// Takes note of what a person does, to be written when they are done.
#[derive(Debug, Clone, Default)]
pub struct Recorder {
    done: Vec<Did>,
}

/// Something that was done: when it began and when it was over.
#[derive(Debug, Clone, PartialEq)]
struct Did {
    from: u64,
    to: u64,
    act: Act,
}

impl Recorder {
    /// Something was done, at this simulated millisecond since the board was
    /// turned on. They come in order.
    pub fn note(&mut self, ms: u64, act: Act) {
        if let (Some(last), Act::Set { part, kind }) = (self.done.last_mut(), &act)
            && let Act::Set {
                part: known,
                kind: at,
            } = &mut last.act
            && known == part
            && ms.saturating_sub(last.to) <= TURNING
        {
            // The same knob, still in the hand.
            *at = *kind;
            last.to = ms.max(last.to);
            return;
        }
        let (from, to) = (ms, ms);
        self.done.push(Did { from, to, act });
    }

    /// Whether nothing was done yet.
    pub fn is_empty(&self) -> bool {
        self.done.is_empty()
    }

    /// The file of it: what was done and when, on a project as it was when the
    /// board was turned on, up to the millisecond `until`. What must be true
    /// after each thing is for the person to say.
    pub fn write(&self, name: &str, project: &Project, until: u64) -> String {
        let mut text = format!("name: {}\nsteps:\n", quoted(name));
        let mut project = project.clone();
        let mut now = 0;
        let mut left = self.done.iter().peekable();
        while let Some(did) = left.next() {
            let mut step;
            let mut ends = did.to;
            match &did.act {
                Act::Type(line) => step = format!("type: {}", quoted(line)),
                Act::Hold { part, key, down } => {
                    let Some(there) = project.parts.get(*part) else {
                        continue;
                    };
                    let (id, printed) = (&there.id, &there.kind.package().keys);
                    let does = if *down { "press" } else { "release" };
                    step = format!("{does}: {}", quoted(id));
                    if let Some(key) = key.and_then(|key| printed.names.get(key)) {
                        let _ = write!(step, "\n    key: {}", quoted(key));
                    }
                    let up = Act::Hold {
                        part: *part,
                        key: *key,
                        down: false,
                    };
                    let is_next = |next: &&Did| *down && next.act == up && next.from > did.from;
                    if let Some(up) = left.next_if(is_next) {
                        let held = lasting(up.from - did.from);
                        let _ = write!(step, "\n    for: {held}");
                        ends = up.from;
                    }
                }
                Act::Set { part, kind } => {
                    let Some(there) = project.parts.get_mut(*part) else {
                        continue;
                    };
                    let was = std::mem::replace(&mut there.kind, *kind);
                    let settings = settings(was, *kind);
                    if settings.is_empty() {
                        // It was taken back to where it was.
                        continue;
                    }
                    step = format!("set: {}", quoted(&there.id));
                    for (key, value) in settings {
                        let _ = write!(step, "\n    {key}: {value}");
                    }
                    let took = did.to - did.from;
                    if took > 0 && between(was, *kind, 0.5).is_some() {
                        let _ = write!(step, "\n    over: {}", lasting(took));
                    } else {
                        // A switch has nothing in between, and stays as it
                        // was left.
                        wait(&mut text, &mut now, did.to);
                    }
                }
            }
            wait(&mut text, &mut now, did.from);
            let _ = writeln!(text, "  - {step}");
            now = ends.max(now);
        }
        wait(&mut text, &mut now, until);
        if now == 0 {
            text += "  - wait: 1 s\n";
        }
        text
    }
}

/// Lets time go by up to then, when there is any left.
fn wait(text: &mut String, now: &mut u64, until: u64) {
    if until > *now {
        let _ = writeln!(text, "  - wait: {}", lasting(until - *now));
        *now = until;
    }
}

/// What is different from one setting of a part to another, as it is written.
fn settings(was: Kind, now: Kind) -> Vec<(&'static str, String)> {
    let share = |value: f64| format!("{}%", tenths(value * 100.0));
    let yes = |is: bool| if is { "yes" } else { "no" }.to_owned();
    let of = |kind: Kind| {
        let set = kind.package().settings.iter().zip(kind.settings());
        let set = set.filter(|(range, _)| range.rest.is_some());
        let told = set.map(|(range, (name, at))| {
            let told = match range.unit {
                Some(Unit::Share) => share(at),
                Some(Unit::Percent) => format!("{}%", tenths(at)),
                Some(Unit::YesOrNo) => yes(at != 0.0),
                Some(Unit::Clicks) => at.to_string(),
                Some(Unit::Date) => date::written(at),
                _ => tenths(at),
            };
            (name, told)
        });
        told.collect::<Vec<_>>()
    };
    let was = of(was);
    let mut now = of(now);
    now.retain(|setting| !was.contains(setting));
    now
}

/// A number as a person would write it: no hand sets more than a tenth.
fn tenths(value: f64) -> String {
    let value = (value * 10.0).round() / 10.0;
    // There is no less than nothing here but the cold.
    let value = if value == 0.0 { 0.0 } else { value };
    value.to_string()
}

/// A text as the file has it: between quotes, unless it is plainly a text.
fn quoted(text: &str) -> String {
    let is_plain = text.starts_with(|c: char| c.is_alphanumeric())
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || " _-.".contains(c))
        && !text.ends_with(' ');
    if is_plain {
        return text.to_owned();
    }
    let mut out = String::from("\"");
    for letter in text.chars() {
        match letter {
            '"' | '\\' => out.extend(['\\', letter]),
            '\n' => out += "\\n",
            '\t' => out += "\\t",
            letter if letter.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(letter));
            }
            letter => out.push(letter),
        }
    }
    out + "\""
}

#[cfg(test)]
mod tests {
    use protobench_project::Pick;

    use super::*;
    use crate::{read, run};
    use std::sync::Arc;

    const ENGLISH: Pick = |english, _| english;

    fn project(text: &str) -> Project {
        Project::read(text).unwrap()
    }

    fn part(project: &Project, id: &str) -> usize {
        project.parts.iter().position(|part| part.id == id).unwrap()
    }

    fn hold(part: usize, key: Option<usize>, down: bool) -> Act {
        Act::Hold { part, key, down }
    }

    /// What is written is tried, and does the same at the same instants.
    fn played(project: &Project, text: &str) -> (Vec<(u64, Act)>, u64) {
        let scenes =
            read(text, "", project, ENGLISH).unwrap_or_else(|why| panic!("{why:?}\n{text}"));
        let scene = Arc::new(scenes.into_iter().next().unwrap());
        let outcome = run(project, &[0xCFFF], &scene, ENGLISH, None);
        assert!(outcome.is_passed(), "{outcome:?}\n{text}");
        (outcome.done, outcome.ms)
    }

    #[test]
    fn presses_become_steps_with_their_times_and_play_the_same() {
        let project = project(include_str!("../../../examples/blink/blink.json"));
        let button = part(&project, "S1");
        let done = [
            (120, hold(button, None, true)),
            (340, hold(button, None, false)),
            (1_000, hold(button, None, true)),
            (1_500, Act::Type("on: \"now\" #1".to_owned())),
            (2_000, hold(button, None, false)),
        ];
        let mut recorder = Recorder::default();
        assert!(recorder.is_empty());
        for (ms, act) in done.clone() {
            recorder.note(ms, act);
        }
        let text = recorder.write("Twice: short, long", &project, 2_250);
        assert_eq!(
            text,
            "name: \"Twice: short, long\"
steps:
  - wait: 120 ms
  - press: S1
    for: 220 ms
  - wait: 660 ms
  - press: S1
  - wait: 500 ms
  - type: \"on: \\\"now\\\" #1\"
  - wait: 500 ms
  - release: S1
  - wait: 250 ms
"
        );
        assert_eq!(played(&project, &text), (done.to_vec(), 2_250));
    }

    #[test]
    fn a_knob_in_the_hand_is_one_step_and_ends_where_it_was_left() {
        let project = project(include_str!("../../../examples/talk/talk.json"));
        let knob = part(&project, "R1");
        let set = |turn: f64| Act::Set {
            part: knob,
            kind: Kind::ours("potentiometer")
                .with("ohms", 10_000.0)
                .with("turn", turn),
        };
        let mut recorder = Recorder::default();
        for (ms, turn) in [(100, 0.35), (116, 0.41), (300, 0.5), (900, 0.8)] {
            recorder.note(ms, set(turn));
        }
        let text = recorder.write("Turned", &project, 900);
        assert_eq!(
            text,
            "name: Turned
steps:
  - wait: 100 ms
  - set: R1
    turn: 50%
    over: 200 ms
  - wait: 600 ms
  - set: R1
    turn: 80%
"
        );
        let (done, ms) = played(&project, &text);
        assert_eq!((done.last(), ms), (Some(&(900, set(0.8))), 900));
        assert!(done.contains(&(300, set(0.5))), "{done:?}");
    }

    #[test]
    fn a_keypad_says_which_key_and_nothing_done_is_still_a_scenario() {
        let project = project(include_str!("../../../examples/safe/safe.json"));
        let is_keypad = |part: &protobench_project::Part| part.kind == Kind::ours("keypad");
        let pad = project.parts.iter().position(is_keypad).unwrap();
        let mut recorder = Recorder::default();
        let (done, _) = played(&project, &recorder.write("Nothing", &project, 0));
        assert_eq!(done, [] as [(u64, Act); 0]);
        let star = Kind::ours("keypad").package().keys.named("*");
        let done = [(10, hold(pad, star, true)), (60, hold(pad, star, false))];
        for (ms, act) in done.clone() {
            recorder.note(ms, act);
        }
        let text = recorder.write("Star", &project, 60);
        assert!(text.contains("key: \"*\"\n    for: 50 ms\n"), "{text}");
        assert_eq!(played(&project, &text), (done.to_vec(), 60));
    }

    #[test]
    fn a_clock_that_is_set_is_written_with_its_date() {
        let project = project(include_str!("../../../examples/alarm/alarm.json"));
        let clock = part(&project, "U1");
        let was = project.parts[clock].kind;
        let at = was.at("time").unwrap();
        let set = |ms, kind| (ms, Act::Set { part: clock, kind });
        let later = was.with("time", at + 3_600.0);
        let done = [set(100, later), set(2_100, later.with("battery", 0.0))];
        let mut recorder = Recorder::default();
        for (ms, act) in done.clone() {
            recorder.note(ms, act);
        }
        let text = recorder.write("Set", &project, 2_100);
        assert!(text.contains("\n    time: 2027-01-01T07:59:55\n"), "{text}");
        assert!(text.contains("\n    battery: no\n"), "{text}");
        assert_eq!(played(&project, &text), (done.to_vec(), 2_100));
    }
}
