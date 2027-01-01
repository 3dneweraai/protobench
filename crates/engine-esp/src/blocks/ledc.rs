use protobench_contracts::{State, Unfit, state};

use super::{Block, Flags, Signals, bit, bits};
use crate::pace::{CRYSTAL, NEVER, TICKS};

/// How many timers and channels it has.
const TIMERS: usize = 4;
/// Parts of a tick: the clock of a timer is divided to 1/256.
const PARTS: u64 = 256;
/// Bytes the registers of a channel take.
const CHANNEL: u32 = 0x14;

const ENDED: u32 = 4;

/// What differs between the chips that have it.
#[derive(Debug)]
pub(crate) struct Shape {
    /// The signal of the first channel.
    pub(crate) signal: u8,
    /// Bits of the setting of how far a counter goes, and the most it says.
    pub(crate) limit: u32,
    pub(crate) most: u32,
}

impl Shape {
    /// Bits of the settings of a counter, which come after the first.
    const fn pause(&self) -> u32 {
        self.limit + 18
    }

    const fn reset(&self) -> u32 {
        self.limit + 19
    }

    const fn take(&self) -> u32 {
        self.limit + 21
    }
}

/// A counter that goes round.
#[derive(Debug, Clone, Copy)]
struct Timer {
    conf: u32,
    /// What it goes by: the setting that was taken.
    taken: u32,
    /// When a round of it began, in parts of a tick; or, when it is still,
    /// the count it is at.
    since: u64,
    still: Option<u64>,
    /// Parts of a tick its clock lasts.
    clock: u64,
}

state!(value Timer { conf, taken, since, still, clock });

/// What a channel is set to.
#[derive(Debug, Clone, Copy, Default)]
#[allow(clippy::struct_excessive_bools)]
struct Channel {
    conf: u32,
    high: u32,
    duty: u32,
    steps: u32,
    /// What it goes by, taken when its counter goes round.
    is_on: bool,
    from: u32,
    lasts: u32,
    waits: bool,
    starts: bool,
    /// Steps to go, and rounds to go to the next.
    to_go: u32,
    rounds: u32,
    up: bool,
}

state!(value Channel {
    conf, high, duty, steps, is_on, from, lasts, waits, starts, to_go, rounds, up,
});

/// The PWM of these chips (chapter 32 of the manual): counters, and channels
/// that are up for a part of each round of one of them.
#[derive(Debug, Clone)]
pub(crate) struct Ledc<const CHANNELS: usize> {
    shape: &'static Shape,
    bus: u64,
    timers: [Timer; TIMERS],
    channels: [Channel; CHANNELS],
    flags: Flags,
    conf: u32,
    /// The last tick it looked at.
    seen: u64,
}

impl<const CHANNELS: usize> State for Ledc<CHANNELS> {
    fn save(&self, to: &mut Vec<u8>) {
        let Self {
            shape: _,
            bus,
            timers,
            channels,
            flags,
            conf,
            seen,
        } = self;
        bus.save(to);
        timers.save(to);
        channels.save(to);
        flags.save(to);
        conf.save(to);
        seen.save(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.bus.restore(from)?;
        self.timers.restore(from)?;
        self.channels.restore(from)?;
        self.flags.restore(from)?;
        self.conf.restore(from)?;
        self.seen.restore(from)
    }
}

impl Timer {
    /// How many counts a round has.
    const fn round(&self, shape: &Shape) -> u64 {
        1 << bits(self.taken, 0, shape.limit)
    }

    /// Parts of a tick a count lasts, by its divider.
    const fn count(&self, shape: &Shape) -> u64 {
        // A divider under one is none that it has.
        let divider = bits(self.taken, shape.limit, 18) as u64;
        let count = if divider < PARTS { PARTS } else { divider } * self.clock / PARTS;
        if count == 0 { 1 } else { count }
    }

    /// The count at a tick.
    const fn at(&self, now: u64, shape: &Shape) -> u64 {
        match self.still {
            Some(count) => count,
            None => (now * PARTS - self.since) / self.count(shape) % self.round(shape),
        }
    }

