use std::collections::VecDeque;

use protobench_contracts::state;

use super::{Block, Flags, Kept, Signals, bit, bits};
use crate::pace::{CRYSTAL, NEVER, TICKS};

/// What differs between the chips that have it.
#[derive(Debug)]
pub(crate) struct Shape {
    /// The signals of the clock and of the data.
    pub(crate) clock: u8,
    pub(crate) data: u8,
    /// How many commands it has.
    pub(crate) commands: u32,
    /// What it calls a start, to write, to read, a stop and an end.
    pub(crate) calls: [u32; 5],
}

/// What a command does, by its place among those of a chip.
const BEGINS: usize = 0;
const WRITES: usize = 1;
const READS: usize = 2;
const STOPS: usize = 3;
const ENDS: usize = 4;

const CTR: u32 = 0x04;
const TIMEOUT: u32 = 0x0c;
const FIFO: u32 = 0x18;
const LOW: u32 = 0x00;
const HIGH: u32 = 0x38;
const HOLD: u32 = 0x30;
const SAMPLE: u32 = 0x34;
const START_HOLD: u32 = 0x40;
const START_SETUP: u32 = 0x44;
const STOP_HOLD: u32 = 0x48;
const STOP_SETUP: u32 = 0x4c;
const CLOCKS: u32 = 0x54;
const COMMANDS: u32 = 0x58;
const FREE: u32 = 0x80;

/// Bytes each queue holds.
const DEEP: usize = 32;

/// Interrupts.
const RECEIVED: u32 = 0;
const TO_SEND: u32 = 1;
const ENDED: u32 = 3;
const BYTE: u32 = 4;
const LOST: u32 = 5;
const DONE: u32 = 7;
const LATE: u32 = 8;
const STARTED: u32 = 9;
const REFUSED: u32 = 10;

/// What it is in the middle of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Nothing.
    Still,
    /// The clock is low before a start, and the data goes up.
    StartLow,
    /// The clock goes up before a start.
    StartRise,
    /// Both are up, long enough for a start.
    StartSetup,
    /// The data went down: a start.
    StartHold,
    /// The clock is low, and the data still what it was.
    BitHold,
    /// The clock is low.
    BitLow,
    /// The clock goes up, which others may hold back.
    BitRise,
    /// The clock is up, before the data is read.
    BitSample,
    /// The clock is up, after it.
    BitHigh,
    /// Waits for a byte to send, or for room for one, with the clock low.
    Starved,
    /// The clock is low before a stop.
    StopLow,
    /// The clock goes up before a stop.
    StopRise,
    /// The clock is up, long enough for a stop.
    StopSetup,
    /// The data went up: a stop.
    StopHold,
    /// The clock is down or up in the pulses that free the wires.
    FreeLow,
    FreeHigh,
}

state!(
    enum Step {
        Still,
        StartLow,
        StartRise,
        StartSetup,
        StartHold,
        BitHold,
        BitLow,
        BitRise,
        BitSample,
        BitHigh,
        Starved,
        StopLow,
        StopRise,
        StopSetup,
        StopHold,
        FreeLow,
        FreeHigh,
    }
);

/// The I²C port, as the master (chapter 28 of the manual), step by step on its
/// two wires.
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct I2c {
    shape: &'static Shape,
    kept: Kept,
    /// Ticks of its clock, where no setting of it chooses.
    source: Option<u64>,
    flags: Flags,
    to_send: VecDeque<u8>,
    got: VecDeque<u8>,
    commands: [u32; 16],
    step: Step,
    /// When the step ends.
    ends: u64,
    /// When a wait for the clock is given up.
    gives_up: u64,
    /// Which command it is at, the bytes it has to go, and its byte and bit.
    at: u32,
    to_go: u32,
    byte: u8,
    bit: u32,
    /// What it does to its wires: down or not.
    clock: bool,
    data: bool,
    /// What is on them.
    heard: [bool; 2],
    is_busy: bool,
    answer: bool,
    pulses: u32,
}

state!(struct I2c {
    kept, source, flags, to_send, got, commands, step, ends, gives_up, at, to_go, byte, bit, clock, data,
    heard, is_busy, answer, pulses,
} leaves { shape });

