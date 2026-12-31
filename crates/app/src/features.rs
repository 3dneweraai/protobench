//! Every feature of the window, in the order of the alphabet. This is the one
//! list of them: a new one is one more line of it, and its `mod` in `lib.rs`.

use crate::feature::Feature;

pub(crate) static FEATURES: &[&Feature] = &[
    &crate::above::FEATURE,
    &crate::accuracy::FEATURE,
    &crate::again::FEATURE,
    &crate::analyzer::FEATURE,
    &crate::arrange::FEATURE,
    &crate::assembly::FEATURE,
    &crate::assistant::FEATURE,
    &crate::bars::FEATURE,
    &crate::before::FEATURE,
    &crate::bench::FEATURE,
    &crate::board::FEATURE,
    &crate::callouts::FEATURE,
    &crate::carry::FEATURE,
    &crate::code::FEATURE,
    #[cfg(not(target_arch = "wasm32"))]
    &crate::company::FEATURE,
    &crate::copies::FEATURE,
    &crate::files::FEATURE,
    #[cfg(not(target_arch = "wasm32"))]
    &crate::fits::FEATURE,
    &crate::generator::FEATURE,
    #[cfg(target_arch = "wasm32")]
    &crate::guest::FEATURE,
    &crate::hurts::FEATURE,
    &crate::inspect::FEATURE,
    &crate::language::FEATURE,
    #[cfg(not(target_arch = "wasm32"))]
    &crate::mcp::FEATURE,
    &crate::monitor::FEATURE,
    &crate::newer::FEATURE,
    &crate::notes::FEATURE,
    &crate::overlay::FEATURE,
    &crate::palette::FEATURE,
    &crate::panels::FEATURE,
    &crate::past::FEATURE,
    &crate::problems::FEATURE,
    &crate::projects::FEATURE,
    &crate::reports::FEATURE,
    &crate::run::FEATURE,
    &crate::scenarios::FEATURE,
    &crate::schematic::FEATURE,
    &crate::scope::FEATURE,
    &crate::select::FEATURE,
    &crate::selftest::FEATURE,
    #[cfg(target_arch = "wasm32")]
    &crate::sent::FEATURE,
    &crate::sharing::FEATURE,
    &crate::shelf::FEATURE,
    &crate::shopping::FEATURE,
    &crate::sides::FEATURE,
    &crate::sound::FEATURE,
    &crate::spectrum::FEATURE,
    &crate::timeline::FEATURE,
    &crate::together::FEATURE,
    &crate::versions::FEATURE,
    &crate::visit::FEATURE,
    &crate::why::FEATURE,
];
