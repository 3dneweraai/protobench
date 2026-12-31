//! A real board on a table against the project: whether it is wired as the
//! project says, and where what it does parts from the simulated one.

use crate::feature::{Feature, on_desk};

#[cfg(not(target_arch = "wasm32"))]
mod tools;

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("selftest").tools(on_desk!(tools::TOOLS));
