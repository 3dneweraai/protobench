//! What a part looks like on the bench, as its `drawing.json` tells it.
//!
//! Lengths are in millimeters. A point is said from the middle of the part: so
//! much to its right, which is from its first leg to its last, so much up from
//! where its legs go in, and so much to its front. A number may be a formula of
//! the settings, as in the rest of a part.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
};

use serde::{Deserialize, Deserializer, de::Error as _};

use crate::Formula;

/// A point: to the right, up, and to the front.
pub type At = [Formula; 3];

/// A color, as its red, green and blue: `1c58a8`.
pub type Rgb = [u8; 3];

/// A part on the bench.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drawing {
    /// The settings its shapes go by: with one of them at another, it is
    /// drawn again.
    #[serde(skip)]
    pub follows: Vec<String>,
    /// The legs its right goes from and to, counted from 1. Left out, the
    /// first and the last.
    pub along: Option<[usize; 2]>,
    /// The legs its middle is halfway between. Left out, those of `along`.
    pub middle: Option<[usize; 2]>,
    /// Whether it leans when one of its legs is higher than the other, as what
    /// hangs from its leads does.
    #[serde(default)]
    pub tilts: bool,
    /// Whether its two legs are across from each other, on a part that has
    /// four: when they are apart both ways it stands straight, and the other
    /// two are its legs 3 and 4.
    #[serde(default)]
    pub corners: bool,
    /// The cable it is at the end of, when it stands beside the breadboard.
    pub cable: Option<Cable>,
    /// The room it takes, which is where it is pointed at.
    pub body: Room,
    /// How far up from its legs current is seen to go through it.
    #[serde(default = "low")]
    pub current: f64,
    /// What its shapes are painted with, by name.
    pub paints: BTreeMap<String, Paint>,
    /// What is printed on it, by name.
    #[serde(default)]
    pub labels: BTreeMap<String, Label>,
    /// What it is made of.
    pub shapes: Vec<Shape>,
    /// What it is from straight above, on the pages of the assembly guide.
    #[serde(default)]
    pub above: Above,
}

fn low() -> f64 {
    1.6
}

/// The cable of what stands beside the breadboard.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cable {
    /// The color of each thread, in the order of the legs.
    #[serde(deserialize_with = "colors")]
    pub colors: Vec<Rgb>,
    /// How far behind the middle of the part it ends.
    pub reach: f64,
    /// Where in it current turns back, if not in the middle of it: what has
    /// something to read is not crossed.
    pub turns_back: Option<[f64; 3]>,
    /// Half the room it takes on the desk with what turns on it: across, and
    /// along. Between them, how tall that is.
    pub room: [f64; 3],
}

/// A box around a part.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    /// Where its middle is, on the ground.
    #[serde(default)]
    pub at: At,
    /// Half of it, across and along.
    pub half: [Formula; 2],
    /// From how high to how high.
    pub tall: [Formula; 2],
}

/// What a surface is like.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paint {
    /// Its color.
    pub color: Color,
    /// From 0, a mirror, to 1, chalk.
    pub rough: f64,
    /// Whether it is bare metal.
    #[serde(default)]
    pub metal: bool,
    /// Which of the lamps beside it in the same list of shapes shine through
    /// it: the first, counted from 0, and how many.
    pub lamps: Option<[u8; 2]>,
    /// The light it shines by, of those the code of the part shows.
    pub shine: Option<ByLight>,
}

/// A light, of those the code of a part shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ByLight {
    /// Which, counted from 0. What is drawn at more than one place shines by
    /// it at the first, and by the one after at each that follows.
    pub light: usize,
}

/// A color, or how it comes from a setting.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "WrittenColor")]
pub enum Color {
    /// Always the same.
    Is(Rgb),
    /// By what a setting that is a choice is at.
    By {
        /// The setting.
        by: String,
        /// The color for each thing it can be.
        is: BTreeMap<String, Rgb>,
    },
    /// That of a band of the code of colors that resistors are read by.
    Band {
        /// Which: the first digit is 0, the second 1, and how many zeros 2.
        band: u8,
        /// The setting that is read.
        of: String,
    },
}

