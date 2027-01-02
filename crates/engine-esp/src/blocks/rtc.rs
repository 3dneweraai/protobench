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
const ALARM: u32 = 0x04;
const UPDATE: u32 = 0x0c;
const STATE: u32 = 0x18;
const RESET: u32 = 0x38;
const WAKERS: u32 = 0x3c;
const REJECTS: u32 = 0x68;
const POWER: u32 = 0x88;
const PADS: u32 = 0x8c;
const DOG: u32 = 0x90;
const FEED: u32 = 0xa4;
const LOCK: u32 = 0xa8;
const SUPER: u32 = 0xac;
const SUPER_LOCK: u32 = 0xb0;
const HOLD: u32 = 0xd0;
const HOLD_MORE: u32 = 0xd4;
const REJECTED: u32 = 0xf0;
const WOKEN: u32 = 0xf8;
const PINS: u32 = 0x110;

/// What can wake it out of a deep sleep, among what the program lets.
const BY_PIN: u32 = 1 << 2;
const BY_TIME: u32 = 1 << 3;
/// Its interrupts: it woke, it did not fall asleep, and the time came.
const WOKE: u32 = 1;
const STAYED: u32 = 1 << 1;
const RANG: u32 = 1 << 10;

/// Why the chip started, by the number the program reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cause {
    Power = 1,
    Software = 3,
    Sleep = 5,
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
    /// The slow time it is to be woken at, and whether that time came.
    alarm: Option<u64>,
    rang: bool,
    /// The levels outside of the pins it can be woken by.
    levels: u32,
    /// All but this part is off.
    sleeps: bool,
    /// The pins that have no register here stay as they were when it fell
    /// asleep.
    keeps: bool,
    /// It falls asleep or wakes now.
    turns: bool,
}

state!(struct Rtc {
    kept, told, flags, dog, bite, again, alarm, rang, levels, sleeps, keeps, turns,
} leaves {});

const fn slow(now: u64) -> u64 {
    // 136 kHz to 960 MHz, in its lowest terms.
    (now / 120_000) * 17 + now % 120_000 * 17 / 120_000
}

/// The first tick at which the slow time is that one.
fn tick_of(slow: u64) -> u64 {
    let tick = (u128::from(slow) * 120_000).div_ceil(17);
    u64::try_from(tick).unwrap_or(NEVER)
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
            alarm: None,
            rang: false,
            levels: 0,
            sleeps: false,
            keeps: false,
            turns: false,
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
        self.bite.is_some() || self.again.is_some() || self.turns
    }

    /// Whether it is asleep.
    pub(crate) const fn sleeps(&self) -> bool {
        self.sleeps
    }

    /// Whether it fell asleep or woke, once.
    pub(crate) fn turns(&mut self) -> Option<bool> {
        std::mem::take(&mut self.turns).then_some(self.sleeps)
    }

    /// The pins that stay as they are, by their numbers: the first six have a
    /// register of their own.
    pub(crate) fn holds(&self) -> u32 {
        let more = if self.keeps {
            !0
        } else {
            self.kept.get(HOLD_MORE)
        };
        self.kept.get(HOLD) & 0x3f | more & !0x3f
    }

    /// The levels outside, which may wake it.
    pub(crate) fn hears(&mut self, levels: u32) {
        self.levels = levels;
        self.wake();
    }

    /// The pins that wake it as they are.
    fn pins(&self) -> u32 {
        let set = self.kept.get(PINS);
        (0..6).fold(0, |all, pin| {
            let is_up = bit(self.levels, pin);
            let wakes = bit(set, 31 - pin)
                && match bits(set, 23 - 3 * pin, 3) {
                    4 => !is_up,
                    5 => is_up,
                    _ => false,
                };
            all | u32::from(wakes) << pin
        })
    }

    /// What is there now that would wake it, and is let.
    fn wakers(&self) -> u32 {
        let pin = if self.pins() == 0 { 0 } else { BY_PIN };
        let time = if self.rang { BY_TIME } else { 0 };
        (pin | time) & bits(self.kept.get(WAKERS), 15, 17)
    }

    /// Falls asleep, all but this part: what wakes it then starts the chip
    /// anew. Of the sleep in which the program goes on after it nothing is
    /// simulated.
    fn sleep(&mut self, now: u64) -> Option<()> {
        if !bit(self.kept.get(POWER), 31) {
            return None;
        }
        self.ring(now);
        let rejects = self.kept.get(REJECTS);
        let stays = self.wakers() & bits(rejects, 12, 18);
        if bit(rejects, 31) && stays != 0 {
            self.kept.set(REJECTED, stays);
            self.flags.raw |= STAYED;
            return Some(());
        }
        (self.sleeps, self.turns) = (true, true);
        self.keeps = bit(self.kept.get(PADS), 11);
        // What is there already wakes it at once.
        self.wake();
        Some(())
    }

    fn wake(&mut self) {
        let by = self.wakers();
        if !self.sleeps || by == 0 {
            return;
        }
        self.kept.set(WOKEN, by);
        let pins = self.kept.get(PINS) | self.pins();
        self.kept.set(PINS, pins);
        self.flags.raw |= WOKE;
        (self.sleeps, self.turns) = (false, true);
    }

    /// Whether the time it is to be woken at came.
    fn ring(&mut self, now: u64) {
        if self.alarm.is_some_and(|at| at <= slow(now)) {
            self.alarm = None;
            self.rang = true;
            self.flags.raw |= RANG;
        }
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
            STATE => {
                self.kept.set(at, value & !(1 << 31));
                if bit(value, 1) {
                    self.kept.set(REJECTED, 0);
                }
                if bit(value, 31) {
                    return self.sleep(now);
                }
            }
            PADS => {
                self.kept.set(at, value & !(1 << 10));
                self.keeps &= !bit(value, 10);
            }
            0x08 => {
                self.kept.set(at, value & 0xffff);
                if bit(value, 16) {
                    let high = u64::from(value & 0xffff) << 32;
                    self.alarm = Some(high | u64::from(self.kept.get(ALARM)));
                    self.rang = false;
                }
            }
            PINS => {
                let was = self.kept.get(at) & 0x3f;
                let status = if bit(value, 6) { 0 } else { was };
                self.kept.set(at, value & !0x7f | status);
            }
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
        let alarm = self.alarm.map_or(NEVER, tick_of);
        if self.dog.is_on && !self.sleeps {
            self.dog.next().min(alarm)
        } else {
            alarm
        }
    }

    fn turn(&mut self, now: u64) {
        self.ring(now);
        if self.sleeps {
            self.wake();
            return;
        }
        if self.dog.next() > now {
            return;
        }
        match self.dog.turn(now) {
            Some(Bite::Interrupt) => self.flags.raw |= 1 << 3,
            bite => self.bite = bite,
        }
    }

    fn asks(&self) -> bool {
        self.flags.shown() != 0
    }
}
