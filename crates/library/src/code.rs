//! What the code of a part hears, and what it shows.
//!
//! The code itself is a WebAssembly module, `code.wasm` in the folder of the
//! part. Here is only what is said of it in `part.json`, so that whoever runs
//! it knows when to call it: a part that hears little costs little.

use serde::Deserialize;

use crate::{
    Leg,
    package::{OnBus, Which},
};

/// The version of what a module and the bench say to each other. A module says
/// which one it was written for by the name of what it exports.
pub const INTERFACE: u32 = 1;

/// The most voltages a part can hear leave where they are nothing to it.
const LEAVES: usize = 8;

/// The longest the wire of a burst rests before its end, in seconds.
const RESTS: f64 = 0.1;

/// The most a leg is let to be from where it should, in volts.
const HAIR: f64 = 0.1;

/// The most lights the code of a part shows, and how many they are where it
/// does not say.
const LIGHTS: usize = 256;
const STRIP: usize = 8;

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
    /// How many characters or dots that has, across and down, if it is a glass.
    pub size: Option<[usize; 2]>,
    /// How many lights it has, where it shows its `lights`.
    pub lights: usize,
    /// The branches that are contacts and close when it says so, and not a
    /// millisecond after.
    pub at_once: Vec<usize>,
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

impl Face {
    /// How many it has across and down, when nothing is said of it.
    pub fn usual(self) -> Option<[usize; 2]> {
        match self {
            Self::Characters => Some([16, 2]),
            Self::Dots => Some([128, 64]),
            _ => None,
        }
    }

    /// How many it has with what is said of it.
    fn sized(self, size: Option<[usize; 2]>) -> Result<Option<[usize; 2]>, String> {
        let Some([across, down]) = size else {
            return Ok(self.usual());
        };
        let (is_so, told) = match self {
            Self::Characters => (
                (1..=40).contains(&across) && (1..=4).contains(&down) && across * down <= 80,
                "a glass of `characters` has up to 40 in a line and 4 lines, 80 in all",
            ),
            Self::Dots => (
                (1..=128).contains(&across) && (1..=64).contains(&down),
                "a glass of `dots` has up to 128 across and 64 down",
            ),
            _ => (false, "only `characters` and `dots` have a `size`"),
        };
        if is_so {
            Ok(Some([across, down]))
        } else {
            Err(format!("{told}, not {across} by {down}"))
        }
    }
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
    /// A glass of characters: two lines of 16, or what its `size` says.
    Characters,
    /// A glass of dots that shine: 128 by 64, or what its `size` says.
    Dots,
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
    size: Option<[usize; 2]>,
    lights: Option<usize>,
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
    /// How many lights it says it has.
    pub(crate) fn lights(&self) -> Result<usize, String> {
        match (self.shows, self.lights) {
            (Some(Face::Lights), None) => Ok(STRIP),
            (Some(Face::Lights), Some(many)) if (1..=LIGHTS).contains(&many) => Ok(many),
            (Some(Face::Lights), Some(many)) => {
                Err(format!("`lights` is from 1 to {LIGHTS}, not {many}"))
            }
            (_, Some(_)) => Err("`lights` is how many there are in what `shows` its lights".into()),
            (_, None) => Ok(0),
        }
    }

    pub(crate) fn read(
        self,
        wasm: Option<&[u8]>,
        legs: &[Leg],
        bus: Option<&OnBus>,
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
        let lights = self.lights()?;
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
            })
        };
        let hears: Vec<Ear> = self.hears.iter().map(ear).collect::<Result<_, _>>()?;
        let same = |is: fn(&Ear) -> bool| hears.iter().filter(|ear| is(ear)).count() > 1;
        if same(|ear| matches!(ear, Ear::Step { .. }))
            || same(|ear| matches!(ear, Ear::Pulses { .. }))
            || same(|ear| matches!(ear, Ear::I2c(_)))
        {
            return Err("it hears one `step`, one `pulses` and one `i2c` at most".into());
        }
        if hears
            .iter()
            .filter(|ear| matches!(ear, Ear::Leaves(_)))
            .count()
            > LEAVES
        {
            return Err(format!("it hears {LEAVES} `leaves` at most"));
        }
        if !(0.0..=HAIR).contains(&self.hair) {
            return Err(format!(
                "`hair` is from 0 to {HAIR} volts, not {}",
                self.hair
            ));
        }
        let size = match self.shows {
            Some(face) => face.sized(self.size)?,
            None if self.size.is_some() => {
                return Err("`size` is of what it `shows`, and it shows nothing".into());
            }
            None => None,
        };
        Ok(Code {
            wasm: wasm.to_vec(),
            fed,
            hears,
            passes: self.passes,
            after: seconds("after", self.after, 1.0)?,
            hair: self.hair,
            told_as: self.told_as,
            shows: self.shows,
            size,
            lights,
            at_once: Vec::new(),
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
        written.read(Some(b"code"), &legs, None)
    }

    #[test]
    fn a_part_says_how_many_lights_it_has_or_has_eight() {
        let read = |told: &str| read(&format!(r#"{{"interface": 1, {told}}}"#));
        for (told, many) in [
            (r#""shows": "lights""#, 8),
            (r#""shows": "lights", "lights": 64"#, 64),
            (r#""shows": "lights", "lights": 256"#, 256),
            (r#""shows": "tone""#, 0),
        ] {
            assert_eq!(read(told).unwrap().lights, many, "{told}");
        }
        for (told, wrong) in [
            (r#""shows": "lights", "lights": 0"#, "from 1 to 256"),
            (r#""shows": "lights", "lights": 257"#, "from 1 to 256"),
            (r#""shows": "dots", "lights": 8"#, "what `shows` its lights"),
            (r#""lights": 8"#, "what `shows` its lights"),
        ] {
            let said = read(told).unwrap_err();
            assert!(said.contains(wrong), "{told}: {said}");
        }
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
        for (hair, told) in [("-0.001", "`hair`"), ("0.2", "`hair`")] {
            let wrong = read(&format!(r#"{{"interface": 1, "hair": {hair}}}"#)).unwrap_err();
            assert!(wrong.contains(told), "{wrong}");
        }
        let wrong = read(r#"{"interface": 1, "hears": [{"held": {"leg": "A"}}]}"#).unwrap_err();
        assert!(wrong.contains("`A`"), "{wrong}");
    }

    #[test]
    fn a_glass_is_of_the_size_it_says_and_of_the_usual_one_if_it_says_none() {
        let sized = |rest: &str| read(&format!(r#"{{"interface": 1{rest}}}"#));
        for (rest, size) in [
            ("", None),
            (r#", "shows": "lights""#, None),
            (r#", "shows": "characters""#, Some([16, 2])),
            (r#", "shows": "characters", "size": [20, 4]"#, Some([20, 4])),
            (r#", "shows": "dots""#, Some([128, 64])),
            (r#", "shows": "dots", "size": [128, 32]"#, Some([128, 32])),
        ] {
            assert_eq!(sized(rest).unwrap().size, size, "{rest}");
        }
        for (rest, told) in [
            (r#", "size": [20, 4]"#, "it shows nothing"),
            (
                r#", "shows": "lights", "size": [8, 1]"#,
                "only `characters`",
            ),
            (r#", "shows": "characters", "size": [40, 4]"#, "80 in all"),
            (r#", "shows": "characters", "size": [16, 0]"#, "16 by 0"),
            (r#", "shows": "dots", "size": [128, 128]"#, "64 down"),
        ] {
            let wrong = sized(rest).unwrap_err();
            assert!(wrong.contains(told), "{wrong}");
        }
    }
}