/// The same with its colors as they are written, so that what is wrong with
/// one of them is told.
#[derive(Deserialize)]
#[serde(untagged)]
enum WrittenColor {
    Is(String),
    By {
        by: String,
        is: BTreeMap<String, String>,
    },
    Band {
        band: u8,
        of: String,
    },
}

impl TryFrom<WrittenColor> for Color {
    type Error = String;

    fn try_from(written: WrittenColor) -> Result<Self, String> {
        Ok(match written {
            WrittenColor::Is(text) => Self::Is(hex(&text)?),
            WrittenColor::By { by, is } => {
                let is = is.into_iter().map(|(name, text)| Ok((name, hex(&text)?)));
                Self::By {
                    by,
                    is: is.collect::<Result<_, String>>()?,
                }
            }
            WrittenColor::Band { band, of } => Self::Band { band, of },
        })
    }
}

/// The light of a lamp: one of the colors LEDs come in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Light {
    /// Always the same.
    Is(Shine),
    /// What a setting that is a choice is at.
    By {
        /// The setting.
        by: String,
    },
}

/// A color an LED shines in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shine {
    /// Red.
    Red,
    /// Yellow.
    Yellow,
    /// Green.
    Green,
    /// Blue.
    Blue,
    /// White.
    White,
}

/// A point a tube goes by.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Point {
    /// From the middle.
    At(At),
    /// From a leg.
    Leg(FromLeg),
}

/// A point said from where a leg goes in.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FromLeg {
    /// The leg, counted from 1.
    pub leg: usize,
    /// From there: to the right, up, and to the front.
    pub by: At,
    /// Whether up is from the middle of the part, and not from the leg, for a
    /// lead that comes to the level of its body.
    #[serde(default)]
    pub level: bool,
}

/// Which way the line goes that something turned on a lathe is around.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Toward {
    /// Up.
    #[default]
    Up,
    /// To the right of the part, along it.
    Right,
    /// To its front.
    Front,
}

/// What a display shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Glass {
    /// Lines of characters, dark over a light: as many as its code shows.
    Characters,
    /// Dots that shine: as many as its code shows.
    Dots,
}

