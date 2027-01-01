//! The two ways a circuit is drawn: with the symbols of this crate, in the
//! room each of them needs, and with those of KiCad, whose pins are where its
//! library puts them.

use protobench_project::Terminal;

use crate::{
    Area, Flag, PinOf, Point, Sign,
    draft::End,
    size::{Spot, point, up},
};

/// Whose symbols a circuit is drawn with.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Look<'a> {
    /// The ones of this crate.
    Own,
    /// The ones of KiCad.
    Kicad {
        /// That of each part of the project.
        parts: &'a [Outline],
        /// That of the board.
        board: &'a Outline,
        /// And what KiCad calls it.
        called: &'a str,
    },
}

/// A way to turn a symbol: so many quarters of a turn to the left, and then,
/// if it is mirrored, its left to its right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Turn {
    pub(crate) quarters: u8,
    pub(crate) is_mirrored: bool,
}

impl Turn {
    /// Left to right.
    pub(crate) const MIRRORED: Self = Self {
        quarters: 0,
        is_mirrored: true,
    };
    /// Upside down, with its left still on the left.
    pub(crate) const FLIPPED: Self = Self {
        quarters: 2,
        is_mirrored: true,
    };

    /// Every way there is, those that are not mirrored first.
    pub(crate) fn all() -> impl Iterator<Item = Self> {
        [false, true].into_iter().flat_map(|is_mirrored| {
            (0..4).map(move |quarters| Self {
                quarters,
                is_mirrored,
            })
        })
    }

    pub(crate) fn spot(self, (mut x, mut y): Spot) -> Spot {
        for _ in 0..self.quarters {
            (x, y) = (y, -x);
        }
        (if self.is_mirrored { -x } else { x }, y)
    }

    fn point(self, Point { mut x, mut y }: Point) -> Point {
        for _ in 0..self.quarters {
            (x, y) = (y, -x);
        }
        Point::new(if self.is_mirrored { -x } else { x }, y)
    }

    pub(crate) fn area(self, area: Area) -> Area {
        Area::between(self.point(area.from), self.point(area.to))
    }
}

/// A pin of a symbol of KiCad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tip {
    /// What it is of ours. The board has some that nothing is joined to.
    pub(crate) of: Option<PinOf>,
    /// Where it is.
    pub(crate) pin: Spot,
    /// Where a wire comes to: there, or at the end of a short one that is
    /// always drawn with it.
    pub(crate) at: Spot,
    /// Which way it faces.
    pub(crate) face: Spot,
}

/// How much room a symbol of KiCad takes, and where its pins are.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Outline {
    pub(crate) tips: Vec<Tip>,
    /// What is drawn, without its pins.
    pub(crate) body: Area,
    /// Whether what goes to the board is on its right, as the library has it.
    pub(crate) is_backwards: bool,
    /// Whether what stands out of it is over it when it lies: the button of a
    /// switch, which nobody presses from below.
    pub(crate) is_upright: bool,
}

/// An area, moved.
pub(crate) fn moved(area: Area, by: Point) -> Area {
    let at = |point: Point| Point::new(point.x + by.x, point.y + by.y);
    Area {
        from: at(area.from),
        to: at(area.to),
    }
}

impl Outline {
    pub(crate) fn turned(&self, turn: Turn) -> Self {
        let tip = |tip: &Tip| Tip {
            of: tip.of,
            pin: turn.spot(tip.pin),
            at: turn.spot(tip.at),
            face: turn.spot(tip.face),
        };
        Self {
            tips: self.tips.iter().map(tip).collect(),
            body: turn.area(self.body),
            ..*self
        }
    }

    fn end(&self, leg: usize) -> Spot {
        let own = self.tips.iter().find(|tip| tip.of == Some(PinOf::Leg(leg)));
        own.map_or((0, 0), |tip| tip.at)
    }

