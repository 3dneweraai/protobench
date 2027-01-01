use protobench_contracts::state;

use super::{Block, Flags, Kept, Signals, bit, bits};
use crate::pace::{CRYSTAL, NEVER};

/// Its signals: the clock, what comes in, what goes out, and the lines that
/// choose who listens.
#[derive(Debug)]
pub(crate) struct Shape {
    pub(crate) clock: u8,
    pub(crate) comes: u8,
    pub(crate) goes: u8,
    pub(crate) chooses: &'static [u8],
}

const CTRL: u32 = 0x08;
const DIVIDER: u32 = 0x0c;
const USER: u32 = 0x10;
const USER1: u32 = 0x14;
const USER2: u32 = 0x18;
const LENGTH: u32 = 0x1c;
const MISC: u32 = 0x20;
const DMA: u32 = 0x30;
const WORDS: u32 = 0x98;
const SLAVE: u32 = 0xe0;
const GATE: u32 = 0xe8;

const DONE: u32 = 12;

/// Where in a bit it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Still,
    /// Before the first edge of the clock in a bit.
    First,
    /// Before the second.
    Second,
    /// After the last bit.
    Last,
}

state!(
    enum Step {
        Still,
        First,
        Second,
        Last,
    }
);

/// The SPI port, as the master, over one wire each way (chapter 27 of the
/// manual). Two and four wires, the DMA and the slave are not here yet.
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct Spi {
    shape: &'static Shape,
    kept: Kept,
    /// Bits that come in, where they are not as many as go out.
    back: Option<u32>,
    bus: u64,
    flags: Flags,
    words: [u32; 16],
    step: Step,
    ends: u64,
    /// The bit it is at, of all it sends and reads.
    at: u32,
    clock: bool,
    out: bool,
    chooses: bool,
    heard: bool,
}

state!(struct Spi {
    kept, back, bus, flags, words, step, ends, at, clock, out, chooses, heard,
} leaves { shape });

/// How many bits each part of what is sent has.
struct Parts {
    command: u32,
    address: u32,
    dummy: u32,
    out: u32,
    both: bool,
    all: u32,
}

impl Spi {
    pub(crate) fn new(bus: u64, shape: &'static Shape) -> Self {
        Self {
            shape,
            back: None,
            kept: Kept::new(
                &[(0x04, 0x38), (0xe0, 0xe8), (0xf0, 0xf0)],
                &[
                    (CTRL, 15 << 18),
                    (DIVIDER, 1 << 31 | 3 << 12 | 1 << 6 | 3),
                    (USER, 1 << 31 | 1 << 7 | 1 << 6),
                    (USER1, 23 << 27 | 1 << 22 | 1 << 16 | 7),
                    (USER2, 7 << 28 | 1 << 27),
                    (MISC, 0x3e),
                    (SLAVE, 10 << 22),
                    (0xf0, 0x0200_7220),
                ],
            ),
            bus,
            flags: Flags::default(),
            words: [0; 16],
            step: Step::Still,
            ends: NEVER,
            at: 0,
            clock: false,
            out: false,
            chooses: false,
            heard: false,
        }
    }

    pub(crate) fn clocked(&mut self, bus: u64) {
        self.bus = bus;
    }

    /// So many bits come in, whatever goes out.
    pub(crate) const fn takes(&mut self, count: u32) {
        self.back = Some(count);
    }

    /// All was sent, and nobody said yet that this was seen.
    pub(crate) const fn is_done(&self) -> bool {
        bit(self.flags.raw, DONE)
    }

    pub(crate) fn hears(&mut self, level: bool) {
        self.heard = level;
    }

    pub(crate) fn signal(&self, signals: &mut Signals) {
        let misc = self.kept.get(MISC);
        let clock = if self.step == Step::Still {
            bit(misc, 29)
        } else {
            self.clock
        };
        signals.put(self.shape.clock, clock, true);
        signals.put(self.shape.goes, self.out, true);
        signals.put(self.shape.comes, false, false);
        for (n, line) in (0..).zip(self.shape.chooses) {
            let is_chosen = self.chooses && !bit(misc, n);
            signals.put(*line, is_chosen == bit(misc, 7 + n), true);
        }
    }

    /// Ticks half a period of its clock lasts.
    fn half(&self) -> u64 {
        let divider = self.kept.get(DIVIDER);
        let by = if bit(divider, 31) {
            1
        } else {
            (bits(divider, 18, 13) + 1) * (bits(divider, 12, 6) + 1)
        };
        let source = if bit(self.kept.get(GATE), 2) {
            self.bus
        } else {
            CRYSTAL
        };
        source * u64::from(by) / 2
    }

    fn parts(&self) -> Parts {
        let user = self.kept.get(USER);
        let (one, two) = (self.kept.get(USER1), self.kept.get(USER2));
        let when = |on, count| if bit(user, on) { count } else { 0 };
        let command = when(31, bits(two, 28, 4) + 1);
        let address = when(30, bits(one, 27, 5) + 1);
        let dummy = when(29, bits(one, 0, 8) + 1);
        let length = bits(self.kept.get(LENGTH), 0, 18) + 1;
        let (out, back) = (when(27, length), when(28, self.back.unwrap_or(length)));
        let both = bit(user, 0);
        let data = if both { out.max(back) } else { out + back };
        Parts {
            command,
            address,
            dummy,
            out,
            both,
            all: command + address + dummy + data,
        }
    }