/// Something a part is made of.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Shape {
    /// A box.
    Block {
        /// Its middle.
        at: At,
        /// Half of it.
        half: At,
        /// How much is cut from its edges.
        #[serde(default)]
        bevel: f64,
        /// How it is turned, in degrees: around the vertical, and then around
        /// its own right.
        #[serde(default)]
        turned: [f64; 2],
        /// What it is painted with.
        paint: String,
    },
    /// A cylinder that stands.
    Post {
        /// The middle of its foot.
        at: At,
        /// How far from its middle to its side.
        radius: Formula,
        /// How tall it is.
        height: Formula,
        /// How much is cut from its top edge.
        #[serde(default)]
        bevel: f64,
        /// What it is painted with.
        paint: String,
    },
    /// A shape turned on a lathe.
    Lathe {
        /// Where its line starts.
        at: At,
        /// Which way the line goes.
        #[serde(default)]
        toward: Toward,
        /// How far along the line, and how far from it there.
        profile: Vec<[Formula; 2]>,
        /// How many sides it has.
        sides: u16,
        /// What it is painted with.
        paint: String,
    },
    /// A solid that stands on an outline.
    Prism {
        /// Its outline, to the right and to the front, clockwise from above.
        /// It bulges everywhere.
        outline: Vec<[f64; 2]>,
        /// From how high to how high.
        tall: [f64; 2],
        /// How much is cut from its top edge.
        #[serde(default)]
        bevel: f64,
        /// What it is painted with.
        paint: String,
    },
    /// A wire.
    Tube {
        /// The points it goes by.
        path: Vec<Point>,
        /// How far from its middle to its side.
        radius: f64,
        /// How many sides it has.
        #[serde(default = "round")]
        sides: u16,
        /// What it is painted with.
        paint: String,
    },
    /// Its legs, straight, up to this high over where they go in.
    Pins(f64),
    /// Something printed.
    Label {
        /// Its top left corner.
        at: At,
        /// How wide it is, and how tall.
        size: [f64; 2],
        /// Whether it is on the front of the part, and not on its top.
        #[serde(default)]
        stands: bool,
        /// What is printed, of `labels`.
        print: String,
        /// How much of the edge of that is left out.
        #[serde(default)]
        inset: f64,
        /// From 0, a mirror, to 1, chalk.
        rough: f64,
    },
    /// The glass of a display, face up.
    Screen {
        /// Its middle.
        at: At,
        /// Half of it, across and along.
        half: [f64; 2],
        /// What it shows.
        shows: Glass,
        /// What it is painted with.
        paint: String,
    },
    /// What gives light to what is around. In the order of the branches that
    /// light them.
    Lamp {
        /// Where the light comes from.
        at: At,
        /// Its color, when it is one.
        light: Option<Light>,
        /// The lights it is all of, of those the code of the part shows: the
        /// first, counted from 0, and how many. At each place that follows it
        /// is of the ones after.
        of: Option<[usize; 2]>,
        /// How strong it is beside that of an LED.
        #[serde(default = "whole")]
        times: f64,
        /// How far it reaches.
        reach: f64,
    },
    /// What turns around the vertical at a point, which its shapes are said
    /// from.
    Turns {
        /// The point.
        at: At,
        /// How far it is, in degrees and seen from below: by what the part
        /// is set to, and by its `angle`, which is how far it turned.
        #[serde(default = "with_the_hands")]
        by: Formula,
        /// What turns.
        shapes: Vec<Shape>,
    },
    /// What goes down when it is pressed.
    Pressed {
        /// Where its shapes are said from.
        #[serde(default)]
        at: At,
        /// Half the room of it, across and along, and between them how tall
        /// it is, where a part has more than one to press.
        key: Option<[f64; 3]>,
        /// What goes down.
        shapes: Vec<Shape>,
    },
    /// The same shapes at more than one place.
    Each {
        /// The places, which the shapes are said from.
        at: Vec<At>,
        /// The shapes.
        shapes: Vec<Shape>,
    },
    /// The same shapes at more than one leg.
    Legs {
        /// The legs, counted from 1.
        of: Vec<usize>,
        /// The shapes, said from where each goes in.
        shapes: Vec<Shape>,
    },
    /// Shapes that do not turn with the part: they look the way the desk does.
    Still {
        /// Where they are said from.
        at: At,
        /// The shapes.
        shapes: Vec<Shape>,
    },
}

/// A part from straight above, as it is printed. A point is said from the
/// middle of its legs: to the right, and down the page.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Above {
    /// Whether it lies along its two legs, and turns with them: the first is
    /// on the left.
    pub lies: bool,
    /// How far it goes past its legs.
    pub reach: f64,
    /// How far from its middle its + is written, if that is not just past its
    /// leg.
    pub plus: Option<f64>,
    /// The case it is, which is also how it is drawn when it lies on the desk.
    pub case: Case,
    /// What is drawn of it. Where there is nothing, or `over`, its case is.
    pub marks: Vec<Drawn>,
    /// Whether the marks go over its case.
    pub over: bool,
    /// What is drawn of it when it lies on the desk, over its name.
    pub on_desk: Option<OnDesk>,
}

impl Default for Above {
    fn default() -> Self {
        Self {
            lies: false,
            reach: 2.0,
            plus: None,
            case: Case::default(),
            marks: Vec::new(),
            over: false,
            on_desk: None,
        }
    }
}

/// A case with something written on it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Case {
    /// Its color.
    #[serde(deserialize_with = "color")]
    pub fill: Rgb,
    /// That of what is written on it.
    #[serde(deserialize_with = "color")]
    pub ink: Rgb,
    /// What is written on it.
    pub name: String,
    /// How far around its legs it goes.
    pub grown: f64,
    /// Whether it has a notch on the side of its first leg, as a chip.
    pub notch: bool,
}

