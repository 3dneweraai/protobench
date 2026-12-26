//! The contracts between the core and everything that simulates something.
//!
//! This crate has no dependencies and is meant to change as little as possible:
//! an engine written in Rust, a C library behind FFI and a separate process all
//! look the same from here.
#![no_std]
extern crate alloc;

mod engine;
mod signal;
mod time;
mod units;

pub use engine::{
    Capability, Descriptor, Engine, EngineError, Fidelity, Input, Output, PinId, PinInfo,
    Requirement, Stop, Unmet,
};
pub use signal::{Drive, Level, Thresholds};
pub use time::{Clock, Span, Time};
pub use units::{Ampere, Hertz, Joule, Ohm, Volt, Watt};

/// Version of these contracts, `(major, minor)`. While major is 0 they may
/// still change; 1.0 freezes them.
pub const CONTRACT_VERSION: (u16, u16) = (0, 1);
