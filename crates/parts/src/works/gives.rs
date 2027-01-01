//! Parts that feed the others.

use protobench_contracts::{Engine, State, Unfit};

use super::{Setting, Works, at};
use crate::Adapter;

/// A supply that goes in the wall.
#[derive(Debug)]
pub(super) struct Supply {
    volts: f64,
}

/// All there is to keep of it is kept with what drives its legs.
impl State for Supply {
    fn save(&self, _: &mut Vec<u8>) {}

    fn restore(&mut self, _: &mut &[u8]) -> Result<(), Unfit> {
        Ok(())
    }
}

impl Supply {
    pub(super) fn new(settings: &[Setting]) -> Self {
        Self {
            volts: at(settings, "volts"),
        }
    }
}

impl Works for Supply {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        Some(Box::new(Adapter::new(self.volts)))
    }
}