impl Default for Case {
    fn default() -> Self {
        Self {
            fill: [0xe9, 0xe7, 0xe1],
            ink: [0x1d, 0x1d, 0x1f],
            name: String::new(),
            grown: 2.2,
            notch: false,
        }
    }
}

/// What is drawn of a part that lies on the desk.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnDesk {
    /// How far over the bottom of its case.
    pub up: f64,
    /// What is drawn there.
    pub marks: Vec<Drawn>,
}

/// Something drawn of a part from above.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Drawn {
    /// A box.
    Box {
        /// Its top left corner.
        from: [f64; 2],
        /// Its bottom right corner.
        to: [f64; 2],
        /// How round its corners are.
        #[serde(default)]
        round: f64,
        /// Its color.
        fill: Color,
        /// That of its line, if it has one.
        #[serde(default, deserialize_with = "maybe_color")]
        edge: Option<Rgb>,
    },
    /// A box around its legs.
    Around {
        /// How far past them.
        by: f64,
        /// How round its corners are.
        #[serde(default)]
        round: f64,
        /// Its color.
        fill: Color,
        /// That of its line, if it has one.
        #[serde(default, deserialize_with = "maybe_color")]
        edge: Option<Rgb>,
    },
    /// A disc.
    Disc {
        /// Its middle.
        #[serde(default)]
        at: [f64; 2],
        /// How far from its middle to its side.
        radius: f64,
        /// Its color.
        fill: Color,
        /// That of its line, if it has one.
        #[serde(default, deserialize_with = "maybe_color")]
        edge: Option<Rgb>,
    },
    /// A line.
    Line {
        /// The points it goes by.
        path: Vec<[f64; 2]>,
        /// How wide it is.
        width: f64,
        /// Its color.
        #[serde(deserialize_with = "color")]
        ink: Rgb,
    },
    /// Words, around the middle.
    Words {
        /// The words.
        text: String,
        /// How large they are.
        size: f64,
        /// Their color.
        #[serde(deserialize_with = "color")]
        ink: Rgb,
    },
}

fn round() -> u16 {
    10
}

fn whole() -> f64 {
    1.0
}

/// Something printed, seen from the front.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Label {
    /// How wide it is, and how tall.
    pub size: [f64; 2],
    /// What it is printed on.
    #[serde(deserialize_with = "color")]
    pub ground: Rgb,
    /// What is on it, the last over the others. A point is said from its top
    /// left corner: to the right, and down.
    #[serde(default)]
    pub marks: Vec<Mark>,
}

/// Something on a label.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Mark {
    /// Words, around a point.
    Text {
        /// The words.
        text: String,
        /// Their middle.
        at: [f64; 2],
        /// How tall a capital is.
        tall: f64,
        /// Its color.
        #[serde(deserialize_with = "color")]
        color: Rgb,
    },
    /// A disc.
    Disc {
        /// Its middle.
        at: [f64; 2],
        /// How far from its middle to its side.
        radius: f64,
        /// Its color.
        #[serde(deserialize_with = "color")]
        color: Rgb,
    },
    /// The outline of a box.
    Frame {
        /// Its middle.
        at: [f64; 2],
        /// Half of it.
        half: [f64; 2],
        /// How wide its line is.
        width: f64,
        /// Its color.
        #[serde(deserialize_with = "color")]
        color: Rgb,
    },
}

fn hex(text: &str) -> Result<Rgb, String> {
    let is_hex = text.len() == 6 && text.bytes().all(|b| b.is_ascii_hexdigit());
    let number = u32::from_str_radix(text, 16).ok().filter(|_| is_hex);
    let [_, red, green, blue] = number
        .ok_or_else(|| format!("a color is written as in `1c58a8`, not `{text}`"))?
        .to_be_bytes();
    Ok([red, green, blue])
}

fn color<'de, D: Deserializer<'de>>(from: D) -> Result<Rgb, D::Error> {
    hex(&String::deserialize(from)?).map_err(D::Error::custom)
}

