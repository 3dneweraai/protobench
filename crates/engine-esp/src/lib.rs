//! The ESP32 family of Espressif, simulated from the flash image a build
//! makes.
//!
//! The chips differ in their processor (RISC-V in the ESP32-C3, Xtensa in the
//! ESP32 and the ESP32-S3) and in where their peripherals are, and share most
//! of what those peripherals do. The processor is apart from the rest for
//! that: [`riscv`] and [`xtensa`] know nothing of what is on their bus. Nothing
//! here is an ESP32 yet: its processor is, and what is around it is not.

// A register holds the low bits of what is written there, and what a register
// or an address gives fits a place in memory.
#![allow(clippy::cast_possible_truncation)]
// Registers read best in the order of their addresses, as in the manual.
#![allow(clippy::match_same_arms)]

pub mod riscv;
pub mod xtensa;

mod blocks;
mod c3;
mod chip;
mod esp32;
mod memory;
mod pace;
mod radio;
mod rom;

pub use c3::Esp32c3;
pub use chip::{Chip, ChipError};
pub use esp32::Esp32;
pub use rom::RomError;