impl I2c {
    pub(crate) fn new(shape: &'static Shape) -> Self {
        Self {
            shape,
            source: None,
            kept: Kept::new(
                &[
                    (0x00, 0x00),
                    (0x0c, 0x18),
                    (0x30, 0x38),
                    (0x40, 0x54),
                    (0x78, 0x84),
                    (0xf8, 0xf8),
                ],
                &[
                    (CTR, 1 << 9 | 1 << 3 | 3),
                    (TIMEOUT, 0x10),
                    (FIFO, 1 << 14 | 4 << 5 | 0xb),
                    (START_HOLD, 8),
                    (START_SETUP, 8),
                    (STOP_HOLD, 8),
                    (STOP_SETUP, 8),
                    (0x50, 0x300),
                    (CLOCKS, 1 << 21),
                    (0x78, 0x10),
                    (0x7c, 0x10),
                    (0xf8, 0x2007_0201),
                ],
            ),
            flags: Flags::default(),
            to_send: VecDeque::new(),
            got: VecDeque::new(),
            commands: [0; 16],
            step: Step::Still,
            ends: NEVER,
            gives_up: NEVER,
            at: 0,
            to_go: 0,
            byte: 0,
            bit: 0,
            clock: true,
            data: true,
            heard: [true; 2],
            is_busy: false,
            answer: false,
            pulses: 0,
        }
    }

    /// Its clock is that of the peripherals, of so many ticks, undivided.
    pub(crate) const fn go_by(&mut self, bus: u64) {
        self.source = Some(bus);
    }

    /// What the command it is at does.
    fn does(&self, command: u32) -> Option<usize> {
        let called = bits(command, 11, 3);
        self.shape.calls.iter().position(|call| *call == called)
    }

    /// Which command a register is.
    fn command(&self, at: u32) -> Option<usize> {
        let end = COMMANDS + 4 * self.shape.commands;
        (COMMANDS..end)
            .contains(&at)
            .then_some((at.wrapping_sub(COMMANDS) / 4) as usize)
    }

    fn setting(&self, at: u32) -> u32 {
        self.kept.get(at)
    }

    /// So many periods of its clock, in ticks.
    fn periods(&self, count: u32) -> u64 {
        if let Some(source) = self.source {
            return u64::from(count) * source;
        }
        let clocks = self.setting(CLOCKS);
        let source = if bit(clocks, 20) {
            TICKS / 17_500_000
        } else {
            CRYSTAL
        };
        let (a, b) = (bits(clocks, 8, 6), bits(clocks, 14, 6));
        let whole = u64::from(bits(clocks, 0, 8) + 1);
        let part = if a == 0 {
            0
        } else {
            source * u64::from(b) / u64::from(a)
        };
        u64::from(count) * (source * whole + part)
    }

    fn high(&self) -> u32 {
        let high = self.setting(HIGH);
        if self.source.is_some() {
            // What the filter of the wire takes is added to it.
            let filter = self.setting(0x50);
            let more = if bit(filter, 3) {
                bits(filter, 0, 3).max(2) + 6
            } else {
                7
            };
            return bits(high, 0, 14) + more;
        }
        bits(high, 0, 9) + bits(high, 9, 7) + 1
    }

    pub(crate) fn signal(&self, signals: &mut Signals) {
        signals.put(self.shape.clock, self.clock, true);
        signals.put(self.shape.data, self.data, true);
    }

    /// What is on the wires.
    pub(crate) fn hears(&mut self, clock: bool, data: bool, now: u64) {
        self.heard = [clock, data];
        if clock && self.is_rising() {
            self.risen(now);
        }
    }

    const fn is_rising(&self) -> bool {
        matches!(self.step, Step::StartRise | Step::BitRise | Step::StopRise)
    }

    fn go(&mut self, step: Step, now: u64, count: u32) {
        self.step = step;
        self.ends = now + self.periods(count.max(1));
        self.gives_up = NEVER;
    }

    /// Lets the clock go up, and waits until it is.
    fn rise(&mut self, step: Step, now: u64) {
        self.clock = true;
        self.step = step;
        self.ends = NEVER;
        let late = self.setting(TIMEOUT);
        self.gives_up = if self.source.is_some() {
            // It says how many periods, and not a power of two.
            now + self.periods(bits(late, 0, 20))
        } else if bit(late, 5) {
            now + self.periods(1 << bits(late, 0, 5).min(22))
        } else {
            NEVER
        };
        if self.heard[0] {
            self.risen(now);
        }
    }

    fn risen(&mut self, now: u64) {
        let (step, count) = match self.step {
            Step::StartRise => (Step::StartSetup, self.setting(START_SETUP) + 1),
            Step::BitRise => (Step::BitSample, self.setting(SAMPLE) + 1),
            _ => (Step::StopSetup, self.setting(STOP_SETUP) + 1),
        };
        self.go(step, now, count);
    }

    fn stop_here(&mut self) {
        self.step = Step::Still;
        (self.ends, self.gives_up) = (NEVER, NEVER);
    }

