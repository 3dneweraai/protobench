//! What is said to the test program, and what it answers: the lines
//! `firmware/selftest.c` tells of.

use protobench_project::Terminal;

/// The pins of the board: 0 to 13, then A0 to A5.
pub const PINS: u8 = 20;
/// The first of the analog ones.
pub(crate) const ANALOG: u8 = 14;
/// Counts of the converter for all of its 5V.
const FULL: f64 = 1_024.0;
/// What the board is taken to run at: what its converter tells is a share of
/// it.
pub(crate) const SUPPLY: f64 = 5.0;

/// The pin of the board with a number.
pub fn pin_of(n: u8) -> Terminal {
    if n < ANALOG {
        Terminal::Digital(n)
    } else {
        Terminal::Analog(n - ANALOG)
    }
}

/// One thing the board does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// Lets go of every pin, and tells which have a way to 5V.
    Rest,
    /// Pulls a pin up, through 35 kΩ.
    Pull(u8),
    /// Holds a pin low and pulls all the others up.
    Hold(u8),
    /// Drives a pin high, for a person to see what shines.
    Shine(u8),
}

impl Step {
    pub(crate) fn body(self) -> String {
        match self {
            Self::Rest => "r".to_owned(),
            Self::Pull(n) => format!("p {n:02x}"),
            Self::Hold(n) => format!("s {n:02x}"),
            Self::Shine(n) => format!("h {n:02x}"),
        }
    }
}

/// What the board saw in a step. A set of pins has a bit for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Seen {
    /// The pins with a way to 5V.
    pub up: u32,
    /// How long the pin that is pulled took to go up, in halves of a
    /// microsecond. `None` when it did not.
    pub took: Option<u16>,
    /// The pins that are high.
    pub high: u32,
    /// What the converter made of A0 to A5.
    pub counts: [u16; 6],
}

impl Seen {
    /// The voltage of one of A0 to A5, if the board runs at 5 V.
    pub(crate) fn volts(&self, input: usize) -> f64 {
        let count = self.counts.get(input).copied().unwrap_or_default();
        f64::from(count) / FULL * SUPPLY
    }
}

/// What the board answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Answer {
    /// It is the test program, and what it made of the 1.1 V of the chip.
    Hello(u16),
    /// It took which pins may be touched.
    Set,
    /// The pins with a way to 5V.
    Rest(u32),
    /// What it saw.
    Seen(Seen),
    /// It did not hold the pin, or had to let go of it: something stronger is
    /// there. The pins with a way to 5V before it was.
    Strong(u32),
    /// It did not understand.
    Wrong,
}

/// A line with its sum.
pub(crate) fn line(body: &str) -> Vec<u8> {
    format!("{body}*{:02x}\n", sum(body)).into_bytes()
}

fn sum(body: &str) -> u8 {
    body.bytes().fold(0, u8::wrapping_add)
}

/// Which pins may be pulled up, held low and driven high.
pub(crate) fn leave(pull: u32, low: u32, high: u32) -> String {
    format!("m {pull:05x} {low:05x} {high:05x}")
}

/// Reads a line, without its end. `None` when it is not whole, or is of
/// something else: the program that was there before, or the bootloader.
pub(crate) fn read(line: &str) -> Option<Answer> {
    let (body, said) = line.trim_end_matches('\r').rsplit_once('*')?;
    if u8::from_str_radix(said, 16) != Ok(sum(body)) || said.len() != 2 {
        return None;
    }
    if body.starts_with('!') {
        return Some(Answer::Wrong);
    }
    let mut words = body.split(' ');
    let first = words.next()?;
    let mut rest = words;
    if first == "protobench" {
        let count = rest.next().filter(|version| *version == "1");
        let count = count.and_then(|_| rest.next())?;
        return Some(Answer::Hello(u16::from_str_radix(count, 16).ok()?));
    }
    let numbers: Option<Vec<u32>> = rest
        .map(|word| u32::from_str_radix(word, 16).ok())
        .collect();
    match (first, &numbers?[..]) {
        ("m", []) => Some(Answer::Set),
        ("r", [up]) => Some(Answer::Rest(*up)),
        ("s" | "h", [_, up]) => Some(Answer::Strong(*up)),
        ("p" | "s" | "h", [_, up, took, high, counts @ ..]) => {
            let small = |number: &u32| u16::try_from(*number).ok();
            let counts: Option<Vec<u16>> = counts.iter().map(small).collect();
            Some(Answer::Seen(Seen {
                up: *up,
                took: small(took).filter(|took| *took != u16::MAX),
                high: *high,
                counts: counts?.try_into().ok()?,
            }))
        }
        _ => None,
    }
}