    /// How far one leg of two is from the other.
    pub(crate) fn long(&self) -> i32 {
        let (one, other) = (self.end(0), self.end(1));
        (one.0 - other.0).abs().max((one.1 - other.1).abs())
    }

    /// Where the body of a part of two legs is, with its legs at two points.
    /// Of the two ways it can be, what stands out of it is under it, or on its
    /// left: its name goes on the other side.
    pub(crate) fn between(&self, ends: [Spot; 2]) -> Area {
        let is_lying = ends[0].1 == ends[1].1;
        let far = |[one, other]: [Spot; 2]| (other.0 - one.0, other.1 - one.1);
        let mut best: Option<(f64, Area)> = None;
        for turn in Turn::all() {
            let own = [0, 1].map(|leg| turn.spot(self.end(leg)));
            if far(own) != far(ends) {
                continue;
            }
            let body = moved(turn.area(self.body), point(far([own[0], ends[0]])));
            let start = point(ends[0]);
            let out = match (is_lying, self.is_upright) {
                (true, true) => start.y - body.from.y,
                (true, false) => body.to.y - start.y,
                (false, _) => start.x - body.from.x,
            };
            if best.is_none_or(|(most, _)| out > most + 1e-6) {
                best = Some((out, body));
            }
        }
        best.map_or_else(
            || Area::between(point(ends[0]), point(ends[1])),
            |(_, body)| body,
        )
    }

    /// How far to each side of its line it goes: over and under it when it
    /// lies, and to the left and to the right when it stands.
    pub(crate) fn girth(&self, is_lying: bool) -> (f64, f64) {
        let long = self.long();
        if is_lying {
            let body = self.between([(0, 0), (long, 0)]);
            (-body.from.y, body.to.y)
        } else {
            let body = self.between([(0, 0), (0, long)]);
            (-body.from.x, body.to.x)
        }
    }

    /// Whether what stands out of it goes past its legs, as the arrows of a
    /// light do: a name that goes up or down from there would touch it.
    pub(crate) fn is_past(&self) -> bool {
        let long = self.long();
        let body = self.between([(0, 0), (0, long)]);
        body.from.y < -1e-6 || body.to.y > f64::from(long) + 1e-6
    }

    /// The pin right under one that is at a side of it.
    pub(crate) fn under(&self, tip: &Tip) -> Option<PinOf> {
        let is_under = |own: &&Tip| own.face == tip.face && own.at == (tip.at.0, tip.at.1 + 2);
        let own = self.tips.iter().filter(|_| tip.face.1 == 0).find(is_under);
        own.and_then(|own| own.of)
    }

    /// What of it is taken by its pins: nobody else's wire goes over one.
    pub(crate) fn stems(&self) -> impl Iterator<Item = Area> {
        self.tips.iter().map(|tip| {
            let from = point((tip.at.0 - tip.face.0, tip.at.1 - tip.face.1));
            let to = match tip.face {
                (-1, _) => Point::new(self.body.from.x, from.y),
                (1, _) => Point::new(self.body.to.x, from.y),
                (_, -1) => Point::new(from.x, self.body.from.y),
                _ => Point::new(from.x, self.body.to.y),
            };
            Area::between(from, to)
        })
    }
}

/// How wide a text is in the letters KiCad draws, to a few hundredths each.
pub(crate) fn width(text: &str) -> f64 {
    let wide = |letter: char| match letter {
        'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '\'' | '!' => 0.5,
        'f' | 't' | 'r' | '(' | ')' => 0.62,
        ' ' | 'J' | 'T' | 'v' | 'y' | '_' => 0.76,
        'k' | 's' | 'x' | 'z' | 'L' => 0.81,
        'A' | 'E' | 'F' | 'V' | 'Y' => 0.87,
        'M' | 'W' => 1.14,
        '+' | '-' => 1.24,
        'm' => 1.33,
        letter if letter.is_ascii_lowercase() => 0.9,
        letter if letter.is_ascii_uppercase() => 1.02,
        _ => 0.95,
    };
    text.chars().map(wide).sum()
}