    /// The command it is at, from its first step. `None` for one there is not.
    fn begin(&mut self, now: u64) -> Option<()> {
        if self.at >= self.shape.commands {
            return None;
        }
        let command = self.commands[self.at as usize];
        self.to_go = bits(command, 0, 8);
        match self.does(command)? {
            BEGINS => {
                self.data = true;
                if self.clock {
                    self.rise(Step::StartRise, now);
                } else {
                    self.go(Step::StartLow, now, self.setting(LOW) + 1);
                }
            }
            WRITES | READS if self.to_go > 0 => self.next_byte(now),
            WRITES | READS => self.done(now),
            STOPS => self.stop(now),
            ENDS => {
                self.finish_command();
                self.flags.raw |= 1 << ENDED;
                self.stop_here();
            }
            _ => return None,
        }
        Some(())
    }

    fn stop(&mut self, now: u64) {
        self.go(Step::StopLow, now, self.setting(LOW) + 1);
        self.data = false;
    }

    fn finish_command(&mut self) {
        self.commands[self.at as usize] |= 1 << 31;
    }

    fn done(&mut self, now: u64) {
        self.finish_command();
        self.at += 1;
        if self.begin(now).is_none() {
            // Nothing says how it ends: it stays there.
            self.stop_here();
        }
    }

    fn is_writing(&self) -> bool {
        self.does(self.commands[self.at as usize]) == Some(WRITES)
    }

    fn next_byte(&mut self, now: u64) {
        if self.is_writing() {
            let Some(byte) = self.to_send.pop_front() else {
                self.step = Step::Starved;
                (self.ends, self.gives_up) = (NEVER, NEVER);
                return;
            };
            self.byte = if bit(self.setting(CTR), 6) {
                byte.reverse_bits()
            } else {
                byte
            };
        } else if self.got.len() >= DEEP {
            self.step = Step::Starved;
            (self.ends, self.gives_up) = (NEVER, NEVER);
            return;
        } else {
            self.byte = 0;
        }
        self.bit = 0;
        self.go(Step::BitHold, now, self.setting(HOLD) + 1);
    }

    /// What it puts on the data wire for the bit it is at.
    fn bit_out(&self) -> bool {
        let command = self.commands[self.at as usize];
        match (self.is_writing(), self.bit) {
            (true, 0..8) => self.byte >> (7 - self.bit) & 1 != 0,
            (false, 8) => bit(command, 10),
            _ => true,
        }
    }

    fn sample(&mut self) {
        let is = self.heard[1];
        if self.bit == 8 {
            self.answer = is;
        } else if !self.is_writing() {
            self.byte = self.byte << 1 | u8::from(is);
        }
    }

    /// Whether another holds the data wire down while it lets it up.
    fn has_lost(&self) -> bool {
        self.is_writing()
            && self.bit < 8
            && self.data
            && !self.heard[1]
            && bit(self.setting(CTR), 9)
    }

    fn bit_done(&mut self, now: u64) {
        self.clock = false;
        self.bit += 1;
        if self.bit < 9 {
            self.go(Step::BitHold, now, self.setting(HOLD) + 1);
            return;
        }
        self.flags.raw |= 1 << BYTE;
        self.to_go -= 1;
        if self.is_writing() {
            let command = self.commands[self.at as usize];
            if bit(command, 8) && self.answer != bit(command, 9) {
                // It says so, and ends with a stop by itself.
                self.flags.raw |= 1 << REFUSED;
                self.stop(now);
                return;
            }
        } else {
            let byte = if bit(self.setting(CTR), 7) {
                self.byte.reverse_bits()
            } else {
                self.byte
            };
            self.got.push_back(byte);
        }
        if self.to_go == 0 {
            self.done(now);
        } else {
            self.next_byte(now);
        }
    }

    /// The interrupts that are up for as long as something is so.
    fn levels(&self) -> u32 {
        let conf = self.setting(FIFO);
        if !bit(conf, 14) {
            return 0;
        }
        let received = self.got.len() > bits(conf, 0, 5) as usize;
        let to_send = self.to_send.len() < bits(conf, 5, 5) as usize;
        u32::from(received) << RECEIVED | u32::from(to_send) << TO_SEND
    }

    fn raw(&self) -> u32 {
        self.flags.raw | self.levels()
    }
}

