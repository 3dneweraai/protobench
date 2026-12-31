use protobench_contracts::state;

use super::{
    Block, Flags, Kept, bit, bits,
    watchdog::{Bite, Watchdog},
};
use crate::pace::{NEVER, TICKS};

/// What opens the registers of its watchdog, and those of the one that
/// watches everything.
const KEY: u32 = 0x50d8_3aa1;
const SUPER_KEY: u32 = 0x8f1d_312a;

/// The oscillator the always-on part counts with, in hertz, as the datasheet
/// has it. That of a real chip is off by some percent, and drifts.
pub(crate) const SLOW: u64 = 136_000;

const OPTIONS: u32 = 0x00;
const UPDATE: u32 = 0x0c;
const STATE: u32 = 0x18;
const RESET: u32 = 0x38;
const DOG: u32 = 0x90;
const FEED: u32 = 0xa4;
const LOCK: u32 = 0xa8;
const SUPER: u32 = 0xac;
const SUPER_LOCK: u32 = 0xb0;

/// Why the chip started, by the number the program reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cause {
    Power = 1,
    Software = 3,
    MainDog = 7,
    MainDogProcessor = 11,
    SoftwareProcessor = 12,
    SlowDogProcessor = 13,
    SlowDog = 9,
    SlowDogChip = 16,
}

/// The part that is always on: why the chip started, the slow time, what is
/// kept through a reset, and a watchdog (chapters 9 and 12 of the manual).
#[derive(Debug)]
pub(crate) struct Rtc {
    kept: Kept,
    /// The two times the program was told.
    told: [u64; 2],
    flags: Flags,
    dog: Watchdog,
    bite: Option<Bite>,
    /// It asked to start again: all of it, or the processor.
    again: Option<Bite>,
}

state!(struct Rtc { kept, told, flags, dog, bite, again } leaves {});

const fn slow(now: u64) -> u64 {
    // 136 kHz to 960 MHz, in its lowest terms.
    (now / 120_000) * 17 + now % 120_000 * 17 / 120_000
}

impl Rtc {
    pub(crate) fn new() -> Self {
        let mut rtc = Self {
            kept: Kept::new(
                &[(0, 0x124), (0x1fc, 0x1fc)],
                &[
                    (OPTIONS, 0x1c00_a000),
                    (0x3c, 0xc << 15),
                    (0x70, 0x1158_3218),
                    (0x74, 1 << 22),
                    (DOG, 0x0001_3214),
                    (DOG + 4, 200_000),
                    (DOG + 8, 80_000),
                    (DOG + 12, 0xfff),
                    (DOG + 16, 0xfff),
                    (LOCK, KEY),
                    (SUPER, 300 << 18),
                    (SUPER_LOCK, SUPER_KEY),
                    (0x1fc, 0x0200_7270),
                ],
            ),
            told: [0; 2],
            flags: Flags::default(),
            dog: Watchdog::default(),
            bite: None,
            again: None,
        };
        rtc.dog.count(TICKS * 1024 / SLOW);
        rtc.start(Cause::Power, 0);
        rtc
    }

    /// The chip starts at `now`. What the program put away stays, unless it
    /// starts because power came.
    pub(crate) fn start(&mut self, cause: Cause, now: u64) {
        self.kept.set(RESET, 0x3000 | cause as u32);
        // The start is watched, whatever the program had asked for.
        self.kept.set(DOG, 0x0001_3214);
        self.kept.set(DOG + 4, 200_000);
        self.kept.set(LOCK, KEY);
        self.set_dog();
        self.dog.feed(now);
    }

    pub(crate) fn bite(&mut self) -> Option<Bite> {
        self.bite.take()
    }

    /// Whether something asks for a new start.
    pub(crate) const fn is_bitten(&self) -> bool {
        self.bite.is_some() || self.again.is_some()
    }

    /// Whether the program asked to start again.
    pub(crate) fn again(&mut self) -> Option<Bite> {
        self.again.take()
    }

    fn set_dog(&mut self) {
        let conf = self.kept.get(DOG);
        let is_start = bit(conf, 12);
        self.dog.is_on = bit(conf, 31) || is_start;
        self.dog.does = [28, 25, 22, 19].map(|from| bits(conf, from, 3));
        if is_start {
            self.dog.does[0] = 3;
        }
        self.dog.lasts = [4, 8, 12, 16].map(|at| self.kept.get(DOG + at));
        // The first is multiplied as the fuses say, twice when none is blown.
        self.dog.lasts[0] = self.dog.lasts[0].saturating_mul(2);
    }
}

impl Block for Rtc {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        Some(match at {
            UPDATE => 0,
            0x10 => self.told[0] as u32,
            0x14 => (self.told[0] >> 32) as u32 & 0xffff,
            0xdc => self.told[1] as u32,
            0xe0 => (self.told[1] >> 32) as u32 & 0xffff,
            0x40 => self.flags.let_through,
            0x44 => self.flags.raw,
            0x48 => self.flags.shown(),
            _ => self.kept.has(at).then(|| self.kept.get(at))?,
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        match at {
            OPTIONS => {
                self.kept.set(at, value & !(1 << 31 | 1 << 5));
                if bit(value, 31) {
                    self.again = Some(Bite::System);
                } else if bit(value, 5) {
                    self.again = Some(Bite::Processor);
                }
            }
            UPDATE => {
                if bit(value, 31) {
                    self.told = [slow(now), self.told[0]];
                }
            }
            // To sleep.
            STATE if bit(value, 31) => return None,
            // To hold pins as they are.
            0xd0 | 0xd4 if value != 0 => return None,
            0x40 => self.flags.let_through = value,
            0x100 => self.flags.let_through |= value,
            0x104 => self.flags.let_through &= !value,
            0x4c => self.flags.raw &= !value,
            RESET => self
                .kept
                .set(at, self.kept.get(at) & 0xfff | value & !0xfff),
            DOG..=0xa0 => {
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
            SUPER => {
                if self.kept.get(SUPER_LOCK) == SUPER_KEY {
                    self.kept.set(at, value);
                }
            }
            0x10 | 0x14 | 0x44 | 0x48 | 0xdc | 0xe0 => {}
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
