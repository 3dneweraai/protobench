//! The same circuit with less to it, on a breadboard or without one: what
//! `protobench-arrange` finds, for who asks for it. How it decides is in
//! `docs/arrange.md`.

use crate::feature::{Feature, on_desk};

#[cfg(not(target_arch = "wasm32"))]
mod tools;

/// What it adds.
pub(crate) const FEATURE: Feature = Feature::new("arrange").tools(on_desk!(tools::TOOLS));
