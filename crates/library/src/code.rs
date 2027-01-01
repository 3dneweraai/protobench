//! What the code of a part hears, and what it shows.
//!
//! The code itself is a WebAssembly module, `code.wasm` in the folder of the
//! part. Here is only what is said of it in `part.json`, so that whoever runs
//! it knows when to call it: a part that hears little costs little.

use serde::Deserialize;

use crate::{
    Leg,
    package::{OnBus, OnSpi, Which},
};

/// The version of what a module and the bench say to each other. A module says
/// which one it was written for by the name of what it exports.
pub const INTERFACE: u32 = 1;

/// The most voltages a part can hear leave where they are nothing to it.
const LEAVES: usize = 8;

/// The most dots from one side to the other of a picture.
pub const SIDE: u16 = 320;

/// The most bits of a word on SPI.
const WORD: u8 = 16;

/// The longest the wire of a burst rests before its end, in seconds.
const RESTS: f64 = 0.1;

/// The most a leg is let to be from where it should, in volts.
const HAIR: f64 = 0.1;

/// The code of a part, and when it is called.
#[derive(Debug, Clone, PartialEq)]
pub struct Code {
    /// The module.
    pub wasm: Vec<u8>,
    /// What feeds it. One with none is always awake.
    pub fed: Option<Fed>,
    /// What it hears.
    pub hears: Vec<Ear>,
    /// Whether it does something as time goes by, once a millisecond.
    pub passes: bool,
    /// How long after something changes its legs move, in seconds.
    pub after: f64,
    /// By how little what a leg is pulled to may move and the leg not follow,
    /// in volts.
    pub hair: f64,
    /// What a run that it stops calls it, where that is not its `id`.
    pub told_as: Option<String>,
    /// What it has to be looked at or listened to, if it has any.
    pub shows: Option<Face>,
    /// Whether it has a slot for a memory card.
    pub slot: bool,
    /// Whether it hears the keys of the part.
    pub keys: bool,
}

/// Between which legs a part is fed, and how much it needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fed {
    /// The leg of the supply.
    pub by: usize,
    /// The leg of ground, which all voltages are told from.
    pub against: usize,
    /// It is awake above this, in volts.
    pub volts: f64,
}

/// Which voltage leaves where it is nothing to a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Across {
    /// That of a leg.
    Leg(usize),
    /// That between two legs, the one told as positive first.
    Legs([usize; 2]),
    /// How far a leg stays below what the part pulls it to, which by the ohms of
    /// that is how much goes out of it. 0 while it is let go of.
    Pull(usize),
}

/// What is worth a call.
#[derive(Debug, Clone, PartialEq)]
pub enum Ear {
    /// A leg goes high or low.
    Level {
        /// The leg.
        leg: usize,
        /// When.
        at: Threshold,
    },
    /// The voltage between two legs moves by this much from where it last
    /// did.
    Step {
        /// The leg told as positive, and the other.
        legs: [usize; 2],
        /// By how much, in volts.
        volts: f64,
    },
    /// The voltage of a leg changes, however little. This is for what no other
    /// ear can say, and it is dear.
    Volts {
        /// The leg.
        leg: usize,
    },
    /// A voltage is not between the two it told last, in which it is nothing to
    /// it. The part is woken once for all that moved together.
    Leaves(Across),
    /// Something begins to hold a leg, or lets go of it. One that nothing holds
    /// is at no voltage at all, which is not 0 V.
    Held {
        /// The leg.
        leg: usize,
    },
    /// The pulses that come one after the other on a leg, all at once when it
    /// rests low.
    Pulses {
        /// The leg.
        leg: usize,
        /// When it is high.
        at: Threshold,
        /// How long it is low before that is a rest, in seconds.
        rests: f64,
    },
    /// The talk on an I²C bus, at the address and by the legs the part has
    /// on it.
    I2c(OnBus),
    /// The words on an SPI bus, by the legs the part has on it. It takes a bit
    /// as the clock rises and sends the next as it falls, the highest first.
    Spi {
        /// The legs.
        bus: OnSpi,
        /// How many bits make a word, up to 16.
        bits: u8,
        /// When its inputs are high.
        at: Threshold,
        /// What it sends a 1 as, in volts. `None` for its supply.
        gives: Option<f64>,
    },
}

/// When a leg counts as high: from the second up, until it is down to the
/// first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Threshold {
    /// In volts.
    Volts([f64; 2]),
    /// As a share of the supply.
    Share([f64; 2]),
}

impl Threshold {
    /// Whether a leg at so many volts is high, for one that was so or not.
    pub fn is_high(&self, volts: f64, supply: f64, was: bool) -> bool {
        let [down, up] = match self {
            Self::Volts(both) => *both,
            Self::Share(both) => both.map(|share| share * supply),
        };
        volts >= up || (was && volts > down)
    }
}

