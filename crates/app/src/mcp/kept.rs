//! Where the last runs ended, for a `run` that goes on from there: only so
//! many of them, and none of a project that changed.

use std::{
    fmt,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use crate::{Opened, sim::Sim};

/// The runs that are kept, the oldest first, one for each who asked.
#[derive(Debug)]
pub(super) struct Runs {
    most: usize,
    all: Mutex<Vec<Run>>,
}

/// A run, as it ended.
struct Run {
    who: String,
    /// The project it is of, by its file or as an example, and as it was read.
    of: PathBuf,
    opened: Opened,
    sim: Box<Sim>,
}

impl fmt::Debug for Run {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a run of {} at {} s",
            self.of.display(),
            self.sim.seconds()
        )
    }
}

impl Runs {
    pub(super) const fn new(most: usize) -> Self {
        Self {
            most,
            all: Mutex::new(Vec::new()),
        }
    }

    fn change<T>(&self, change: impl FnOnce(&mut Vec<Run>) -> T) -> T {
        change(&mut self.all.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Keeps how a run ended, in place of the last one of who asked for it.
    /// With too many, the oldest is let go.
    pub(super) fn keep(&self, who: &str, of: PathBuf, opened: Opened, sim: Sim) {
        let run = Run {
            who: who.to_owned(),
            of,
            opened,
            sim: Box::new(sim),
        };
        self.change(|all| {
            all.retain(|run| run.who != who);
            all.push(run);
            if all.len() > self.most {
                all.remove(0);
            }
        });
    }

    /// Lets go of the run of somebody.
    pub(super) fn forget(&self, who: &str) {
        self.change(|all| all.retain(|run| run.who != who));
    }

    /// Takes the last run of somebody, to go on with it: only when it is of
    /// this project, as the project is now.
    pub(super) fn take(&self, who: &str, of: &Path, opened: &Opened) -> Result<Sim, String> {
        self.change(|all| {
            let last = all.iter().position(|run| run.who == who && run.of == of);
            let last = last.ok_or(
                "there is no run of this project to go on from: only the last `run` is kept, and \
                 not one that stopped with an error. Leave out `continue`, to start from power-on",
            )?;
            let run = all.remove(last);
            if run.opened != *opened {
                return Err(
                    "the project changed since its last run, and there is no going on from it: \
                     leave out `continue`, to start from power-on"
                        .to_owned(),
                );
            }
            Ok(*run.sim)
        })
    }
}
