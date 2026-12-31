//! A RISC-V processor of 32 bits: integers, multiplication and the compressed
//! instructions (RV32IMC), as in the ESP32-C3.

#[cfg(test)]
mod against;
mod cpu;
#[cfg(test)]
mod named;
mod op;
mod run;
#[cfg(test)]
mod tests;

pub use cpu::{Cpu, Fault};
pub use op::{Kind, Op, decode};
pub use run::{Bus, Left, Pieces, Refused};
