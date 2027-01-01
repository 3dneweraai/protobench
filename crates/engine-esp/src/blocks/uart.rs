use std::collections::VecDeque;

use protobench_contracts::state;

use super::{Block, Flags, Kept, bit, bits};
use crate::pace::{CRYSTAL, NEVER, TICKS};

/// Bytes each way.
const ROOM: usize = 128;

const FIFO: u32 = 0x00;
const DIVIDER: u32 = 0x14;
const FRAME: u32 = 0x20;
const LIMITS: u32 = 0x24;
const SILENCE: u32 = 0x60;
const CLOCK: u32 = 0x78;
const ID: u32 = 0x80;

/// Its interrupts.
const FULL: u32 = 1 << 0;
const EMPTY: u32 = 1 << 1;
const PARITY: u32 = 1 << 2;
const FRAMING: u32 = 1 << 3;
const OVERFLOW: u32 = 1 << 4;
const BREAK: u32 = 1 << 7;
const SILENT: u32 = 1 << 8;
const DONE: u32 = 1 << 14;

/// A frame on its way: its bits from the first on, and when the next of them
/// begins or is heard.
#[derive(Debug, Clone, Copy)]
struct Frame {
    bits: u32,
    since: u64,
    /// Bits that are done.
    done: u32,
    /// Halves of a bit that were gone at `since`: 0 until its speed changes.
    gone: u64,
}

state!(value Frame { bits, since, done, gone });

/// A serial port (chapter 26 of the manual), bit by bit on its wires.
#[derive(Debug)]
pub(crate) struct Uart {
    kept: Kept,
    /// Ticks of the clock of the peripherals.
    bus: u64,
    /// Bits of the whole part of its divider.
    whole: u32,
    flags: Flags,
    to_send: VecDeque<u8>,
    heard: VecDeque<u8>,
    sending: Option<Frame>,
    hearing: Option<Frame>,
    /// The wire it sends on, and the one it hears.
    out: bool,
    line: bool,
    /// When the wire will have been silent for as long as is told.
    silent: u64,
}

state!(struct Uart {
    kept, bus, flags, to_send, heard, sending, hearing, out, line, silent,
} leaves { whole });

/// Bits a tick is divided in, for the length of a bit on the wire.
const PARTS: u32 = 12;

impl Uart {
    pub(crate) fn new(bus: u64) -> Self {
        Self {
            kept: Kept::new(
                &[(DIVIDER, 0x18), (FRAME, 0x2c), (0x34, SILENCE), (CLOCK, ID)],
                &[
                    (DIVIDER, 0x2b6),
                    (0x18, 8),
                    (FRAME, 0x1000_001c),
                    (LIMITS, 0x60 << 9 | 0x60),
                    (0x28, 0xfff),
                    (0x2c, 0xfff),
                    (0x38, 0xf0),
                    (0x3c, 0x13 << 9 | 0xe0),
                    (0x40, 0x11 << 9),
                    (0x44, 10),
                    (0x48, 0x100 << 10 | 0x100),
                    (0x50, 0x901),
                    (0x54, 0x901),
                    (0x58, 11),
                    (0x5c, 3 << 8 | 0x2b),
                    (SILENCE, 10 << 16 | 0x12),
                    (CLOCK, 0x0370_1000),
                    (0x7c, 0x0200_8270),
                    (ID, 1 << 30 | 0x500),
                ],
            ),
            bus,
            whole: 12,
            flags: Flags {
                raw: EMPTY,
                let_through: 0,
            },
            to_send: VecDeque::new(),
            heard: VecDeque::new(),
            sending: None,
            hearing: None,
            out: true,
            line: true,
            silent: NEVER,
        }
    }

    /// Its divider goes up to 20 bits, and not 12.
    pub(crate) const fn with_whole_dividers(mut self) -> Self {
        self.whole = 20;
        self
    }

    pub(crate) fn clocked(&mut self, bus: u64, now: u64) {
        let was = self.bit();
        self.bus = bus;
        self.go_on(was, now);
    }

    /// Bits that last another time begin with the one that is on the wire.
    fn go_on(&mut self, was: u64, now: u64) {
        let bit = self.bit();
        if bit == was {
            return;
        }
        // Where each frame last did something, and the halves of a bit from
        // there to where it does something next.
        let again = |frame: Frame, last: u64, next: u64| {
            let began = Self::after(frame, was, last);
            // What is due before now is due now, and only once.
            let lasts = (bit * (next - last) / 2) >> PARTS;
            Frame {
                since: began.max(now.saturating_sub(lasts)),
                gone: last,
                ..frame
            }
        };
        self.sending = self.sending.map(|frame| {
            let next = 2 * u64::from(frame.done);
            again(frame, next.saturating_sub(2), next)
        });
        self.hearing = self.hearing.map(|frame| {
            let next = 2 * u64::from(frame.done) + 1;
            again(frame, next.saturating_sub(2), next)
        });
    }

    /// The level it sends.
    pub(crate) fn sends(&self) -> bool {
        self.out != bit(self.kept.get(FRAME), 22)
    }