    /// The place of a bit of the data in its words, in the order it goes.
    const fn place(at: u32, is_low_first: bool) -> (usize, u32) {
        let at = at % 512;
        let within = if is_low_first { at % 8 } else { 7 - at % 8 };
        ((at / 32) as usize, at % 32 / 8 * 8 + within)
    }

    /// What goes out for the bit it is at.
    fn bit_out(&self) -> bool {
        let parts = self.parts();
        let mut at = self.at;
        if at < parts.command {
            let (_, place) = Self::place(at, false);
            return bit(self.kept.get(USER2), place);
        }
        at -= parts.command;
        if at < parts.address {
            return bit(self.kept.get(0x04), 31 - at);
        }
        at -= parts.address;
        if at < parts.dummy {
            return false;
        }
        at -= parts.dummy;
        if at >= parts.out {
            return self.out;
        }
        let (word, place) = Self::place(at, bit(self.kept.get(CTRL), 26));
        bit(self.words[word], place)
    }

    /// Reads the bit it is at, if it is one that comes in.
    fn sample(&mut self) {
        if !bit(self.kept.get(USER), 28) {
            return;
        }
        let parts = self.parts();
        let before =
            parts.command + parts.address + parts.dummy + if parts.both { 0 } else { parts.out };
        if self.at >= before {
            let is_low_first = bit(self.kept.get(CTRL), 25);
            let (word, place) = Self::place(self.at - before, is_low_first);
            self.words[word] = self.words[word] & !(1 << place) | u32::from(self.heard) << place;
        }
    }

    /// What it was told that is not here.
    fn is_beyond(&self) -> bool {
        let several = 1 << 15 | 1 << 14 | 1 << 9 | 1 << 8 | 1 << 6 | 1 << 5;
        self.kept.get(CTRL) & several != 0
            || self.kept.get(USER) & (1 << 17 | 1 << 15 | 3 << 12 | 1 << 3 | 3 << 24) != 0
            || self.kept.get(DMA) & (3 << 27) != 0
            || bit(self.kept.get(SLAVE), 26)
            || bit(self.kept.get(MISC), 6)
    }

    /// Whether the clock is up between bits, and whether the data is read at
    /// the second edge.
    fn mode(&self) -> (bool, bool) {
        let idle = bit(self.kept.get(MISC), 29);
        (idle, idle != bit(self.kept.get(USER), 9))
    }

    fn begin(&mut self, now: u64) {
        self.at = 0;
        let (idle, reads_second) = self.mode();
        self.clock = idle;
        self.chooses = true;
        if self.parts().all == 0 {
            self.step = Step::Last;
            self.ends = now + self.half();
            return;
        }
        if !reads_second {
            self.out = self.bit_out();
        }
        self.step = Step::First;
        let user = self.kept.get(USER);
        let setup = if bit(user, 7) {
            u64::from(bits(self.kept.get(USER1), 17, 5) + 1)
        } else {
            0
        };
        self.ends = now + self.half() * (1 + 2 * setup);
    }
}

impl Block for Spi {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        Some(match at {
            0x00 => u32::from(self.step != Step::Still) << 24,
            0x34 => self.flags.let_through,
            0x3c => self.flags.raw,
            0x40 => self.flags.shown(),
            WORDS..0xd8 => self.words[(at - WORDS) as usize / 4],
            _ => return self.kept.read(at, now),
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        match at {
            0x00 => {
                // Settings are taken as they are written: there is no wait.
                if bit(value, 24) && self.step == Step::Still {
                    if self.is_beyond() {
                        return None;
                    }
                    self.begin(now);
                }
            }
            0x34 => self.flags.let_through = value,
            0x38 => self.flags.raw &= !value,
            0x44 => self.flags.raw |= value,
            WORDS..0xd8 => self.words[(at - WORDS) as usize / 4] = value,
            DMA => self.kept.set(at, value & !(7 << 29)),
            SLAVE => self.kept.set(at, value & !(1 << 27)),
            _ => return self.kept.write(at, value, now),
        }
        Some(())
    }

    fn next(&self) -> u64 {
        self.ends
    }

    fn turn(&mut self, now: u64) {
        let (idle, reads_second) = self.mode();
        match self.step {
            Step::Still => self.ends = NEVER,
            Step::First => {
                self.clock = !idle;
                if reads_second {
                    self.out = self.bit_out();
                } else {
                    self.sample();
                }
                self.step = Step::Second;
                self.ends = now + self.half();
            }
            Step::Second => {
                self.clock = idle;
                if reads_second {
                    self.sample();
                }
                self.at += 1;
                self.step = if self.at >= self.parts().all {
                    Step::Last
                } else {
                    if !reads_second {
                        self.out = self.bit_out();
                    }
                    Step::First
                };
                self.ends = now + self.half();
            }
            Step::Last => {
                self.chooses = bit(self.kept.get(MISC), 30);
                self.step = Step::Still;
                self.ends = NEVER;
                self.flags.raw |= 1 << DONE;
            }
        }
    }

    fn asks(&self) -> bool {
        self.flags.shown() != 0
    }
}
