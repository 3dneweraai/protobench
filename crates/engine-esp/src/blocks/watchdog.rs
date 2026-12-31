use protobench_contracts::state;

use crate::pace::NEVER;

/// What a stage of a watchdog that is over does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bite {
    /// It asks for an interrupt.
    Interrupt,
    /// The processor starts again.
    Processor,
    /// All but what is always on does.
    System,
    /// All does.
    Chip,
}

/// A watchdog of four stages: the main ones and the one that is always on
/// differ in how their registers are laid out, and not in this.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Watchdog {
    /// What each stage does, 0 for nothing, and how many of its counts it
    /// lasts.
    pub(crate) does: [u32; 4],
    pub(crate) lasts: [u32; 4],
    pub(crate) is_on: bool,
    stage: usize,
    /// When the stage began, and the ticks of 1024 counts: some of its clocks
    /// are no whole number of ticks.
    since: u64,
    slow: u64,
}

state!(value Watchdog { does, lasts, is_on, stage, since, slow });

impl Watchdog {
    /// How long a count lasts, in ticks for 1024 of them.
    pub(crate) fn count(&mut self, slow: u64) {
        self.slow = slow;
    }

    /// Whoever it watches is alive.
    pub(crate) fn feed(&mut self, now: u64) {
        self.stage = 0;
        self.since = now;
    }

    pub(crate) fn next(&self) -> u64 {
        if self.is_on {
            // One that is told to last nothing lasts a count, for time to go on.
            let counts = self.lasts[self.stage].max(1);
            let lasts = u128::from(counts) * u128::from(self.slow) / 1024;
            self.since
                .saturating_add(u64::try_from(lasts).unwrap_or(NEVER).max(1))
        } else {
            NEVER
        }
    }

    /// Its stage is over.
    pub(crate) fn turn(&mut self, now: u64) -> Option<Bite> {
        let does = self.does[self.stage];
        self.stage = (self.stage + 1) % 4;
        self.since = now;
        Some(match does {
            1 => Bite::Interrupt,
            2 => Bite::Processor,
            3 => Bite::System,
            4 => Bite::Chip,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stage_that_lasts_nothing_does_not_hold_time() {
        let mut dog = Watchdog {
            is_on: true,
            ..Watchdog::default()
        };
        for slow in [0, 1, 12 * 1024] {
            dog.count(slow);
            dog.feed(5);
            assert!(dog.next() > 5);
            assert_eq!(dog.turn(dog.next()), None);
            assert!(dog.next() > 6);
        }
    }
}
