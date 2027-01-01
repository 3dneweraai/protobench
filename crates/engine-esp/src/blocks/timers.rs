use protobench_contracts::state;

use super::{
    Block, Flags, bit, bits,
    watchdog::{Bite, Watchdog},
};
use crate::pace::{CRYSTAL, NEVER};

/// What opens the registers of a watchdog.
const KEY: u32 = 0x50d8_3aa1;

/// A group of timers: one of 54 bits, a watchdog, and what measures the slow
/// clocks against the crystal (chapters 11 and 12 of the manual).
#[derive(Debug, Clone)]
pub(crate) struct Timers {
    /// Ticks of the clock of the peripherals.
    bus: u64,
    conf: u32,
    count: u64,
    since: u64,
    told: u64,
    target: u64,
    load: u64,
    flags: Flags,
    watch: [u32; 6],
    key: u32,
    dog: Watchdog,
    bite: Option<Bite>,
    measure: u32,
    measured: u32,
    ready: u64,
    timeout: u32,
    /// The clocks it measures, in hertz: the slow one, and the fast one.
    clocks: (u64, u64),
}

protobench_contracts::state!(
    enum Bite {
        Interrupt,
        Processor,
        System,
        Chip,
    }
);
state!(struct Timers {
    bus, conf, count, since, told, target, load, flags, watch, key, dog, bite, measure,
    measured, ready, timeout,
} leaves { clocks });

const COUNT: u64 = (1 << 54) - 1;

impl Timers {
    /// As after a reset at `now`. The first group watches the start of the
    /// chip.
    pub(crate) fn new(now: u64, bus: u64, watches: bool) -> Self {
        let mut timers = Self {
            bus,
            conf: 0x6000_2000,
            count: 0,
            since: now,
            told: 0,
            target: 0,
            load: 0,
            flags: Flags::default(),
            watch: [
                0x0004_c000,
                0x0001_0000,
                26_000_000,
                0x07ff_ffff,
                0x000f_ffff,
                0x000f_ffff,
            ],
            key: KEY,
            dog: Watchdog::default(),
            bite: None,
            measure: 0x0001_3000,
            measured: 0,
            ready: 0,
            timeout: 0xffff_ff98,
            clocks: (136_000, 17_500_000),
        };
        timers.dog.feed(now);
        if watches {
            timers.set_dog();
        } else {
            timers.watch[0] &= !(1 << 14);
        }
        timers
    }

    /// The clocks it measures are of other frequencies. It measured the one it
    /// is set to after a reset already: a ROM looks at that for its crystal.
    pub(crate) fn that_measures(mut self, clocks: (u64, u64), now: u64) -> Self {
        self.clocks = clocks;
        self.start_measuring(now);
        self.ready = now;
        self
    }

    /// The clock of the peripherals is another from `now` on.
    pub(crate) fn clocked(&mut self, now: u64, bus: u64) {
        let was = self.each();
        self.settle(now);
        self.bus = bus;
        self.go_on(was, now);
        self.set_dog();
    }

    /// What the watchdog did, once.
    pub(crate) const fn bite(&mut self) -> Option<Bite> {
        self.bite.take()
    }

    pub(crate) const fn is_bitten(&self) -> bool {
        self.bite.is_some()
    }

    /// Ticks of its counter.
    fn each(&self) -> u64 {
        let divider = match bits(self.conf, 13, 16) {
            0 => 65_536,
            1 => 2,
            divider => u64::from(divider),
        };
        let clock = if bit(self.conf, 9) { CRYSTAL } else { self.bus };
        divider * clock
    }

    fn count(&self, now: u64) -> u64 {
        if !bit(self.conf, 31) {
            return self.count;
        }
        let passed = (now - self.since) / self.each();
        if bit(self.conf, 30) {
            self.count.wrapping_add(passed) & COUNT
        } else {
            self.count.wrapping_sub(passed) & COUNT
        }
    }

    const fn set(&mut self, count: u64, now: u64) {
        self.count = count;
        self.since = now;
    }

    /// Takes the count it is at as where it goes on from. The part of a count
    /// that is gone is not lost.
    fn settle(&mut self, now: u64) {
        let count = self.count(now);
        self.since = if bit(self.conf, 31) {
            now - (now - self.since) % self.each()
        } else {
            now
        };
        self.count = count;
    }

    /// Counts that last another time begin now.
    fn go_on(&mut self, was: u64, now: u64) {
        if self.each() != was {
            self.since = now;
        }
    }

    /// Its timer and its watchdog, a bit each, by which of them ask.
    pub(crate) const fn which_ask(&self) -> u32 {
        self.flags.shown() & 3
    }

