use protobench_contracts::state;

use crate::{
    blocks::{Bite, Block, Flags, Kept, Watchdog, bit, bits},
    pace::{NEVER, TICKS},
};

const KEY: u32 = 0x50d8_3aa1;

/// The oscillator the always-on part counts with, in hertz, as the datasheet
/// has it. That of a real chip is off by some percent, and drifts.
pub(crate) const SLOW: u64 = 150_000;

const OPTIONS: u32 = 0x00;
const UPDATE: u32 = 0x0c;
const STATE: u32 = 0x18;
const RESET: u32 = 0x34;
const CLOCKS: u32 = 0x70;
const DOG: u32 = 0x8c;
const FEED: u32 = 0xa0;
const LOCK: u32 = 0xa4;
const STALLS: u32 = 0xac;

/// The settings of the watchdog after a reset: it watches the start.
const WATCHES: u32 = 1 << 14 | 1 << 11 | 1 << 10 | 1 << 7;

/// Why a processor started, by the number the program reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cause {
    Power = 1,
    Software = 3,
    MainDog = 7,
    SecondMainDog = 8,
    SlowDog = 9,
    MainDogProcessor = 11,
    SoftwareProcessor = 12,
    SlowDogProcessor = 13,
    /// The first processor held the second and let it go.
    ByTheFirst = 14,
    SlowDogChip = 16,
}

/// The part of the ESP32 that is always on: why it started, the slow time,
/// what is kept through a reset, which clock runs, and a watchdog (chapters 5,
/// 9 and 30 of its manual).
#[derive(Debug)]
pub(crate) struct Rtc {
    kept: Kept,
    told: u64,
    flags: Flags,
    dog: Watchdog,
    bite: Option<Bite>,
    /// The program asked to start again: all of it, or the first processor.
    again: Option<Bite>,
    /// Or the second.
    starts_second: bool,
}

state!(struct Rtc { kept, told, flags, dog, bite, again, starts_second } leaves {});

impl Rtc {
    pub(crate) fn new() -> Self {
        let mut rtc = Self {
            kept: Kept::new(
                &[(0, 0xd8), (0x13c, 0x13c)],
                &[
                    (OPTIONS, 0x1c49_2000),
                    (0x1c, 40 << 24 | 80 << 14 | 16 << 6 | 1 << 1 | 1),
                    (0x20, 1 << 24 | 16 << 15),
                    (0x24, 10 << 25 | 22 << 16 | 5 << 9 | 8),
                    (0x28, 8 << 25 | 32 << 16 | 5 << 9 | 8),
                    (0x2c, 9 << 25 | 20 << 16 | 0x80 << 8 | 1),
                    (0x30, 1 << 23),
                    (0x38, 12 << 11),
                    (CLOCKS, 2 << 12 | 1 << 9 | 1 << 4),
                    (0x74, 1 << 25 | 1 << 23 | 1 << 21),
                    (0x7c, 0xa920_2400),
                    (0x80, 0x0001_2925),
                    (0x84, 0x0015_5550),
                    (0x88, 0xaaaa_5000),
                    (DOG + 8, 80_000),
                    (DOG + 12, 0xfff),
                    (DOG + 16, 0xfff),
                    (0xd4, 2 << 27 | 0x3ff << 16),
                    (0x13c, 0x0160_4280),
                ],
            ),
            told: 0,
            flags: Flags::default(),
            dog: Watchdog::default(),
            bite: None,
            again: None,
            starts_second: false,
        };
        rtc.dog.count(TICKS * 1024 / SLOW);
        rtc.start(Cause::Power, 0);
        rtc
    }

    /// The whole chip starts at `now`. What the program put away stays.
    pub(crate) fn start(&mut self, cause: Cause, now: u64) {
        let cause = cause as u32;
        self.kept.set(RESET, 0x3000 | cause << 6 | cause);
        self.kept.set(CLOCKS, self.kept.get(CLOCKS) & !(3 << 27));
        self.kept.set(STALLS, 0);
        self.kept.set(OPTIONS, self.kept.get(OPTIONS) & !0x3f);
        self.kept.set(DOG, WATCHES);
        self.kept.set(DOG + 4, 128_000);
        self.kept.set(LOCK, KEY);
        self.set_dog();
        self.dog.feed(now);
    }

    /// One of the processors starts.
    pub(crate) fn start_one(&mut self, who: usize, cause: Cause) {
        let from = 6 * who as u32;
        let was = self.kept.get(RESET);
        self.kept
            .set(RESET, was & !(0x3f << from) | (cause as u32) << from);
    }

    pub(crate) fn bite(&mut self) -> Option<Bite> {
        self.bite.take()
    }

    pub(crate) fn again(&mut self) -> Option<Bite> {
        self.again.take()
    }

