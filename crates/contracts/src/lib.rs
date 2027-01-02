//! The contracts between the core and everything that simulates something.
//!
//! This crate has no dependencies and is meant to change as little as possible:
//! an engine written in Rust, a C library behind FFI and a separate process all
//! look the same from here.
#![no_std]
extern crate alloc;

mod circuit;
mod engine;
mod kept;
mod signal;
mod time;
mod units;
mod uses;

pub use circuit::{
    Change, Circuit, DiodeModel, Element, ElementId, FieldModel, Netlist, NodeId, PortId, Side,
    Steering, TransistorModel,
};
pub use engine::{
    Capability, Descriptor, Engine, EngineError, Fidelity, Input, Output, PinId, PinInfo,
    Requirement, Stop, Unmet,
};
pub use kept::{State, Unfit, Value};
pub use signal::{Drive, Level, Thresholds};
pub use time::{Clock, Span, Time};
pub use units::{Ampere, Coulomb, Farad, Henry, Hertz, Joule, Ohm, Volt, Watt};
pub use uses::{PinUse, Reads};

/// Version of these contracts, `(major, minor)`. While major is 0 they may
/// still change; 1.0 freezes them.
pub const CONTRACT_VERSION: (u16, u16) = (0, 4);
