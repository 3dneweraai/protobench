use protobench_contracts::state;

use crate::blocks::{Bite, Block, Each, Timers, bit};

/// Timers of a group: two that are the program's, and one that the system
/// counts its time with.
const TIMERS: usize = 3;
/// Settings of a timer that mean something else to those of other chips.
const APART: u32 = 0x13ff;
/// To ask only when it goes off, by a line of its own.
const EDGE: u32 = 12;
/// How the watchdog asks: it does nothing else with these.
const HOW: u32 = 3 << 21;

const DOG: u32 = 0x48;
const LOCK: u32 = 0x64;
const MEASURE: u32 = 0x68;
const MEASURED: u32 = 0x6c;
const THIRD: u32 = 0x70;
const STEP: u32 = 0x74;
const ASKS: u32 = 0x98;
const KEY: u32 = 0x50d8_3aa1;

/// The clocks it measures, in hertz: the slow one, and the fast one.
const CLOCKS: (u64, u64) = (super::rtc::SLOW, super::efuse::FAST as u64 * 100_000);

/// A group of timers of the ESP32 (chapters 18, 19 and 30 of its manual): the
/// timer of the other chips three times, with the watchdog of the first.
#[derive(Debug)]
pub(super) struct Group {
    timers: Each<Timers, TIMERS>,
    /// What is said to each timer and does nothing to it here.
    apart: [u32; TIMERS],
    how: u32,
    step: u32,
    clock: u32,
}

state!(struct Group { timers, apart, how, step, clock } leaves {});

/// Which timer a register is of, and which of its registers it is.
const fn place(at: u32) -> Option<(usize, u32)> {
    Some(match at {
        0x00..=0x20 => (0, at),
        0x24..=0x44 => (1, at - 0x24),
        THIRD => (2, 0),
        0x78..=0x94 => (2, at - 0x74),
        _ => return None,
    })
}

impl Group {
    /// As after a reset at `now`. The first group watches the start of the
    /// chip.
    pub(super) fn new(now: u64, bus: u64, watches: bool) -> Self {
        Self {
            timers: Each(
                [0, 1, 2]
                    .map(|n| Timers::new(now, bus, watches && n == 0).that_measures(CLOCKS, now)),
            ),
            apart: [0; TIMERS],
            how: 0,
            step: 0,
            clock: 0,
        }
    }

    pub(super) fn clocked(&mut self, now: u64, bus: u64) {
        for timer in self.timers.iter_mut() {
            timer.clocked(now, bus);
        }
    }

    pub(super) fn bite(&mut self) -> Option<Bite> {
        self.timers[0].bite()
    }

    pub(super) fn is_bitten(&self) -> bool {
        self.timers[0].is_bitten()
    }

    /// Its two timers, its watchdog and its third timer, by which of them ask.
    pub(super) fn which_ask(&self) -> u32 {
        Self::gather(self.timers.each_ref().map(Timers::which_ask))
    }

    /// From the bits of each timer and its watchdog to those of the group.
    fn gather(each: [u32; TIMERS]) -> u32 {
        each[0] & 1 | (each[1] & 1) << 1 | (each[0] >> 1 & 1) << 2 | (each[2] & 1) << 3
    }
}

