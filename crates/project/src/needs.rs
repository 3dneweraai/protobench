//! What each part is there to do, and what it needs around it to do that: the
//! table that [`why`](crate::why()) follows, one need after the other, to find
//! the first that is not met.
//!
//! The legs are counted as [`Kind::legs`] lists them.

use crate::Kind;

/// Something a part can be expected to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// Enough for an LED to be seen, in amperes.
const SEEN: f64 = 0.5e-3;
/// Enough for a buzzer to be heard.
const LOUD: f64 = 8e-3;
/// Enough for a small motor to go on.
const TURNS: f64 = 20e-3;
/// Less than this is what leaks.
const LEAKS: f64 = 1e-5;
/// What most modules work from, in volts.
const MODULE: f64 = 4.0;

/// Any current at all, either way or one way only.
const ANY: Need = through(1, LEAKS, false);
const ANY_ONWARDS: Need = through(1, LEAKS, true);
/// What lights one light, any of three, or any of eight.
const LIGHT: Need = through(1, SEEN, true);
const LIGHT_OF_3: Need = through(3, SEEN, true);
const LIGHT_OF_8: Need = through(8, SEEN, true);
/// What a buzzer beeps with, what a coil makes a note with, and what a motor
/// or the coil of a relay moves with.
const BEEP: Need = through(1, LOUD, false);
const NOTE: Need = through(1, SEEN, false);
const FORCE: Need = through(1, TURNS, false);

const fn through(ways: usize, least: f64, is_polar: bool) -> Need {
    Need::Current {
        ways,
        least,
        is_polar,
    }
}

