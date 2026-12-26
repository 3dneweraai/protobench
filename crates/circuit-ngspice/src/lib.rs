//! Circuits solved by ngspice, for what the built-in solver refuses: anything
//! with a memory, such as a capacitor.
//!
//! ngspice is a C library, and it is loaded while running: nothing links it, so
//! the program works without it. A browser cannot load one, and there this
//! crate is empty.
#![cfg(not(target_arch = "wasm32"))]

mod circuit;
mod library;

pub use circuit::Ngspice;
