//! What a part is there to do, and what it needs around it to do that.

use serde::Deserialize;

use crate::package::{Leg, Which};

/// Picks the words in the language being spoken, of the English and the
/// Portuguese.
type Pick = fn(&'static str, &'static str) -> &'static str;

/// Something a part can be expected to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Deed {
    /// It shines.
    Lights,
    /// It shines and goes out, slowly enough to be seen.
    Blinks,
    /// It is heard.
    Sounds,
    /// It turns, or goes where it is told.
    Turns,
    /// Its contacts move.
    Pulls,
    /// It shows what the program writes.
    Shows,
    /// The program gets to know of it: that it is pressed, or what it feels.
    IsHeard,
    /// Current goes through it.
    LetsThrough,
    /// It holds a charge.
    Charges,
    /// Its outputs do what the program says.
    Outputs,
}

impl Deed {
    /// What a part is asked to do, in a few words that come after its name.
    pub fn name(self, pick: Pick) -> &'static str {
        match self {
            Self::Lights => pick("should light up", "devia acender"),
            Self::Blinks => pick("should blink", "devia piscar"),
            Self::Sounds => pick("should make a sound", "devia tocar"),
            Self::Turns => pick("should turn", "devia girar"),
            Self::Pulls => pick("should switch over", "devia armar"),
            Self::Shows => pick("should show something", "devia mostrar algo"),
            Self::IsHeard => pick(
                "should be noticed by the program",
                "devia ser percebido pelo programa",
            ),
            Self::LetsThrough => pick("should let current through", "devia deixar passar corrente"),
            Self::Charges => pick("should charge", "devia carregar"),
            Self::Outputs => pick(
                "should do what it is told on its outputs",
                "devia obedecer nas saídas",
            ),
        }
    }

    /// All of them.
    pub const ALL: [Self; 10] = [
        Self::Lights,
        Self::Blinks,
        Self::Sounds,
        Self::Turns,
        Self::Pulls,
        Self::Shows,
        Self::IsHeard,
        Self::LetsThrough,
        Self::Charges,
        Self::Outputs,
    ];

    /// What it is in a word, for a program to know it by.
    pub fn tag(self) -> &'static str {
        match self {
            Self::Lights => "lights",
            Self::Blinks => "blinks",
            Self::Sounds => "sounds",
            Self::Turns => "turns",
            Self::Pulls => "pulls",
            Self::Shows => "shows",
            Self::IsHeard => "is-heard",
            Self::LetsThrough => "lets-through",
            Self::Charges => "charges",
            Self::Outputs => "outputs",
        }
    }
}

/// How a pin talks to a leg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Talk {
    /// A pulse says where to go: 0.5 to 2.5 ms.
    Place,
    /// A pulse of 10 µs asks for an answer.
    Trigger,
    /// Bits, one after the other.
    Bits,
    /// Held low for a while, and let go: a question.
    Question,
}

/// One thing a part needs, or one that shows that it did what it is for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Need {
    /// Its legs joined to something.
    Joined,
    /// A supply across its first way of at least this, in volts.
    Power(f64),
    /// Something that sends current through one of its first ways, and
    /// somewhere for it to go.
    Current {
        /// How many of its ways, from the first, do what it is for.
        ways: usize,
        /// How much of it, in amperes.
        least: f64,
        /// Whether it goes one way only.
        is_polar: bool,
    },
    /// Its base fed, for a transistor to open.
    Opens,
    /// Somebody, or something, that closes it.
    Closes,
    /// This leg on a pin of the board.
    Pin(usize),
    /// This leg held high by a resistor, while nobody talks.
    Pulled(usize),
    /// This leg on a pin that talks to it.
    Told(usize, Talk),
    /// This leg on a pin that is an output, or on something else that drives
    /// it.
    Driven(usize),
    /// These two legs on the two wires of the I²C bus, `SDA` and `SCL`, and the
    /// program talking on it.
    Bus(usize, usize),
    /// This leg high for it to work, or low.
    Tied {
        /// Which.
        leg: usize,
        /// Whether high.
        high: bool,
    },
    /// This leg, which says something, saying it.
    Answers(usize),
    /// A program that looks at the pin this leg is on.
    Read(usize),
    /// One of these legs, whichever of them, on a pin that the program looks
    /// at: a module says the same on two of them, and whoever wires it takes
    /// one.
    Either(&'static [usize]),
    /// Between a pin that something holds and the supply, or ground, so that
    /// the pin changes when it closes.
    Contact,
    /// A voltage that changes with it on this leg, which a pin measures. One
    /// with no leg that slides needs another resistor for that.
    Divides(Option<usize>),
    /// Its keys between pins that ask and pins that hear.
    Keys,
    /// Its contacts on pins that hear them.
    Knob,
    /// That it did what is expected of it, as it shows itself.
    Does,
}

