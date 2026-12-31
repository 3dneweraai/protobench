//! A scenario being played, a millisecond of the bench at a time: whoever has
//! the bench asks what is to be done, does it, and tells what came of it.

use std::sync::Arc;

use protobench_project::{Did, Kind, Pick, Terminal, fill};

use crate::{
    Scenario, View,
    amount::lasting,
    expect::{Check, Subject},
    ledger::{Ledger, Search},
    step::{Expect, Move, Step, between},
};

/// How often a part that is set little by little is set, in milliseconds.
const NOTCH: u64 = 10;
/// How many of the last lines the board said a report has.
const TOLD: usize = 5;

/// Something a person does on the bench.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// Holds down a button, the knob of an encoder or a key of a keypad, or
    /// lets go of it.
    Hold {
        /// The part, by its place in the project.
        part: usize,
        /// The key, of a keypad.
        key: Option<usize>,
        /// Whether it goes down.
        down: bool,
    },
    /// Sets a part.
    Set {
        /// Which, by its place in the project.
        part: usize,
        /// It as it is set.
        kind: Kind,
    },
    /// Types a line to the board, on its serial port.
    Type(String),
}

/// How a scenario ended.
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    /// All of it was done, and all that must be true was.
    Passed,
    /// Something was not as it should be.
    Failed(Failure),
    /// The bench could not go on.
    Broke(String),
}

/// What was not as it should be.
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    /// The line of the file it is about, from 1.
    pub line: usize,
    /// When, in simulated milliseconds.
    pub ms: u64,
    /// The step, on one line. Empty for what goes for the whole scenario.
    pub step: String,
    /// Each thing that was not true.
    pub missed: Vec<Missed>,
    /// What may help to understand it.
    pub hint: Option<String>,
}

/// Something that was not true.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missed {
    /// The line it is written on, from 1.
    pub line: usize,
    /// What should have been, as a sentence with no end.
    pub expected: String,
    /// What there was in its place.
    pub seen: String,
}

/// How a step stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mark {
    /// It was not reached.
    #[default]
    Waiting,
    /// It is being done.
    Doing,
    /// It was done, or was true, at this simulated millisecond.
    Passed(u64),
    /// It was not true, at this one.
    Failed(u64),
}

/// What a look at an expectation answers.
enum Turn {
    Met,
    NotYet,
    Missed,
}

/// A scenario being played.
#[derive(Debug, Clone)]
pub struct Player {
    scenario: Arc<Scenario>,
    pick: Pick,
    ledger: Ledger,
    /// Where it is: the step, the move of that step, and how many
    /// milliseconds went by in it.
    step: usize,
    place: usize,
    gone: u64,
    /// What is expected now: how far each check got, since when all of them
    /// have been true, and for how long they were before they stopped.
    searches: Vec<Search>,
    since: Option<u64>,
    held: Option<u64>,
    /// How far each check of the whole scenario got.
    always: Vec<Search>,
    marks: Vec<Mark>,
    end: Option<End>,
    /// The last the board had said by then.
    said: Vec<String>,
}

impl Player {
    /// One at the start, for a bench that was just turned on. `pick` chooses
    /// the language it tells what is wrong in.
    pub fn new(scenario: Arc<Scenario>, pick: Pick) -> Self {
        let expected = scenario.steps.iter().flat_map(|step| &step.moves);
        let expected = expected.filter_map(|step| match step {
            Move::Expect(expect) => Some(&expect.checks),
            _ => None,
        });
        let all = expected.flatten().chain(&scenario.always);
        let mut parts: Vec<usize> = Vec::new();
        let mut pins: Vec<Terminal> = Vec::new();
        for check in all {
            match check.subject {
                Subject::Part(part) if !parts.contains(&part) => parts.push(part),
                Subject::Pin(pin) if !pins.contains(&pin) => pins.push(pin),
                _ => {}
            }
        }
        Self {
            pick,
            ledger: Ledger::new(&parts, &pins),
            step: 0,
            place: 0,
            gone: 0,
            searches: Vec::new(),
            since: None,
            held: None,
            always: vec![Search::default(); scenario.always.len()],
            marks: vec![Mark::default(); scenario.steps.len()],
            end: None,
            said: Vec::new(),
            scenario,
        }
    }

    /// What is played.
    pub fn scenario(&self) -> &Scenario {
        &self.scenario
    }

    /// How it ended, once it did.
    pub fn end(&self) -> Option<&End> {
        self.end.as_ref()
    }