    /// The level on the wire it hears is another from `now` on.
    pub(crate) fn hears(&mut self, level: bool, now: u64) {
        let line = level != bit(self.kept.get(FRAME), 19);
        let fell = self.line && !line;
        self.line = line;
        if fell && self.hearing.is_none() {
            self.silent = NEVER;
            self.hearing = Some(Frame {
                bits: 0,
                since: now,
                done: 0,
                gone: 0,
            });
        }
    }

    /// How long a bit lasts, in parts of a tick.
    fn bit(&self) -> u64 {
        let clock = self.kept.get(CLOCK);
        let source = match bits(clock, 20, 2) {
            1 => self.bus << PARTS,
            2 => (TICKS << PARTS) / 17_500_000,
            _ => CRYSTAL << PARTS,
        };
        let divider = self.kept.get(DIVIDER);
        let sixteenths = u64::from(bits(divider, 0, self.whole) * 16 + bits(divider, 20, 4));
        let (a, b) = (u64::from(bits(clock, 6, 6)), u64::from(bits(clock, 0, 6)));
        let whole = source * (u64::from(bits(clock, 12, 8)) + 1);
        let more = (source * b).checked_div(a).unwrap_or(0);
        ((whole + more) * sixteenths.max(16) / 16).max(1)
    }

    /// Data bits and the bit of parity, if there is one and which.
    fn shape(&self) -> (u32, Option<bool>) {
        let frame = self.kept.get(FRAME);
        (
            bits(frame, 2, 2) + 5,
            bit(frame, 1).then_some(bit(frame, 0)),
        )
    }

    const fn after(frame: Frame, bit: u64, halves: u64) -> u64 {
        frame.since + ((bit * halves.saturating_sub(frame.gone) / 2) >> PARTS)
    }

    /// How many bits, in halves, a frame that is sent has.
    fn halves(&self) -> u64 {
        let (data, parity) = self.shape();
        let stops = u64::from(bits(self.kept.get(FRAME), 4, 2).max(1)) + 1;
        2 * u64::from(1 + data + u32::from(parity.is_some())) + stops
    }

    fn start(&mut self, now: u64) {
        let Some(byte) = self.to_send.pop_front() else {
            return;
        };
        let (data, parity) = self.shape();
        let byte = u32::from(byte) & ((1 << data) - 1);
        // The start bit is down, and all after the last data bit is up.
        let mut bits = !0 << (1 + data) | byte << 1;
        if let Some(odd) = parity {
            let is_odd = byte.count_ones() % 2 == 1;
            if is_odd == odd {
                bits &= !(1 << (1 + data));
            }
        }
        self.out = false;
        self.sending = Some(Frame {
            bits,
            since: now,
            done: 1,
            gone: 0,
        });
        self.weigh();
    }

    /// Raises what depends on how many bytes there are.
    fn weigh(&mut self) {
        let limits = self.kept.get(LIMITS);
        if self.to_send.len() <= bits(limits, 9, 9) as usize {
            self.flags.raw |= EMPTY;
        }
        if self.heard.len() >= (bits(limits, 0, 9) as usize).max(1) {
            self.flags.raw |= FULL;
        }
    }

    fn sent_at(&self) -> u64 {
        self.sending.map_or(NEVER, |frame| {
            let halves = (2 * u64::from(frame.done)).min(self.halves());
            Self::after(frame, self.bit(), halves)
        })
    }

    fn heard_at(&self) -> u64 {
        self.hearing.map_or(NEVER, |frame| {
            Self::after(frame, self.bit(), 2 * u64::from(frame.done) + 1)
        })
    }

    fn send_bit(&mut self, now: u64) {
        let Some(mut frame) = self.sending else {
            return;
        };
        if 2 * u64::from(frame.done) >= self.halves() {
            self.sending = None;
            self.start(now);
            if self.sending.is_none() {
                self.flags.raw |= DONE;
            }
            return;
        }
        self.out = bit(frame.bits, frame.done);
        frame.done += 1;
        self.sending = Some(frame);
    }

    /// Hears the middle of a bit.
    fn hear_bit(&mut self, now: u64) {
        let Some(mut frame) = self.hearing else {
            return;
        };
        let (data, parity) = self.shape();
        if frame.done == 0 && self.line {
            // It was no start bit.
            self.hearing = None;
            return;
        }
        frame.bits |= u32::from(self.line) << frame.done;
        frame.done += 1;
        let len = 1 + data + u32::from(parity.is_some()) + 1;
        if frame.done < len {
            self.hearing = Some(frame);
            return;
        }
        self.hearing = None;
        let byte = bits(frame.bits, 1, data);
        if frame.bits == 0 {
            self.flags.raw |= BREAK;
        }
        if !self.line {
            self.flags.raw |= FRAMING;
        }
        if let Some(odd) = parity {
            let ones = byte.count_ones() + u32::from(bit(frame.bits, 1 + data));
            if (ones % 2 == 1) != odd {
                self.flags.raw |= PARITY;
            }
        }
        if self.heard.len() < ROOM {
            self.heard.push_back(byte as u8);
        } else {
            self.flags.raw |= OVERFLOW;
        }
        self.weigh();
        let silence = u64::from(bits(self.kept.get(SILENCE), 16, 10));
        self.silent = if bit(self.kept.get(LIMITS), 21) {
            now + ((self.bit() * silence) >> PARTS)
        } else {
            NEVER
        };
    }
}

