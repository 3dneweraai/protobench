use std::collections::VecDeque;

use protobench_contracts::state;

use super::{Block, Flags, Kept, bit};
use crate::pace::{NEVER, TICKS};

/// The most bytes a packet has.
const PACKET: usize = 64;
/// How long after a packet is ready the computer takes it: it asks again and
/// again within a millisecond.
const TAKES: u64 = TICKS / 20_000;
const FRAME: u64 = TICKS / 1_000;

const START: u32 = 1 << 1;
const ARRIVED: u32 = 1 << 2;
const TAKEN: u32 = 1 << 3;
/// The computer asked whether there is something to take.
const ASKED: u32 = 1 << 8;

/// The most bytes that wait for who reads what the computer got.
pub(crate) const MOST: usize = 1 << 16;

/// The serial port inside the chip that is a USB device (chapter 30 of the
/// manual): the bytes and not the wire.
#[derive(Debug)]
pub(crate) struct Usb {
    kept: Kept,
    flags: Flags,
    /// A computer is at the other end.
    is_there: bool,
    since: u64,
    /// The frame it last told the program of.
    frame: u64,
    packet: Vec<u8>,
    is_ready: bool,
    taken: u64,
    heard: VecDeque<u8>,
    coming: VecDeque<u8>,
    /// What the computer got, and when.
    pub(crate) told: Vec<(u64, u8)>,
}

state!(struct Usb {
    kept, flags, is_there, since, frame, packet, is_ready, taken, heard, coming,
} leaves { told });

impl Usb {
    pub(crate) fn new(is_there: bool) -> Self {
        Self {
            kept: Kept::new(
                &[(0x18, 0x1c), (0x28, 0x48), (0x80, 0x80)],
                &[
                    (0x18, 0x4200),
                    (0x28, 1),
                    (0x2c, 1),
                    (0x30, 1),
                    (0x34, 1),
                    (0x48, 2),
                    (0x80, 0x0200_7300),
                ],
            ),
            flags: Flags {
                raw: TAKEN,
                let_through: 0,
            },
            is_there,
            since: 0,
            frame: 0,
            packet: Vec::new(),
            is_ready: false,
            taken: NEVER,
            heard: VecDeque::new(),
            coming: VecDeque::new(),
            told: Vec::new(),
        }
    }

    /// As after a reset at `now`; the computer stays where it is.
    pub(crate) fn reset(&mut self, now: u64) {
        let (coming, told) = (
            std::mem::take(&mut self.coming),
            std::mem::take(&mut self.told),
        );
        *self = Self {
            since: now,
            coming,
            told,
            ..Self::new(self.is_there)
        };
    }

    /// Nothing is on its way any more.
    pub(crate) fn forget(&mut self) {
        self.coming.clear();
    }

    /// The computer sends it bytes.
    pub(crate) fn hears(&mut self, bytes: &[u8]) {
        self.coming.extend(bytes);
        self.arrive();
    }

    fn arrive(&mut self) {
        if self.is_there && self.heard.is_empty() && !self.coming.is_empty() {
            let len = self.coming.len().min(PACKET);
            self.heard.extend(self.coming.drain(..len));
            self.flags.raw |= ARRIVED;
        }
    }

    fn hand_over(&mut self, now: u64) {
        if !self.is_ready {
            self.is_ready = true;
            self.taken = if self.is_there { now + TAKES } else { NEVER };
        }
    }

    const fn frames(&self, now: u64) -> u64 {
        if self.is_there {
            (now - self.since) / FRAME
        } else {
            0
        }
    }

    /// The computer marks every millisecond. Who reads what it gets has the
    /// port open, and so it asks for more all the time: here that is told once
    /// in each.
    const fn mark(&mut self, now: u64) {
        let frame = self.frames(now);
        if frame != self.frame {
            self.frame = frame;
            self.flags.raw |= START | ASKED;
        }
    }
}

impl Block for Usb {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        self.mark(now);
        Some(match at {
            0x00 => {
                let byte = self.heard.pop_front().unwrap_or(0);
                self.arrive();
                byte.into()
            }
            0x04 => {
                let is_free = !self.is_ready && self.packet.len() < PACKET;
                u32::from(is_free) << 1 | u32::from(!self.heard.is_empty()) << 2
            }
            0x08 => self.flags.raw,
            0x0c => self.flags.shown(),
            0x10 => self.flags.let_through,
            0x14 => 0,
            0x20 => 0x44,
            0x24 => (self.frames(now) & 0x7ff) as u32,
            _ => self.kept.has(at).then(|| self.kept.get(at))?,
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        self.mark(now);
        match at {
            0x00 => {
                if !self.is_ready && self.packet.len() < PACKET {
                    self.packet.push(value as u8);
                    if self.packet.len() == PACKET {
                        self.hand_over(now);
                    }
                }
            }
            0x04 => {
                if bit(value, 0) {
                    self.hand_over(now);
                }
            }
            0x08 | 0x0c | 0x20 | 0x24 => {}
            0x10 => self.flags.let_through = value,
            0x14 => self.flags.raw &= !value,
            _ => return self.kept.write(at, value, now),
        }
        Some(())
    }

    fn next(&self) -> u64 {
        if self.is_there && self.flags.let_through & !self.flags.raw & (START | ASKED) != 0 {
            self.taken.min(self.since + (self.frame + 1) * FRAME)
        } else {
            self.taken
        }
    }

    fn turn(&mut self, now: u64) {
        self.mark(now);
        if self.taken <= now {
            self.told
                .extend(self.packet.drain(..).map(|byte| (now, byte)));
            // Nobody may be there to take them.
            if self.told.len() > MOST {
                self.told.drain(..MOST / 2);
            }
            self.is_ready = false;
            self.taken = NEVER;
            self.flags.raw |= TAKEN;
        }
    }

    fn asks(&self) -> bool {
        self.flags.shown() != 0
    }
}
