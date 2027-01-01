//! An Xtensa LX6 processor, as the ESP32 has two of: windows of registers,
//! instructions of two and three bytes, loops that cost nothing, a multiplier
//! with an accumulator, booleans, and numbers of 32 bits with a point.

#[cfg(test)]
mod against;
mod cpu;
mod float;
#[cfg(test)]
mod named;
mod op;
mod run;
#[cfg(test)]
mod tests;

pub use cpu::{Cpu, Fault};
pub use op::{Kind, Op, decode};
pub use run::Pieces;
