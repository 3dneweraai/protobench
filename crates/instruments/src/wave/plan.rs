//! A wave as what it is on the lines: which is driven how, and when.

use std::f64::consts::TAU;

use protobench_contracts::{Drive, Ohm, Volt, state};

use super::{SHORTEST, Wave};

/// What pulls a line of I²C up when nobody holds it.
const PULL_UP: f64 = 4_700.0;

/// A line is driven another way from an instant on, in picoseconds since the
/// wave began.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Step {
    pub(crate) at: u64,
    pub(crate) output: usize,
    pub(crate) drive: Drive,
}
state!(value Step { at, output, drive });

/// All there is to do, in order, and after how long it is done again.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Plan {
    pub(crate) steps: Vec<Step>,
    pub(crate) every: Option<u64>,
}
state!(value Plan { steps, every });

/// A wave being drawn.
#[derive(Debug)]
pub(super) struct Pen {
    steps: Vec<Step>,
    /// Where it is, in picoseconds. Not a whole number, so that what does not
    /// divide does not add up.
    at: f64,
    volts: f64,
    ohms: f64,
}

/// A time in seconds, in picoseconds.
const SECOND: f64 = 1e12;

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(picoseconds: f64) -> u64 {
    picoseconds.round() as u64
}

impl Pen {
    fn put(&mut self, output: usize, drive: Drive) {
        self.steps.push(Step {
            at: whole(self.at),
            output,
            drive,
        });
    }

    fn volts(&mut self, output: usize, volts: f64) {
        let drive = Drive::Source {
            voltage: Volt(volts),
            resistance: Ohm(self.ohms),
        };
        self.put(output, drive);
    }

    fn level(&mut self, output: usize, high: bool) {
        self.volts(output, if high { self.volts } else { 0.0 });
    }

    /// Holds a line low, or leaves it to what pulls it up.
    fn hold(&mut self, output: usize, low: bool) {
        if low {
            self.volts(output, 0.0);
        } else {
            let drive = Drive::Source {
                voltage: Volt(self.volts),
                resistance: Ohm(PULL_UP),
            };
            self.put(output, drive);
        }
    }

    fn wait(&mut self, seconds: f64) {
        self.at += seconds * SECOND;
    }

    /// How long all of it takes, in seconds.
    pub(super) fn takes(&self) -> f64 {
        self.at / SECOND
    }

    /// Nine bits on I²C, from the highest: the clock is low before each, and
    /// after the last.
    fn nine(&mut self, bits: u16, quarter: f64) {
        for n in (0..9).rev() {
            self.hold(0, bits >> n & 1 == 0);
            self.wait(quarter);
            self.hold(1, false);
            self.wait(quarter * 2.0);
            self.hold(1, true);
            self.wait(quarter);
        }
    }

    /// A master takes the bus, or keeps it: the data comes down with the clock
    /// up.
    fn start(&mut self, quarter: f64) {
        self.hold(0, false);
        self.wait(quarter);
        self.hold(1, false);
        self.wait(quarter);
        self.hold(0, true);
        self.wait(quarter);
        self.hold(1, true);
        self.wait(quarter);
    }

    fn i2c(&mut self, address: u8, write: &[u8], read: u8, quarter: f64) {
        // What it lets go of for the answer is a 1.
        let sent = |byte: u8| u16::from(byte) << 1 | 1;
        self.hold(0, false);
        self.hold(1, false);
        self.wait(quarter);
        if !write.is_empty() || read == 0 {
            self.start(quarter);
            self.nine(sent(address << 1), quarter);
            for byte in write {
                self.nine(sent(*byte), quarter);
            }
        }
        if read > 0 {
            self.start(quarter);
            self.nine(sent(address << 1 | 1), quarter);
            for left in (0..read).rev() {
                // It takes every byte but the last, and so ends it.
                self.nine(0x1FE | u16::from(left == 0), quarter);
            }
        }
        self.hold(0, true);
        self.wait(quarter);
        self.hold(1, false);
        self.wait(quarter);
        self.hold(0, false);
        self.wait(quarter);
    }

    fn spi(&mut self, bytes: &[u8], half: f64, mode: u8, lowest_first: bool) {
        let rests = mode & 2 != 0;
        let second = mode & 1 != 0;
        self.level(0, rests);
        self.level(1, false);
        self.level(2, true);
        self.wait(half);
        self.level(2, false);
        self.wait(half);
        for byte in bytes {
            for n in 0..8 {
                let n = if lowest_first { n } else { 7 - n };
                let bit = byte >> n & 1 == 1;
                // The data moves on the edge that is not the one it is read at.
                if second {
                    self.level(0, !rests);
                    self.level(1, bit);
                    self.wait(half);
                    self.level(0, rests);
                } else {
                    self.level(1, bit);
                    self.wait(half);
                    self.level(0, !rests);
                }
                self.wait(half);
                if !second {
                    self.level(0, rests);
                }
            }
        }
        self.wait(half);
        self.level(2, true);
        self.wait(half);
    }
}

