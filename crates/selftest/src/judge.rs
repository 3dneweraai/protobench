//! What is wrong on the table, from what the board said.

use std::collections::{HashMap, HashSet};

use protobench_project::{Netlist, Project, Terminal};

use crate::{
    Fault, Heard, Plan,
    expect::{Care, Cost, Forecast},
    faults::{all, with},
    protocol::pin_of,
    shape::Shape,
    ways::Ways,
};

/// The most things that are looked for, one after the other.
const ROUNDS: usize = 3;
/// Of the circuits that look likely, how many are looked at again with care.
const LIKELY: usize = 12;

/// One thing that is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// What it may be: any of these makes a board say just this, and from its
    /// pins there is no telling which. The one to look at first is first.
    pub may_be: Vec<Fault>,
}

/// What came of a test.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Verdict {
    /// All that the board can feel is as the project says.
    Right {
        /// The parts it cannot feel: one that is missing would change nothing.
        unfelt_parts: Vec<usize>,
        /// The wires it cannot feel.
        unfelt_wires: Vec<usize>,
    },
    /// Some is not.
    Wrong {
        /// What it is, as far as it was worked out.
        found: Vec<Found>,
        /// The pins that say something none of that explains.
        unexplained: Vec<Terminal>,
    },
}

impl Verdict {
    /// Whether nothing is wrong only because the board feels nothing of this
    /// project: not one of its parts and wires would be missed.
    pub fn is_blind(&self, project: &Project) -> bool {
        let Self::Right {
            unfelt_parts,
            unfelt_wires,
        } = self
        else {
            return false;
        };
        unfelt_parts.len() == project.parts.len() && unfelt_wires.len() == project.wires.len()
    }
}

#[derive(Debug, Clone, Copy)]
enum Doing {
    /// Trying each fault on a typical board.
    Guessing,
    /// Trying the likely ones with care.
    Weighing,
    /// Seeing what would be felt if it was missing.
    Covering,
    Over,
}

/// Works out what is wrong, a little at a time: each step tries one thing on
/// the simulated circuit, and takes some hundredths of a second.
#[derive(Debug)]
pub struct Judge {
    project: Project,
    plan: Plan,
    heard: Heard,
    doing: Doing,
    /// What a board says with all that was found so far.
    now: Forecast,
    cost: Cost,
    /// What is still to be tried, and what was, with how it did.
    left: Vec<Fault>,
    tried: Vec<(Cost, Fault)>,
    count: usize,
    /// What each circuit that was tried says: most of what a hand gets wrong
    /// comes to one of a few.
    known: HashMap<(Shape, Care), Option<Forecast>>,
    found: Vec<Found>,
    unfelt: Vec<Fault>,
}

impl Judge {
    /// Of a board that should be wired as `project`, and said `heard` when
    /// asked what `plan` asks. `None` when the project makes no circuit.
    pub fn new(project: &Project, plan: &Plan, heard: Heard) -> Option<Self> {
        let now = Forecast::new(project, plan, Care::Full)?;
        let cost = now.against(&heard);
        let mut judge = Self {
            project: project.clone(),
            plan: plan.clone(),
            heard,
            doing: Doing::Covering,
            now,
            cost,
            left: missing(project),
            tried: Vec::new(),
            count: 0,
            known: HashMap::new(),
            found: Vec::new(),
            unfelt: Vec::new(),
        };
        if cost.misses > 0 {
            judge.guess();
        }
        judge.count = judge.left.len();
        Some(judge)
    }

    /// Whether all it can feel is right, which is known from the start.
    pub fn is_right(&self) -> bool {
        self.found.is_empty() && self.cost.misses == 0
    }

    /// How many things it tried of those it is to try now.
    pub fn progress(&self) -> (usize, usize) {
        (self.count.saturating_sub(self.left.len()), self.count)
    }

    /// Tries one more thing. Answers once it is over.
    pub fn step(&mut self) -> Option<Verdict> {
        match (self.doing, self.left.pop()) {
            (Doing::Guessing, Some(fault)) => self.try_one(fault, Care::Quick),
            (Doing::Guessing, None) => self.weigh(),
            (Doing::Weighing, Some(fault)) => self.try_one(fault, Care::Full),
            (Doing::Weighing, None) => self.settle(),
            (Doing::Covering, Some(fault)) => self.cover(fault),
            (Doing::Covering, None) => self.doing = Doing::Over,
            (Doing::Over, _) => return Some(self.verdict()),
        }
        None
    }

    /// Goes on to the end at once.
    pub fn finish(mut self) -> Verdict {
        loop {
            if let Some(verdict) = self.step() {
                return verdict;
            }
        }
    }

