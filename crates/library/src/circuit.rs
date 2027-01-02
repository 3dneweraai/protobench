//! What is between two legs of a part, as a circuit has it.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::{Formula, How, Reach, Setting, Steered};

/// A contact, or two legs of the same metal, in ohms, where its folder does
/// not say.
const CONTACT: f64 = 0.1;
const METAL: f64 = 0.01;

/// The current LEDs are rated at, in amperes, and how the voltage of one goes
/// with its current.
const TEST: f64 = 0.020;
const EMISSION: f64 = 2.0;
/// What heat alone gives a charge at 27 °C, in volts.
const THERMAL: f64 = 0.025_852;

/// What a way through a part is in a circuit.
#[derive(Debug, Clone, PartialEq)]
pub enum Element {
    /// So many ohms. For a contact, when it is closed.
    Ohms(Formula),
    /// So many farads.
    Farads(Formula),
    /// A wire that is wound: so many ohms, and so many henries.
    Winds(Formula, Formula),
    /// It conducts one way, from its first leg to the other.
    Junction(Junction),
    /// A transistor, from its collector to its emitter.
    Transistor(Npn),
    /// A field-effect transistor, from its drain to its source.
    Field(Field),
    /// The base of the transistor before it, or the gate: the same thing, in
    /// the circuit.
    Base,
    /// Nothing of its own: a leg that pushes, by the code of the part.
    Pushes,
    /// A leg that is brought somewhere by what is around it: what it gives from
    /// its first leg, or what it takes to the other.
    Steered(Steered, Reach),
    /// The other side of the leg before it, which that one steers too.
    Shares(Reach),
}

/// A junction, the same always or by a choice the part has.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Junction {
    /// By what this choice is, such as the color of an LED.
    By {
        /// The name of the choice.
        by: String,
        /// The one for each it can be.
        is: BTreeMap<String, Diode>,
    },
    /// Always this.
    Is(Diode),
}

/// How a junction conducts.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Diode {
    /// As the datasheet of an LED tells it.
    Lit(Lit),
    /// As the model of a diode tells it.
    Model(Model),
}

/// An LED by its datasheet.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lit {
    /// The voltage across it at 20 mA, with what its ohms take.
    pub volts: f64,
    /// What it has in line with it, inside. With 50 or more, that is its
    /// resistor, and it needs no other.
    pub ohms: f64,
}

/// A diode by its model.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    /// What leaks the wrong way, in amperes.
    pub saturation: f64,
    /// How far from an ideal one it is, from 1 to 2.
    pub emission: f64,
    /// What it has in line with it, inside.
    pub ohms: f64,
}

/// A transistor, of either kind.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(untagged)]
pub(crate) enum Transistor {
    /// By what goes into its base.
    Npn(Npn),
    /// By the voltage on its gate.
    Field(Field),
}

/// A field-effect transistor of the N kind, as its datasheet tells it.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    /// The voltage from its source to its gate at which it begins to let
    /// through.
    pub threshold: f64,
    /// The resistance of its channel when it is open.
    pub ohms: f64,
    /// The voltage of its gate at which it is that.
    pub at: f64,
}

/// An NPN transistor by its model.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Npn {
    /// What leaks, in amperes.
    pub saturation: f64,
    /// How many times the current of its base it lets through.
    pub gain: f64,
    /// The same with its collector and its emitter swapped.
    pub reverse_gain: f64,
}

impl Diode {
    /// Its model, worked out where only a datasheet is known.
    pub fn model(self) -> Model {
        match self {
            Self::Model(model) => model,
            Self::Lit(Lit { volts, ohms }) => {
                let junction = volts - TEST * ohms;
                Model {
                    saturation: TEST * libm::exp(-junction / (EMISSION * THERMAL)),
                    emission: EMISSION,
                    ohms,
                }
            }
        }
    }

    fn check(self) -> Result<(), String> {
        let Model {
            saturation,
            emission,
            ohms,
        } = self.model();
        let is_so = (1e-30..=1e-3).contains(&saturation)
            && (0.5..=10.0).contains(&emission)
            && (0.0..=1e6).contains(&ohms);
        is_so
            .then_some(())
            .ok_or_else(|| "its `junction` is none that exists".into())
    }
}

impl Field {
    /// How steep it is, in amperes for each volt squared: that by which its
    /// channel is as its datasheet says.
    pub fn steepness(self) -> f64 {
        1.0 / (self.ohms * (self.at - self.threshold))
    }
}

impl Junction {
    /// The one it is, `chosen` telling what a choice of the part is.
    pub fn of<'a>(&self, chosen: impl Fn(&str) -> Option<&'a str>) -> Option<Diode> {
        match self {
            Self::Is(diode) => Some(*diode),
            Self::By { by, is } => is.get(chosen(by)?).copied(),
        }
    }
}