    /// Whether something asks for a new start.
    pub(crate) const fn is_bitten(&self) -> bool {
        self.bite.is_some() || self.again.is_some()
    }

    /// The clock the program chose: the crystal, the PLL, or others.
    pub(crate) fn source(&self) -> u32 {
        bits(self.kept.get(CLOCKS), 27, 2)
    }

    /// Whether each processor is stopped by the number that does it, which is
    /// in two parts for it not to be written by mistake.
    pub(crate) fn stops(&self) -> [bool; 2] {
        let (low, high) = (self.kept.get(OPTIONS), self.kept.get(STALLS));
        [(2, 26), (0, 20)].map(|(from, to)| bits(low, from, 2) == 2 && bits(high, to, 6) == 0x21)
    }

    /// Whether the program asked for the second processor to start again, once.
    pub(crate) const fn starts_second(&mut self) -> bool {
        std::mem::replace(&mut self.starts_second, false)
    }

    /// Which processors its watchdog starts again, when that is what it does.
    pub(crate) fn bites(&self) -> [bool; 2] {
        let conf = self.kept.get(DOG);
        [bit(conf, 9), bit(conf, 8)]
    }

    fn set_dog(&mut self) {
        let conf = self.kept.get(DOG);
        let is_start = bit(conf, 10);
        self.dog.is_on = bit(conf, 31) || is_start;
        self.dog.does = [28, 25, 22, 19].map(|from| bits(conf, from, 3));
        if is_start {
            self.dog.does[0] = 3;
        }
        self.dog.lasts = [4, 8, 12, 16].map(|at| self.kept.get(DOG + at));
    }
}

impl Block for Rtc {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        Some(match at {
            // The time it was told is there at once.
            UPDATE => 1 << 30,
            0x10 => self.told as u32,
            0x14 => (self.told >> 32) as u32 & 0xffff,
            0x3c => self.flags.let_through,
            0x40 => self.flags.raw,
            0x44 => self.flags.shown(),
            _ => self.kept.has(at).then(|| self.kept.get(at))?,
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        match at {
            OPTIONS => {
                self.kept.set(at, value & !(1 << 31 | 3 << 4));
                self.starts_second |= bit(value, 4);
                if bit(value, 31) {
                    self.again = Some(Bite::System);
                } else if bit(value, 5) {
                    self.again = Some(Bite::Processor);
                }
            }
            UPDATE => {
                if bit(value, 31) {
                    self.told = now / (TICKS / SLOW);
                }
            }
            // To sleep, and to start the small processor or the pins that
            // feel a touch by a timer.
            STATE if value & (1 << 31 | 1 << 24 | 1 << 23) != 0 => return None,
            // To hold pins as they are.
            0xc8 if value != 0 => return None,
            0x3c => self.flags.let_through = value,
            0x48 => self.flags.raw &= !value,
            RESET => self
                .kept
                .set(at, self.kept.get(at) & 0xfff | value & !0xfff),
            DOG..=0x9c => {
                if self.kept.get(LOCK) == KEY {
                    let was = self.dog.is_on;
                    self.kept.set(at, value);
                    self.set_dog();
                    if !was {
                        self.dog.feed(now);
                    }
                }
            }
            FEED => {
                if self.kept.get(LOCK) == KEY && bit(value, 31) {
                    self.dog.feed(now);
                }
            }
            // The supply never falls: nothing is ever found.
            0xd4 => self.kept.set(at, value & !(1 << 31)),
            0x10 | 0x14 | 0x40 | 0x44 | 0xc0 | 0xc4 | 0xd0 => {}
            _ => return self.kept.write(at, value, now),
        }
        Some(())
    }

    fn next(&self) -> u64 {
        if self.dog.is_on {
            self.dog.next()
        } else {
            NEVER
        }
    }

    fn turn(&mut self, now: u64) {
        match self.dog.turn(now) {
            Some(Bite::Interrupt) => self.flags.raw |= 1 << 3,
            bite => self.bite = bite,
        }
    }

    fn asks(&self) -> bool {
        self.flags.shown() != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_processor_is_stopped_by_both_halves_of_the_number() {
        let mut rtc = Rtc::new();
        assert_eq!(rtc.read(RESET, 0), Some(0x3041));
        let options = rtc.read(OPTIONS, 0).unwrap_or(0);
        assert_eq!(rtc.write(OPTIONS, options | 2, 0), Some(()));
        assert_eq!(rtc.stops(), [false, false]);
        assert_eq!(rtc.write(STALLS, 0x21 << 20, 0), Some(()));
        assert_eq!(rtc.stops(), [false, true]);
        rtc.start_one(1, Cause::SoftwareProcessor);
        assert_eq!(rtc.read(RESET, 0), Some(0x3301));
        for asks in [23, 24, 31] {
            assert_eq!(rtc.write(STATE, 1 << asks, 0), None);
        }
    }
}
