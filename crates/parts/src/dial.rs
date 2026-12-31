use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use protobench_contracts::{State, Unfit, Value};

/// A number shared with a part: what a person sets on it, such as how far the
/// wall in front of a sensor is, or what it shows, such as where a servo wants
/// to go.
#[derive(Debug, Clone, Default)]
pub struct Dial(Arc<AtomicU64>);

impl Dial {
    /// A dial at some value.
    pub fn new(value: f64) -> Self {
        let dial = Self::default();
        dial.set(value);
        dial
    }

    /// What it is at.
    pub fn get(&self) -> f64 {
        f64::from_bits(self.0.load(Ordering::Relaxed))
    }

    /// Turns it.
    pub fn set(&self, value: f64) {
        self.0.store(value.to_bits(), Ordering::Relaxed);
    }
}

/// Kept and put back in place: whoever holds one goes on seeing this.
impl State for Dial {
    fn save(&self, to: &mut Vec<u8>) {
        self.get().to_state(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.set(f64::from_state(from)?);
        Ok(())
    }
}
