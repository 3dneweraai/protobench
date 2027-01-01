//! Feeling what is wired to the pins of a real Uno, and telling where it is
//! not what the project says.
//!
//! A small program of ours goes to the board and does one thing at a time, as
//! it is asked: it pulls a pin up through 35 kΩ, or holds it low, and says
//! which others felt it. The same program runs on the simulated board, with
//! the circuit of the project, and what it says there is what the real one
//! should. Where they differ, every single thing that a hand gets wrong is
//! tried on the simulated circuit, a wire that is not there, an LED the wrong
//! way round, a leg one row over, and what tells the same as the board is what
//! the person is told to look at.
//!
//! What may be done to which pin is worked out first, by [`Plan`]: see
//! `docs/wiring-test.md`.

pub mod compare;
mod expect;
mod faults;
mod judge;
mod plan;
mod protocol;
mod run;
mod shape;
mod simulated;
#[cfg(any(test, feature = "fake"))]
mod table;
#[cfg(test)]
mod tests;
pub mod visit;
mod ways;
mod words;

use protobench_engine_avr::Model;

pub use faults::Fault;
pub use judge::{Found, Judge, Verdict};
pub use plan::{Left, Plan, Refusal};
pub use protocol::{Answer, PINS, Seen, Step, pin_of};
pub use run::{Failure, Heard, run};
pub use simulated::Simulated;
#[cfg(any(test, feature = "fake"))]
pub use table::Table;

/// The chip the programs that go to a board from here are for.
const OURS: Model = Model::Atmega328p;

/// The program that goes to the board, `firmware/selftest.c` compiled.
pub const FIRMWARE: &str = include_str!("../firmware/selftest.hex");
