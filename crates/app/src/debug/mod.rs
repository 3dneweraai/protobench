//! Looking inside a program that runs: the way back from its instructions to
//! the lines a person wrote, and where it stops for them to look.

#![cfg_attr(
    target_arch = "wasm32",
    expect(
        dead_code,
        reason = "a browser has no compiler, so nothing there goes by lines"
    )
)]

pub(crate) mod chip;
#[cfg(not(target_arch = "wasm32"))]
mod dwarf;
#[cfg(not(target_arch = "wasm32"))]
mod elf;
mod held;
mod kinds;
mod map;
mod read;
mod steps;

pub(crate) use held::{DATA, Held, Image};
pub(crate) use kinds::Kind;
pub(crate) use map::{Map, Space, Variable};
pub(crate) use read::{FLAGS, Reading, Unread, flags, place_of};
pub(crate) use steps::{Debugger, Why, levels};
// What is told in words, to an assistant.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use {read::listing, steps::Level};

#[cfg(test)]
pub(crate) mod tests;
