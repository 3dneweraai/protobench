//! What a part is on paper, as its `symbol.json` tells it.
//!
//! It is drawn in units of the grid of the schematic: `x` goes from the board
//! outwards, or from its first leg to its second, and `y` down. Of a part of
//! two legs, which is drawn lying or standing, the second number of a point
//! goes to its other side: up when it lies.

use serde::Deserialize;

use crate::{
    Formula,
    package::{Leg, Which},
};

/// A point of a symbol. It may move with the settings, as a contact does.
pub type At = [Formula; 2];

/// A part on paper.
#[derive(Debug, Clone)]
pub struct Symbol {
    /// What is written beside it: what it is, or what it measures. A name
    /// between braces is what a setting or a choice of it is at: `{ohms}`.
    pub value: String,
    /// How it is drawn.
    pub form: Form,
    /// What it is in KiCad: the first of these that suits what its legs are
    /// on. The last suits always.
    pub kicad: Vec<Kicad>,
}

/// How a part is drawn.
#[derive(Debug, Clone)]
pub enum Form {
    /// Along a line, from its first leg to its second, six apart.
    Lies(Lies),
    /// With its legs always at the same places.
    Fixed(Fixed),
    /// A box with its legs on its sides, which are read in this order.
    Block(Vec<usize>),
}

/// A symbol that is drawn along a line.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lies {
    /// Where the first leg ends inside it, and where the second begins.
    pub leads: [f64; 2],
    /// How far to each side of its line it goes: over and under it.
    pub girth: [f64; 2],
    /// What it is drawn with.
    #[serde(rename = "strokes", deserialize_with = "loose")]
    pub strokes: Vec<Stroke>,
}

/// A symbol with its legs always at the same places.
#[derive(Debug, Clone)]
pub struct Fixed {
    /// Its legs, in the order in which they are joined.
    pub legs: Vec<Slot>,
    /// Legs that change places, by what they are on. The first turns the
    /// symbol of KiCad over too.
    pub swaps: Vec<Swap>,
    /// Two corners of the room it takes.
    pub room: [[f64; 2]; 2],
    /// How far from where it starts what it is called is written.
    pub label: f64,
    /// Whether that is over it, and not beside it.
    pub is_over: bool,
    /// What it is drawn with.
    pub strokes: Vec<Stroke>,
}

/// The place of a leg in a symbol.
#[derive(Debug, Clone)]
pub struct Slot {
    /// The leg that has it, unless it changed places with another.
    pub leg: usize,
    /// Where a wire is joined to it.
    pub at: [i32; 2],
    /// Which way it looks.
    pub faces: Faces,
    /// When it is on the other side of the row, upside down.
    pub flips: Vec<When>,
}

/// Which way a leg looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Faces {
    /// Towards the board.
    Board,
    /// The other way.
    Away,
    /// Up.
    Up,
    /// Down.
    Down,
}

/// Two legs that take each other's place when any of `when` holds.
#[derive(Debug, Clone)]
pub struct Swap {
    /// The two of them.
    pub legs: [usize; 2],
    /// Any of these is enough.
    pub when: Vec<When>,
}

/// What some legs are on, or are not. All that it says has to hold.
#[derive(Debug, Clone, Default)]
pub struct When {
    /// On ground.
    pub ground: Option<usize>,
    /// On the supply.
    pub supply: Option<usize>,
    /// Not on ground.
    pub not_ground: Option<usize>,
    /// Not on the supply.
    pub not_supply: Option<usize>,
}

/// What a closed shape is filled with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paint {
    /// Nothing: what is behind it shows.
    Empty,
    /// The color of the page.
    Page,
    /// The body of a part.
    Body,
    /// The color of the lines.
    Ink,
    /// The color it shines in.
    Light,
}

/// One thing a symbol is drawn with.
#[derive(Debug, Clone)]
pub enum Stroke {
    /// A line from point to point.
    Line(Vec<At>),
    /// One that means something by being wide, such as a plate.
    Wide(Vec<At>),
    /// The metal of the leg that has the place at this position of
    /// [`Fixed::legs`].
    Lead(usize, Vec<At>),
    /// A closed shape.
    Shape(Vec<At>, Paint),
    /// A rectangle, by two corners.
    Box([At; 2], Paint),
    /// A circle.
    Circle(At, f64, Paint),
    /// An arrow of light, from its tail to its head.
    Ray([At; 2]),
    /// The sign of its positive.
    Plus(At),
    /// A big letter in the middle of it.
    Letter(String, At),
    /// The name of the leg that has a place, inside of it.
    Name(usize, At),
    /// These, which stay upright from this point whichever way the part is.
    Upright(At, Vec<Self>),
    /// These, upside down when the leg of a place is not its own.
    Follows(usize, Vec<Self>),
}