    /// How each step stands.
    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    /// How many simulated milliseconds it has gone for.
    pub fn ms(&self) -> u64 {
        self.ledger.ms
    }

    /// The last lines the board said, the oldest first: by the end, once
    /// there is one.
    pub fn said(&self) -> Vec<String> {
        if self.end.is_some() {
            return self.said.clone();
        }
        self.ledger.serial.last(TOLD)
    }

    /// Ends it, for the bench could not go on.
    pub fn stop(&mut self, why: String) {
        self.finish(Some(self.step), End::Broke(why));
    }

    /// Takes note of a millisecond that went by: what was counted in it, and
    /// what the board said.
    pub fn note(&mut self, view: &View<'_>, did: &Did, said: &[u8]) {
        self.ledger.note(view.built, did, said);
        self.gone += 1;
    }

    /// Goes as far as it can without time going by, and answers what is to be
    /// done on the bench before the next millisecond, in order. With an
    /// [`end`](Self::end) these are the last there are.
    pub fn turn(&mut self, view: &View<'_>) -> Vec<Act> {
        let mut acts = Vec::new();
        if self.end.is_some() || self.is_broken(view) {
            return acts;
        }
        let scenario = Arc::clone(&self.scenario);
        while let Some(step) = scenario.steps.get(self.step) {
            let Some(next) = step.moves.get(self.place) else {
                self.marks[self.step] = Mark::Passed(self.ledger.ms);
                self.step += 1;
                self.place = 0;
                continue;
            };
            self.marks[self.step] = Mark::Doing;
            match next {
                Move::Wait(ms) => {
                    if self.gone < *ms {
                        return acts;
                    }
                }
                Move::Act(act) => {
                    acts.push(act.clone());
                    self.ledger.act();
                }
                Move::Turn { part, from, to, ms } => {
                    if self.gone == 0 {
                        self.ledger.act();
                    }
                    if self.gone.is_multiple_of(NOTCH) || self.gone >= *ms {
                        #[allow(clippy::cast_precision_loss)]
                        let share = self.gone as f64 / *ms as f64;
                        let kind = between(*from, *to, share).unwrap_or(*to);
                        acts.push(Act::Set { part: *part, kind });
                    }
                    if self.gone < *ms {
                        return acts;
                    }
                    self.ledger.act();
                }
                // What was just done is not seen before time goes by.
                Move::Expect(_) if self.ledger.since_done() == 0 => return acts,
                Move::Expect(expect) => match self.look(expect, view) {
                    Turn::Met => {}
                    Turn::NotYet => return acts,
                    Turn::Missed => {
                        self.miss(step, expect, view);
                        return acts;
                    }
                },
            }
            self.place += 1;
            self.gone = 0;
            self.searches.clear();
            (self.since, self.held) = (None, None);
        }
        self.finish(None, End::Passed);
        acts
    }

    /// Whether what goes for the whole scenario is not true: then it ends.
    fn is_broken(&mut self, view: &View<'_>) -> bool {
        let scenario = Arc::clone(&self.scenario);
        // Before the first millisecond there is nothing to see.
        let always = if self.ledger.ms == 0 {
            &[]
        } else {
            &scenario.always[..]
        };
        let mut missed = Vec::new();
        for (check, search) in always.iter().zip(&mut self.always) {
            if !check.holds(&self.ledger, view, search) {
                missed.push(self::missed(check, &self.ledger, view, self.pick));
            }
        }
        let mut line = missed.first().map(|missed| missed.line);
        if !scenario.allows_danger {
            let check = Check::no_danger(scenario.line);
            if !check.holds(&self.ledger, view, &mut Search::default()) {
                line = line.or(Some(scenario.line));
                missed.push(self::missed(&check, &self.ledger, view, self.pick));
            }
        }
        let Some(line) = line else { return false };
        let failure = Failure {
            line,
            ms: self.ledger.ms,
            step: String::new(),
            missed,
            hint: None,
        };
        self.finish(Some(self.step), End::Failed(failure));
        true
    }

