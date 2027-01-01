//! The Wi-Fi around the bench, for a board whose chip has a radio: what an
//! assistant asks of it, and what is told of what went on in it.

use crate::feature::{Feature, on_desk};

#[cfg(not(target_arch = "wasm32"))]
mod steps;
#[cfg(not(target_arch = "wasm32"))]
mod tools;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use steps::{DOES, read, tell};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("wifi").tools(on_desk!(tools::TOOLS));
