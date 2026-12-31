//! Generators: a wave or a message on a point of the circuit, with no program
//! for it. What they play, and how, is in `protobench-instruments`.

use crate::feature::{Feature, on_desk};

#[cfg(not(target_arch = "wasm32"))]
mod tools;

/// What they add.
pub(crate) const FEATURE: Feature = Feature::new("generator").tools(on_desk!(tools::TOOLS));
