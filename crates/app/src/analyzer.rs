//! The logic analyzer: what the lines of a circuit did, change by change, and
//! what was said on them. What it measures by is in `protobench-instruments`.

use crate::feature::{Feature, on_desk};

#[cfg(not(target_arch = "wasm32"))]
mod tools;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use tools::{ms, run, too_long};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("analyzer").tools(on_desk!(tools::TOOLS));
