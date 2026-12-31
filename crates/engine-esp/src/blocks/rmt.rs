use protobench_contracts::state;

use super::{Block, Flags, Kept, Signals, bit, bits};
use crate::pace::{CRYSTAL, NEVER, TICKS};

/// The signal of the first channel that sends.
const SIGNAL: u8 = 51;
/// Words of memory a channel has, and all there are.
const BLOCK: u32 = 48;
const WORDS: usize = 4 * BLOCK as usize;
const MEMORY: u32 = 0x400;
const CLOCKS: u32 = 0x68;

/// Interrupts of the first of the two channels that send.
const DONE: u32 = 0;
const LIMIT: u32 = 8;
const LOOP: u32 = 12;

/// A channel that sends.
#[derive(Debug, Clone, Copy)]
struct Sender {
    conf: u32,
    limit: u32,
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

/// The remote control of the ESP32-C3 (chapter 33 of the manual): it sends
/// levels and how long they last from a memory. Receiving is not here yet, nor
/// a carrier under what is sent.
#[derive(Debug)]
pub(crate) struct Rmt {
    kept: Kept,
    bus: u64,
    flags: Flags,
    senders: [Sender; 2],
    memory: [u32; WORDS],
}

state!(struct Rmt { kept, bus, flags, senders, memory } leaves {});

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
            senders: [Sender {
                conf: 7 << 20 | 1 << 16 | 2 << 8,
                limit: 0x80,
                at: 0,
                sent: 0,
                rounds: 0,
                level: false,
                ends: NEVER,
            }; 2],
            memory: [0; WORDS],
        }
    }

    pub(crate) fn clocked(&mut self, bus: u64) {
        self.bus = bus;
    }

    pub(crate) fn signal(&self, signals: &mut Signals) {
        for (signal, sender) in (SIGNAL..).zip(&self.senders) {
            let is_still = sender.ends == NEVER && bit(sender.conf, 6);
            let level = if is_still {
                bit(sender.conf, 5)
            } else {
                sender.level
            };
            signals.put(signal, level, true);
        }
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

    /// Goes to the next level of a channel, at `now`.
    fn step(&mut self, n: usize, now: u64) {
        let unit = self.unit(self.senders[n].conf);
        let sender = &mut self.senders[n];
        let len = bits(sender.conf, 16, 3) * BLOCK;
        let mut ends_seen = 0;
        loop {
            // A word was sent when its second half was.
            if sender.at > 0 && sender.at.is_multiple_of(2) {
                sender.sent += 1;
                if sender.sent == bits(sender.limit, 0, 9) {
                    sender.sent = 0;
                    self.flags.raw |= 1 << (LIMIT + n as u32);
                }
            }
            if sender.at / 2 >= len {
                sender.at = 0;
                if !bit(sender.conf, 4) {
                    break;
                }
            }
            let word = self.memory[(n as u32 * BLOCK + sender.at / 2) as usize % WORDS];
            let half = word >> (16 * (sender.at % 2)) & 0xffff;
            let lasts = u64::from(half & 0x7fff);
            sender.level = half >> 15 != 0;
            if lasts > 0 {
                sender.at += 1;
                sender.ends = now + lasts * unit;
                return;
            }
            // The end of what is sent.
            sender.at = 0;
            ends_seen += 1;
            if !bit(sender.conf, 3) || ends_seen > 1 {
                break;
            }
            if bit(sender.limit, 19) {
                sender.rounds += 1;
                if sender.rounds >= bits(sender.limit, 9, 10) {
                    sender.rounds = 0;
                    self.flags.raw |= 1 << (LOOP + n as u32);
                }
            }
        }
        sender.ends = NEVER;
        self.flags.raw |= 1 << (DONE + n as u32);
    }
}

impl Block for Rmt {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        Some(match at {
            0x10 | 0x14 => self.senders[at as usize / 4 - 4].conf,
            0x28 | 0x2c => {
                let n = at as usize / 4 - 10;
                let sender = &self.senders[n];
                let is_on = u32::from(sender.ends != NEVER);
                is_on << 9 | (n as u32 * BLOCK + sender.at / 2)
            }
            0x30 | 0x34 => 0,
            0x38 => self.flags.raw,
            0x3c => self.flags.shown(),
            0x40 => self.flags.let_through,
            0x58 | 0x5c => self.senders[at as usize / 4 - 22].limit,
            MEMORY..0x700 => self.memory[(at - MEMORY) as usize / 4],
            // Only to be written.
            0x44 | 0x70 => 0,
            _ => return self.kept.read(at, now),
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        match at {
            0x10 | 0x14 => {
                let n = at as usize / 4 - 4;
                let sender = &mut self.senders[n];
                // Those that only start something read as 0.
                sender.conf = value & !(1 << 24 | 1 << 23 | 1 << 7 | 7 & !(1 << 3));
                if bit(value, 7) {
                    sender.ends = NEVER;
                }
                if bit(value, 1) {
                    (sender.at, sender.sent) = (0, 0);
                }
                if bit(value, 0) {
                    if bit(value, 21) {
                        return None;
                    }
                    sender.rounds = 0;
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
                let sender = &mut self.senders[at as usize / 4 - 22];
                sender.limit = value & !(1 << 20);
                if bit(value, 20) {
                    sender.rounds = 0;
                }
            }
            0x70 => {}
            MEMORY..0x700 => self.memory[(at - MEMORY) as usize / 4] = value,
            _ => return self.kept.write(at, value, now),
        }
        Some(())
    }

    fn next(&self) -> u64 {
        self.senders[0].ends.min(self.senders[1].ends)
    }

    fn turn(&mut self, now: u64) {
        for n in 0..self.senders.len() {
            if self.senders[n].ends <= now {
                self.step(n, now);
            }
        }
    }

    fn asks(&self) -> bool {
        self.flags.shown() != 0
    }
}