    /// The first of what each thing found may be.
    fn taken(&self) -> Vec<Fault> {
        let first = |found: &Found| found.may_be.first().copied();
        self.found.iter().filter_map(first).collect()
    }

    /// Starts on what may explain what is not explained yet.
    fn guess(&mut self) {
        self.doing = Doing::Guessing;
        self.tried.clear();
        let pins = self.now.missed(&self.heard);
        let taken = self.taken();
        let there = with(&self.project, &taken).unwrap_or_else(|| self.project.clone());
        let netlist = Netlist::new(&there);
        let about = Ways::new(&there).about(&pins);
        let is_about = |at: &Terminal| match netlist.of_terminal(*at) {
            Some(net) => about.get(net).copied().unwrap_or_default(),
            // A pin with nothing on it, which said something all the same.
            None => pins.iter().any(|pin| pin_of(*pin) == *at),
        };
        let mut left = all(&self.project);
        left.retain(|fault| !taken.contains(fault) && fault.at(&self.project).iter().any(is_about));
        self.left = left;
        self.count = self.left.len();
    }

    /// What a board says with some things wrong. `None` when that could not be.
    fn forecast(&mut self, faults: &[Fault], care: Care) -> Option<&Forecast> {
        let wrong = with(&self.project, faults)?;
        let known = self.known.entry((Shape::of(&wrong), care));
        let forecast = known.or_insert_with(|| Forecast::new(&wrong, &self.plan, care));
        forecast.as_ref()
    }

    fn try_one(&mut self, fault: Fault, care: Care) {
        let mut faults = self.taken();
        faults.push(fault);
        let forecast = self.forecast(&faults, care).cloned();
        if let Some(forecast) = forecast {
            self.tried.push((forecast.against(&self.heard), fault));
        }
    }

    fn weigh(&mut self) {
        self.doing = Doing::Weighing;
        self.tried
            .sort_by_key(|(cost, fault)| (cost.misses, fault.rank()));
        let least = self.tried.first().map_or(0, |(cost, _)| cost.misses);
        let taken = self.taken();
        let mut shapes = HashSet::new();
        self.left.clear();
        for (cost, fault) in std::mem::take(&mut self.tried) {
            // A typical board misses a little more than one looked at with
            // care.
            if cost.misses > least + 3 {
                break;
            }
            let faults: Vec<Fault> = taken.iter().copied().chain([fault]).collect();
            let shape = with(&self.project, &faults).map(|wrong| Shape::of(&wrong));
            if shapes.contains(&shape) || shapes.len() < LIKELY {
                shapes.insert(shape);
                self.left.push(fault);
            }
        }
        self.count = self.left.len();
    }

    /// Takes what explains the most, if anything explains more than nothing.
    fn settle(&mut self) {
        let best = self.tried.iter().map(|(cost, _)| cost.misses).min();
        let Some(best) = best.filter(|best| *best < self.cost.misses) else {
            self.doing = Doing::Over;
            return;
        };
        let mut same = std::mem::take(&mut self.tried);
        same.retain(|(cost, _)| cost.misses == best);
        same.sort_by_key(|(cost, fault)| (fault.rank(), cost.vague));
        let may_be = same.into_iter().map(|(_, fault)| fault).collect();
        self.found.push(Found { may_be });
        let taken = self.taken();
        if let Some(now) = self.forecast(&taken, Care::Full).cloned() {
            self.cost = now.against(&self.heard);
            self.now = now;
        }
        if self.cost.misses > 0 && self.found.len() < ROUNDS {
            self.guess();
        } else {
            self.doing = Doing::Over;
        }
    }

    fn cover(&mut self, fault: Fault) {
        let without = self.forecast(&[fault], Care::Full).cloned();
        if !without.is_some_and(|without| self.now.is_apart_from(&without)) {
            self.unfelt.push(fault);
        }
    }

    fn verdict(&self) -> Verdict {
        if self.is_right() {
            let sorted = |mut all: Vec<usize>| {
                all.sort_unstable();
                all
            };
            return Verdict::Right {
                unfelt_parts: sorted(self.unfelt.iter().filter_map(Fault::part).collect()),
                unfelt_wires: sorted(self.unfelt.iter().filter_map(Fault::wire).collect()),
            };
        }
        let pins = self.now.missed(&self.heard);
        Verdict::Wrong {
            found: self.found.clone(),
            unexplained: pins.into_iter().map(pin_of).collect(),
        }
    }
}

/// Each part and each wire, not there.
fn missing(project: &Project) -> Vec<Fault> {
    let parts = project.parts.iter().enumerate();
    let parts = parts.filter(|(_, part)| !part.is_loose());
    let parts = parts.map(|(part, _)| Fault::Missing { part });
    let wires = (0..project.wires.len()).map(|wire| Fault::NoWire { wire });
    parts.chain(wires).collect()
}
