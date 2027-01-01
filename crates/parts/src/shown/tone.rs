//! What something that sounds is given to sound with.

use std::sync::{
    Arc,
    atomic::{AtomicU32, AtomicU64, Ordering},
};

use protobench_contracts::{Span, State, Time, Unfit, Value};

/// How the voltage across a buzzer goes up and down, for whoever sounds it
/// or tells of it.
#[derive(Debug, Clone, Default)]
pub struct Tone(Arc<Given>);

#[derive(Debug, Default)]
struct Given {
    /// How many times it went up.
    rises: AtomicU64,
    /// When it last did, and how long after the time before, in picoseconds.
    last: AtomicU64,
    period: AtomicU64,
    /// By how much it went up, in millivolts.
    swing: AtomicU32,
}

impl Tone {
    /// One that was never given anything.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many times the voltage went up since the start.
    pub fn rises(&self) -> u64 {
        self.0.rises.load(Ordering::Relaxed)
    }

    /// By how much it last went up, in volts.
    pub fn swing(&self) -> f64 {
        f64::from(self.0.swing.load(Ordering::Relaxed)) / 1e3
    }

    /// The note it is given at `now`, in hertz: by the time between the last
    /// two times it went up. None once it is late for the next by as long
    /// again, and for what is slower than 20 times a second, which is heard
    /// as ticks.
    pub fn hertz(&self, now: Time) -> Option<f64> {
        let period = self.0.period.load(Ordering::Relaxed);
        let last = Time::ZERO + Span::from_ps(self.0.last.load(Ordering::Relaxed));
        let slowest = Span::from_ms(50).as_ps();
        if self.rises() < 2 || period == 0 || period > slowest {
            return None;
        }
        let since = if now > last { (now - last).as_ps() } else { 0 };
        #[allow(clippy::cast_precision_loss)]
        (since <= period * 2).then_some(1e12 / period as f64)
    }
}

/// Kept and put back in place: whoever holds one goes on seeing this.
impl State for Tone {
    fn save(&self, to: &mut Vec<u8>) {
        for kept in [&self.0.rises, &self.0.last, &self.0.period] {
            kept.load(Ordering::Relaxed).to_state(to);
        }
        self.0.swing.load(Ordering::Relaxed).to_state(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        for kept in [&self.0.rises, &self.0.last, &self.0.period] {
            kept.store(u64::from_state(from)?, Ordering::Relaxed);
        }
        self.0
            .swing
            .store(u32::from_state(from)?, Ordering::Relaxed);
        Ok(())
    }
}