/// What there is of a part to look at or to listen to, which its code writes
/// and the bench draws, sounds and tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    /// A glass of two lines of 16 characters.
    Characters,
    /// A glass of 128 by 64 dots that shine.
    Dots,
    /// A glass of dots of any color, with a light behind it.
    Picture {
        /// How many from side to side.
        across: u16,
        /// How many from top to bottom.
        down: u16,
    },
    /// Lights of any color.
    Lights,
    /// The note it is given.
    Tone,
    /// How often it was asked, and how often in vain.
    Asked,
    /// A knob that clicks as it turns.
    Knob,
    /// How the steps of a motor go: those it did not take, and whether its
    /// coils undo each other.
    Steps,
    /// The time a clock keeps, and how often it was read.
    Hours,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Written {
    interface: u32,
    fed: Option<WrittenFed>,
    #[serde(default)]
    hears: Vec<WrittenEar>,
    #[serde(default)]
    passes: bool,
    #[serde(default)]
    after: f64,
    #[serde(default)]
    hair: f64,
    told_as: Option<String>,
    shows: Option<Face>,
    #[serde(default)]
    slot: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenFed {
    by: Which,
    against: Which,
    volts: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum WrittenEar {
    Level {
        leg: Which,
        volts: Option<Marks>,
        share: Option<Marks>,
    },
    Step {
        between: [Which; 2],
        volts: f64,
    },
    Volts {
        leg: Which,
    },
    Leaves {
        leg: Option<Which>,
        between: Option<[Which; 2]>,
        pull: Option<Which>,
    },
    Held {
        leg: Which,
    },
    Pulses {
        leg: Which,
        volts: Option<Marks>,
        share: Option<Marks>,
        rests: f64,
    },
    I2c {},
    Spi {
        bits: Option<u8>,
        volts: Option<Marks>,
        share: Option<Marks>,
        gives: Option<f64>,
    },
}

/// One mark, or one to go down by and one to go up by.
#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
enum Marks {
    One(f64),
    Two([f64; 2]),
}

impl Marks {
    fn both(self) -> Result<[f64; 2], String> {
        let both = match self {
            // At the mark itself it is still low.
            Self::One(mark) => [mark, mark.next_up()],
            Self::Two(both) => both,
        };
        let is_sound = both.iter().all(|mark| mark.is_finite()) && both[0] <= both[1];
        is_sound
            .then_some(both)
            .ok_or_else(|| "what a leg goes low at is not above what it goes high at".into())
    }
}

fn threshold(
    volts: Option<Marks>,
    share: Option<Marks>,
    is_fed: bool,
) -> Result<Threshold, String> {
    match (volts, share) {
        (Some(volts), None) => Ok(Threshold::Volts(volts.both()?)),
        (None, Some(_)) if !is_fed => {
            Err("a `share` is of the supply: say what feeds it, in `fed`".into())
        }
        (None, Some(share)) => Ok(Threshold::Share(share.both()?)),
        _ => Err("a leg is high by `volts` or by `share`, one of the two".into()),
    }
}

/// A time a file can ask for.
fn seconds(name: &str, at: f64, most: f64) -> Result<f64, String> {
    if (0.0..=most).contains(&at) {
        Ok(at)
    } else {
        Err(format!("`{name}` is from 0 to {most} seconds, not {at}"))
    }
}

impl Written {
    pub(crate) fn read(
        self,
        wasm: Option<&[u8]>,
        legs: &[Leg],
        bus: Option<&OnBus>,
        spi: Option<&OnSpi>,
    ) -> Result<Code, String> {
        let Some(wasm) = wasm else {
            return Err("`code` is told, and there is no `code.wasm` beside it".into());
        };
        if self.interface != INTERFACE {
            return Err(format!(
                "its code is for the interface {}, and this has {INTERFACE}",
                self.interface
            ));
        }
        let fed = self.fed.map(|fed| {
            Ok::<_, String>(Fed {
                by: fed.by.among(legs)?,
                against: fed.against.among(legs)?,
                volts: fed.volts,
            })
        });
        let fed = fed.transpose()?;
        let ear = |ear: &WrittenEar| -> Result<Ear, String> {
            Ok(match ear {
                WrittenEar::Level { leg, volts, share } => Ear::Level {
                    leg: leg.among(legs)?,
                    at: threshold(*volts, *share, fed.is_some())?,
                },
                WrittenEar::Step { between, volts } if *volts > 0.0 => Ear::Step {
                    legs: [between[0].among(legs)?, between[1].among(legs)?],
                    volts: *volts,
                },
                WrittenEar::Step { .. } => return Err("a `step` is above 0 volts".into()),
                WrittenEar::Volts { leg } => Ear::Volts {
                    leg: leg.among(legs)?,
                },
                WrittenEar::Leaves { leg, between, pull } => {
                    Ear::Leaves(match (leg, between, pull) {
                        (Some(leg), None, None) => Across::Leg(leg.among(legs)?),
                        (None, Some([one, other]), None) => {
                            Across::Legs([one.among(legs)?, other.among(legs)?])
                        }
                        (None, None, Some(leg)) => Across::Pull(leg.among(legs)?),
                        _ => {
                            let one =
                                "`leaves` is of a `leg`, of a `pull` or of what is `between` two";
                            return Err(one.into());
                        }
                    })
                }
                WrittenEar::Held { leg } => Ear::Held {
                    leg: leg.among(legs)?,
                },
                WrittenEar::Pulses {
                    leg,
                    volts,
                    share,
                    rests,
                } => Ear::Pulses {
                    leg: leg.among(legs)?,
                    at: threshold(*volts, *share, fed.is_some())?,
                    rests: seconds("rests", *rests, RESTS)?,
                },
                WrittenEar::I2c {} => match (bus, fed) {
                    (Some(bus), Some(_)) => Ear::I2c(bus.clone()),
                    _ => return Err("one that hears `i2c` says `i2c` and `fed`".into()),
                },
                WrittenEar::Spi {
                    bits,
                    volts,
                    share,
                    gives,
                } => {
                    let (Some(bus), Some(_)) = (spi, fed) else {
                        return Err("one that hears `spi` says `spi` and `fed`".into());
                    };
                    let bits = bits.unwrap_or(8);
                    if !(1..=WORD).contains(&bits) {
                        return Err(format!(
                            "a word on `spi` has 1 to {WORD} `bits`, not {bits}"
                        ));
                    }
                    if gives.is_some_and(|gives| !(gives > 0.0 && gives.is_finite())) {
                        return Err("what `spi` `gives` is above 0 volts".into());
                    }
                    Ear::Spi {
                        bus: *bus,
                        bits,
                        at: threshold(*volts, *share, true)?,
                        gives: *gives,
                    }
                }
            })
        };
        let hears: Vec<Ear> = self.hears.iter().map(ear).collect::<Result<_, _>>()?;
        let same = |is: fn(&Ear) -> bool| hears.iter().filter(|ear| is(ear)).count() > 1;
        if same(|ear| matches!(ear, Ear::Step { .. }))
            || same(|ear| matches!(ear, Ear::Pulses { .. }))
            || same(|ear| matches!(ear, Ear::I2c(_)))
            || same(|ear| matches!(ear, Ear::Spi { .. }))
        {
            let most = "it hears one `step`, one `pulses`, one `i2c` and one `spi` at most";
            return Err(most.into());
        }
        // A leg is high at one voltage, and not at one for each that hears it.
        let is_heard = |bus: &OnSpi| {
            let level = |ear: &Ear| match ear {
                Ear::Level { leg, .. } => bus.hears().find(|one| one == leg),
                _ => None,
            };
            hears.iter().find_map(level)
        };
        let twice = hears.iter().find_map(|ear| match ear {
            Ear::Spi { bus, .. } => is_heard(bus),
            _ => None,
        });
        if let Some(leg) = twice {
            return Err(format!(
                "`{}` is a wire of `spi`, which hears it: it needs no `level`",
                legs[leg].name
            ));
        }
        if hears
            .iter()
            .filter(|ear| matches!(ear, Ear::Leaves(_)))
            .count()
            > LEAVES
        {
            return Err(format!("it hears {LEAVES} `leaves` at most"));
        }
        if let Some(Face::Picture { across, down }) = self.shows
            && ![across, down].iter().all(|side| (1..=SIDE).contains(side))
        {
            return Err(format!(
                "a `picture` has 1 to {SIDE} dots across and down, not {across} by {down}"
            ));
        }
        if !(0.0..=HAIR).contains(&self.hair) {
            return Err(format!(
                "`hair` is from 0 to {HAIR} volts, not {}",
                self.hair
            ));
        }
        Ok(Code {
            wasm: wasm.to_vec(),
            fed,
            hears,
            passes: self.passes,
            after: seconds("after", self.after, 1.0)?,
            hair: self.hair,
            told_as: self.told_as,
            shows: self.shows,
            slot: self.slot,
            keys: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(code: &str) -> Result<Code, String> {
        let legs = ["VCC", "OUT", "GND"].map(|name| format!("{{\"name\": \"{name}\"}}"));
        let legs: Vec<Leg> = serde_json::from_str(&format!("[{}]", legs.join(", "))).unwrap();
        let written = serde_json::from_str::<Written>(code).map_err(|wrong| wrong.to_string())?;
        written.read(Some(b"code"), &legs, None, None)
    }

    #[test]
    fn what_was_added_is_there_to_be_left_out() {
        let code = read(r#"{"interface": 1}"#).unwrap();
        assert_eq!((code.hair.to_bits(), code.shows), (0.0_f64.to_bits(), None));
        let hears = r#""hears": [{"held": {"leg": "OUT"}}, {"leaves": {"pull": 3}}]"#;
        let code = read(&format!(r#"{{"interface": 1, "hair": 0.001, {hears}}}"#)).unwrap();
        assert_eq!(
            code.hears,
            [Ear::Held { leg: 1 }, Ear::Leaves(Across::Pull(2))]
        );
        assert!((code.hair - 1e-3).abs() < 1e-12);
        for (name, face) in [("steps", Face::Steps), ("hours", Face::Hours)] {
            let code = read(&format!(r#"{{"interface": 1, "shows": "{name}"}}"#)).unwrap();
            assert_eq!(code.shows, Some(face));
        }
        let picture = |across: u16| {
            read(&format!(
                r#"{{"interface": 1, "shows": {{"picture": {{"across": {across}, "down": 320}}}}}}"#
            ))
        };
        let (across, down) = (240, 320);
        let shows = picture(240).unwrap().shows;
        assert_eq!(shows, Some(Face::Picture { across, down }));
        for across in [0, 321] {
            let wrong = picture(across).unwrap_err();
            assert!(wrong.contains("1 to 320 dots"), "{wrong}");
        }
        for (hair, told) in [("-0.001", "`hair`"), ("0.2", "`hair`")] {
            let wrong = read(&format!(r#"{{"interface": 1, "hair": {hair}}}"#)).unwrap_err();
            assert!(wrong.contains(told), "{wrong}");
        }
        let wrong = read(r#"{"interface": 1, "hears": [{"held": {"leg": "A"}}]}"#).unwrap_err();
        assert!(wrong.contains("`A`"), "{wrong}");
    }

    /// One that hears SPI, on a part whose legs on it are these.
    fn on_spi(hears: &str) -> Result<Code, String> {
        let names = ["VCC", "SCK", "GND", "MISO", "MOSI", "CS"];
        let legs = names.map(|name| format!("{{\"name\": \"{name}\"}}"));
        let legs: Vec<Leg> = serde_json::from_str(&format!("[{}]", legs.join(", "))).unwrap();
        let fed = r#""fed": {"by": "VCC", "against": "GND", "volts": 3}"#;
        let code = format!(r#"{{"interface": 1, {fed}, "hears": [{hears}]}}"#);
        let bus = OnSpi {
            sck: 1,
            mosi: Some(4),
            miso: Some(3),
            cs: Some(5),
        };
        let written = serde_json::from_str::<Written>(&code).map_err(|wrong| wrong.to_string())?;
        written.read(Some(b"code"), &legs, None, Some(&bus))
    }

    #[test]
    fn what_hears_spi_says_how_long_a_word_is() {
        let hears = |ear: &str| on_spi(ear).unwrap().hears;
        let [Ear::Spi { bits, gives, .. }] = hears(r#"{"spi": {"volts": [0.8, 2]}}"#)[..] else {
            panic!("it hears something else");
        };
        assert_eq!((bits, gives), (8, None));
        let long = hears(r#"{"spi": {"bits": 16, "share": [0.3, 0.7], "gives": 3.3}}"#);
        assert!(matches!(long[..], [Ear::Spi { bits: 16, .. }]));
        // What tells a command from what goes with it is heard beside it.
        assert!(
            on_spi(r#"{"spi": {"volts": 1.5}}, {"level": {"leg": "MISO", "volts": 1.5}}"#).is_ok()
        );
        for (ear, told) in [
            (r#"{"spi": {}}"#, "`volts` or by `share`"),
            (r#"{"spi": {"volts": 1.5, "bits": 0}}"#, "1 to 16"),
            (r#"{"spi": {"volts": 1.5, "bits": 17}}"#, "1 to 16"),
            (r#"{"spi": {"volts": 1.5, "gives": 0}}"#, "`gives`"),
            (
                r#"{"spi": {"volts": 1.5}}, {"spi": {"volts": 1.5}}"#,
                "one `spi`",
            ),
            (
                r#"{"spi": {"volts": 1.5}}, {"level": {"leg": "CS", "volts": 1.5}}"#,
                "`CS` is a wire of `spi`",
            ),
        ] {
            let wrong = on_spi(ear).unwrap_err();
            assert!(wrong.contains(told), "{ear}: {wrong}");
        }
        let wrong = read(r#"{"interface": 1, "hears": [{"spi": {"volts": 1.5}}]}"#).unwrap_err();
        assert!(wrong.contains("says `spi`"), "{wrong}");
    }
}