pub(crate) fn maybe_color<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Rgb>, D::Error> {
    color(from).map(Some)
}

fn colors<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Rgb>, D::Error> {
    let all = Vec::<String>::deserialize(from)?;
    let all = all.iter().map(|text| hex(text));
    all.collect::<Result<_, _>>().map_err(D::Error::custom)
}

/// As the hands of a clock do, by how far the part turned.
fn with_the_hands() -> Formula {
    Formula::read("-angle").expect("it is one")
}

/// The most corners a part has, the shapes of all it repeats among them, so
/// that a table full of parts is still drawn at once.
const CORNERS: usize = 40_000;
/// The most sides something round has.
const SIDES: u16 = 64;
/// The most lamps that shine through one surface, displays, and keys: what the
/// bench can tell apart.
const LAMPS: u8 = 16;
/// The largest label, in millimeters, and the most room all of a part take.
const LABEL: f64 = 40.0;
const LABELS: f64 = 1_200.0;

/// The most marks a part has from above, and points a line of it goes by.
const MARKS: usize = 100;

/// What is known of a part when its drawing is read.
pub(crate) struct Known<'a> {
    pub(crate) legs: usize,
    pub(crate) is_apart: bool,
    /// How many lights its code shows.
    pub(crate) lights: usize,
    /// Whether a setting that is a number has this name.
    pub(crate) is_number: &'a dyn Fn(&str) -> bool,
    /// What a setting that is a choice can be.
    pub(crate) choice: &'a dyn Fn(&str) -> Option<Vec<String>>,
    /// The settings its shapes were found to go by.
    pub(crate) seen: RefCell<BTreeSet<String>>,
}

impl Drawing {
    /// How far what turns on it is, where something does.
    pub fn turns(&self) -> Option<&Formula> {
        fn first(shapes: &[Shape]) -> Option<&Formula> {
            shapes.iter().find_map(|shape| match shape {
                Shape::Turns { by, .. } => Some(by),
                Shape::Pressed { shapes, .. }
                | Shape::Still { shapes, .. }
                | Shape::Each { shapes, .. }
                | Shape::Legs { shapes, .. } => first(shapes),
                _ => None,
            })
        }
        first(&self.shapes)
    }

    /// Reads a `drawing.json`.
    pub(crate) fn read(text: &str, known: &Known) -> Result<Self, String> {
        let mut drawing: Self = serde_json::from_str(text).map_err(|wrong| wrong.to_string())?;
        let legs = [drawing.along, drawing.middle].into_iter().flatten();
        for leg in legs.flatten() {
            known.leg(leg, known.legs)?;
        }
        if drawing.corners && known.legs != 2 {
            return Err("only a part of two legs has `corners`".into());
        }
        match &drawing.cable {
            Some(cable) if known.is_apart => {
                if cable.colors.len() != known.legs {
                    return Err("a cable has a color for each leg".into());
                }
            }
            None if !known.is_apart => {}
            _ => return Err("what stands apart has a `cable`, and nothing else has one".into()),
        }
        let Room { at, half, tall } = &drawing.body;
        known.numbers(at.iter().chain(half).chain(tall))?;
        for paint in drawing.paints.values() {
            known.color(&paint.color)?;
            if paint
                .lamps
                .is_some_and(|[_, many]| !(1..=LAMPS).contains(&many))
            {
                return Err(format!("1 to {LAMPS} lamps shine through a surface"));
            }
        }
        let above = &drawing.above;
        if above.lies && known.legs != 2 {
            return Err("only a part of two legs `lies` along them".into());
        }
        let on_desk = above.on_desk.iter().flat_map(|desk| &desk.marks);
        let marks: Vec<_> = above.marks.iter().chain(on_desk).collect();
        if marks.len() > MARKS {
            return Err(format!("`above` has up to {MARKS} marks"));
        }
        for mark in marks {
            match mark {
                Drawn::Box { fill, .. } | Drawn::Around { fill, .. } | Drawn::Disc { fill, .. } => {
                    known.color(fill)?;
                }
                Drawn::Line { path, .. } if !(2..=MARKS).contains(&path.len()) => {
                    return Err(format!("a line goes by 2 to {MARKS} points"));
                }
                Drawn::Line { .. } | Drawn::Words { .. } => {}
            }
        }
        let mut room = 0.0;
        for label in drawing.labels.values() {
            let [wide, tall] = label.size;
            if !(0.5..=LABEL).contains(&wide) || !(0.5..=LABEL).contains(&tall) {
                return Err(format!("a label is up to {LABEL} mm wide and tall"));
            }
            room += wide * tall;
        }
        if room > LABELS {
            return Err(format!("its labels take {room:.0} mm², over {LABELS}"));
        }
        let corners = drawing.corners_of(&drawing.shapes, known, 1)?;
        if corners > CORNERS {
            return Err(format!("it has {corners} corners, over {CORNERS}"));
        }
        drawing.follows = known.seen.take().into_iter().collect();
        Ok(drawing)
    }

