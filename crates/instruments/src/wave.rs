//! What a generator puts on a line: a wave, or a message as who sends it
//! would, described the way a person says it.

mod plan;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

pub(crate) use plan::Plan;

/// What is put on the lines, with times in seconds and levels in volts.
///
/// What says `every` is sent again after that long, counted from when it began
/// the last time. Without it, it is sent once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "wave", rename_all = "snake_case")]
pub enum Wave {
    /// Up and down, over and over.
    Square {
        /// How many times a second.
        hertz: f64,
        /// How much of the time it is high, from 0 to 1.
        duty: f64,
    },
    /// Some pulses, and then low.
    Pulses {
        /// How many.
        count: u32,
        /// How long each is.
        high: f64,
        /// How long it is low after each.
        low: f64,
        /// After how long they come again.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        every: Option<f64>,
    },
    /// A sine between two voltages, beginning half way up.
    Sine {
        /// How many times a second.
        hertz: f64,
        /// Its lowest.
        low: f64,
        /// Its highest.
        high: f64,
    },
    /// From one voltage to another in a straight line, and again.
    Ramp {
        /// Where it begins.
        start: f64,
        /// Where it ends.
        end: f64,
        /// How long it takes.
        seconds: f64,
    },
    /// A message on a serial line: eight bits, no parity, one stop bit.
    Serial {
        /// What it says.
        text: String,
        /// How many bits a second.
        baud: f64,
        /// After how long it is sent again.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        every: Option<f64>,
    },
    /// A talk on I²C as a master has it: it writes, and then reads if it is
    /// to. It has pull-ups of its own, and goes on whoever answers.
    I2c {
        /// Seven bits.
        address: u8,
        /// What it writes. With nothing here and nothing to read, it only
        /// asks who is there.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        write: Vec<u8>,
        /// How many bytes it reads.
        #[serde(default, skip_serializing_if = "is_zero")]
        read: u8,
        /// How fast its clock goes.
        hertz: f64,
        /// After how long it is sent again.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        every: Option<f64>,
    },
    /// Bytes on SPI as a master sends them.
    Spi {
        /// The bytes.
        bytes: Vec<u8>,
        /// How fast its clock goes.
        hertz: f64,
        /// 0 to 3, as datasheets number them.
        #[serde(default)]
        mode: u8,
        /// Whether the lowest bit goes first.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        lowest_first: bool,
        /// After how long they are sent again.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        every: Option<f64>,
    },
    /// What a person wrote down, instant by instant.
    Table {
        /// When, and the voltage from then on. `null` lets go of the line.
        steps: Vec<(f64, Option<f64>)>,
        /// After how long it begins again.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        every: Option<f64>,
    },
}

// Serde asks for a reference.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(count: &u8) -> bool {
    *count == 0
}

/// The most a generator gives, in volts: a pin of the chip burns above.
pub const MOST_VOLTS: f64 = 5.0;
/// The longest anything takes or waits, in seconds.
const LONGEST: f64 = 3_600.0;
/// The shortest, in seconds: less than a cycle of the chip.
const SHORTEST: f64 = 50e-9;
/// How many bytes a message has at most, and how many steps a table.
const BYTES: usize = 1_024;
const STEPS: usize = 10_000;

/// Whether a number is one there can be, and what it can be when it is not.
fn within(key: &str, value: f64, low: f64, high: f64) -> Result<(), String> {
    if (low..=high).contains(&value) {
        Ok(())
    } else {
        Err(format!("`{key}` is from {low} to {high}, not {value}"))
    }
}

/// The same of how many there are of something.
fn counted(key: &str, count: usize, most: usize) -> Result<(), String> {
    if (1..=most).contains(&count) {
        Ok(())
    } else {
        Err(format!("`{key}` has from 1 to {most}, not {count}"))
    }
}

impl Wave {
    /// What each of its outputs is called, in the order they are wired.
    pub fn outputs(&self) -> &'static [&'static str] {
        match self {
            Self::I2c { .. } => &["SDA", "SCL"],
            Self::Spi { .. } => &["SCK", "MOSI", "SS"],
            _ => &["OUT"],
        }
    }

    /// How many bytes it holds besides itself, for who has a limit to keep to.
    pub fn size(&self) -> usize {
        match self {
            Self::Serial { text, .. } => text.len(),
            Self::I2c { write: bytes, .. } | Self::Spi { bytes, .. } => bytes.len(),
            Self::Table { steps, .. } => size_of_val(&steps[..]),
            Self::Square { .. } | Self::Pulses { .. } | Self::Sine { .. } | Self::Ramp { .. } => 0,
        }
    }

    /// After how long it begins again, for one that is told that.
    fn every(&self) -> Option<f64> {
        match self {
            Self::Pulses { every, .. }
            | Self::Serial { every, .. }
            | Self::I2c { every, .. }
            | Self::Spi { every, .. }
            | Self::Table { every, .. } => *every,
            Self::Square { .. } | Self::Sine { .. } | Self::Ramp { .. } => None,
        }
    }

    /// Says what of it no generator can do.
    pub fn check(&self) -> Result<(), String> {
        let volts = |key, value| within(key, value, 0.0, MOST_VOLTS);
        let time = |key, value| within(key, value, SHORTEST, LONGEST);
        match self {
            Self::Square { hertz, duty } => {
                within("hertz", *hertz, 0.001, 1e7)?;
                within("duty", *duty, 0.0, 1.0)?;
            }
            Self::Pulses {
                count, high, low, ..
            } => {
                within("count", f64::from(*count), 1.0, 10_000.0)?;
                time("high", *high)?;
                time("low", *low)?;
            }
            Self::Sine { hertz, low, high } => {
                within("hertz", *hertz, 0.001, 1e6)?;
                volts("low", *low)?;
                volts("high", *high)?;
            }
            Self::Ramp {
                start,
                end,
                seconds,
            } => {
                volts("start", *start)?;
                volts("end", *end)?;
                within("seconds", *seconds, 1e-6, LONGEST)?;
            }
            Self::Serial { text, baud, .. } => {
                counted("text", text.len(), BYTES)?;
                within("baud", *baud, 50.0, 2e6)?;
            }
            Self::I2c {
                address,
                write,
                hertz,
                ..
            } => {
                within("address", f64::from(*address), 0.0, 127.0)?;
                if write.len() > BYTES {
                    counted("write", write.len(), BYTES)?;
                }
                within("hertz", *hertz, 100.0, 1e6)?;
            }
            Self::Spi {
                bytes, hertz, mode, ..
            } => {
                counted("bytes", bytes.len(), BYTES)?;
                within("hertz", *hertz, 1.0, 8e6)?;
                within("mode", f64::from(*mode), 0.0, 3.0)?;
            }
            Self::Table { steps, .. } => {
                counted("steps", steps.len(), STEPS)?;
                let mut last: Option<f64> = None;
                for (at, level) in steps {
                    within("steps", *at, 0.0, LONGEST)?;
                    if last.is_some_and(|last| at - last < SHORTEST) {
                        return Err(format!(
                            "each of the `steps` comes later than the one before: {at} does not"
                        ));
                    }
                    last = Some(*at);
                    if let Some(level) = level {
                        volts("steps", *level)?;
                    }
                }
            }
        }
        let Some(every) = self.every() else {
            return Ok(());
        };
        time("every", every)?;
        let takes = self.draw(MOST_VOLTS, 1.0).takes();
        // But for what is lost in adding up.
        if every < takes * (1.0 - 1e-9) {
            return Err(format!(
                "`every` is {every}, and it takes {takes} by itself"
            ));
        }
        Ok(())
    }
}
