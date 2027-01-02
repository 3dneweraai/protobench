//! A run in a text: all that was done to a bench since the power came, for
//! another bench to do it again, on another computer or another day. It goes
//! with the project it is of, and says which version of itself it is:
//!
//! ```json
//! { "version": 1, "acts": [{ "steps": [1000000000, 250] }, { "press": [2, true] }], "sum": "9f3c..." }
//! ```
//!
//! Times are in picoseconds. `sum` is of all that was on the bench at the end:
//! whoever does the run again knows by it whether it went the same.

use protobench_contracts::{Span, State, Time};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    Generator, Kind, OnAir, Project,
    build::{Act, Acts},
};

/// The version of the text. A newer one is not read.
const VERSION: u64 = 1;
/// The longest that is run at once. What is longer was not written here, and
/// would hold whoever does it again.
const LONGEST: Span = Span::from_ms(10_000);

/// See the module.
#[derive(Debug, Clone, PartialEq)]
pub struct Replay {
    acts: Vec<Acts>,
    sum: Option<u64>,
    /// The next one: in which of them, and which of that.
    next: (usize, u64),
    /// When the ones before it were over.
    at: Time,
    to: Time,
}

/// An act, as it is written.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Told {
    /// So many times it ran for as long, and was counted.
    Steps(u64, u64),
    Run(u64),
    Settle,
    Count,
    Press(usize, bool),
    Key(usize, usize, bool),
    Set(usize, Kind),
    Burn(usize, f64),
    Replace(usize),
    Type(Vec<u8>),
    Generate(usize, Generator),
    Air(OnAir),
}

impl From<&Acts> for Told {
    fn from(acts: &Acts) -> Self {
        let act = match acts {
            Acts::Steps(long, count) => return Self::Steps(long.as_ps(), *count),
            Acts::One(act) => act,
        };
        match act {
            Act::Run(until) => Self::Run(until.as_ps()),
            Act::Settle => Self::Settle,
            Act::Count => Self::Count,
            Act::Press(part, down) => Self::Press(*part, *down),
            Act::Key(part, key, down) => Self::Key(*part, *key, *down),
            Act::Set(part, kind) => Self::Set(*part, **kind),
            Act::Burn(part, by) => Self::Burn(*part, *by),
            Act::Replace(part) => Self::Replace(*part),
            Act::Type(bytes) => Self::Type(bytes.to_vec()),
            Act::Generate(generator, now) => Self::Generate(*generator, (**now).clone()),
            Act::Air(what) => Self::Air((**what).clone()),
        }
    }
}

impl Told {
    /// The act, when it is one that can be done then to what is in `project`,
    /// which is as it is then.
    fn act(self, project: &mut Project, at: Time) -> Option<Acts> {
        let act = match self {
            Self::Steps(long, count) => {
                let is_one = long > 0 && count > 0 && long <= LONGEST.as_ps();
                return is_one.then_some(Acts::Steps(Span::from_ps(long), count));
            }
            Self::Run(until) => {
                let long = until.checked_sub(at.as_ps())?;
                (long <= LONGEST.as_ps()).then_some(Act::Run(Time::from_ps(until)))?
            }
            Self::Settle => Act::Settle,
            Self::Count => Act::Count,
            Self::Press(part, down) => {
                let kind = project.parts.get(part)?.kind;
                let is_pressed = kind.package().presses.is_some();
                is_pressed.then_some(Act::Press(part, down))?
            }
            Self::Key(part, key, down) => {
                let is_key = !project.parts.get(part)?.kind.package().keys.is_empty();
                (is_key && key < crate::Keys::COUNT).then_some(Act::Key(part, key, down))?
            }
            Self::Set(part, kind) => {
                kind.check().ok()?;
                let is = &mut project.parts.get_mut(part)?.kind;
                // Only what a hand sets is another: the part is the same.
                let mut hand = Vec::new();
                kind.save(&mut hand);
                let mut same = *is;
                same.restore(&mut &hand[..]).ok()?;
                *is = kind;
                (same == kind).then_some(Act::Set(part, Box::new(kind)))?
            }
            Self::Burn(part, by) => {
                project.parts.get(part)?;
                by.is_finite().then_some(Act::Burn(part, by))?
            }
            Self::Replace(part) => {
                project.parts.get(part)?;
                Act::Replace(part)
            }
            Self::Type(bytes) => Act::Type(bytes.into()),
            Self::Generate(generator, now) => {
                let is = project.generators.get_mut(generator)?;
                // Where its outputs go is as it was built.
                let is_same = is.to == now.to;
                is.clone_from(&now);
                (is_same && project.check().is_ok())
                    .then(|| Act::Generate(generator, now.into()))?
            }
            Self::Air(what) => {
                what.check().ok()?;
                Act::Air(what.into())
            }
        };
        Some(Acts::One(act))
    }
}