    /// The first tick after `now` at which the count is `count`.
    const fn when(&self, count: u64, now: u64, shape: &Shape) -> u64 {
        if self.still.is_some() || count >= self.round(shape) {
            return NEVER;
        }
        let one = self.count(shape);
        let round = one * self.round(shape);
        let first = self.since + count * one;
        // The rounds up to now, and those that are rounded up to now.
        let past = (now * PARTS + 1).saturating_sub(first).div_ceil(round);
        let tick = (first + past * round).div_ceil(PARTS);
        if tick > now {
            tick
        } else {
            (first + (past + 1) * round).div_ceil(PARTS)
        }
    }

    fn set(&mut self, taken: u32, now: u64, shape: &Shape) {
        let count = self.at(now, shape);
        self.taken = taken;
        let is_still = bit(self.conf, shape.reset()) || bit(self.conf, shape.pause());
        let count = if bit(self.conf, shape.reset()) {
            0
        } else {
            count % self.round(shape)
        };
        self.still = is_still.then_some(count);
        // The parts gone of the count are given up.
        self.since = (now * PARTS).saturating_sub(count * self.count(shape));
    }
}

impl<const CHANNELS: usize> Ledc<CHANNELS> {
    pub(crate) fn new(bus: u64, shape: &'static Shape) -> Self {
        Self {
            shape,
            bus,
            timers: [Timer {
                conf: 1 << shape.reset(),
                taken: 0,
                since: 0,
                still: Some(0),
                clock: CRYSTAL * PARTS,
            }; TIMERS],
            channels: [Channel::default(); CHANNELS],
            flags: Flags::default(),
            conf: 0,
            seen: 0,
        }
    }

    /// Ticks the clock all its counters may go by lasts.
    const fn clock(&self) -> u64 {
        match bits(self.conf, 0, 2) {
            1 => self.bus * PARTS,
            2 => TICKS * PARTS / 17_500_000,
            _ => CRYSTAL * PARTS,
        }
    }

    pub(crate) fn clocked(&mut self, bus: u64, now: u64) {
        self.bus = bus;
        self.go_on(now);
    }

    fn go_on(&mut self, now: u64) {
        for n in 0..TIMERS {
            self.go_by(n, self.clock(), now);
        }
    }

    /// The clock of a counter lasts so many parts of a tick from `now` on: the
    /// counter goes on from where it is.
    pub(crate) fn go_by(&mut self, n: usize, clock: u64, now: u64) {
        let timer = &mut self.timers[n];
        if timer.clock == clock {
            return;
        }
        let count = timer.at(now, self.shape);
        timer.clock = clock;
        if timer.still.is_none() {
            timer.since = (now * PARTS).saturating_sub(count * timer.count(self.shape));
        }
    }

    /// Puts its signals among the others.
    pub(crate) fn signal(&self, signals: &mut Signals, now: u64) {
        for (signal, channel) in (self.shape.signal..).zip(&self.channels) {
            let count = self.timers[channel.timer()].at(now, self.shape) as u32;
            let level = if channel.is_on {
                (channel.from..channel.from + channel.lasts).contains(&count)
            } else {
                bit(channel.conf, 3)
            };
            signals.put(signal, level, true);
        }
    }
}

impl Channel {
    const fn timer(&self) -> usize {
        bits(self.conf, 0, 2) as usize
    }

    /// Its counter went round. Says whether what it was to do it has done.
    fn go_round(&mut self, most: u32) -> bool {
        if std::mem::take(&mut self.waits) {
            self.is_on = bit(self.conf, 2);
            self.from = self.high;
        }
        if std::mem::take(&mut self.starts) {
            self.lasts = self.duty >> 4;
            self.to_go = bits(self.steps, 20, 10);
            self.rounds = bits(self.steps, 10, 10);
            self.up = bit(self.steps, 30);
            return self.to_go == 0;
        }
        if self.to_go == 0 {
            return false;
        }
        self.rounds = self.rounds.saturating_sub(1);
        if self.rounds > 0 {
            return false;
        }
        self.rounds = bits(self.steps, 10, 10);
        let by = bits(self.steps, 0, 10);
        self.lasts = if self.up {
            self.lasts.wrapping_add(by)
        } else {
            self.lasts.wrapping_sub(by)
        } & bits(!0, 0, most + 1);
        self.to_go -= 1;
        self.to_go == 0
    }

