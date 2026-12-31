//! What a person does on the bench, and what must then be true, written in a
//! file and tried as often as anyone wants.
//!
//! ```yaml
//! name: The button turns the light on
//! steps:
//!   - expect: { D1: dark }
//!   - press: S1
//!   - expect:
//!       D1: lit
//!       pin 8: high
//!     within: 100 ms
//!   - release: S1
//! ```
//!
//! Time in it is that of the simulation, a millisecond at a time from when the
//! board is turned on. The bench is a calculation with nothing of the computer
//! it is made on, no clock and no chance: a scenario tried twice, on two
//! computers, one of them ten times as fast, does the same things at the same
//! instants and ends the same.
//!
//! [`read`] reads a file against the project it is about, and says what is
//! wrong with it by its lines. [`run()`] tries a scenario with no window. A
//! [`Play`] is for who has a bench already, a window: it goes a millisecond at a
//! time on any [`Stage`], and [`run()`] is one of them that goes to its end.

mod amount;
mod expect;
mod judge;
mod ledger;
mod pattern;
mod play;
mod player;
mod record;
mod report;
mod run;
mod step;
mod tree;
mod waves;

use std::fmt;

use protobench_project::{Pick, Project, fill};

pub use judge::View;
pub use play::{Play, Stage};
pub use player::{Act, End, Failure, Mark, Missed, Player};
pub use record::Recorder;
pub use report::{Report, Tried};
pub use run::{Outcome, Table, run};
pub use step::Step;
pub use waves::waves;

use expect::Check;
use tree::{Entry, Node, What};

/// Something wrong with a file of scenarios.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flaw {
    /// The line it is on, from 1.
    pub line: usize,
    /// What it is, and how it is written.
    pub said: String,
}

impl Flaw {
    fn new(line: usize, said: impl Into<String>) -> Self {
        Self {
            line,
            said: said.into(),
        }
    }
}

impl fmt::Display for Flaw {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.said)
    }
}

impl std::error::Error for Flaw {}

/// What is done on the bench, and what must be true.
#[derive(Debug, Clone, PartialEq)]
pub struct Scenario {
    /// What it is called.
    pub name: String,
    /// The line of the file it begins on, from 1.
    pub line: usize,
    /// What is done, in order.
    pub steps: Vec<Step>,
    /// What must be true all the while.
    always: Vec<Check>,
    /// Whether what would break something on a real table is let pass.
    allows_danger: bool,
}

/// What a scenario has, in the order it is written.
const HAS: [&str; 4] = ["name", "dangers", "always", "steps"];

/// Reads the scenarios of a file, which `---` parts, for a project. One with
/// no name is called `called`, as its file is. All that is wrong is told, each
/// with its line, in the language `pick` chooses.
pub fn read(
    text: &str,
    called: &str,
    project: &Project,
    pick: Pick,
) -> Result<Vec<Scenario>, Vec<Flaw>> {
    let documents = tree::documents(text, pick).map_err(|flaw| vec![flaw])?;
    let mut all = Vec::new();
    let mut flaws = Vec::new();
    for node in &documents {
        if node.what == What::Nothing {
            continue;
        }
        match scenario(node, called, project, pick) {
            Ok(scenario) => all.push(scenario),
            Err(mut more) => flaws.append(&mut more),
        }
    }
    if flaws.is_empty() && all.is_empty() {
        let said = pick(
            "there is no scenario here: it begins with `steps:`",
            "não há cenário aqui: ele começa com `steps:`",
        );
        flaws.push(Flaw::new(1, said));
    }
    if flaws.is_empty() {
        Ok(all)
    } else {
        Err(flaws)
    }
}

fn scenario(
    node: &Node,
    called: &str,
    project: &Project,
    pick: Pick,
) -> Result<Scenario, Vec<Flaw>> {
    let entries = match &node.what {
        What::Map(entries) => &entries[..],
        _ => &[],
    };
    let get = |key: &str| entries.iter().find(|entry| entry.key == key);
    let mut flaws = Vec::new();
    let is_known = |entry: &&Entry| !HAS.contains(&entry.key.as_str());
    for entry in entries.iter().filter(is_known) {
        let said = pick(
            "a scenario has {has}, and not `{key}`",
            "um cenário tem {has}, e não `{key}`",
        );
        let has = expect::listed(&HAS, pick);
        let said = fill(said, &[("has", &has), ("key", &entry.key)]);
        flaws.push(Flaw::new(entry.line, said));
    }
    let mut name = called.to_owned();
    if let Some(entry) = get("name") {
        match entry.value.text() {
            Some(text) => text.clone_into(&mut name),
            None => flaws.push(Flaw::new(
                entry.line,
                pick("`name` is a text", "`name` é um texto"),
            )),
        }
    }
    let mut allows_danger = false;
    if let Some(entry) = get("dangers") {
        allows_danger = entry.value.text() == Some("allowed");
        if !allows_danger {
            let said = pick(
                "`dangers` is `allowed`, for a circuit that is meant to be wrong; left out, a \
                 scenario fails when something would break on a real table",
                "`dangers` é `allowed`, para um circuito que é errado de propósito; sem isso, um \
                 cenário falha quando algo estragaria numa mesa de verdade",
            );
            flaws.push(Flaw::new(entry.line, said));
        }
    }
    let mut always = Vec::new();
    if let Some(entry) = get("always") {
        match expect::checks(project, &entry.value, pick) {
            Ok(checks) => always = checks,
            Err(flaw) => flaws.push(flaw),
        }
    }
    let mut steps = Vec::new();
    if let Some(entry) = get("steps") {
        match step::steps(project, &entry.value, pick) {
            Ok(all) => steps = all,
            Err(mut more) => flaws.append(&mut more),
        }
    } else {
        let said = pick(
            "a scenario has `steps:`, a list of what is done and expected",
            "um cenário tem `steps:`, uma lista do que se faz e se espera",
        );
        flaws.push(Flaw::new(node.line, said));
    }
    if flaws.is_empty() {
        Ok(Scenario {
            name,
            line: node.line,
            steps,
            always,
            allows_danger,
        })
    } else {
        flaws.sort_by_key(|flaw| flaw.line);
        Err(flaws)
    }
}
