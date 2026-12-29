use core::ops::{Add, Sub};

use crate::Hertz;

const PS_PER_SEC: u64 = 1_000_000_000_000;

/// An instant of simulated time, in picoseconds since the start.
///
/// An integer on purpose: a float loses precision as the run gets longer. 64
/// bits hold a little over 213 days.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Time(u64);

/// A length of simulated time, in picoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Span(u64);

impl Time {
    /// The start of the simulation.
    pub const ZERO: Self = Self(0);
    /// The last instant that can be expressed.
    pub const MAX: Self = Self(u64::MAX);

    /// From picoseconds since the start.
    pub const fn from_ps(ps: u64) -> Self {
        Self(ps)
    }

    /// Picoseconds since the start.
    pub const fn as_ps(self) -> u64 {
        self.0
    }
}

impl Span {
    /// From picoseconds.
    pub const fn from_ps(ps: u64) -> Self {
        Self(ps)
    }

    /// From nanoseconds.
    pub const fn from_ns(ns: u64) -> Self {
        Self(ns * 1_000)
    }

    /// From microseconds.
    pub const fn from_us(us: u64) -> Self {
        Self(us * 1_000_000)
    }

    /// From milliseconds.
    pub const fn from_ms(ms: u64) -> Self {
        Self(ms * 1_000_000_000)
    }

    /// In picoseconds.
    pub const fn as_ps(self) -> u64 {
        self.0
    }

    /// In seconds, for energy and for display. Never feed it back into time.
    #[allow(clippy::cast_precision_loss)]
    pub fn as_secs_f64(self) -> f64 {
        self.0 as f64 / PS_PER_SEC as f64
    }
}

impl Add<Span> for Time {
    type Output = Self;
    /// Saturates at [`Time::MAX`].
    fn add(self, span: Span) -> Self {
        Self(self.0.saturating_add(span.0))
    }
}

impl Sub for Time {
    type Output = Span;
    /// Zero when `earlier` is in fact later.
    fn sub(self, earlier: Self) -> Span {
        Span(self.0.saturating_sub(earlier.0))
    }
}

/// Converts cycles of one clock into time and back.
///
/// Each conversion starts from the cycle count, never from the previous
/// instant, so a period that is not a whole number of picoseconds (240 MHz)
/// does not drift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    frequency: Hertz,
    /// Its period, when that is a whole number of picoseconds, or 0: with it,
    /// a conversion fits in 64 bits.
    period: u64,
}

impl Clock {
    /// A clock whose cycle 0 is at [`Time::ZERO`].
    pub const fn new(frequency: Hertz) -> Self {
        let hz = frequency.get();
        let period = if PS_PER_SEC.is_multiple_of(hz) {
            PS_PER_SEC / hz
        } else {
            0
        };
        Self { frequency, period }
    }

    /// Its frequency.
    pub const fn frequency(self) -> Hertz {
        self.frequency
    }

    /// The instant at which `cycles` cycles have elapsed, rounded down to the
    /// picosecond. Saturates at [`Time::MAX`].
    #[inline]
    pub fn time_of(self, cycles: u64) -> Time {
        if self.period != 0 {
            return Time(cycles.saturating_mul(self.period));
        }
        let ps = u128::from(cycles) * u128::from(PS_PER_SEC) / u128::from(self.frequency.get());
        Time(u64::try_from(ps).unwrap_or(u64::MAX))
    }

    /// How many whole cycles have elapsed at `time`; the inverse of
    /// [`Clock::time_of`].
    #[inline]
    pub fn cycles_at(self, time: Time) -> u64 {
        if let Some(cycles) = time.0.checked_div(self.period) {
            return cycles;
        }
        let scaled = (u128::from(time.0) + 1) * u128::from(self.frequency.get()) - 1;
        u64::try_from(scaled / u128::from(PS_PER_SEC)).unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(hz: u64) -> Clock {
        Clock::new(Hertz::new(hz).unwrap())
    }

    #[test]
    fn a_long_run_does_not_drift() {
        // One hour at 240 MHz, whose period is 4166.66… ps.
        let hour = 3_600;
        assert_eq!(
            clock(240_000_000).time_of(240_000_000 * hour),
            Time::from_ps(hour * PS_PER_SEC)
        );
    }

    #[test]
    fn a_whole_period_converts_as_any_other() {
        for hz in [1, 32_000, 8_000_000, 16_000_000, 1_000_000_000_000] {
            let fast = clock(hz);
            assert_ne!(fast.period, 0, "{hz} Hz");
            let slow = Clock { period: 0, ..fast };
            for n in [
                0,
                1,
                2,
                62_499,
                62_500,
                62_501,
                1 << 40,
                u64::MAX - 1,
                u64::MAX,
            ] {
                let time = Time::from_ps(n);
                assert_eq!(fast.time_of(n), slow.time_of(n), "{hz} Hz, {n}");
                assert_eq!(fast.cycles_at(time), slow.cycles_at(time), "{hz} Hz, {n}");
            }
        }
        assert_eq!(clock(240_000_000).period, 0);
    }

    #[test]
    fn cycles_and_time_are_inverses() {
        for hz in [32_768, 16_000_000, 240_000_000, 2_400_000_000] {
            for cycles in [0, 1, 2, 3, 7, 1_000_003, 987_654_321] {
                let at = clock(hz).time_of(cycles);
                assert_eq!(clock(hz).cycles_at(at), cycles, "{hz} Hz");
                if cycles > 0 {
                    let before = Time::from_ps(at.as_ps() - 1);
                    assert_eq!(clock(hz).cycles_at(before), cycles - 1, "{hz} Hz");
                }
            }
        }
    }
}
