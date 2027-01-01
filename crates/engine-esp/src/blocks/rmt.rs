use protobench_contracts::{State, Unfit, state};

use super::{Block, Flags, Kept, Signals, bit, bits};
use crate::pace::{CRYSTAL, NEVER, TICKS};

/// The signal of the first channel that sends.
const SIGNAL: u8 = 51;
/// Words of memory a channel has, and all there are.
const BLOCK: usize = 48;
const WORDS: usize = 4 * BLOCK;
const MEMORY: u32 = 0x400;
const CLOCKS: u32 = 0x68;

/// Interrupts of the first of the two channels that send.
const DONE: u32 = 0;
const LIMIT: u32 = 8;
const LOOP: u32 = 12;

/// What a channel is set to do, bit by bit of `Sender::conf`: to send again
/// when it ends, to go round its memory, the level it rests at and whether it
/// gives it, and how many blocks of memory it has.
pub(crate) const AGAIN: u32 = 3;
pub(crate) const ROUND: u32 = 4;
pub(crate) const RESTS_AT: u32 = 5;
pub(crate) const RESTS: u32 = 6;
pub(crate) const HAS: u32 = 16;

/// A channel that sends.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sender {
    pub(crate) conf: u32,
    /// After how many words it tells, and after how many times it sent all.
    pub(crate) limit: u32,
    /// The half word it reads next, from its first.
    at: u32,
    /// Words sent since it last told.
    sent: u32,
    rounds: u32,
    level: bool,
    /// When the level it is at ends.
    ends: u64,
}

state!(value Sender { conf, limit, at, sent, rounds, level, ends });

/// What a channel has to tell: it sent all, or as many words, or as many
/// times, as it was to say.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Told {
    pub(crate) done: bool,
    pub(crate) limit: bool,
    pub(crate) rounds: bool,
}

/// Channels that send levels, and how long each lasts, from a memory they
/// share.
#[derive(Debug)]
pub(crate) struct Senders<const N: usize, const WORDS: usize> {
    pub(crate) each: [Sender; N],
    pub(crate) memory: [u32; WORDS],
    /// Words of a block of the memory, and the signal of the first.
    block: usize,
    signal: u8,
}

impl<const N: usize, const WORDS: usize> State for Senders<N, WORDS> {
    fn save(&self, to: &mut Vec<u8>) {
        self.each.save(to);
        self.memory.save(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.each.restore(from)?;
        self.memory.restore(from)
    }
}

impl<const N: usize, const WORDS: usize> Senders<N, WORDS> {
    /// Channels with so many words each, the first of which gives `signal`.
    pub(crate) const fn new(block: usize, signal: u8, conf: u32) -> Self {
        Self {
            each: [Sender {
                conf,
                limit: 0x80,
                at: 0,
                sent: 0,
                rounds: 0,
                level: false,
                ends: NEVER,
            }; N],
            memory: [0; WORDS],
            block,
            signal,
        }
    }

    pub(crate) fn signal(&self, signals: &mut Signals) {
        for (signal, sender) in (self.signal..).zip(&self.each) {
            let is_still = sender.ends == NEVER && bit(sender.conf, RESTS);
            let level = if is_still {
                bit(sender.conf, RESTS_AT)
            } else {
                sender.level
            };
            signals.put(signal, level, true);
        }
    }

    pub(crate) fn is_on(&self, n: usize) -> bool {
        self.each[n].ends != NEVER
    }

    /// The level a channel is at ends by `now`.
    pub(crate) fn is_due(&self, n: usize, now: u64) -> bool {
        self.each[n].ends <= now
    }

    /// The word of the memory a channel is at.
    pub(crate) fn place(&self, n: usize) -> u32 {
        (n * self.block) as u32 + self.each[n].at / 2
    }

    pub(crate) fn stop(&mut self, n: usize) {
        self.each[n].ends = NEVER;
    }

    /// It reads from its first word again.
    pub(crate) fn rewind(&mut self, n: usize) {
        (self.each[n].at, self.each[n].sent) = (0, 0);
    }

    pub(crate) fn forget_rounds(&mut self, n: usize) {
        self.each[n].rounds = 0;
    }

    pub(crate) fn next(&self) -> u64 {
        self.each.iter().map(|one| one.ends).min().unwrap_or(NEVER)
    }

