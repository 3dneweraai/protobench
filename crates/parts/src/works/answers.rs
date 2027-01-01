//! Parts that answer the program by their legs, and keep nothing of their own.

use protobench_contracts::{Engine, EngineError, State, Unfit};

use super::{Setting, Works, at};
use crate::{Asked, Dht, Dial, Motion, Ranger, ShiftRegister, Sort};

/// The state of what drives its legs is all there is.
macro_rules! stateless {
    ($name:ty) => {
        impl State for $name {
            fn save(&self, _: &mut Vec<u8>) {}

            fn restore(&mut self, _: &mut &[u8]) -> Result<(), Unfit> {
                Ok(())
            }
        }
    };
}
stateless!(Distance);
stateless!(Seeing);
stateless!(Air);
stateless!(Shifts);

/// An HC-SR04.
#[derive(Debug)]
pub(super) struct Distance(Dial);

impl Distance {
    pub(super) fn new(settings: &[Setting]) -> Self {
        Self(Dial::new(at(settings, "cm")))
    }
}

impl Works for Distance {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        Some(Box::new(Ranger::new(self.0.clone())))
    }

    fn set(&mut self, settings: &[Setting]) -> Result<(), EngineError> {
        self.0.set(at(settings, "cm"));
        Ok(())
    }
}

/// An HC-SR501.
#[derive(Debug)]
pub(super) struct Seeing(Dial);

impl Seeing {
    pub(super) fn new(settings: &[Setting]) -> Self {
        Self(Dial::new(at(settings, "moving")))
    }
}

impl Works for Seeing {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        Some(Box::new(Motion::new(self.0.clone())))
    }

    fn set(&mut self, settings: &[Setting]) -> Result<(), EngineError> {
        self.0.set(at(settings, "moving"));
        Ok(())
    }
}

/// A DHT11 or a DHT22: how warm the air is, and how damp.
#[derive(Debug)]
pub(super) struct Air {
    sort: Sort,
    warm: Dial,
    damp: Dial,
    asked: Asked,
}

impl Air {
    pub(super) fn new(sort: Sort, settings: &[Setting]) -> Self {
        Self {
            sort,
            warm: Dial::new(at(settings, "celsius")),
            damp: Dial::new(at(settings, "humidity")),
            asked: Asked::default(),
        }
    }
}

impl Works for Air {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        let (warm, damp) = (self.warm.clone(), self.damp.clone());
        let dht = Dht::telling(self.sort, warm, damp, self.asked.clone());
        Some(Box::new(dht))
    }

    fn set(&mut self, settings: &[Setting]) -> Result<(), EngineError> {
        self.warm.set(at(settings, "celsius"));
        self.damp.set(at(settings, "humidity"));
        Ok(())
    }

    fn asked(&self) -> Option<&Asked> {
        Some(&self.asked)
    }
}

/// A 74HC595.
#[derive(Debug)]
pub(super) struct Shifts;

impl Works for Shifts {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        Some(Box::new(ShiftRegister::new()))
    }
}