impl Block for Group {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        if let Some((n, to)) = place(at) {
            let word = self.timers[n].read(to, now)?;
            let apart = if to == 0 { self.apart[n] } else { 0 };
            return Some(word | apart);
        }
        Some(match at {
            DOG => self.timers[0].read(at, now)? | self.how,
            0x4c..=MEASURE => self.timers[0].read(at, now)?,
            MEASURED => self.timers[0].read(at, now)? & !0x7f,
            STEP => self.step,
            ASKS..=0xa4 => {
                let [a, b, c] = &mut *self.timers;
                let to = at - ASKS + 0x70;
                Self::gather([a.read(to, now)?, b.read(to, now)?, c.read(to, now)?])
            }
            0xf8 => 0x0160_4290,
            0xfc => self.clock,
            _ => return None,
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        if let Some((n, to)) = place(at) {
            if to != 0 {
                return self.timers[n].write(to, value, now);
            }
            if bit(value, EDGE) {
                return None;
            }
            self.apart[n] = value & APART;
            return self.timers[n].write(0, value & !APART, now);
        }
        match at {
            DOG => {
                if self.timers[0].read(LOCK, now) == Some(KEY) {
                    self.how = value & HOW;
                }
                self.timers[0].write(at, value & !HOW, now)
            }
            0x4c..=MEASURE => self.timers[0].write(at, value, now),
            MEASURED => Some(()),
            STEP => {
                self.step = value;
                Some(())
            }
            ASKS..=0xa4 => {
                let to = at - ASKS + 0x70;
                if to == 0x74 || to == 0x78 {
                    return Some(());
                }
                let each = [
                    value & 1 | (value >> 2 & 1) << 1,
                    value >> 1 & 1,
                    value >> 3 & 1,
                ];
                for (timer, value) in self.timers.iter_mut().zip(each) {
                    timer.write(to, value, now)?;
                }
                Some(())
            }
            0xfc => {
                self.clock = value;
                Some(())
            }
            _ => None,
        }
    }

    fn next(&self) -> u64 {
        let all = self.timers.iter().map(Block::next);
        all.min().unwrap_or(u64::MAX)
    }

    fn turn(&mut self, now: u64) {
        for timer in self.timers.iter_mut() {
            if timer.next() <= now {
                timer.turn(now);
            }
        }
    }

    fn asks(&self) -> bool {
        self.which_ask() != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pace::{BUS, CRYSTAL};

    #[test]
    fn each_timer_asks_with_its_own_bit() {
        let mut group = Group::new(0, BUS, false);
        assert_eq!(group.write(ASKS, 0xf, 0), Some(()));
        assert_eq!(group.read(ASKS, 0), Some(0xf));
        // By 80, a count is a microsecond; each goes off one after the other.
        let conf = 1 << 31 | 1 << 30 | 80 << 13 | 1 << 11 | 1 << 10;
        for (n, from) in [(1, 0x00), (2, 0x24), (3, 0x74)] {
            assert_eq!(group.write(from + 0x10, n, 0), Some(()));
            let at = if from == 0x74 { THIRD } else { from };
            assert_eq!(group.write(at, conf, 0), Some(()));
            assert_eq!(group.read(at, 0), Some(conf));
        }
        let mut rang = Vec::new();
        for n in 1..=3 {
            assert_eq!(group.next(), n * 80 * BUS);
            group.turn(group.next());
            rang.push(group.which_ask());
        }
        assert_eq!(rang, [1, 3, 11]);
        assert_eq!(group.write(0xa4, 9, 0), Some(()));
        assert_eq!(group.which_ask(), 2);
    }

    /// The sum the ROM does: 15,625 times the count, by the fast clock in
    /// hundreds of kilohertz, over 40.
    #[test]
    fn the_crystal_was_measured_when_it_starts() {
        let mut group = Group::new(0, CRYSTAL, true);
        let count = group.read(MEASURED, 0).unwrap() >> 7;
        let crystal = u64::from(count) * 15_625 * u64::from(super::super::efuse::FAST) / 40;
        assert!((39_900_000..40_100_000).contains(&crystal), "{crystal}");
    }

    #[test]
    fn the_slow_clock_is_measured_against_the_crystal() {
        let mut group = Group::new(0, BUS, false);
        assert_eq!(group.write(MEASURE, 1 << 31 | 100 << 16, 0), Some(()));
        assert_eq!(group.read(MEASURE, 0).map(|word| word >> 15 & 1), Some(0));
        let later = 960_000_000 / 150_000 * 100;
        assert_eq!(
            group.read(MEASURE, later).map(|word| word >> 15 & 1),
            Some(1)
        );
        assert_eq!(
            group.read(MEASURED, later).map(|word| word >> 7),
            Some(26_666)
        );
    }
}
