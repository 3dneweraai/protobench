//! The same program on a real board and on the simulated one: what each says
//! and does, side by side, and where they part.

mod levels;
mod likely;
mod shadow;
#[cfg(test)]
mod tests;
mod text;

use std::time::Duration;

use protobench_contracts::{Span, Time};
use protobench_project::{Built, Project, build};

pub use levels::{Levels, Parting};
pub use likely::{Likely, Pin, by_levels, by_text, pins};
pub use shadow::{NoShadow, Shadow, Used, shadow};
pub use text::{Like, Line, Lines, Pair, first_apart, pairs};

/// The simulated board running a program, for what it says.
#[derive(Debug)]
pub struct Twin {
    built: Built,
}

impl Twin {
    /// The board of a project, just turned on, with a program. `None` when it
    /// makes no circuit.
    pub fn new(project: &Project, program: &[u16]) -> Option<Self> {
        let built = build(project, program).ok()?;
        Some(Self { built })
    }

    /// Goes on for this long, and answers what it said meanwhile. `None` once
    /// it stopped for good.
    pub fn go(&mut self, time: Duration) -> Option<Vec<u8>> {
        let micros = u64::try_from(time.as_micros()).unwrap_or(u64::MAX);
        let until = self.built.bench.now() + Span::from_us(micros.min(HOUR));
        self.built.run_until(until).ok()?;
        Some(self.built.serial.take())
    }

    /// How long it has been on.
    pub fn clock(&self) -> Duration {
        let on = self.built.bench.now() - Time::ZERO;
        Duration::from_micros(on.as_ps() / 1_000_000)
    }

    /// What is on its bench.
    pub fn built(&self) -> &Built {
        &self.built
    }
}

/// An hour in microseconds: more than anybody asks for at once.
const HOUR: u64 = 3_600_000_000;