    /// How many corners shapes have, once each of them is found to be right.
    /// They are drawn at so many places.
    fn corners_of(&self, shapes: &[Shape], known: &Known, places: usize) -> Result<usize, String> {
        let lamps = shapes.iter().filter(|s| matches!(s, Shape::Lamp { .. }));
        let lamps = lamps.count();
        let painted = |name: &str| -> Result<(), String> {
            let paint = self.paints.get(name);
            let paint = paint.ok_or_else(|| format!("no paint is called `{name}`"))?;
            if paint.lamps.is_some() && paint.shine.is_some() {
                return Err(format!(
                    "`{name}` shines by `lamps` or by a `shine`, one of the two"
                ));
            }
            if let Some(ByLight { light }) = paint.shine {
                known.light(light, places)?;
            }
            let through = paint.lamps.map_or(0, |[first, many]| first + many);
            if usize::from(through) > lamps {
                return Err(format!("`{name}` shines by lamps that are not beside it"));
            }
            Ok(())
        };
        let round = |sides: u16| -> Result<usize, String> {
            if (3..=SIDES).contains(&sides) {
                Ok(usize::from(sides) + 1)
            } else {
                Err(format!("what is round has 3 to {SIDES} sides"))
            }
        };
        // Four legs, of a part that is drawn with two.
        let legs = if self.corners { 4 } else { known.legs };
        let mut all = 0_usize;
        for shape in shapes {
            let corners = match shape {
                Shape::Block {
                    at, half, paint, ..
                } => {
                    known.numbers(at.iter().chain(half))?;
                    painted(paint)?;
                    96
                }
                Shape::Post {
                    at,
                    radius,
                    height,
                    paint,
                    ..
                } => {
                    known.numbers(at.iter().chain([radius, height]))?;
                    painted(paint)?;
                    232
                }
                Shape::Lathe {
                    at,
                    profile,
                    sides,
                    paint,
                    ..
                } => {
                    known.numbers(at.iter().chain(profile.iter().flatten()))?;
                    painted(paint)?;
                    if profile.len() < 2 {
                        return Err("a `profile` has two points at least".into());
                    }
                    round(*sides)? * 2 * (profile.len() - 1)
                }
                Shape::Prism { outline, paint, .. } => {
                    painted(paint)?;
                    if outline.len() < 3 {
                        return Err("an `outline` has three points at least".into());
                    }
                    outline.len() * 10
                }
                Shape::Tube {
                    path, sides, paint, ..
                } => {
                    painted(paint)?;
                    for point in path {
                        match point {
                            Point::At(at) => known.numbers(at)?,
                            Point::Leg(from) => {
                                known.leg(from.leg, known.legs)?;
                                known.numbers(&from.by)?;
                            }
                        }
                    }
                    if path.len() < 2 {
                        return Err("a `path` has two points at least".into());
                    }
                    round(*sides)? * path.len()
                }
                Shape::Pins(_) => known.legs * 22,
                Shape::Label { at, print, .. } => {
                    known.numbers(at)?;
                    if !self.labels.contains_key(print) {
                        return Err(format!("no label is called `{print}`"));
                    }
                    4
                }
                Shape::Screen { at, paint, .. } => {
                    known.numbers(at)?;
                    painted(paint)?;
                    4
                }
                Shape::Lamp { at, light, of, .. } => {
                    known.numbers(at)?;
                    match (light, of) {
                        (Some(Light::By { by }), None) => {
                            (known.choice)(by).ok_or_else(|| format!("no choice is `{by}`"))?;
                        }
                        (Some(Light::Is(_)), None) => {}
                        (None, Some([first, many])) if *many > 0 => {
                            known.light(*first, many.saturating_mul(places))?;
                        }
                        _ => {
                            let one = "a lamp is a `light`, or is `of` one or more of its lights";
                            return Err(one.into());
                        }
                    }
                    0
                }
                Shape::Turns { at, by, shapes } => {
                    known.numbers(at)?;
                    let is_known = |name: &&str| *name == "angle" || (known.is_number)(name);
                    if let Some(name) = by.names().find(|name| !is_known(name)) {
                        return Err(format!(
                            "it turns `by` its settings and `angle`, not `{name}`"
                        ));
                    }
                    self.corners_of(shapes, known, places)?
                }
                Shape::Pressed { at, shapes, .. } | Shape::Still { at, shapes } => {
                    known.numbers(at)?;
                    self.corners_of(shapes, known, places)?
                }
                Shape::Each { at, shapes } => {
                    known.numbers(at.iter().flatten())?;
                    let places = places.saturating_mul(at.len());
                    self.corners_of(shapes, known, places)?
                        .saturating_mul(at.len())
                }
                Shape::Legs { of, shapes } => {
                    for leg in of {
                        known.leg(*leg, legs)?;
                    }
                    let places = places.saturating_mul(of.len());
                    self.corners_of(shapes, known, places)?
                        .saturating_mul(of.len())
                }
            };
            all = all.saturating_add(corners);
        }
        Ok(all)
    }
}