impl Block for Uart {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        Some(match at {
            FIFO => {
                let byte = self.heard.pop_front().unwrap_or(0);
                self.weigh();
                byte.into()
            }
            0x04 => self.flags.raw,
            0x08 => self.flags.shown(),
            0x0c => self.flags.let_through,
            0x10 => 0,
            0x1c => {
                let (sends, line) = (u32::from(self.sends()), u32::from(self.line));
                sends << 31
                    | 3 << 29
                    | (self.to_send.len() as u32) << 16
                    | line << 15
                    | 1 << 14
                    | self.heard.len() as u32
            }
            0x30 => 0,
            0x64 => 0,
            0x68 => 0x0008_0100,
            0x6c => {
                let sends = self.sending.map_or(0, |frame| frame.done.min(11));
                let hears = self.hearing.map_or(0, |frame| (frame.done + 1).min(11));
                sends << 4 | hears
            }
            0x70 | 0x74 => 0xfff,
            // What is to be told to the other clock is told at once.
            ID => self.kept.get(at) & !(1 << 31),
            _ => self.kept.has(at).then(|| self.kept.get(at))?,
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        match at {
            FIFO => {
                if self.to_send.len() < ROOM {
                    self.to_send.push_back(value as u8);
                }
                if self.sending.is_none() {
                    self.start(now);
                }
            }
            0x04 | 0x08 => {}
            0x0c => {
                // What has to do with other uses of the port is not here.
                if value & (0x3f << 13 | 3 << 9) & !(1 << 14) != 0 {
                    return None;
                }
                self.flags.let_through = value;
            }
            0x10 => {
                self.flags.raw &= !value;
                self.weigh();
            }
            FRAME => {
                // To measure the speed of who sends, infrared, a wire that is
                // asked first, itself as the other end, and a long silence.
                if value & (1 << 27 | 1 << 16 | 1 << 15 | 1 << 14 | 1 << 8) != 0 {
                    return None;
                }
                if bit(value, 17) {
                    self.heard.clear();
                }
                if bit(value, 18) {
                    self.to_send.clear();
                }
                // The wire is what it was, and turned round may be another.
                let wire = self.line != bit(self.kept.get(at), 19);
                self.kept.set(at, value);
                self.hears(wire, now);
                self.weigh();
            }
            // To tell the other end when to wait.
            LIMITS if bit(value, 20) => return None,
            LIMITS => {
                self.kept.set(at, value);
                self.weigh();
            }
            0x34 | 0x4c if value & 1 != 0 => return None,
            DIVIDER => {
                let was = self.bit();
                self.kept.set(at, value);
                self.go_on(was, now);
            }
            CLOCK => {
                let was = self.bit();
                self.kept.set(at, value);
                self.go_on(was, now);
                if bit(value, 23) {
                    self.sending = None;
                    self.hearing = None;
                    self.out = true;
                }
            }
            _ => return self.kept.write(at, value, now),
        }
        Some(())
    }

    fn next(&self) -> u64 {
        self.sent_at().min(self.heard_at()).min(self.silent)
    }

    fn turn(&mut self, now: u64) {
        if self.sent_at() <= now {
            self.send_bit(now);
        }
        if self.heard_at() <= now {
            self.hear_bit(now);
        }
        if self.silent <= now {
            self.silent = NEVER;
            if !self.heard.is_empty() {
                self.flags.raw |= SILENT;
            }
        }
    }

    fn asks(&self) -> bool {
        self.flags.shown() != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs it until it does nothing, and gives when its wire moved.
    fn moves(uart: &mut Uart, mut now: u64) -> Vec<u64> {
        let (mut moves, mut out) = (Vec::new(), uart.sends());
        while uart.next() != NEVER {
            assert!(uart.next() >= now, "time went back");
            now = uart.next();
            uart.turn(now);
            if uart.sends() != out {
                out = uart.sends();
                moves.push(now);
            }
        }
        moves
    }

    #[test]
    fn a_speed_that_changes_in_a_byte_takes_no_time_back() {
        let mut uart = Uart::new(CRYSTAL);
        uart.write(DIVIDER, 400, 0).unwrap();
        // The bits are down and up in turns, from the first on.
        uart.write(FIFO, 0x55, 0).unwrap();
        let slow = uart.next();
        for _ in 0..3 {
            uart.turn(uart.next());
        }
        // Nearly at the end of the fourth, bits are ten times as short.
        let now = 4 * slow - 10;
        uart.write(DIVIDER, 40, now).unwrap();
        let bit = slow / 10;
        let expected: Vec<u64> = (0..6).map(|n| now + n * bit).collect();
        assert_eq!(moves(&mut uart, now), expected);
    }
}
