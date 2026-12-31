//! What a signal is made of, and what a filter does to each frequency. How it
//! is measured is in `protobench-instruments` and in `protobench-project`.

use crate::feature::{Feature, on_desk};

#[cfg(not(target_arch = "wasm32"))]
mod tools;

/// What it adds.
pub(crate) const FEATURE: Feature = Feature::new("spectrum").tools(on_desk!(tools::TOOLS));
