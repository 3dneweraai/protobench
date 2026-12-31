//! The scenarios of a project: what a person does on the bench and what must
//! then be true, tried by itself. How one is written is in
//! `docs/scenarios.md`.

use crate::feature::{Feature, on_desk};

/// What they add to the window.
pub(crate) const FEATURE: Feature =
    Feature::new("scenarios").tools(on_desk!(crate::mcp::scenarios::TOOLS));