/// What a branch says of the circuit, as it is written.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct Told {
    pub(crate) ohms: Option<Formula>,
    pub(crate) farads: Option<Formula>,
    pub(crate) henries: Option<Formula>,
    pub(crate) junction: Option<Junction>,
    pub(crate) transistor: Option<Transistor>,
    #[serde(skip)]
    pub(crate) steered: Option<Steered>,
    #[serde(skip)]
    pub(crate) reach: Option<Reach>,
}

impl Told {
    /// What it comes to, `before` being the branch before it, `is_number` which
    /// settings there are, and `choice` what can be chosen.
    pub(crate) fn read(
        self,
        how: How,
        before: Option<&Element>,
        is_number: &dyn Fn(&str) -> bool,
        choice: &dyn Fn(&str) -> Option<Vec<String>>,
    ) -> Result<Element, String> {
        let is_after_steered = matches!(before, Some(Element::Steered(..)));
        let element = match (how, self) {
            (
                How::Resists | How::Supply | How::Contact | How::Metal,
                Self {
                    ohms,
                    farads: None,
                    henries: None,
                    junction: None,
                    transistor: None,
                    steered: None,
                    reach: None,
                },
            ) => {
                let usual = match how {
                    How::Contact => Some(CONTACT),
                    How::Metal => Some(METAL),
                    _ => None,
                };
                let ohms = ohms.or(usual.map(Formula::from));
                Element::Ohms(ohms.ok_or("it does not say its `ohms`")?)
            }
            (
                How::Resists,
                Self {
                    ohms: Some(ohms),
                    farads: None,
                    henries: Some(henries),
                    junction: None,
                    transistor: None,
                    steered: None,
                    reach: None,
                },
            ) => Element::Winds(ohms, henries),
            (
                How::Holds,
                Self {
                    ohms: None,
                    farads: Some(farads),
                    henries: None,
                    junction: None,
                    transistor: None,
                    steered: None,
                    reach: None,
                },
            ) => Element::Farads(farads),
            (
                How::Light | How::Diode,
                Self {
                    ohms: None,
                    farads: None,
                    henries: None,
                    junction: Some(junction),
                    transistor: None,
                    steered: None,
                    reach: None,
                },
            ) => Element::Junction(junction),
            (
                How::Channel,
                Self {
                    ohms: None,
                    farads: None,
                    henries: None,
                    junction: None,
                    transistor: Some(transistor),
                    steered: None,
                    reach: None,
                },
            ) => match transistor {
                Transistor::Npn(npn) => Element::Transistor(npn),
                Transistor::Field(field) => Element::Field(field),
            },
            (
                How::Diode | How::Holds | How::Pushes,
                Self {
                    ohms: None,
                    farads: None,
                    henries: None,
                    junction: None,
                    transistor: None,
                    steered: None,
                    reach: None,
                },
            ) if match how {
                How::Diode => matches!(before, Some(Element::Transistor(_))),
                How::Holds => matches!(before, Some(Element::Field(_))),
                _ => true,
            } =>
            {
                match how {
                    How::Pushes => Element::Pushes,
                    _ => Element::Base,
                }
            }
            (
                How::Pushes | How::Channel,
                Self {
                    ohms: None,
                    farads: None,
                    henries: None,
                    junction: None,
                    transistor: None,
                    steered,
                    reach: Some(reach),
                },
            ) => match steered {
                Some(steered) => Element::Steered(steered, reach),
                None if is_after_steered => Element::Shares(reach),
                None => return Err("it says what it gives and not by what: `steered`".into()),
            },
            _ => {
                return Err(
                    "what it is in the circuit does not go with its `how`: `ohms`, \
                            `farads`, `henries`, `junction`, `transistor` or `steered`"
                        .into(),
                );
            }
        };
        element.check(is_number, choice)?;
        Ok(element)
    }
}

impl Element {
    fn check(
        &self,
        is_number: &dyn Fn(&str) -> bool,
        choice: &dyn Fn(&str) -> Option<Vec<String>>,
    ) -> Result<(), String> {
        match self {
            Self::Ohms(formula)
            | Self::Farads(formula)
            | Self::Steered(Steered { volts: formula, .. }, _) => {
                let unknown = formula.names().find(|name| !is_number(name));
                unknown.map_or(Ok(()), |name| Err(format!("`{name}` is not a setting")))
            }
            Self::Winds(ohms, henries) => {
                let mut names = ohms.names().chain(henries.names());
                let unknown = names.find(|name| !is_number(name));
                unknown.map_or(Ok(()), |name| Err(format!("`{name}` is not a setting")))
            }
            Self::Junction(Junction::Is(diode)) => diode.check(),
            Self::Junction(Junction::By { by, is }) => {
                let of = choice(by).ok_or_else(|| format!("`{by}` is not a choice"))?;
                if of.len() != is.len() || !of.iter().all(|one| is.contains_key(one)) {
                    return Err(format!("its `junction` is not told for every `{by}`"));
                }
                is.values().try_for_each(|diode| diode.check())
            }
            Self::Transistor(npn) => {
                let is_so = (1e-30..=1e-3).contains(&npn.saturation)
                    && (0.1..=1e5).contains(&npn.gain)
                    && (0.1..=1e5).contains(&npn.reverse_gain);
                is_so
                    .then_some(())
                    .ok_or_else(|| "its `transistor` is none that exists".into())
            }
            Self::Field(field) => {
                let is_so = (0.1..=20.0).contains(&field.threshold)
                    && (1e-4..=1e4).contains(&field.ohms)
                    && (field.threshold + 0.1..=50.0).contains(&field.at);
                is_so
                    .then_some(())
                    .ok_or_else(|| "its `transistor` is none that exists".into())
            }
            Self::Base | Self::Pushes | Self::Shares(_) => Ok(()),
        }
    }

