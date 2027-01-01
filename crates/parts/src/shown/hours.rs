//! The time a clock keeps.

use protobench_contracts::state;

use crate::{Asked, Dial};

/// What a clock shows, and how often it was read, for whoever tells of it.
/// Cloned, it is the same clock.
#[derive(Debug, Clone)]
pub struct Hours {
    /// In seconds since 2000, or below 0 while it stands still.
    at: Dial,
    asked: Asked,
}
state!(struct Hours { at, asked });

impl Hours {
    /// One that stands still, and that nobody read.
    pub fn new() -> Self {
        Self {
            at: Dial::new(-1.0),
            asked: Asked::default(),
        }
    }

    /// What it shows, in seconds since 2000, to the second. `None` while it
    /// stands still.
    pub fn shown(&self) -> Option<f64> {
        // What is no number is no time.
        Some(self.at.get()).filter(|at| at.is_finite() && *at >= 0.0)
    }

    /// How often it was read.
    pub fn asked(&self) -> &Asked {
        &self.asked
    }
}

impl Default for Hours {
    fn default() -> Self {
        Self::new()
    }
}
