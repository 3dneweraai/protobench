//! The ESP32 family of Espressif, simulated from the flash image a build
//! makes.
//!
//! The chips differ in their processor (RISC-V in the ESP32-C3, Xtensa in the
//! ESP32 and the ESP32-S3) and in where their peripherals are, and share most
//! of what those peripherals do. The processor is apart from the rest for
//! that: [`riscv`] knows nothing of what is on its bus.

pub mod riscv;

mod blocks;
mod c3;
mod memory;
mod pace;
mod radio;
mod rom;

pub use c3::{ChipError, Esp32c3};
pub use rom::RomError;