/// What KiCad has for a part.
#[derive(Debug, Clone)]
pub struct Kicad {
    /// The library of its symbol, and what it is called there.
    pub library: String,
    /// See [`Kicad::library`].
    pub name: String,
    /// What is soldered in its place, with its library.
    pub footprint: String,
    /// The pins of the symbol each leg is, in the order of its legs. The pads
    /// of the footprint have the same numbers.
    pub pins: Vec<Vec<String>>,
    /// Whether what goes to the board is on the right of the symbol.
    pub is_backwards: bool,
    /// Whether what stands out of it goes over it when it lies.
    pub is_upright: bool,
    /// How much of a wire each leg has, where the symbol needs it to be clear
    /// of what it is joined to.
    pub lead: i32,
    /// What is written as its value, where that is not [`Symbol::value`].
    pub value: Option<String>,
    /// It is this one only when the first of these legs is joined to nothing,
    /// or to the second.
    pub only_if_spare: Option<[usize; 2]>,
}

/// The file as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Written {
    #[serde(default)]
    value: String,
    lies: Option<Lies>,
    fixed: Option<WrittenFixed>,
    #[serde(default)]
    reads: Vec<Which>,
    kicad: Vec<WrittenKicad>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenFixed {
    legs: Vec<WrittenSlot>,
    #[serde(default)]
    swaps: Vec<WrittenSwap>,
    room: [[f64; 2]; 2],
    label: f64,
    #[serde(default)]
    label_over: bool,
    strokes: Vec<WrittenStroke>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenSlot {
    leg: Which,
    at: [i32; 2],
    faces: Faces,
    #[serde(default)]
    flips_when: Vec<WrittenWhen>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenSwap {
    legs: [Which; 2],
    when: Vec<WrittenWhen>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenWhen {
    ground: Option<Which>,
    supply: Option<Which>,
    not_ground: Option<Which>,
    not_supply: Option<Which>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum WrittenStroke {
    Line(Vec<At>),
    Wide(Vec<At>),
    Lead { of: Which, by: Vec<At> },
    Shape { by: Vec<At>, fill: Paint },
    Box { between: [At; 2], fill: Paint },
    Circle { at: At, radius: f64, fill: Paint },
    Ray([At; 2]),
    Plus(At),
    Letter { is: String, at: At },
    Name { of: Which, at: At },
    Upright { at: At, strokes: Vec<Self> },
    Follows { leg: Which, strokes: Vec<Self> },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenKicad {
    library: String,
    name: String,
    footprint: String,
    /// In order, from 1, where nothing is said.
    #[serde(default)]
    pins: Vec<Vec<String>>,
    #[serde(default)]
    backwards: bool,
    #[serde(default)]
    upright: bool,
    #[serde(default)]
    lead: i32,
    value: Option<String>,
    only_if_spare: Option<[Which; 2]>,
}

/// The most strokes a symbol has, and points one of them goes by.
const STROKES: usize = 200;

/// The strokes of a part of two legs, whose leads are drawn by themselves.
fn loose<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<Stroke>, D::Error> {
    let written = Vec::<WrittenStroke>::deserialize(from)?;
    strokes(written, &|_: &Which| {
        Err("the legs of a part of two are drawn by its `leads`".to_owned())
    })
    .map_err(serde::de::Error::custom)
}

/// What strokes say, where `place` finds the place of a leg.
fn strokes(
    written: Vec<WrittenStroke>,
    place: &dyn Fn(&Which) -> Result<usize, String>,
) -> Result<Vec<Stroke>, String> {
    if written.len() > STROKES {
        return Err(format!("a symbol has up to {STROKES} strokes"));
    }
    let read = |stroke| {
        Ok(match stroke {
            WrittenStroke::Line(by) => Stroke::Line(by),
            WrittenStroke::Wide(by) => Stroke::Wide(by),
            WrittenStroke::Lead { of, by } => Stroke::Lead(place(&of)?, by),
            WrittenStroke::Shape { by, fill } => Stroke::Shape(by, fill),
            WrittenStroke::Box { between, fill } => Stroke::Box(between, fill),
            WrittenStroke::Circle { at, radius, fill } => Stroke::Circle(at, radius, fill),
            WrittenStroke::Ray(ends) => Stroke::Ray(ends),
            WrittenStroke::Plus(at) => Stroke::Plus(at),
            WrittenStroke::Letter { is, at } => Stroke::Letter(is, at),
            WrittenStroke::Name { of, at } => Stroke::Name(place(&of)?, at),
            WrittenStroke::Upright { at, strokes: all } => {
                Stroke::Upright(at, strokes(all, place)?)
            }
            WrittenStroke::Follows { leg, strokes: all } => {
                Stroke::Follows(place(&leg)?, strokes(all, place)?)
            }
        })
    };
    written.into_iter().map(read).collect()
}

impl WrittenWhen {
    fn read(self, legs: &[Leg]) -> Result<When, String> {
        let at = |leg: Option<Which>| leg.map(|leg| leg.among(legs)).transpose();
        let when = When {
            ground: at(self.ground)?,
            supply: at(self.supply)?,
            not_ground: at(self.not_ground)?,
            not_supply: at(self.not_supply)?,
        };
        if when.ground.is_none() && when.supply.is_none() {
            return Err("a `when` says which leg is on `ground` or on the `supply`".into());
        }
        Ok(when)
    }
}

impl WrittenFixed {
    fn read(self, legs: &[Leg]) -> Result<Fixed, String> {
        let whens = |all: Vec<WrittenWhen>| -> Result<Vec<When>, String> {
            all.into_iter().map(|when| when.read(legs)).collect()
        };
        let slot = |slot: WrittenSlot| {
            Ok(Slot {
                leg: slot.leg.among(legs)?,
                at: slot.at,
                faces: slot.faces,
                flips: whens(slot.flips_when)?,
            })
        };
        let slots = self.legs.into_iter().map(slot);
        let slots = slots.collect::<Result<Vec<Slot>, String>>()?;
        let mut there: Vec<usize> = slots.iter().map(|slot| slot.leg).collect();
        there.sort_unstable();
        if !there.iter().copied().eq(0..legs.len()) {
            return Err("each leg has one place in `fixed`".into());
        }
        let swap = |swap: WrittenSwap| {
            let [one, other] = &swap.legs;
            Ok(Swap {
                legs: [one.among(legs)?, other.among(legs)?],
                when: whens(swap.when)?,
            })
        };
        let swaps = self.swaps.into_iter().map(swap);
        let place = |which: &Which| {
            let leg = which.among(legs)?;
            let place = slots.iter().position(|slot| slot.leg == leg);
            place.ok_or_else(|| "a leg has no place".to_owned())
        };
        Ok(Fixed {
            swaps: swaps.collect::<Result<_, String>>()?,
            room: self.room,
            label: self.label,
            is_over: self.label_over,
            strokes: strokes(self.strokes, &place)?,
            legs: slots,
        })
    }
}

impl WrittenKicad {
    fn read(self, legs: &[Leg]) -> Result<Kicad, String> {
        let pins = if self.pins.is_empty() {
            (1..=legs.len()).map(|n| vec![n.to_string()]).collect()
        } else {
            self.pins
        };
        if pins.len() != legs.len() {
            let (told, has) = (pins.len(), legs.len());
            return Err(format!(
                "`pins` of KiCad are of {told} legs, and it has {has}"
            ));
        }
        let spare = |[one, other]: [Which; 2]| Ok([one.among(legs)?, other.among(legs)?]);
        Ok(Kicad {
            library: self.library,
            name: self.name,
            footprint: self.footprint,
            pins,
            is_backwards: self.backwards,
            is_upright: self.upright,
            lead: self.lead,
            value: self.value,
            only_if_spare: self
                .only_if_spare
                .map(spare)
                .transpose()
                .map_err(|wrong: String| wrong)?,
        })
    }
}

impl Symbol {
    /// Reads a `symbol.json`, of a part with these legs. `is_known` is whether
    /// a name between braces is one that its value can be written with.
    pub(crate) fn read(
        text: &str,
        legs: &[Leg],
        is_known: &dyn Fn(&str) -> bool,
    ) -> Result<Self, String> {
        let written: Written = serde_json::from_str(text).map_err(|wrong| wrong.to_string())?;
        for piece in written.value.split('{').skip(1) {
            match piece.split_once('}') {
                Some((name, _)) if is_known(name) => {}
                _ => return Err(format!("`{{{piece}` in its value is not a setting")),
            }
        }
        let is_said = !written.reads.is_empty();
        let form = match (written.lies, written.fixed) {
            (Some(lies), None) if legs.len() == 2 && !is_said => Form::Lies(lies),
            _ if legs.len() == 2 && !is_said => {
                return Err(
                    "a part of two legs `lies` along a line, or is a box by `reads`".into(),
                );
            }
            (None, Some(fixed)) if !is_said => Form::Fixed(fixed.read(legs)?),
            (None, None) => {
                let order = if is_said {
                    let order = written.reads.iter().map(|leg| leg.among(legs));
                    order.collect::<Result<Vec<_>, _>>()?
                } else {
                    (0..legs.len()).collect()
                };
                let mut each = order.clone();
                each.sort_unstable();
                if !each.into_iter().eq(0..legs.len()) {
                    return Err("`reads` has each leg once".into());
                }
                Form::Block(order)
            }
            _ => {
                return Err("only a part of two legs `lies`, and one with `reads` is a box".into());
            }
        };
        let kicad = written.kicad.into_iter().map(|one| one.read(legs));
        let kicad = kicad.collect::<Result<Vec<_>, _>>()?;
        if kicad.last().is_none_or(|last| last.only_if_spare.is_some()) {
            return Err("the last of `kicad` suits always".into());
        }
        Ok(Self {
            value: written.value,
            form,
            kicad,
        })
    }
}

impl When {
    /// Whether it holds, where these tell which legs are on ground and on the
    /// supply.
    pub fn holds(
        &self,
        on_ground: impl Fn(usize) -> bool,
        on_supply: impl Fn(usize) -> bool,
    ) -> bool {
        self.ground.is_none_or(&on_ground)
            && self.supply.is_none_or(&on_supply)
            && !self.not_ground.is_some_and(&on_ground)
            && !self.not_supply.is_some_and(&on_supply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn legs(names: &[&'static str]) -> Vec<Leg> {
        let all = names
            .iter()
            .map(|name| serde_json::json!({ "name": name }).to_string());
        all.map(|text| serde_json::from_str(&text).unwrap())
            .collect()
    }

    const KICAD: &str = r#""kicad": [{"library": "L", "name": "N", "footprint": "F:F"}]"#;

    fn read(text: &str, names: &[&'static str]) -> Result<Symbol, String> {
        let text = format!("{{{text}, {KICAD}}}");
        Symbol::read(&text, &legs(names), &|name| name == "ohms")
    }

    #[test]
    fn a_box_is_read_by_its_legs_in_order_unless_it_tells_another() {
        let form = |text: &str| match read(text, &["A", "B", "C"]).unwrap().form {
            Form::Block(order) => order,
            other => panic!("{other:?}"),
        };
        assert_eq!(form(r#""value": "X""#), [0, 1, 2]);
        assert_eq!(form(r#""reads": ["C", 1, "B"]"#), [2, 0, 1]);
    }

    #[test]
    fn what_is_wrong_with_a_symbol_is_told() {
        let lies = r#""lies": {"leads": [1, 2], "girth": [1, 1], "strokes": [STROKE]}"#;
        let lies = |stroke: &str| lies.replace("STROKE", stroke);
        assert!(read(&lies(r#"{"line": [[0, 0], [1, "1 - ohms"]]}"#), &["", ""]).is_ok());
        for (text, count, told) in [
            (r#""value": "{farads}""#.to_owned(), 3, "farads"),
            (r#""value": "X""#.to_owned(), 2, "`lies`"),
            (lies(""), 3, "only a part of two legs"),
            (lies(r#"{"lead": {"of": 1, "by": []}}"#), 2, "`leads`"),
            (r#""reads": [1, 1, 2]"#.to_owned(), 3, "once"),
            (
                r#""fixed": {"legs": [], "room": [[0, 0], [1, 1]], "label": 1, "strokes": []}"#
                    .to_owned(),
                3,
                "one place",
            ),
        ] {
            let wrong = read(&text, &["", "", ""][..count]).unwrap_err();
            assert!(wrong.contains(told), "{text}: {wrong}");
        }
    }
}