impl Wave {
    /// Draws it once, with a high level of so many volts, behind so many ohms.
    /// It is one that was checked.
    pub(super) fn draw(&self, volts: f64, ohms: f64) -> Pen {
        let mut pen = Pen {
            steps: Vec::new(),
            at: 0.0,
            volts,
            ohms,
        };
        match self {
            Self::Square { hertz, duty } => {
                if *duty > 0.0 {
                    pen.level(0, true);
                }
                pen.wait(duty / hertz);
                if *duty < 1.0 {
                    pen.level(0, false);
                }
                pen.wait((1.0 - duty) / hertz);
            }
            Self::Pulses {
                count, high, low, ..
            } => {
                for _ in 0..*count {
                    pen.level(0, true);
                    pen.wait(*high);
                    pen.level(0, false);
                    pen.wait(*low);
                }
            }
            Self::Sine { hertz, low, high } => {
                let steps = fine(*hertz);
                for n in 0..steps {
                    // What it is half way through the step, for it not to be
                    // late.
                    let turn = (f64::from(n) + 0.5) / f64::from(steps);
                    pen.volts(0, low + (high - low) * (0.5 + 0.5 * libm::sin(turn * TAU)));
                    pen.wait(1.0 / hertz / f64::from(steps));
                }
            }
            Self::Ramp {
                start,
                end,
                seconds,
            } => {
                let steps = fine(1.0 / seconds);
                for n in 0..steps {
                    let part = f64::from(n) / f64::from(steps - 1);
                    pen.volts(0, start + (end - start) * part);
                    pen.wait(seconds / f64::from(steps));
                }
            }
            Self::Serial { text, baud, .. } => {
                let bit = 1.0 / baud;
                pen.level(0, true);
                pen.wait(bit);
                for byte in text.bytes() {
                    pen.level(0, false);
                    pen.wait(bit);
                    for n in 0..8 {
                        pen.level(0, byte >> n & 1 == 1);
                        pen.wait(bit);
                    }
                    pen.level(0, true);
                    pen.wait(bit);
                }
            }
            Self::I2c {
                address,
                write,
                read,
                hertz,
                ..
            } => pen.i2c(*address, write, *read, 0.25 / hertz),
            Self::Spi {
                bytes,
                hertz,
                mode,
                lowest_first,
                ..
            } => pen.spi(bytes, 0.5 / hertz, *mode, *lowest_first),
            Self::Table { steps, .. } => {
                for (at, level) in steps {
                    pen.at = at * SECOND;
                    match level {
                        Some(volts) => pen.volts(0, *volts),
                        None => pen.put(0, Drive::HighZ),
                    }
                }
                // The last of them is there for a while too.
                pen.wait(SHORTEST);
            }
        }
        pen
    }

    /// What there is to do on the lines. Of what [`Wave::check`] refuses it
    /// does nothing.
    pub(crate) fn plan(&self, volts: f64, ohms: f64) -> Plan {
        let is_fine = volts.is_finite() && ohms.is_finite() && ohms > 0.0;
        if !is_fine || self.check().is_err() {
            return Plan::default();
        }
        let pen = self.draw(volts, ohms);
        let repeats = matches!(
            self,
            Self::Square { .. } | Self::Sine { .. } | Self::Ramp { .. }
        );
        let every = match self.every() {
            Some(every) => Some(every * SECOND),
            None => repeats.then_some(pen.at),
        };
        // Only what is another way than before is something to do.
        let mut now: Vec<Option<Drive>> = vec![None; self.outputs().len()];
        let mut steps = pen.steps;
        steps.retain(|step| now[step.output].replace(step.drive) != Some(step.drive));
        // What never changes does not begin again.
        let changes = steps.len() > now.iter().flatten().count();
        Plan {
            steps,
            every: every.map(whole).filter(|every| changes && *every > 0),
        }
    }
}

/// How many steps a turn of a wave that is not square is made of: 256, and
/// fewer for a fast one, that a run does not come to be all steps.
fn fine(hertz: f64) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = (4e6 / hertz).clamp(16.0, 256.0) as u32;
    steps
}