    fn alarm(&self) -> u64 {
        if !bit(self.conf, 31) || !bit(self.conf, 10) {
            return NEVER;
        }
        let left = if bit(self.conf, 30) {
            self.target.saturating_sub(self.count)
        } else {
            self.count.saturating_sub(self.target)
        };
        self.since.saturating_add(left.saturating_mul(self.each()))
    }

    fn set_dog(&mut self) {
        let conf = self.watch[0];
        let is_start = bit(conf, 14);
        self.dog.is_on = bit(conf, 31) || is_start;
        self.dog.does = [29, 27, 25, 23].map(|from| bits(conf, from, 2));
        if is_start {
            self.dog.does[0] = 3;
        }
        self.dog.lasts = [2, 3, 4, 5].map(|word| self.watch[word]);
        let clock = if bit(conf, 21) { CRYSTAL } else { self.bus };
        let prescale = u64::from(bits(self.watch[1], 16, 16).max(1));
        self.dog.count(prescale * clock * 1024);
    }

    /// Measures a slow clock: how many turns of the crystal some of its own
    /// last.
    fn start_measuring(&mut self, now: u64) -> Option<()> {
        let turns = u64::from(bits(self.measure, 16, 15));
        // The fast clock is measured divided by 256. No crystal of 32 kHz is
        // there.
        let crystal = match bits(self.measure, 13, 2) {
            0 => turns * 40_000_000 / self.clocks.0,
            1 => turns * 256 * 40_000_000 / self.clocks.1,
            _ => return None,
        };
        self.measured = u32::try_from(crystal).ok()? << 7;
        self.ready = now + crystal * CRYSTAL;
        Some(())
    }
}

impl Block for Timers {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        Some(match at {
            0x00 => self.conf,
            0x04 => self.told as u32,
            0x08 => (self.told >> 32) as u32,
            0x0c => 0,
            0x10 => self.target as u32,
            0x14 => (self.target >> 32) as u32,
            0x18 => self.load as u32,
            0x1c => (self.load >> 32) as u32,
            0x48..=0x5c => self.watch[(at as usize - 0x48) / 4],
            0x64 => self.key,
            0x68 => {
                // Left to itself after a reset, it measures all the time.
                let is_ready = bit(self.measure, 12) || bit(self.measure, 31) && now >= self.ready;
                self.measure & !(1 << 15) | u32::from(is_ready) << 15
            }
            0x6c => self.measured | u32::from(self.measured != 0 && now >= self.ready),
            0x70 => self.flags.let_through,
            0x74 => self.flags.raw,
            0x78 => self.flags.shown(),
            // Only to be written.
            0x7c => 0,
            0x80 => self.timeout,
            0xf8 => 0x0200_6191,
            0xfc => 1 << 31 | 3 << 29,
            _ => return None,
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        let half = u64::from(value);
        match at {
            0x00 => {
                let was = self.each();
                self.settle(now);
                self.conf = value & !(1 << 12);
                self.go_on(was, now);
                // Its divider starts again.
                if bit(value, 12) {
                    self.since = now;
                }
            }
            0x0c => self.told = self.count(now),
            0x10 => self.target = self.target & !0xffff_ffff | half,
            0x14 => self.target = self.target & 0xffff_ffff | (half << 32) & COUNT,
            0x18 => self.load = self.load & !0xffff_ffff | half,
            0x1c => self.load = self.load & 0xffff_ffff | (half << 32) & COUNT,
            0x20 => self.set(self.load, now),
            0x48..=0x5c if self.key == KEY => {
                let was = self.dog.is_on;
                self.watch[(at as usize - 0x48) / 4] = value;
                self.set_dog();
                if !was {
                    self.dog.feed(now);
                }
            }
            0x60 if self.key == KEY => self.dog.feed(now),
            0x48..=0x60 => {}
            0x64 => self.key = value,
            0x68 => {
                let starts = bit(value, 31) && !bit(self.measure, 31);
                self.measure = value;
                if starts {
                    self.start_measuring(now)?;
                }
            }
            0x70 => self.flags.let_through = value & 3,
            0x7c => self.flags.raw &= !value,
            0x80 => self.timeout = value & !1,
            0xfc => {}
            _ => return None,
        }
        Some(())
    }

    fn next(&self) -> u64 {
        self.alarm().min(self.dog.next())
    }

    fn turn(&mut self, now: u64) {
        if self.alarm() <= now {
            self.flags.raw |= 1;
            if bit(self.conf, 29) {
                self.set(self.load, now);
            }
            // It stays down until the program asks for it again.
            self.conf &= !(1 << 10);
        }
        if self.dog.next() <= now {
            match self.dog.turn(now) {
                Some(Bite::Interrupt) => self.flags.raw |= 2,
                bite => self.bite = bite,
            }
        }
    }

    fn asks(&self) -> bool {
        self.flags.shown() != 0
    }
}