impl Block for I2c {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        Some(match at {
            CTR => self.setting(CTR),
            0x08 => {
                (self.to_send.len() as u32) << 18
                    | 3 << 14
                    | (self.got.len() as u32) << 8
                    | u32::from(self.is_busy) << 4
                    | u32::from(self.answer)
            }
            0x1c => self.got.pop_front().unwrap_or(0).into(),
            0x20 => self.raw(),
            0x28 => self.flags.let_through,
            0x2c => self.raw() & self.flags.let_through,
            _ => match self.command(at) {
                Some(n) => self.commands[n],
                None => return self.kept.read(at, now),
            },
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        if let Some(n) = self.command(at) {
            self.commands[n] = value;
            return Some(());
        }
        match at {
            CTR => {
                // As a slave that answers by itself it is not here.
                if bit(value, 12) || (bit(value, 5) && !bit(value, 4)) {
                    return None;
                }
                self.kept.set(CTR, value & !(1 << 5 | 1 << 10 | 1 << 11));
                if bit(value, 10) {
                    self.stop_here();
                    (self.clock, self.data, self.is_busy) = (true, true, false);
                }
                if bit(value, 5) {
                    self.at = 0;
                    self.flags.raw |= 1 << STARTED;
                    return self.begin(now);
                }
            }
            0x08 | 0x14 | 0x20 | 0x2c => {}
            0x10 if value != 0 => return None,
            FIFO => {
                // A memory in place of the queues is not here.
                if bit(value, 10) {
                    return None;
                }
                if bit(value, 13) {
                    self.to_send.clear();
                }
                if bit(value, 12) {
                    self.got.clear();
                }
                self.kept.set(FIFO, value);
            }
            0x1c => {
                if self.to_send.len() < DEEP {
                    self.to_send.push_back(value as u8);
                } else {
                    self.flags.raw |= 1 << 11;
                }
                if self.step == Step::Starved {
                    self.next_byte(now);
                }
            }
            0x24 => self.flags.raw &= !value,
            0x28 => self.flags.let_through = value,
            FREE => {
                self.kept.set(FREE, value);
                let is_at_it = matches!(self.step, Step::FreeLow | Step::FreeHigh);
                if bit(value, 0) && bits(value, 1, 5) > 0 && !is_at_it {
                    self.pulses = bits(value, 1, 5);
                    self.clock = false;
                    self.go(Step::FreeLow, now, self.setting(LOW) + 1);
                }
            }
            _ => return self.kept.write(at, value, now),
        }
        Some(())
    }

    fn next(&self) -> u64 {
        self.ends.min(self.gives_up)
    }

    fn turn(&mut self, now: u64) {
        if self.gives_up <= now {
            self.flags.raw |= 1 << LATE;
            self.stop_here();
            return;
        }
        match self.step {
            Step::StartLow => self.rise(Step::StartRise, now),
            Step::StartSetup => {
                self.data = false;
                self.is_busy = true;
                self.go(Step::StartHold, now, self.setting(START_HOLD) + 1);
            }
            Step::StartHold => {
                self.clock = false;
                self.done(now);
            }
            Step::BitHold => {
                self.data = self.bit_out();
                let rest = (self.setting(LOW) + 1).saturating_sub(self.setting(HOLD) + 1);
                self.go(Step::BitLow, now, rest);
            }
            Step::BitLow => self.rise(Step::BitRise, now),
            Step::BitSample => {
                if self.has_lost() {
                    self.flags.raw |= 1 << LOST;
                    (self.clock, self.data) = (true, true);
                    self.stop_here();
                    return;
                }
                self.sample();
                let rest = self.high().saturating_sub(self.setting(SAMPLE) + 1);
                self.go(Step::BitHigh, now, rest);
            }
            Step::BitHigh => self.bit_done(now),
            Step::StopLow => self.rise(Step::StopRise, now),
            Step::StopSetup => {
                self.data = true;
                self.go(Step::StopHold, now, self.setting(STOP_HOLD) + 1);
            }
            Step::StopHold => {
                self.is_busy = false;
                self.finish_command();
                self.flags.raw |= 1 << DONE;
                self.stop_here();
            }
            Step::FreeLow => {
                self.clock = true;
                self.go(Step::FreeHigh, now, self.high());
            }
            Step::FreeHigh => {
                self.pulses -= 1;
                if self.pulses == 0 {
                    let free = self.setting(FREE);
                    self.kept.set(FREE, free & !1);
                    self.stop_here();
                } else {
                    self.clock = false;
                    self.go(Step::FreeLow, now, self.setting(LOW) + 1);
                }
            }
            Step::Still | Step::Starved | Step::StartRise | Step::BitRise | Step::StopRise => {}
        }
    }

    fn asks(&self) -> bool {
        self.raw() & self.flags.let_through != 0
    }
}
