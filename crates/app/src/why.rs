//! Why something on the bench does not do what was expected of it: each thing
//! on the way to it, and the first that is missing.

use crate::feature::{Feature, on_desk};

#[cfg(not(target_arch = "wasm32"))]
mod tools;

/// What it adds.
pub(crate) const FEATURE: Feature = Feature::new("why").tools(on_desk!(tools::TOOLS));