/// How far a sign goes, out of the pin it is at. KiCad has one at the end of a
/// pin turned the way the pin faces.
pub(crate) fn beside(sign: Option<Sign>, name: &str) -> f64 {
    match sign {
        Some(Sign::Ground) => 2.0,
        Some(Sign::Supply) => 5.4,
        Some(Sign::Name) => width(name) + 0.6,
        Some(Sign::Open) => 0.5,
        None => 0.0,
    }
}

/// The same, over or under a pin that faces there.
pub(crate) fn beyond(sign: Option<Sign>, name: &str) -> i32 {
    match sign {
        Some(Sign::Ground) => 2,
        Some(Sign::Supply) => 4,
        Some(Sign::Name) => up(width(name) + 0.6),
        Some(Sign::Open) | None => 1,
    }
}

/// How far from the pin it is of a sign goes, when what is right under it is a
/// name: past the name, that it would touch.
pub(crate) fn stub(sign: Option<Sign>, under: Option<Sign>, name: &str) -> i32 {
    match (sign, under) {
        (Some(Sign::Ground | Sign::Supply), Some(Sign::Name)) => up(width(name) + 0.6),
        _ => 0,
    }
}

/// How far to each side of a pin that faces up or down its sign goes.
pub(crate) fn half(end: End) -> f64 {
    match end.sign {
        Some(Sign::Supply) => 1.6,
        Some(Sign::Name) => 1.4,
        _ => 1.0,
    }
}

/// From a pin to the middle of the name of the supply, out of it.
pub(crate) fn supply_name(face: Spot) -> f64 {
    if face.0 == 0 { 2.9 } else { 3.8 }
}

/// A sign at the end of a pin, with the room it takes: how it is drawn is up
/// to KiCad.
pub(crate) fn flag(sign: Sign, net: usize, name: &str, at: Spot, face: Spot) -> Flag {
    let start = point(at);
    let is_lying = face.0 != 0;
    // How far out it goes, and how far to each side: over and under it, or on
    // its left and on its right.
    let (long, [one, other]) = match sign {
        Sign::Ground => (2.0, [1.0, 1.0]),
        Sign::Supply if is_lying => (5.4, [1.0, 1.0]),
        Sign::Supply => (3.5, [1.5, 1.5]),
        Sign::Name => (width(name) + 0.6, [1.4, 0.1]),
        Sign::Open => (0.5, [0.5, 0.5]),
    };
    let out = [face.0, face.1].map(|way| f64::from(way) * long);
    let sides = if is_lying {
        [(0.0, -one), (out[0], other)]
    } else {
        [(-one, 0.0), (other, out[1])]
    };
    let [from, to] = sides.map(|(x, y)| Point::new(start.x + x, start.y + y));
    let area = Area::between(from, to);
    Flag {
        net,
        sign,
        at: start,
        area,
        strokes: Vec::new(),
        texts: Vec::new(),
    }
}

/// Which way the pin a sign is at faces.
pub(crate) fn face(flag: &Flag) -> Spot {
    let out = |from: f64, at: f64, to: f64| (to - at) - (at - from);
    let across = out(flag.area.from.x, flag.at.x, flag.area.to.x);
    let down = out(flag.area.from.y, flag.at.y, flag.area.to.y);
    let way = |out: f64| if out > 0.0 { 1 } else { -1 };
    if across.abs() > down.abs() {
        (way(across), 0)
    } else {
        (0, way(down))
    }
}

/// What the board is called.
pub(crate) const BOARD: &str = "A1";

/// Whether a pin of the board is `GND` or `5V` once more: KiCad has all of
/// them, and a project one of each.
pub(crate) fn is_again(terminal: Terminal) -> bool {
    matches!(terminal, Terminal::GroundAlso(_) | Terminal::FiveAlso(_))
}