/// When they are over, when they begin then.
fn over(acts: &Acts, at: Time) -> Option<Time> {
    Some(match acts {
        Acts::Steps(long, count) => {
            Time::from_ps(at.as_ps().checked_add(long.as_ps().checked_mul(*count)?)?)
        }
        Acts::One(Act::Run(until)) => *until,
        Acts::One(_) => at,
    })
}

impl Default for Replay {
    /// A bench that nothing was done to.
    fn default() -> Self {
        Self::new(Vec::new(), None)
    }
}

impl Replay {
    pub(crate) fn new(acts: Vec<Acts>, sum: Option<u64>) -> Self {
        let to = acts
            .iter()
            .fold(Time::ZERO, |at, acts| over(acts, at).unwrap_or(at));
        Self {
            acts,
            sum,
            next: (0, 0),
            at: Time::ZERO,
            to,
        }
    }

    /// What is written of it.
    pub fn write(&self) -> Value {
        let acts: Vec<Told> = self.acts.iter().map(Told::from).collect();
        let mut told = json!({ "version": VERSION, "acts": acts });
        if let Some(sum) = self.sum {
            told["sum"] = format!("{sum:016x}").into();
        }
        told
    }

    /// Reads one, of a run of this project. Refuses what could not have been
    /// done to it.
    pub fn read(told: &Value, project: &Project) -> Result<Self, String> {
        match told["version"].as_u64() {
            Some(version) if version <= VERSION => {}
            Some(version) => return Err(format!("run {version} needs a newer Protobench")),
            None => return Err("the run says no version".to_owned()),
        }
        let acts = project.within(|| Vec::<Told>::deserialize(&told["acts"]));
        let acts = acts.map_err(|e| e.to_string())?;
        let (mut project, mut at) = (project.clone(), Time::ZERO);
        let mut read = Vec::with_capacity(acts.len());
        for (n, act) in acts.into_iter().enumerate() {
            let act = act.act(&mut project, at);
            let then = act.and_then(|act| Some((over(&act, at)?, act)));
            let wrong = || format!("act {n} of the run is none that this project can have");
            let (then, act) = then.ok_or_else(wrong)?;
            at = then;
            read.push(act);
        }
        let sum = told["sum"].as_str();
        let sum = sum.and_then(|sum| u64::from_str_radix(sum, 16).ok());
        Ok(Self::new(read, sum))
    }

    /// The next act, once the ones before it were done.
    pub fn next_act(&mut self) -> Option<Act> {
        let (nth, inside) = self.next;
        let act = match self.acts.get(nth)? {
            Acts::One(act) => {
                self.next = (nth + 1, 0);
                act.clone()
            }
            Acts::Steps(_, count) if inside % 2 == 1 => {
                let is_last = inside == count * 2 - 1;
                self.next = if is_last {
                    (nth + 1, 0)
                } else {
                    (nth, inside + 1)
                };
                Act::Count
            }
            Acts::Steps(long, _) => {
                self.next = (nth, inside + 1);
                Act::Run(self.at + *long)
            }
        };
        if let Act::Run(until) = act {
            self.at = until;
        }
        Some(act)
    }

    /// When the acts so far were over, and when the last is.
    pub fn reached(&self) -> (Time, Time) {
        (self.at, self.to)
    }

    /// What [`Built::sum`](crate::Built::sum) told at the end, when the bench
    /// was there.
    pub fn sum(&self) -> Option<u64> {
        self.sum
    }
}

#[cfg(test)]
mod tests;