impl Kind {
    /// What it can be expected to do, the usual first, and what it needs for
    /// each, in the order in which one leads to the next.
    ///
    /// There is no part without an entry: one that is added has to say here
    /// what it takes to work.
    pub fn deeds(self) -> &'static [(Deed, &'static [Need])] {
        match self {
            Self::Resistor { .. } => &[(Deed::LetsThrough, &[Need::Joined, ANY])],
            Self::Diode => &[(Deed::LetsThrough, &[Need::Joined, ANY_ONWARDS])],
            Self::Transistor => &[(Deed::LetsThrough, &[Need::Joined, Need::Opens, ANY_ONWARDS])],
            Self::Capacitor { .. } | Self::Electrolytic { .. } => {
                &[(Deed::Charges, &[Need::Joined, Need::Does])]
            }
            Self::Led { .. } => &[
                (Deed::Lights, &[Need::Joined, LIGHT]),
                (Deed::Blinks, &[Need::Joined, LIGHT, Need::Does]),
            ],
            Self::RgbLed => &[
                (Deed::Lights, &[Need::Joined, LIGHT_OF_3]),
                (Deed::Blinks, &[Need::Joined, LIGHT_OF_3, Need::Does]),
            ],
            Self::SevenSegment => &[
                (Deed::Lights, &[Need::Joined, LIGHT_OF_8]),
                (Deed::Blinks, &[Need::Joined, LIGHT_OF_8, Need::Does]),
            ],
            Self::Ws2812 => &[(
                Deed::Lights,
                &[
                    Need::Joined,
                    Need::Power(3.5),
                    Need::Told(1, Talk::Bits),
                    Need::Does,
                ],
            )],
            Self::Buzzer => &[(Deed::Sounds, &[Need::Joined, BEEP])],
            Self::PassiveBuzzer => &[(Deed::Sounds, &[Need::Joined, NOTE, Need::Does])],
            Self::Motor => &[(Deed::Turns, &[Need::Joined, FORCE, Need::Does])],
            Self::Servo => &[(
                Deed::Turns,
                &[
                    Need::Joined,
                    Need::Power(MODULE),
                    Need::Told(2, Talk::Place),
                    Need::Does,
                ],
            )],
            Self::Relay => &[(Deed::Pulls, &[Need::Joined, FORCE, Need::Does])],
            Self::Lcd => &[(
                Deed::Shows,
                &[
                    Need::Joined,
                    Need::Power(MODULE),
                    Need::Bus(2, 3),
                    Need::Does,
                ],
            )],
            Self::Oled => &[(
                Deed::Shows,
                &[Need::Joined, Need::Power(3.0), Need::Bus(3, 2), Need::Does],
            )],
            Self::ShiftRegister => &[(
                Deed::Outputs,
                &[
                    Need::Joined,
                    Need::Power(2.0),
                    Need::Tied { leg: 9, high: true },
                    Need::Tied {
                        leg: 12,
                        high: false,
                    },
                    Need::Driven(13),
                    Need::Told(10, Talk::Bits),
                    Need::Told(11, Talk::Bits),
                    Need::Does,
                ],
            )],
            Self::Button | Self::Switch { .. } => &[
                (Deed::IsHeard, &[Need::Joined, Need::Contact]),
                (Deed::LetsThrough, &[Need::Joined, Need::Closes, ANY]),
            ],
            Self::Keypad => &[(Deed::IsHeard, &[Need::Joined, Need::Keys])],
            Self::Encoder { .. } => &[(Deed::IsHeard, &[Need::Joined, Need::Knob])],
            Self::Potentiometer { .. } => {
                &[(Deed::IsHeard, &[Need::Joined, Need::Divides(Some(1))])]
            }
            Self::LightSensor { .. } | Self::TemperatureSensor { .. } => {
                &[(Deed::IsHeard, &[Need::Joined, Need::Divides(None)])]
            }
            Self::DistanceSensor { .. } => &[(
                Deed::IsHeard,
                &[
                    Need::Joined,
                    Need::Power(MODULE),
                    Need::Told(1, Talk::Trigger),
                    Need::Pin(2),
                    Need::Answers(2),
                    Need::Read(2),
                ],
            )],
            Self::MotionSensor { .. } => &[(
                Deed::IsHeard,
                &[
                    Need::Joined,
                    Need::Power(MODULE),
                    Need::Pin(1),
                    Need::Read(1),
                    Need::Answers(1),
                ],
            )],
            Self::Dht11 { .. } | Self::Dht22 { .. } => &[(
                Deed::IsHeard,
                &[
                    Need::Joined,
                    Need::Power(3.0),
                    Need::Pin(1),
                    Need::Pulled(1),
                    Need::Told(1, Talk::Question),
                    Need::Answers(1),
                    Need::Read(1),
                ],
            )],
        }
    }

    /// What it needs to do that. `None` for what it does not do.
    pub fn needs(self, deed: Deed) -> Option<&'static [Need]> {
        let mut all = self.deeds().iter();
        all.find(|(known, _)| *known == deed)
            .map(|(_, needs)| *needs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_says_what_it_needs_of_legs_it_has() {
        for kind in crate::kind::every() {
            let (legs, ways) = (kind.legs().len(), kind.branches().len());
            assert!(!kind.deeds().is_empty(), "{kind:?}");
            for (n, (deed, needs)) in kind.deeds().iter().enumerate() {
                // Each is told once, and begins by its legs.
                let before = &kind.deeds()[..n];
                assert!(before.iter().all(|(other, _)| other != deed), "{kind:?}");
                assert_eq!(needs[0], Need::Joined, "{kind:?}");
                assert!(needs.len() > 1, "{kind:?}");
                assert_eq!(kind.needs(*deed), Some(*needs));
                for need in *needs {
                    let is_there = match *need {
                        Need::Pin(leg)
                        | Need::Pulled(leg)
                        | Need::Driven(leg)
                        | Need::Told(leg, _)
                        | Need::Answers(leg)
                        | Need::Read(leg)
                        | Need::Tied { leg, .. }
                        | Need::Divides(Some(leg)) => leg < legs,
                        Need::Bus(data, clock) => {
                            kind.legs()[data] == "SDA" && kind.legs()[clock] == "SCL"
                        }
                        Need::Current { ways: some, .. } => some >= 1 && some <= ways,
                        _ => true,
                    };
                    assert!(is_there, "{kind:?}: {need:?}");
                }
            }
        }
    }

    #[test]
    fn what_shines_can_blink_and_a_part_is_not_asked_what_it_cannot() {
        for kind in crate::kind::every() {
            if kind.lights() > 0 {
                assert!(kind.needs(Deed::Blinks).is_some(), "{kind:?}");
            }
        }
        assert_eq!(Kind::Motor.needs(Deed::Lights), None);
    }

    #[test]
    fn each_deed_has_a_name_of_its_own_and_a_part_that_does_it() {
        for (n, deed) in Deed::ALL.into_iter().enumerate() {
            assert!(Deed::ALL[..n].iter().all(|other| other.tag() != deed.tag()));
            let does = |kind: Kind| kind.needs(deed).is_some();
            assert!(crate::kind::every().into_iter().any(does), "{deed:?}");
        }
    }
}