    const fn is_busy(&self) -> bool {
        self.waits || self.starts || self.to_go > 0
    }
}

impl<const CHANNELS: usize> Block for Ledc<CHANNELS> {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        Some(match at {
            _ if at < CHANNEL * CHANNELS as u32 => {
                let channel = &self.channels[at as usize / CHANNEL as usize];
                match at % CHANNEL {
                    0x00 => channel.conf,
                    0x04 => channel.high,
                    0x08 => channel.duty,
                    0x0c => channel.steps | u32::from(channel.starts) << 31,
                    _ => channel.lasts << 4,
                }
            }
            0xa0..0xc0 => {
                let timer = &self.timers[(at as usize - 0xa0) / 8];
                if at % 8 == 0 {
                    timer.conf
                } else {
                    timer.at(now, self.shape) as u32
                }
            }
            0xc0 => self.flags.raw,
            0xc4 => self.flags.shown(),
            0xc8 => self.flags.let_through,
            0xd0 => self.conf,
            0xfc => 0x1906_1700,
            _ => return None,
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        let most = self.shape.most;
        match at {
            _ if at < CHANNEL * CHANNELS as u32 => {
                let channel = &mut self.channels[at as usize / CHANNEL as usize];
                match at % CHANNEL {
                    0x00 => {
                        // Counting the rounds is not here.
                        if bit(value, 15) {
                            return None;
                        }
                        channel.waits |= bit(value, 4);
                        channel.conf = value & !(1 << 4);
                        // It is off at once.
                        channel.is_on &= bit(value, 2);
                    }
                    0x04 => channel.high = bits(value, 0, most),
                    0x08 => channel.duty = bits(value, 0, most + 5),
                    0x0c => {
                        channel.steps = value & !(1 << 31);
                        channel.starts |= bit(value, 31);
                    }
                    _ => {}
                }
            }
            0xa0..0xc0 if at.is_multiple_of(8) => {
                let timer = &mut self.timers[(at as usize - 0xa0) / 8];
                let take = self.shape.take();
                timer.conf = value & !(1 << take);
                let taken = if bit(value, take) { value } else { timer.taken };
                timer.set(taken, now, self.shape);
            }
            0xc8 => self.flags.let_through = value,
            0xcc => self.flags.raw &= !value,
            0xd0 => {
                self.conf = value;
                self.go_on(now);
            }
            0xfc => {}
            _ => return None,
        }
        self.seen = now;
        Some(())
    }

    fn next(&self) -> u64 {
        let shape = self.shape;
        let mut next = NEVER;
        for (n, timer) in self.timers.iter().enumerate() {
            // A program may ask for it without an interrupt.
            let is_heard = !bit(self.flags.raw, n as u32)
                || self
                    .channels
                    .iter()
                    .any(|channel| channel.timer() == n && channel.is_busy());
            if is_heard {
                next = next.min(timer.when(0, self.seen, shape));
            }
        }
        for channel in self.channels.iter().filter(|channel| channel.is_on) {
            let timer = &self.timers[channel.timer()];
            let (from, to) = (channel.from.into(), u64::from(channel.from + channel.lasts));
            if from == to || (from == 0 && to >= timer.round(shape)) {
                continue;
            }
            next = next.min(timer.when(from, self.seen, shape));
            let down = if to >= timer.round(shape) { 0 } else { to };
            next = next.min(timer.when(down, self.seen, shape));
        }
        next
    }

    fn turn(&mut self, now: u64) {
        let shape = self.shape;
        for n in 0..TIMERS {
            let timer = self.timers[n];
            if timer.when(0, self.seen, shape) > now {
                continue;
            }
            self.flags.raw |= 1 << n;
            for (bit, channel) in (ENDED..).zip(&mut self.channels) {
                if channel.timer() == n && channel.go_round(shape.most) {
                    self.flags.raw |= 1 << bit;
                }
            }
        }
        self.seen = now;
    }

    fn asks(&self) -> bool {
        self.flags.shown() != 0
    }
}
