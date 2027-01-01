//! One time for a chip whose clocks change while it runs.

use protobench_contracts::{Clock, Hertz, Time, state};

/// Ticks in a second of what orders all that happens in a chip. Every clock
/// that comes from the crystal is a whole number of them: 160 MHz is six,
/// 240 MHz four, the 80 MHz of the peripherals twelve, the crystal's own
/// 40 MHz twenty-four.
pub(crate) const TICKS: u64 = 960_000_000;

/// Never.
pub(crate) const NEVER: u64 = u64::MAX;

/// Ticks of the crystal, of the peripherals' clock when the PLL runs, and of
/// the timer of the system.
pub(crate) const CRYSTAL: u64 = TICKS / 40_000_000;
pub(crate) const BUS: u64 = TICKS / 80_000_000;
pub(crate) const SYSTEM: u64 = TICKS / 16_000_000;

/// The clock ticks are counted with, for the bench.
pub(crate) fn clock() -> Clock {
    const FREQUENCY: Hertz = match std::num::NonZeroU64::new(TICKS) {
        Some(ticks) => Hertz(ticks),
        None => unreachable!(),
    };
    Clock::new(FREQUENCY)
}

/// The first tick after an instant.
pub(crate) fn after(time: Time) -> u64 {
    clock().cycles_at(time) + 1
}

/// How the cycles of a processor lie among the ticks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pace {
    /// A cycle and the tick it began at.
    cycle: u64,
    tick: u64,
    /// Ticks in a cycle.
    each: u64,
}

state!(struct Pace { cycle, tick, each });

impl Pace {
    pub(crate) const fn new(each: u64) -> Self {
        Self {
            cycle: 0,
            tick: 0,
            each,
        }
    }

    pub(crate) const fn each(self) -> u64 {
        self.each
    }

    /// When a cycle begins.
    #[inline]
    pub(crate) const fn tick(self, cycle: u64) -> u64 {
        self.tick + (cycle - self.cycle) * self.each
    }

    /// When a cycle begins that may have been before the last change: then it
    /// is that of the change.
    pub(crate) const fn tick_from(self, cycle: u64) -> u64 {
        self.tick + cycle.saturating_sub(self.cycle) * self.each
    }

    /// The first cycle that begins at `tick` or after it.
    pub(crate) const fn cycle(self, tick: u64) -> u64 {
        self.cycle + tick.saturating_sub(self.tick).div_ceil(self.each)
    }

    /// From `cycle` on, a cycle takes another time.
    pub(crate) const fn change(&mut self, cycle: u64, each: u64) {
        *self = Self {
            cycle,
            tick: self.tick(cycle),
            each,
        };
    }
}