    /// Looks at all that is expected now.
    fn look(&mut self, expect: &Expect, view: &View<'_>) -> Turn {
        if self.searches.is_empty() {
            let start = Search {
                next: self.ledger.serial.found,
                found: 0,
            };
            self.searches = vec![start; expect.checks.len()];
        }
        if self.is_true(expect, view) {
            let since = *self.since.get_or_insert(self.gone);
            if self.gone - since < expect.lasting {
                return Turn::NotYet;
            }
            // What was found of what the board said is behind.
            for (check, search) in expect.checks.iter().zip(&self.searches) {
                if check.takes_lines() {
                    self.ledger.serial.found = search.next;
                }
            }
            return Turn::Met;
        }
        if let Some(since) = self.since.take() {
            self.held = Some(self.gone - since);
        }
        if self.gone < expect.within {
            Turn::NotYet
        } else {
            Turn::Missed
        }
    }

    /// Whether all of it is true now. Each is looked at, also after one that
    /// is not: a line the board said is found as it comes.
    fn is_true(&mut self, expect: &Expect, view: &View<'_>) -> bool {
        let mut all = true;
        for (check, search) in expect.checks.iter().zip(&mut self.searches) {
            all &= check.holds(&self.ledger, view, search);
        }
        all
    }

    /// Ends with what was not true.
    fn miss(&mut self, step: &Step, expect: &Expect, view: &View<'_>) {
        let mut missed = Vec::new();
        for (check, search) in expect.checks.iter().zip(&mut self.searches) {
            if !check.holds(&self.ledger, view, search) {
                missed.push(self::missed(check, &self.ledger, view, self.pick));
            }
        }
        let hint = self.held.map(|held| {
            let said = (self.pick)(
                "It was true for {held}, and it should be for {goal}.",
                "Foi verdade por {held}, e deveria ser por {goal}.",
            );
            let (held, goal) = (lasting(held), lasting(expect.lasting));
            fill(said, &[("held", &held), ("goal", &goal)])
        });
        let failure = Failure {
            line: missed.first().map_or(step.line, |missed| missed.line),
            ms: self.ledger.ms,
            step: step.text.clone(),
            missed,
            hint,
        };
        self.finish(Some(self.step), End::Failed(failure));
    }

    fn finish(&mut self, step: Option<usize>, end: End) {
        if self.end.is_some() {
            return;
        }
        if let Some(mark) = step.and_then(|step| self.marks.get_mut(step)) {
            *mark = Mark::Failed(self.ledger.ms);
        }
        self.said = self.said();
        self.end = Some(end);
    }

    /// Whether what it ended for not being true came true since: for whoever
    /// goes on a little further to tell a program that is late from one that
    /// does not do it. `None` when it did not end so.
    pub fn came_true(&mut self, view: &View<'_>) -> Option<bool> {
        let scenario = Arc::clone(&self.scenario);
        let Some(End::Failed(failure)) = &self.end else {
            return None;
        };
        if failure.step.is_empty() || self.held.is_some() {
            return None;
        }
        let step = scenario.steps.get(self.step)?;
        match step.moves.get(self.place)? {
            Move::Expect(expect) => Some(self.is_true(expect, view)),
            _ => None,
        }
    }

    /// Adds to what it ended with that it came true so many milliseconds
    /// after.
    pub fn tell_late(&mut self, late: u64) {
        let scenario = Arc::clone(&self.scenario);
        let next = scenario.steps.get(self.step);
        let next = next.and_then(|step| step.moves.get(self.place));
        let Some(Move::Expect(expect)) = next else {
            return;
        };
        let Some(End::Failed(failure)) = &mut self.end else {
            return;
        };
        let said = (self.pick)(
            "It came true {late} later: `within: {enough}` waits for it.",
            "Virou verdade {late} depois: `within: {enough}` espera por isso.",
        );
        let enough = lasting(round(expect.within + late));
        let late = lasting(late);
        failure.hint = Some(fill(said, &[("late", &late), ("enough", &enough)]));
    }
}

fn missed(check: &Check, ledger: &Ledger, view: &View<'_>, pick: Pick) -> Missed {
    Missed {
        line: check.line,
        expected: check.expected(pick),
        seen: check.seen(ledger, view, pick),
    }
}

/// A round number of milliseconds, with room to spare.
fn round(ms: u64) -> u64 {
    let enough = ms + ms / 5 + 1;
    let mut unit = 1;
    while enough / unit >= 10 {
        unit *= 10;
    }
    enough.div_ceil(unit) * unit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_that_is_enough_is_a_round_one() {
        for (ms, enough) in [(1, 2), (7, 9), (9, 20), (130, 200), (950, 2_000)] {
            assert_eq!(round(ms), enough, "{ms}");
        }
    }
}
