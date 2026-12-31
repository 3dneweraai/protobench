//! A scenario tried with no window: the bench goes as fast as this computer
//! simulates it, and what it tells is the same on any other.

use std::sync::Arc;
use std::time::Duration;

use protobench_contracts::{Span, Time};
use protobench_core::{BenchError, Moment, ProbeId};
use protobench_project::{
    Built, Did, Facts, Finding, Pick, Problem, Project, Record, Terminal, build, fill, findings,
};
use web_time::Instant;

use crate::{Act, End, Mark, Play, Scenario, Stage, View};

/// The bench goes, and is looked at, this much at a time, as in the window.
const STEP: Span = Span::from_ms(1);
/// How often what is wrong with the circuit is looked for, in milliseconds.
const LOOK: u64 = 20;
/// How often the clock of whoever waits is looked at, in milliseconds.
const CLOCK: u64 = 64;

/// A bench with nobody at the window.
#[derive(Debug)]
pub struct Table {
    project: Project,
    built: Built,
    record: Record,
    facts: Facts,
    findings: Vec<Finding>,
    /// What was typed before the program listened.
    unsent: Vec<u8>,
    ms: u64,
}

impl Table {
    /// A project with its program, just turned on.
    pub fn new(project: Project, program: &[u16]) -> Result<Self, Problem> {
        let built = build(&project, program)?;
        let record = Record::default();
        let facts = record.facts();
        Ok(Self {
            findings: findings(&project, Some(&facts)),
            facts,
            record,
            built,
            project,
            unsent: Vec::new(),
            ms: 0,
        })
    }

    /// It as it is now.
    pub fn view(&self) -> View<'_> {
        View {
            project: &self.project,
            built: &self.built,
            record: &self.record,
            findings: &self.findings,
        }
    }

    /// What is wrong with it, the worst first, as far as it has run.
    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }

    /// What is on it, set as it is now.
    pub fn project(&self) -> &Project {
        &self.project
    }

    /// Does what a person would.
    pub fn act(&mut self, act: &Act) -> Result<(), BenchError> {
        match act {
            Act::Hold {
                part,
                key: Some(key),
                down,
            } => self.built.press_key(*part, *key, *down),
            Act::Hold { part, down, .. } => self.built.press(*part, *down),
            Act::Set { part, kind } => {
                self.built.set(*part, *kind)?;
                if let Some(part) = self.project.parts.get_mut(*part) {
                    part.kind = *kind;
                }
                self.look();
                Ok(())
            }
            Act::Type(line) => {
                self.unsent.extend_from_slice(line.as_bytes());
                self.unsent.push(b'\n');
                self.send();
                Ok(())
            }
        }
    }

    /// Watches a pin from now on. `None` for one that cannot be.
    pub(crate) fn watch(&mut self, pin: Terminal) -> Option<ProbeId> {
        self.built.watch(pin)
    }

    /// What a probe saw since this was last asked.
    pub(crate) fn seen(&mut self, probe: ProbeId) -> Vec<Moment> {
        self.built.bench.seen(probe)
    }

    /// Sends what was typed, once the board listens: a person waits for it to
    /// start.
    fn send(&mut self) {
        if !self.unsent.is_empty() && self.built.serial.framing().listens {
            let bytes = std::mem::take(&mut self.unsent);
            self.built.serial.send(self.built.bench.now(), &bytes);
        }
    }

    /// Looks again for what is wrong, when the run told something new.
    fn look(&mut self) {
        self.facts = self.record.facts();
        self.findings = findings(&self.project, Some(&self.facts));
    }

    /// Goes on for a millisecond, and answers what went on in it and what the
    /// board said.
    pub fn pass(&mut self) -> Result<(Did, Vec<u8>), BenchError> {
        self.ms += 1;
        let until = Time::ZERO + Span::from_ps(self.ms * STEP.as_ps());
        self.built.run_until(until)?;
        self.send();
        let did = self.built.did();
        self.record.note(&self.project, &self.built, &did);
        if self.ms.is_multiple_of(LOOK) && self.record.facts() != self.facts {
            self.look();
        }
        Ok((did, self.built.serial.take()))
    }
}

/// What came of a scenario. It has nothing of the computer it was tried on:
/// tried again, there or on another, it is equal to this.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// What the scenario is called.
    pub name: String,
    /// The line of the file it begins on, from 1.
    pub line: usize,
    /// How it ended.
    pub end: End,
    /// How long it went for, in simulated milliseconds.
    pub ms: u64,
    /// Each step: its line, what it says, and how it stands.
    pub steps: Vec<(usize, String, Mark)>,
    /// The last lines the board said, the oldest first.
    pub said: Vec<String>,
    /// What was done, and at which simulated millisecond: done again on the
    /// same project, it leads to the same bench.
    pub done: Vec<(u64, Act)>,
}

impl Outcome {
    /// Whether all that must be true was.
    pub fn is_passed(&self) -> bool {
        self.end == End::Passed
    }
}

/// Tries a scenario on a project with its program, from when it is turned on.
/// Past `most`, on the clock of whoever waits, it stops where it is, and what
/// it answers then depends on how fast this computer is.
pub fn run(
    project: &Project,
    program: &[u16],
    scenario: &Arc<Scenario>,
    pick: Pick,
    most: Option<Duration>,
) -> Outcome {
    let mut play = Play::new(Arc::clone(scenario), pick);
    match Table::new(project.clone(), program) {
        Ok(mut table) => {
            let until = most.and_then(|most| Instant::now().checked_add(most));
            while !play.is_over() {
                play.go(&mut table);
                let ms = play.player().ms();
                if ms.is_multiple_of(CLOCK) && until.is_some_and(|at| Instant::now() > at) {
                    let said = pick(
                        "it was stopped after {ms} ms of the bench: simulating it took too long",
                        "foi parado depois de {ms} ms da bancada: simular estava demorando demais",
                    );
                    play.stop(fill(said, &[("ms", &ms.to_string())]));
                }
            }
        }
        Err(problem) => play.stop(problem.to_string()),
    }
    play.outcome()
}

impl Stage for Table {
    fn view(&self) -> View<'_> {
        Table::view(self)
    }

    fn act(&mut self, act: &Act) -> Result<(), String> {
        Table::act(self, act).map_err(|error| error.to_string())
    }

    fn pass(&mut self) -> Result<(Did, Vec<u8>), String> {
        Table::pass(self).map_err(|error| error.to_string())
    }
}
