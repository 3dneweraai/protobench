//! A run done again from what was written of it, as fast as this computer
//! goes, on a bench that nobody touches meanwhile. What the window makes of a
//! run is made of this one too: what is wrong with it, the traces, what the
//! board said.

use protobench_contracts::Time;
use protobench_project::{Act, Replay};
use web_time::Instant;

use super::{Sim, Terminal};
use crate::Opened;

/// After so many steps what is known to be wrong is looked at again, as at
/// each picture of a run that is seen.
const LOOKS: u32 = 16;

/// See the module.
pub(crate) struct Again {
    sim: Box<Sim>,
    replay: Replay,
    steps: u32,
}

/// How far it is.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Went {
    /// There is more to do again.
    On,
    /// All of it was, and it went as it had gone; or it did not, and this is
    /// another run. `None` when that is not known.
    Through(Option<bool>),
    /// Something that could be done then cannot be now.
    Wrong(String),
}

impl Again {
    /// The project as it was when the power came, and what was done to it. It
    /// remembers the run in at most so many bytes, to go back in it, and what
    /// these points do.
    pub(crate) fn new(
        first: Opened,
        replay: Replay,
        most: usize,
        watched: &[Terminal],
    ) -> Result<Self, String> {
        let mut sim = Box::new(Sim::new(first)?);
        sim.watch(watched);
        sim.remember(Some(most));
        let steps = 0;
        Ok(Self { sim, replay, steps })
    }

    /// Goes on for so many seconds of this computer.
    pub(crate) fn go(&mut self, budget: f64) -> Went {
        let started = Instant::now();
        while started.elapsed().as_secs_f64() < budget {
            let Some(act) = self.replay.next_act() else {
                let sum = self.replay.sum();
                let same = sum.map(|sum| self.sim.built.sum() == Some(sum));
                self.look();
                return Went::Through(same);
            };
            if let Err(error) = self.act(act) {
                return Went::Wrong(error);
            }
        }
        Went::On
    }

    /// The simulated seconds that were done, and all there are.
    pub(crate) fn seconds(&self) -> (f64, f64) {
        let (at, to) = self.replay.reached();
        let of = |time: Time| (time - Time::ZERO).as_secs_f64();
        (of(at), of(to))
    }

    fn act(&mut self, act: Act) -> Result<(), String> {
        let sim = &mut *self.sim;
        let is_run = matches!(act, Act::Run(_));
        match &act {
            Act::Count => {
                // It counts by itself.
                sim.note();
                self.steps += 1;
                if self.steps.is_multiple_of(LOOKS) {
                    self.look();
                }
                return Ok(());
            }
            Act::Set(part, kind) => {
                if let Some(part) = sim.opened.project.parts.get_mut(*part) {
                    part.kind = *kind;
                }
            }
            Act::Type(bytes) => {
                let line = String::from_utf8_lossy(bytes);
                let now = sim.built.bench.now().as_ps();
                sim.heard.typed_at(now, line.trim_end_matches('\n'));
            }
            _ => {}
        }
        let is_of_fire = matches!(act, Act::Burn(..) | Act::Replace(_));
        sim.built.act(act).map_err(|error| error.to_string())?;
        if is_run {
            sim.collect();
        }
        if is_of_fire {
            sim.record.note_burnt(&sim.built);
        }
        Ok(())
    }

    fn look(&mut self) {
        self.sim.listen();
        self.sim.check();
    }

    /// The bench at the end of the run, standing still.
    pub(crate) fn sim(self) -> Sim {
        let mut sim = *self.sim;
        if let Some(past) = sim.past() {
            sim.go_to(past.to);
        } else {
            // Nothing was run.
            sim.running = false;
        }
        sim
    }
}

impl Sim {
    /// All that was done to the bench since the power came, and the project as
    /// it was then, called and drawn as it is now. `None` when it is more than
    /// is kept.
    pub(crate) fn replay(&self) -> Option<(Opened, Replay)> {
        let (project, replay) = self.built.replay(&self.opened.project)?;
        let program = self.opened.program.clone();
        Some((Opened { project, program }, replay))
    }

    /// Takes the place of another bench: the pace is the person's.
    pub(crate) fn follows(&mut self, before: &Self) {
        (self.speed, self.budget) = (before.speed, before.budget);
        self.lets_burn = before.lets_burn;
    }
}

#[cfg(test)]
mod tests;
