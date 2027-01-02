//! All that was done to a bench since the power came, and nothing of what it
//! was: enough to do the whole run again on another bench made of the same
//! project and the same program, and little enough to be kept always.

use std::collections::VecDeque;

use protobench_contracts::Time;
use protobench_core::BenchError;

use super::{Act, Spot, Stretch, Tape, cut, push};
use crate::{Built, Generator, Kind, Project, Replay, Wireless};

/// Past so many stretches it is let go of. A run at full speed is one of them
/// between two things a person does.
const MOST: usize = 50_000;

/// See the module.
#[derive(Debug)]
pub(in crate::build) struct Log {
    acts: VecDeque<Stretch>,
    /// How many acts there are, and when the last was over.
    place: u64,
    at: Time,
    /// How each part was set, what each generator played and what there was
    /// around, when the power came.
    kinds: Vec<Kind>,
    generators: Vec<Generator>,
    network: Option<Wireless>,
    /// Whether all of it is there.
    is_whole: bool,
    /// Whether the bench is where a run that went wrong left it.
    is_lost: bool,
}

impl Built {
    /// Writes down from now on all that is done to the bench, for
    /// [`Built::replay`]. It is asked right after it was built of `project`,
    /// before anything is done, and costs next to nothing.
    pub fn write_down(&mut self, project: &Project) {
        self.log = Some(Box::new(Log {
            acts: VecDeque::new(),
            place: 0,
            at: self.bench.now(),
            kinds: project.parts.iter().map(|part| part.kind).collect(),
            generators: project.generators.clone(),
            network: project.network.clone(),
            is_whole: self.bench.now() == Time::ZERO,
            is_lost: false,
        }));
    }

    /// All that was done to the bench since the power came, up to the end of
    /// the run, also when it went back in it; and the project as it was then,
    /// of what it is now. `None` when that was not written down, or is more
    /// than is kept.
    pub fn replay(&self, project: &Project) -> Option<(Project, Replay)> {
        let log = self.log.as_ref().filter(|log| log.is_whole)?;
        let mut first = project.clone();
        for (part, kind) in first.parts.iter_mut().zip(&log.kinds) {
            part.kind = *kind;
        }
        first.generators.clone_from(&log.generators);
        first.network.clone_from(&log.network);
        // What it came to is told by the bench, when it is there.
        let is_there = !log.is_lost && !self.is_behind();
        let sum = is_there.then(|| self.sum()).flatten();
        let acts = log.acts.iter().map(|acts| acts.acts.clone()).collect();
        Some((first, Replay::new(acts, sum)))
    }

    /// A number that is another one when anything on the bench is.
    pub fn sum(&self) -> Option<u64> {
        let mut state = Vec::new();
        self.snapshot(&mut state).ok()?;
        // FNV-1a.
        let sum = state.iter().fold(0xcbf2_9ce4_8422_2325, |sum: u64, byte| {
            (sum ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
        Some(sum)
    }

    /// Does one of the acts of a [`Replay`], and remembers it as any other.
    pub fn act(&mut self, act: Act) -> Result<(), BenchError> {
        self.begins();
        let done = self.redo(act.clone());
        if done.is_ok() {
            self.wrote(act);
        } else {
            self.goes_nowhere();
        }
        done
    }

    /// Writes down an act that was over at `to`.
    pub(super) fn logs(&mut self, act: &Act, to: Time) {
        let Some(log) = &mut self.log else { return };
        // It is somewhere again once it went back.
        let went_back = |tape: &Tape| tape.spot != Spot::Nowhere;
        log.is_lost &= !self.tape.as_deref().is_some_and(went_back);
        if !log.is_whole || log.is_lost {
            return;
        }
        push(&mut log.acts, log.place, log.at, act.clone(), to);
        (log.place, log.at) = (log.place + 1, to);
        if log.acts.len() > MOST {
            (log.acts, log.is_whole) = (VecDeque::new(), false);
        }
    }

    /// The last acts, so many, never were: it goes on from before them.
    pub(super) fn log_drops(&mut self, count: u64, at: Time) {
        if let Some(log) = self.log.as_mut().filter(|log| log.is_whole) {
            log.place = log.place.saturating_sub(count);
            log.at = at;
            cut(&mut log.acts, log.place);
        }
    }

    /// A run went wrong: nothing leads to where the bench is.
    pub(super) fn goes_nowhere(&mut self) {
        if let Some(tape) = &mut self.tape {
            tape.spot = Spot::Nowhere;
        }
        if let Some(log) = &mut self.log {
            log.is_lost = true;
        }
    }

    /// What it remembers is about to be another thing. From where a run that
    /// went wrong left it, there is no way back any more.
    pub(super) fn log_forgets(&mut self) {
        self.go_on();
        if let Some(log) = &mut self.log {
            log.is_whole &= !log.is_lost;
        }
    }
}
