use protobench_contracts::state;

use crate::{
    blocks::{
        Block, Flags, Kept, Signals, bit, bits,
        rmt::{AGAIN, HAS, RESTS, RESTS_AT, ROUND, Senders},
    },
    pace::TICKS,
};

const CHANNELS: usize = 8;
/// Words of memory a channel has, and all there are.
const BLOCK: usize = 64;
const WORDS: usize = CHANNELS * BLOCK;
/// The signal of the first channel.
const SIGNAL: u8 = 87;

const CONF: u32 = 0x20;
const STATUS: u32 = 0x60;
const RAW: u32 = 0xa0;
const LIMITS: u32 = 0xd0;
const BOTH: u32 = 0xf0;
const MEMORY: u32 = 0x800;

/// In what both share: the channels go round their memory.
const GOES_ROUND: u32 = 1;

/// The remote control of the ESP32 (chapter 15 of its manual): eight channels
/// that send as those of the other chips do. Receiving is not here yet, nor a
/// carrier under what is sent.
#[derive(Debug)]
pub(super) struct Rmt {
    kept: Kept,
    bus: u64,
    flags: Flags,
    senders: Senders<CHANNELS, WORDS>,
}

state!(struct Rmt { kept, bus, flags, senders } leaves {});

const FIRST_0: u32 = 3 << 28 | 1 << 24 | 0x1000 << 8 | 2;
const FIRST_1: u32 = 0xf << 8 | 1 << 5;

impl Rmt {
    pub(super) fn new(bus: u64) -> Self {
        Self {
            kept: Kept::new(
                &[(CONF, 0x5c), (0x80, 0x9c), (0xb0, BOTH), (0xfc, 0xfc)],
                &[
                    (0x20, FIRST_0),
                    (0x24, FIRST_1),
                    (0x28, FIRST_0),
                    (0x2c, FIRST_1),
                    (0x30, FIRST_0),
                    (0x34, FIRST_1),
                    (0x38, FIRST_0),
                    (0x3c, FIRST_1),
                    (0x40, FIRST_0),
                    (0x44, FIRST_1),
                    (0x48, FIRST_0),
                    (0x4c, FIRST_1),
                    (0x50, FIRST_0),
                    (0x54, FIRST_1),
                    (0x58, FIRST_0),
                    (0x5c, FIRST_1),
                    (0xb0, 0x40_0040),
                    (0xb4, 0x40_0040),
                    (0xb8, 0x40_0040),
                    (0xbc, 0x40_0040),
                    (0xc0, 0x40_0040),
                    (0xc4, 0x40_0040),
                    (0xc8, 0x40_0040),
                    (0xcc, 0x40_0040),
                    (0xd0, 0x80),
                    (0xd4, 0x80),
                    (0xd8, 0x80),
                    (0xdc, 0x80),
                    (0xe0, 0x80),
                    (0xe4, 0x80),
                    (0xe8, 0x80),
                    (0xec, 0x80),
                    (0xfc, 0x1602_2600),
                ],
            ),
            bus,
            flags: Flags::default(),
            senders: Senders::new(BLOCK, SIGNAL, 1 << HAS),
        }
    }

    pub(super) fn clocked(&mut self, bus: u64) {
        self.bus = bus;
    }

    pub(super) fn signal(&self, signals: &mut Signals) {
        self.senders.signal(signals);
    }

    /// The two settings of a channel.
    fn conf(&self, n: usize) -> (u32, u32) {
        let at = CONF + 8 * n as u32;
        (self.kept.get(at), self.kept.get(at + 4))
    }

    /// Tells a channel what it is set to.
    fn settle(&mut self, n: usize) {
        let (one, two) = self.conf(n);
        let sender = &mut self.senders.each[n];
        sender.conf = bits(two, 6, 1) << AGAIN
            | bits(self.kept.get(BOTH), GOES_ROUND, 1) << ROUND
            | bits(two, 18, 1) << RESTS_AT
            | bits(two, 19, 1) << RESTS
            | bits(one, 24, 4) << HAS;
        sender.limit = bits(self.kept.get(LIMITS + 4 * n as u32), 0, 9);
    }

    fn step(&mut self, n: usize, now: u64) {
        let (one, two) = self.conf(n);
        let source = if bit(two, 17) {
            self.bus
        } else {
            TICKS / 1_000_000
        };
        let by = match bits(one, 0, 8) {
            0 => 256,
            by => by.into(),
        };
        let told = self.senders.step(n, source * by, now);
        self.flags.raw |= u32::from(told.done) << (3 * n) | u32::from(told.limit) << (24 + n);
    }
}

impl Block for Rmt {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        Some(match at {
            STATUS..0x80 => {
                let n = (at - STATUS) as usize / 4;
                u32::from(self.senders.is_on(n)) << 24 | self.senders.place(n) << 12
            }
            RAW => self.flags.raw,
            0xa4 => self.flags.shown(),
            0xa8 => self.flags.let_through,
            // Only to be written.
            0xac => 0,
            MEMORY..0x1000 => self.senders.memory[(at - MEMORY) as usize / 4],
            _ => return self.kept.read(at, now),
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        match at {
            CONF..STATUS => {
                let n = (at - CONF) as usize / 8;
                if at % 8 == 0 {
                    self.kept.set(at, value);
                    self.settle(n);
                    return Some(());
                }
                // To receive.
                if bit(value, 1) {
                    return None;
                }
                // Those that only start something are not kept.
                self.kept.set(at, value & !(1 << 16 | 0x1f & !(1 << 1)));
                self.settle(n);
                if bit(value, 3) {
                    self.senders.rewind(n);
                }
                if bit(value, 0) {
                    // With a carrier.
                    if bit(self.conf(n).0, 28) {
                        return None;
                    }
                    self.step(n, now);
                }
            }
            RAW | 0xa4 | STATUS..0x80 => {}
            0xa8 => self.flags.let_through = value,
            0xac => self.flags.raw &= !value,
            LIMITS..=BOTH => {
                self.kept.set(at, value);
                for n in 0..CHANNELS {
                    self.settle(n);
                }
            }
            MEMORY..0x1000 => self.senders.memory[(at - MEMORY) as usize / 4] = value,
            _ => return self.kept.write(at, value, now),
        }
        Some(())
    }

    fn next(&self) -> u64 {
        self.senders.next()
    }

    fn turn(&mut self, now: u64) {
        for n in 0..CHANNELS {
            if self.senders.is_due(n, now) {
                self.step(n, now);
            }
        }
    }

    fn asks(&self) -> bool {
        self.flags.shown() != 0
    }
}
