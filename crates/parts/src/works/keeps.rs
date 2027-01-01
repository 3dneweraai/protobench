//! Parts that keep something, and go on with it while the board is off.

use protobench_contracts::{Engine, EngineError, state};

use super::{Setting, Works, at};
use crate::{Asked, Clock, ClockChip, ClockHand, I2c};

/// A clock with a battery of its own.
#[derive(Debug)]
pub(super) struct Hours {
    chip: ClockChip,
    hand: ClockHand,
}
state!(struct Hours { hand } leaves { chip });

impl Hours {
    pub(super) fn new(chip: ClockChip, settings: &[Setting]) -> Self {
        let hand = ClockHand::new(
            at(settings, "time"),
            at(settings, "battery") != 0.0,
            at(settings, "celsius"),
        );
        Self { chip, hand }
    }
}

impl Works for Hours {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        let clock = Clock::held(self.chip, self.hand.clone());
        Some(Box::new(I2c::new("clock-i2c", clock)))
    }

    fn set(&mut self, settings: &[Setting]) -> Result<(), EngineError> {
        self.hand.set_battery(at(settings, "battery") != 0.0);
        self.hand.set(at(settings, "time"));
        self.hand.set_celsius(at(settings, "celsius"));
        Ok(())
    }

    fn asked(&self) -> Option<&Asked> {
        Some(self.hand.asked())
    }

    fn clock(&self) -> Option<&ClockHand> {
        Some(&self.hand)
    }
}