    /// Goes to the next level of a channel, at `now`. A unit of what lasts is
    /// of so many ticks.
    pub(crate) fn step(&mut self, n: usize, unit: u64, now: u64) -> Told {
        let mut told = Told::default();
        let sender = &mut self.each[n];
        let len = bits(sender.conf, HAS, 4) * self.block as u32;
        let mut ends_seen = 0;
        loop {
            // A word was sent when its second half was.
            if sender.at > 0 && sender.at.is_multiple_of(2) {
                sender.sent += 1;
                if sender.sent == bits(sender.limit, 0, 9) {
                    sender.sent = 0;
                    told.limit = true;
                }
            }
            if sender.at / 2 >= len {
                sender.at = 0;
                if !bit(sender.conf, ROUND) {
                    break;
                }
            }
            let word = self.memory[(n * self.block + sender.at as usize / 2) % WORDS];
            let half = word >> (16 * (sender.at % 2)) & 0xffff;
            let lasts = u64::from(half & 0x7fff);
            sender.level = half >> 15 != 0;
            if lasts > 0 {
                sender.at += 1;
                sender.ends = now + lasts * unit;
                return told;
            }
            // The end of what is sent.
            sender.at = 0;
            ends_seen += 1;
            if !bit(sender.conf, AGAIN) || ends_seen > 1 {
                break;
            }
            if bit(sender.limit, 19) {
                sender.rounds += 1;
                if sender.rounds >= bits(sender.limit, 9, 10) {
                    sender.rounds = 0;
                    told.rounds = true;
                }
            }
        }
        sender.ends = NEVER;
        told.done = true;
        told
    }
}

/// The remote control of the ESP32-C3 (chapter 33 of the manual): it sends
/// levels and how long they last from a memory. Receiving is not here yet, nor
/// a carrier under what is sent.
#[derive(Debug)]
pub(crate) struct Rmt {
    kept: Kept,
    bus: u64,
    flags: Flags,
    senders: Senders<2, WORDS>,
}

state!(struct Rmt { kept, bus, flags, senders } leaves {});

impl Rmt {
    pub(crate) fn new(bus: u64) -> Self {
        Self {
            kept: Kept::new(
                &[(0x18, 0x24), (0x48, 0x54), (0x60, 0x6c), (0xcc, 0xcc)],
                &[
                    (0x18, 3 << 28 | 1 << 23 | 0x7fff << 8 | 2),
                    (0x1c, 15 << 5 | 1 << 3),
                    (0x20, 3 << 28 | 1 << 23 | 0x7fff << 8 | 2),
                    (0x24, 15 << 5 | 1 << 3),
                    (0x48, 0x40_0040),
                    (0x4c, 0x40_0040),
                    (0x60, 0x80),
                    (0x64, 0x80),
                    (CLOCKS, 1 << 26 | 1 << 24 | 1 << 4),
                    (0xcc, 0x0200_6231),
                ],
            ),
            bus,
            flags: Flags::default(),
            senders: Senders::new(BLOCK, SIGNAL, 7 << 20 | 1 << HAS | 2 << 8),
        }
    }

    pub(crate) fn clocked(&mut self, bus: u64) {
        self.bus = bus;
    }

    pub(crate) fn signal(&self, signals: &mut Signals) {
        self.senders.signal(signals);
    }

    /// Ticks one unit of the durations of a channel lasts.
    fn unit(&self, conf: u32) -> u64 {
        let clocks = self.kept.get(CLOCKS);
        let source = match bits(clocks, 24, 2) {
            2 => TICKS / 17_500_000,
            3 => CRYSTAL,
            _ => self.bus,
        };
        let (a, b) = (bits(clocks, 12, 6), bits(clocks, 18, 6));
        let whole = source * u64::from(bits(clocks, 4, 8) + 1);
        let part = if a == 0 {
            0
        } else {
            source * u64::from(b) / u64::from(a)
        };
        let by = match bits(conf, 8, 8) {
            0 => 256,
            by => by.into(),
        };
        (whole + part) * by
    }

    fn step(&mut self, n: usize, now: u64) {
        let unit = self.unit(self.senders.each[n].conf);
        let told = self.senders.step(n, unit, now);
        let all = u32::from(told.done) << DONE
            | u32::from(told.limit) << LIMIT
            | u32::from(told.rounds) << LOOP;
        self.flags.raw |= all << n;
    }
}

impl Block for Rmt {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        Some(match at {
            0x10 | 0x14 => self.senders.each[at as usize / 4 - 4].conf,
            0x28 | 0x2c => {
                let n = at as usize / 4 - 10;
                u32::from(self.senders.is_on(n)) << 9 | self.senders.place(n)
            }
            0x30 | 0x34 => 0,
            0x38 => self.flags.raw,
            0x3c => self.flags.shown(),
            0x40 => self.flags.let_through,
            0x58 | 0x5c => self.senders.each[at as usize / 4 - 22].limit,
            MEMORY..0x700 => self.senders.memory[(at - MEMORY) as usize / 4],
            // Only to be written.
            0x44 | 0x70 => 0,
            _ => return self.kept.read(at, now),
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        match at {
            0x10 | 0x14 => {
                let n = at as usize / 4 - 4;
                // Those that only start something read as 0.
                self.senders.each[n].conf = value & !(1 << 24 | 1 << 23 | 1 << 7 | 7 & !(1 << 3));
                if bit(value, 7) {
                    self.senders.stop(n);
                }
                if bit(value, 1) {
                    self.senders.rewind(n);
                }
                if bit(value, 0) {
                    if bit(value, 21) {
                        return None;
                    }
                    self.senders.forget_rounds(n);
                    self.step(n, now);
                }
            }
            // To receive.
            0x1c | 0x24 if bit(value, 0) => return None,
            // Two that start together.
            0x6c if bit(value, 2) => return None,
            0x1c | 0x24 => self.kept.set(at, value & !(1 << 15 | 1 << 14 | 6)),
            0x40 => self.flags.let_through = value,
            0x44 => self.flags.raw &= !value,
            0x58 | 0x5c => {
                let n = at as usize / 4 - 22;
                self.senders.each[n].limit = value & !(1 << 20);
                if bit(value, 20) {
                    self.senders.forget_rounds(n);
                }
            }
            0x70 => {}
            MEMORY..0x700 => self.senders.memory[(at - MEMORY) as usize / 4] = value,
            _ => return self.kept.write(at, value, now),
        }
        Some(())
    }

    fn next(&self) -> u64 {
        self.senders.next()
    }

    fn turn(&mut self, now: u64) {
        for n in 0..self.senders.each.len() {
            if self.senders.is_due(n, now) {
                self.step(n, now);
            }
        }
    }

    fn asks(&self) -> bool {
        self.flags.shown() != 0
    }
}