/// A deed as the file has it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WrittenDeed {
    does: Deed,
    needs: Vec<Written>,
}

/// A need as the file has it: its legs by their names, or by their places from
/// 1.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Written {
    Joined,
    Power(f64),
    Current {
        #[serde(default = "one")]
        ways: usize,
        least: f64,
        #[serde(default)]
        onwards: bool,
    },
    Opens,
    Closes,
    Pin(Which),
    Pulled(Which),
    Told(Which, Talk),
    Driven(Which),
    Bus(Which, Which),
    High(Which),
    Low(Which),
    Answers(Which),
    Read(Which),
    Either(Vec<Which>),
    Contact,
    Divides(Option<Which>),
    Keys,
    Knob,
    Does,
}

const fn one() -> usize {
    1
}

impl Written {
    fn read(self, legs: &[Leg]) -> Result<Need, String> {
        let at = |which: Which| which.among(legs);
        Ok(match self {
            Self::Joined => Need::Joined,
            Self::Power(least) => Need::Power(least),
            Self::Current {
                ways,
                least,
                onwards: is_polar,
            } => Need::Current {
                ways,
                least,
                is_polar,
            },
            Self::Opens => Need::Opens,
            Self::Closes => Need::Closes,
            Self::Pin(leg) => Need::Pin(at(leg)?),
            Self::Pulled(leg) => Need::Pulled(at(leg)?),
            Self::Told(leg, how) => Need::Told(at(leg)?, how),
            Self::Driven(leg) => Need::Driven(at(leg)?),
            Self::Bus(data, clock) => Need::Bus(at(data)?, at(clock)?),
            Self::High(leg) => Need::Tied {
                leg: at(leg)?,
                high: true,
            },
            Self::Low(leg) => Need::Tied {
                leg: at(leg)?,
                high: false,
            },
            Self::Answers(leg) => Need::Answers(at(leg)?),
            Self::Read(leg) => Need::Read(at(leg)?),
            Self::Either(some) => {
                let some = some.into_iter().map(at).collect::<Result<Vec<_>, _>>()?;
                let is_told_twice = |(n, leg)| some[..n].contains(leg);
                if some.len() < 2 || some.iter().enumerate().any(is_told_twice) {
                    return Err("`either` takes two legs or more, each once".into());
                }
                // Kept for as long as the program runs, as the names of its
                // legs are.
                Need::Either(some.leak())
            }
            Self::Contact => Need::Contact,
            Self::Divides(leg) => Need::Divides(leg.map(at).transpose()?),
            Self::Keys => Need::Keys,
            Self::Knob => Need::Knob,
            Self::Does => Need::Does,
        })
    }
}

impl WrittenDeed {
    /// What it says, of a part with these legs and so many ways through it.
    pub(crate) fn read(self, legs: &[Leg], ways: usize) -> Result<(Deed, Vec<Need>), String> {
        let does = self.does.tag();
        let needs = self.needs.into_iter().map(|need| need.read(legs));
        let needs = needs.collect::<Result<Vec<_>, _>>();
        let needs = needs.map_err(|wrong| format!("what `{does}` needs: {wrong}"))?;
        let is_there = |need: &Need| match need {
            Need::Current { ways: some, .. } => (1..=ways).contains(some),
            _ => true,
        };
        if needs.len() < 2 || needs[0] != Need::Joined {
            return Err(format!(
                "`{does}` needs its legs `joined` first, and something else"
            ));
        }
        if !needs.iter().all(is_there) {
            return Err(format!("`{does}` counts more ways than its {ways}"));
        }
        Ok((self.does, needs))
    }
}