    /// Whether something of its own is on the bench for it: a base is of its
    /// transistor, and what pushes is of the code.
    pub fn is_laid(&self) -> bool {
        !matches!(self, Self::Base | Self::Pushes)
    }

    /// Whether it is a side of a leg that is brought somewhere by what is
    /// around it.
    pub fn is_steered(&self) -> bool {
        matches!(self, Self::Steered(..) | Self::Shares(_))
    }

    /// Whether it goes by a setting `is` tells.
    pub(crate) fn goes_by(&self, is: impl Fn(&str) -> bool) -> bool {
        match self {
            Self::Ohms(formula)
            | Self::Farads(formula)
            | Self::Steered(Steered { volts: formula, .. }, _) => formula.names().any(is),
            Self::Winds(ohms, henries) => ohms.names().chain(henries.names()).any(is),
            _ => false,
        }
    }

    /// How many ohms it is, where it is so many.
    pub fn ohms(&self, settings: &[Setting]) -> Option<f64> {
        match self {
            Self::Ohms(ohms) | Self::Winds(ohms, _) => Some(ohms.with(settings)),
            _ => None,
        }
    }

    /// How much it holds for each volt, where it holds anything.
    pub fn farads(&self, settings: &[Setting]) -> Option<f64> {
        match self {
            Self::Farads(farads) => Some(farads.with(settings)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(how: How, told: &str) -> Result<Element, String> {
        let told: Told = serde_json::from_str(told).map_err(|wrong| wrong.to_string())?;
        let colors = |name: &str| (name == "color").then(|| vec!["red".into(), "blue".into()]);
        told.read(how, None, &|name| name == "light", &colors)
    }

    #[test]
    fn an_led_by_its_datasheet_has_that_voltage_at_20_milliamperes() {
        let model = Diode::Lit(Lit {
            volts: 1.8,
            ohms: 5.0,
        })
        .model();
        let across = model.emission * THERMAL * libm::log(TEST / model.saturation + 1.0);
        assert!((across + TEST * model.ohms - 1.8).abs() < 1e-9);
    }

    #[test]
    fn a_way_says_what_it_is_in_the_circuit_and_nothing_else() {
        let ohms = read(How::Resists, r#"{"ohms": "1e5 * pow(10, -2 * light)"}"#).unwrap();
        assert!(ohms.goes_by(|name| name == "light"));
        assert_eq!(ohms.ohms(&[("light", 1.0)]), Some(1e3));
        assert_eq!(read(How::Contact, "{}").unwrap().ohms(&[]), Some(CONTACT));
        let coil = read(How::Resists, r#"{"ohms": 20, "henries": "light / 100"}"#).unwrap();
        assert!(coil.goes_by(|name| name == "light"));
        assert_eq!(coil.ohms(&[]), Some(20.0));
        for (how, told, wrong) in [
            (How::Resists, "{}", "`ohms`"),
            (How::Resists, r#"{"ohms": "dark"}"#, "`dark`"),
            (How::Resists, r#"{"ohms": 1, "farads": 1}"#, "`how`"),
            (How::Holds, r#"{"ohms": 1}"#, "`how`"),
            (How::Resists, r#"{"henries": 1}"#, "`how`"),
            (How::Resists, r#"{"ohms": 1, "henries": "dark"}"#, "`dark`"),
            (How::Diode, "{}", "`how`"),
            (
                How::Light,
                r#"{"junction": {"volts": -400, "ohms": 5}}"#,
                "none that exists",
            ),
            (
                How::Light,
                r#"{"junction": {"by": "color", "is": {"red": {"volts": 2, "ohms": 5}}}}"#,
                "every `color`",
            ),
            (
                How::Channel,
                r#"{"transistor": {"saturation": 1e-14, "gain": 0, "reverse_gain": 3}}"#,
                "none that exists",
            ),
            // Open only where it is closed, and the words of both kinds.
            (
                How::Channel,
                r#"{"transistor": {"threshold": 2, "ohms": 5, "at": 2}}"#,
                "none that exists",
            ),
            (
                How::Channel,
                r#"{"transistor": {"threshold": 2, "ohms": 5, "gain": 9}}"#,
                "Transistor",
            ),
            (How::Holds, "{}", "`how`"),
        ] {
            let said = read(how, told).unwrap_err();
            assert!(said.contains(wrong), "{told}: {said}");
        }
    }
}
