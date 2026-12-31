use protobench_contracts::state;

use super::{Block, Flags, bit};
use crate::pace::{NEVER, SYSTEM};

/// The timer of the system: two counters at 16 MHz and three alarms, which
/// `micros`, the tick of the operating system and every software timer are
/// made of (chapter 10 of the manual).
#[derive(Debug, Clone)]
pub(crate) struct Systimer {
    conf: u32,
    units: [Unit; 2],
    alarms: [Alarm; 3],
    flags: Flags,
}

state!(struct Systimer { conf, units, alarms, flags } leaves {});

/// Bits of a counter.
const COUNT: u64 = (1 << 52) - 1;

#[derive(Debug, Clone, Copy, Default)]
struct Unit {
    /// What it had at a tick.
    count: u64,
    since: u64,
    runs: bool,
    /// What the program was told, and what it will load.
    told: u64,
    load: u64,
}

state!(value Unit { count, since, runs, told, load });

impl Unit {
    const fn count(&self, now: u64) -> u64 {
        if self.runs {
            (self.count + (now - self.since) / SYSTEM) & COUNT
        } else {
            self.count
        }
    }

    const fn run(&mut self, runs: bool, now: u64) {
        if runs != self.runs {
            self.set(self.count(now), now);
            self.runs = runs;
        }
    }

    const fn set(&mut self, count: u64, now: u64) {
        self.count = count;
        // The edges of its clock stay where they are.
        self.since = now - now % SYSTEM;
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Alarm {
    conf: u32,
    target: u64,
    /// The count it goes off at, once that is loaded.
    due: Option<u64>,
    is_on: bool,
}

state!(value Alarm { conf, target, due, is_on });

impl Alarm {
    const fn unit(&self) -> usize {
        (self.conf >> 31) as usize
    }

    /// The count it repeats after.
    const fn period(&self) -> Option<u64> {
        if bit(self.conf, 30) {
            Some((self.conf & 0x03ff_ffff) as u64)
        } else {
            None
        }
    }

    const fn load(&mut self, count: u64) {
        self.due = Some(match self.period() {
            Some(period) => count + period,
            None => self.target,
        });
    }
}

const fn high(word: u64) -> u32 {
    (word >> 32) as u32 & 0xf_ffff
}

const fn with_high(word: u64, high: u32) -> u64 {
    word & 0xffff_ffff | ((high & 0xf_ffff) as u64) << 32
}

const fn with_low(word: u64, low: u32) -> u64 {
    word & !0xffff_ffff | low as u64
}

impl Systimer {
    pub(crate) const fn new() -> Self {
        let unit = Unit {
            count: 0,
            since: 0,
            runs: false,
            told: 0,
            load: 0,
        };
        let alarm = Alarm {
            conf: 0,
            target: 0,
            due: None,
            is_on: false,
        };
        Self {
            conf: 0x4600_0000,
            units: [Unit { runs: true, ..unit }, unit],
            alarms: [alarm; 3],
            flags: Flags {
                raw: 0,
                let_through: 0,
            },
        }
    }

    /// As after a reset at `now`.
    pub(crate) const fn reset(&mut self, now: u64) {
        *self = Self::new();
        self.units[0].set(0, now);
    }

    /// Which of its three alarms ask, a bit for each: each has a line of its
    /// own.
    pub(crate) const fn alarms(&self) -> u32 {
        self.flags.shown()
    }

    /// The tick an alarm goes off at.
    fn when(&self, alarm: &Alarm) -> u64 {
        let unit = &self.units[alarm.unit()];
        match alarm.due {
            Some(due) if alarm.is_on && unit.runs => {
                unit.since + due.saturating_sub(unit.count).saturating_mul(SYSTEM)
            }
            _ => NEVER,
        }
    }
}

impl Block for Systimer {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        let word = at as usize / 4;
        Some(match at {
            0 => self.conf,
            4 | 8 => 1 << 29,
            0x0c | 0x14 => high(self.units[(word - 3) / 2].load),
            0x10 | 0x18 => self.units[(word - 4) / 2].load as u32,
            0x1c | 0x24 | 0x2c => high(self.alarms[(word - 7) / 2].target),
            0x20 | 0x28 | 0x30 => self.alarms[(word - 8) / 2].target as u32,
            0x34..=0x3c => self.alarms[word - 13].conf,
            0x40 | 0x48 => high(self.units[(word - 16) / 2].told),
            0x44 | 0x4c => self.units[(word - 17) / 2].told as u32,
            0x64 => self.flags.let_through,
            0x68 => self.flags.raw,
            // Only to be written.
            0x6c => 0,
            0x70 => self.flags.shown(),
            0xfc => 0x0200_6171,
            _ => return None,
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        let word = at as usize / 4;
        match at {
            0 => {
                self.conf = value;
                self.units[0].run(bit(value, 30), now);
                self.units[1].run(bit(value, 29), now);
                for (alarm, number) in self.alarms.iter_mut().zip([24, 23, 22]) {
                    alarm.is_on = bit(value, number);
                }
            }
            4 | 8 => {
                let unit = &mut self.units[word - 1];
                if bit(value, 30) {
                    unit.told = unit.count(now);
                }
            }
            0x0c | 0x14 => {
                let unit = &mut self.units[(word - 3) / 2];
                unit.load = with_high(unit.load, value);
            }
            0x10 | 0x18 => {
                let unit = &mut self.units[(word - 4) / 2];
                unit.load = with_low(unit.load, value);
            }
            0x1c | 0x24 | 0x2c => {
                let alarm = &mut self.alarms[(word - 7) / 2];
                alarm.target = with_high(alarm.target, value);
            }
            0x20 | 0x28 | 0x30 => {
                let alarm = &mut self.alarms[(word - 8) / 2];
                alarm.target = with_low(alarm.target, value);
            }
            0x34..=0x3c => self.alarms[word - 13].conf = value & 0xc3ff_ffff,
            0x50..=0x58 => {
                let alarm = &mut self.alarms[word - 20];
                alarm.load(self.units[alarm.unit()].count(now));
            }
            0x5c | 0x60 => {
                let unit = &mut self.units[word - 23];
                unit.set(unit.load, now);
            }
            0x64 => self.flags.let_through = value & 7,
            0x6c => self.flags.raw &= !value,
            _ => return None,
        }
        Some(())
    }

    fn next(&self) -> u64 {
        let [a, b, c] = &self.alarms;
        self.when(a).min(self.when(b)).min(self.when(c))
    }

    fn turn(&mut self, now: u64) {
        for number in 0..self.alarms.len() {
            if self.when(&self.alarms[number]) > now {
                continue;
            }
            self.flags.raw |= 1 << number;
            let alarm = &mut self.alarms[number];
            let count = self.units[alarm.unit()].count(now);
            alarm.due = match (alarm.due, alarm.period()) {
                // One that is behind by more than a turn does not catch up.
                (Some(due), Some(period)) if period != 0 => {
                    Some(due + period * ((count.max(due) - due) / period + 1))
                }
                _ => None,
            };
        }
    }
}
