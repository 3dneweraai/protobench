//! What went on on the wire of what is asked and answers.

use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use protobench_contracts::{State, Unfit, Value};

/// What went on on the wire of a sensor, for whoever tells of it.
#[derive(Debug, Clone, Default)]
pub struct Asked(Arc<[AtomicU32; 3]>);

impl Asked {
    /// How many times it answered.
    pub fn answered(&self) -> u32 {
        self.0[0].load(Ordering::Relaxed)
    }

    /// How many times the wire was held low for less than it takes as a
    /// question.
    pub fn too_short(&self) -> u32 {
        self.0[1].load(Ordering::Relaxed)
    }

    /// How many times it was asked before it woke.
    pub fn too_soon(&self) -> u32 {
        self.0[2].load(Ordering::Relaxed)
    }
}

/// Kept and put back in place: whoever holds one goes on seeing this.
impl State for Asked {
    fn save(&self, to: &mut Vec<u8>) {
        for count in &*self.0 {
            count.load(Ordering::Relaxed).to_state(to);
        }
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        for count in &*self.0 {
            count.store(u32::from_state(from)?, Ordering::Relaxed);
        }
        Ok(())
    }
}
