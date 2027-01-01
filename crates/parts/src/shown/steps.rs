//! How the steps of a motor go.

use protobench_contracts::{Unfit, Value};

/// How the steps of a motor go, for whoever tells of them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Steps {
    /// How many it was told to take and did not, less than none when it was to
    /// go backwards.
    pub lost: f64,
    /// Whether coils of it that undo each other are on together.
    pub is_clashing: bool,
}

/// An `f64` and a `u32`, as the code of a part tells them.
impl Value for Steps {
    fn to_state(&self, to: &mut Vec<u8>) {
        self.lost.to_state(to);
        u32::from(self.is_clashing).to_state(to);
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        let lost = f64::from_state(from)?;
        Ok(Self {
            // What is no number of steps is nothing to tell.
            lost: lost.is_finite().then_some(lost).ok_or(Unfit)?,
            is_clashing: u32::from_state(from)? != 0,
        })
    }
}