impl Known<'_> {
    /// Whether it has this light, and as many after it as there are places.
    fn light(&self, first: usize, places: usize) -> Result<(), String> {
        let last = first.saturating_add(places);
        if last <= self.lights {
            Ok(())
        } else {
            Err(format!(
                "it is drawn with {last} lights, and its code shows {}",
                self.lights
            ))
        }
    }

    fn leg(&self, leg: usize, last: usize) -> Result<(), String> {
        if (1..=last).contains(&leg) {
            Ok(())
        } else {
            Err(format!("there is no leg {leg}: it has {}", self.legs))
        }
    }

    fn color(&self, color: &Color) -> Result<(), String> {
        match color {
            Color::Is(_) => {}
            Color::By { by, is } => {
                let all = (self.choice)(by).ok_or_else(|| format!("no choice is `{by}`"))?;
                if let Some(missing) = all.iter().find(|one| !is.contains_key(*one)) {
                    return Err(format!("there is no color for `{by}` at `{missing}`"));
                }
            }
            Color::Band { band, of } => {
                if *band > 2 || !(self.is_number)(of) {
                    return Err(format!("there is no band {band} of `{of}`"));
                }
            }
        }
        Ok(())
    }

    fn numbers<'f>(&self, all: impl IntoIterator<Item = &'f Formula>) -> Result<(), String> {
        for formula in all {
            let mut seen = self.seen.borrow_mut();
            seen.extend(formula.names().map(str::to_owned));
            drop(seen);
            if let Some(name) = formula.names().find(|name| !(self.is_number)(name)) {
                return Err(format!("no setting that is a number is `{name}`"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{
        "body": {"half": [1, 1], "tall": [0, "size"]},
        "paints": {
            "red": {"color": "ff0000", "rough": 0.5},
            "glow": {"color": "eeeeee", "rough": 0.5, "shine": {"light": 1}},
            "lit": {"color": {"by": "color", "is": {"red": "ff0000"}}, "rough": 0.5, "lamps": [0, 1]}
        },
        "labels": {"name": {"size": [4, 2], "ground": "102030"}},
        "shapes": [
            {"pins": 1},
            {"each": {"at": [[0, 0, 0], [1, 0, 0]], "shapes": [
                {"lamp": {"at": [0, 1, 0], "light": {"by": "color"}, "reach": 8}},
                {"post": {"at": [0, 1, 0], "radius": 1, "height": 1, "paint": "glow"}},
                {"block": {"at": [0, 0, 0], "half": [1, 1, 1], "paint": "lit"}}
            ]}},
            {"lamp": {"at": [0, 1, 0], "of": [0, 3], "reach": 9}},
            {"label": {"at": [0, 0, 0], "size": [4, 2], "print": "name", "rough": 0.5}}
        ]
    }"#;

    fn read(text: &str) -> Result<Drawing, String> {
        let choice = |name: &str| (name == "color").then(|| vec!["red".to_owned()]);
        let known = Known {
            legs: 2,
            is_apart: false,
            lights: 3,
            is_number: &|name| name == "size",
            choice: &choice,
            seen: RefCell::default(),
        };
        Drawing::read(text, &known)
    }

    #[test]
    fn a_drawing_is_read_with_its_colors() {
        let drawing = read(GOOD).unwrap();
        assert_eq!(drawing.labels["name"].ground, [0x10, 0x20, 0x30]);
        assert_eq!(drawing.paints["red"].color, Color::Is([0xff, 0, 0]));
        assert_eq!(drawing.shapes.len(), 4);
    }

    #[test]
    fn what_is_wrong_with_a_drawing_is_told() {
        for (was, is, told) in [
            ("ff0000", "ff00", "1c58a8"),
            ("\"size\"", "\"sise\"", "sise"),
            (r#""paint": "lit""#, r#""paint": "let""#, "let"),
            (r#""lamps": [0, 1]"#, r#""lamps": [0, 2]"#, "not beside it"),
            (
                r#"{"light": 1}"#,
                r#"{"light": 2}"#,
                "with 4 lights, and its code shows 3",
            ),
            (r#""of": [0, 3]"#, r#""of": [1, 3]"#, "with 4 lights"),
            (r#""of": [0, 3]"#, r#""of": [0, 0]"#, "one or more"),
            (r#""of": [0, 3], "#, "", "a lamp is a `light`"),
            (
                r#""shine": {"light": 1}"#,
                r#""shine": {"light": 0}, "lamps": [0, 1]"#,
                "one of the two",
            ),
            (r#""print": "name""#, r#""print": "mane""#, "mane"),
            (r#"{"by": "color"}"#, r#"{"by": "colour"}"#, "colour"),
            (r#""is": {"red""#, r#""is": {"blue""#, "`red`"),
            (r#""body""#, r#""along": [1, 3], "body""#, "no leg 3"),
            (r#""size": [4, 2], "g"#, r#""size": [400, 2], "g"#, "40 mm"),
            (r#"{"pins": 1}"#, r#"{"pin": 1}"#, "pin"),
        ] {
            assert!(GOOD.contains(was), "{was}");
            let wrong = read(&GOOD.replacen(was, is, 1)).unwrap_err();
            assert!(wrong.contains(told), "{told}: {wrong}");
        }
    }

    #[test]
    fn one_that_would_fill_the_bench_is_not_taken() {
        let places = vec!["[0, 0, 0]"; 200].join(",");
        let deep = format!(
            r#"{{"each": {{"at": [{places}], "shapes": [{{"each": {{"at": [{places}], "shapes":
            [{{"block": {{"at": [0, 0, 0], "half": [1, 1, 1], "paint": "red"}}}}]}}}}]}}}}"#
        );
        let wrong = read(&GOOD.replacen(r#"{"pins": 1}"#, &deep, 1)).unwrap_err();
        assert!(wrong.contains("corners"), "{wrong}");
    }
}
