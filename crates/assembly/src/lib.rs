//! A project built on a real table: what a careful person does, one thing at a
//! time, from the empty desk to the cable that gives it power.
//!
//! The bench and a table are not the same. A display that on the bench reaches
//! the breadboard by a cable takes a wire for each leg, and a push button has
//! four legs and not two. So the first thing here is the project [as it is
//! built](Assembly::project): the same circuit, with what a hand has to hold.
//! The steps are of that one, and once all of them are done it is on the table.
//!
//! The order is written down in `docs/assembly.md`.

mod drawing;
mod order;
mod paper;
mod table;
#[cfg(test)]
mod tests;
mod words;

use protobench_project::{Project, Terminal};

pub use words::{Note, Spot, Words};

/// What the steps are grouped by, in the order they are done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Stage {
    /// The boards, which all else is placed from.
    Boards,
    /// The parts.
    Parts,
    /// The wires that carry signals.
    Signals,
    /// Those of ground.
    Ground,
    /// Those of the 5 V, with the one from the pin of the board the last.
    Supply,
    /// Looking it over, and the cable.
    Power,
}

/// What one step puts on the table. Parts and wires are by index, in
/// [`Assembly::project`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum What {
    /// The Arduino.
    Board,
    /// The breadboard.
    Breadboard,
    /// A part.
    Part(usize),
    /// A wire.
    Wire(usize),
    /// The USB cable.
    Cable,
}

/// One step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Step {
    /// What it is done with.
    pub stage: Stage,
    /// What it puts on the table.
    pub what: What,
}

/// How a project is built on a table.
#[derive(Debug, Clone, PartialEq)]
pub struct Assembly {
    project: Project,
    /// The holes that legs with no name in the project take, by part.
    spare: Vec<Vec<Terminal>>,
    steps: Vec<Step>,
}

impl Assembly {
    /// Works out the steps for a project.
    pub fn new(project: &Project) -> Self {
        let (project, spare) = table::as_built(project);
        let steps = order::steps(&project);
        Self {
            project,
            spare,
            steps,
        }
    }

    /// The project as it is on the table with every step done: the same
    /// circuit, with a wire for each leg of what stands beside the breadboard,
    /// and room for the legs a button and a switch really have.
    pub fn project(&self) -> &Project {
        &self.project
    }

    /// Every step, in order.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// What is on the table with the first `done` steps done. The breadboard
    /// is there only from its own step on.
    pub fn built(&self, done: usize) -> Project {
        let mut built = Project {
            parts: Vec::new(),
            wires: Vec::new(),
            // One that stands on it is nowhere without it.
            breadboard: self.project.board.is_on_breadboard(),
            ..self.project.clone()
        };
        let done = self.steps.iter().take(done).map(|step| step.what);
        let mut done: Vec<What> = done.collect();
        // In the order of the project, whatever the order they were done in.
        done.sort_unstable_by_key(|what| match what {
            What::Part(n) | What::Wire(n) => *n,
            _ => 0,
        });
        for what in done {
            match what {
                What::Breadboard => built.breadboard = true,
                What::Part(n) => built.parts.extend(self.project.parts.get(n).cloned()),
                What::Wire(n) => built.wires.extend(self.project.wires.get(n).cloned()),
                What::Board | What::Cable => {}
            }
        }
        built
    }

    /// The holes a part takes that the project does not name: the other two
    /// legs of a button, each joined to one that is named, and the third one of
    /// a switch, joined to nothing.
    pub fn spare(&self, part: usize) -> &[Terminal] {
        self.spare.get(part).map_or(&[], Vec::as_slice)
    }
}
