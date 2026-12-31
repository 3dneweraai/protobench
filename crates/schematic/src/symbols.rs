//! How each part looks: the symbols of the IEC, which are the ones of the
//! Brazilian standard too.

use protobench_library::{
    Setting,
    symbol::{At, Fixed, Form, Lies, Paint, Stroke as Drawn, When},
};
use protobench_project::Kind;

use crate::{
    Anchor, Area, Fill, Flag, PEN, Point, Shape, Sign, Stroke, Text, Tone,
    cluster::Reach,
    draft::End,
    size::{PIN, Spot, point, width},
};

/// How wide a line that means something by being wide is, such as the plates
/// of a capacitor.
const WIDE: f64 = 0.24;

/// A pen, over a paper of its own: turned and moved, it draws the same symbol
/// lying or standing.
#[derive(Debug)]
pub(crate) struct Pen {
    at: Point,
    along: (f64, f64),
    across: (f64, f64),
    pub(crate) strokes: Vec<Stroke>,
}

impl Pen {
    /// One that draws where it is told.
    pub(crate) fn plain() -> Self {
        Self::new(Point::default(), (1.0, 0.0), (0.0, 1.0))
    }

    /// One that starts at a point. `along` is where its first number goes, and
    /// `across` its second.
    pub(crate) fn new(at: Point, along: (f64, f64), across: (f64, f64)) -> Self {
        Self {
            at,
            along,
            across,
            strokes: Vec::new(),
        }
    }

    fn point(&self, (along, across): (f64, f64)) -> Point {
        Point::new(
            self.at.x + self.along.0 * along + self.across.0 * across,
            self.at.y + self.along.1 * along + self.across.1 * across,
        )
    }

    fn add(&mut self, points: &[(f64, f64)], closed: bool, fill: Fill, wide: f64) {
        let points = points.iter().map(|at| self.point(*at)).collect();
        self.strokes.push(Stroke {
            shape: Shape::Line { points, closed },
            fill,
            width: wide,
            net: None,
        });
    }

    fn line(&mut self, points: &[(f64, f64)]) {
        self.add(points, false, Fill::Empty, PEN);
    }

    fn wide(&mut self, points: &[(f64, f64)]) {
        self.add(points, false, Fill::Empty, WIDE);
    }

    /// The metal of a leg, which is part of its net.
    pub(crate) fn lead(&mut self, net: usize, points: &[(f64, f64)]) {
        self.line(points);
        if let Some(stroke) = self.strokes.last_mut() {
            stroke.net = Some(net);
        }
    }

    fn body(&mut self, points: &[(f64, f64)], fill: Fill) {
        self.add(points, true, fill, PEN);
    }

    /// A rectangle between two corners.
    pub(crate) fn rectangle(&mut self, one: (f64, f64), other: (f64, f64), fill: Fill) {
        let points = [one, (other.0, one.1), other, (one.0, other.1)];
        self.body(&points, fill);
    }

    fn circle(&mut self, center: (f64, f64), radius: f64, fill: Fill) {
        let center = self.point(center);
        self.strokes.push(Stroke {
            shape: Shape::Circle { center, radius },
            fill,
            width: PEN,
            net: None,
        });
    }

    fn plus(&mut self, (along, across): (f64, f64)) {
        self.line(&[(along - 0.35, across), (along + 0.35, across)]);
        self.line(&[(along, across - 0.35), (along, across + 0.35)]);
    }

    /// An arrow of light, from its tail to its head.
    fn ray(&mut self, tail: (f64, f64), head: (f64, f64)) {
        self.line(&[tail, head]);
        // Its two wings, turned from the way it came.
        let (dx, dy) = (tail.0 - head.0, tail.1 - head.1);
        let long = dx.hypot(dy).max(1e-9);
        let (dx, dy) = (dx / long * 0.5, dy / long * 0.5);
        let wing = |turn: f64| {
            (
                head.0 + dx * 0.88 - dy * turn,
                head.1 + dy * 0.88 + dx * turn,
            )
        };
        self.line(&[wing(0.55), head, wing(-0.55)]);
    }
}

/// Something written inside a symbol.
#[derive(Debug)]
pub(crate) enum Written {
    /// A big letter.
    Letter(String, Point),
    /// The name of a leg.
    Name(usize, Point),
}

/// What draws the symbol of a part, as its folder tells it.
struct Hand<'a> {
    pen: Pen,
    settings: Vec<Setting>,
    light: Fill,
    legs: &'a [Reach],
    nets: &'a [usize],
    /// Whether the leg at each place is not its own.
    swapped: Vec<bool>,
    written: Vec<Written>,
}

impl Hand<'_> {
    fn at(&self, at: &At) -> (f64, f64) {
        (at[0].with(&self.settings), at[1].with(&self.settings))
    }

    fn by(&self, by: &[At]) -> Vec<(f64, f64)> {
        by.iter().map(|at| self.at(at)).collect()
    }

    fn fill(&self, paint: Paint) -> Fill {
        match paint {
            Paint::Empty => Fill::Empty,
            Paint::Page => Fill::Page,
            Paint::Body => Fill::Body,
            Paint::Ink => Fill::Ink,
            Paint::Light => self.light,
        }
    }

    /// Draws with the pen upside down from its own row, when `is_over`.
    fn turned(&mut self, is_over: bool, draw: impl FnOnce(&mut Self)) {
        let across = self.pen.across;
        if is_over {
            self.pen.across = (-across.0, -across.1);
        }
        draw(self);
        self.pen.across = across;
    }

    fn draw(&mut self, strokes: &[Drawn], fixed: Option<&Fixed>) {
        for stroke in strokes {
            match stroke {
                Drawn::Line(by) => self.pen.line(&self.by(by)),
                Drawn::Wide(by) => self.pen.wide(&self.by(by)),
                Drawn::Lead(place, by) => {
                    let (by, net) = (self.by(by), self.nets[*place]);
                    let is_over = fixed
                        .is_some_and(|fixed| fixed.legs[*place].at[1] != self.legs[*place].at.1);
                    self.turned(is_over, |hand| hand.pen.lead(net, &by));
                }
                Drawn::Shape(by, fill) => self.pen.body(&self.by(by), self.fill(*fill)),
                Drawn::Box([one, other], fill) => {
                    let (one, other) = (self.at(one), self.at(other));
                    self.pen.rectangle(one, other, self.fill(*fill));
                }
                Drawn::Circle(at, radius, fill) => {
                    self.pen.circle(self.at(at), *radius, self.fill(*fill));
                }
                Drawn::Ray([tail, head]) => self.pen.ray(self.at(tail), self.at(head)),
                Drawn::Plus(at) => self.pen.plus(self.at(at)),
                Drawn::Letter(is, at) => {
                    let at = self.pen.point(self.at(at));
                    self.written.push(Written::Letter(is.clone(), at));
                }
                Drawn::Name(place, at) => {
                    let at = self.pen.point(self.at(at));
                    let leg = self.legs[*place].leg;
                    self.written.push(Written::Name(leg, at));
                }
                Drawn::Upright(at, strokes) => {
                    let at = self.pen.point(self.at(at));
                    let (along, across) = (self.pen.along, self.pen.across);
                    let own = self.pen.at;
                    (self.pen.at, self.pen.along, self.pen.across) = (at, (1.0, 0.0), (0.0, 1.0));
                    self.draw(strokes, fixed);
                    (self.pen.at, self.pen.along, self.pen.across) = (own, along, across);
                }
                Drawn::Follows(place, strokes) => {
                    let is_over = self.swapped[*place];
                    self.turned(is_over, |hand| hand.draw(strokes, fixed));
                }
            }
        }
    }
}

fn hand<'a>(kind: Kind, pen: Pen, legs: &'a [Reach], nets: &'a [usize]) -> Hand<'a> {
    Hand {
        pen,
        settings: kind.settings(),
        light: kind.color().map_or(Fill::Body, Fill::Light),
        legs,
        nets,
        swapped: vec![false; legs.len()],
        written: Vec::new(),
    }
}

/// How a part of two legs is drawn along a line.
pub(crate) fn lies(kind: Kind) -> Option<&'static Lies> {
    match &kind.package().symbol.form {
        Form::Lies(lies) => Some(lies),
        _ => None,
    }
}

/// How a part whose legs are always at the same places is drawn.
pub(crate) fn fixed(kind: Kind) -> Option<&'static Fixed> {
    match &kind.package().symbol.form {
        Form::Fixed(fixed) => Some(fixed),
        _ => None,
    }
}

/// Whether what these say of the legs of a part holds, by what they are on.
pub(crate) fn holds(when: &[When], ends: &[End]) -> bool {
    let is = |leg: usize, sign| ends.get(leg).is_some_and(|end| end.is(sign));
    when.iter()
        .any(|when| when.holds(|leg| is(leg, Sign::Ground), |leg| is(leg, Sign::Supply)))
}

/// Draws a part of two legs from its first to its second, six apart. Its other
/// side, where light comes in and goes out, is up when it lies and on the left
/// when it stands.
pub(crate) fn plain(
    kind: Kind,
    [first, second]: [Spot; 2],
    nets: [usize; 2],
    pen: &mut Pen,
) -> Vec<Written> {
    let step = |from: i32, to: i32| f64::from((to - from).signum());
    let along = (step(first.0, second.0), step(first.1, second.1));
    let is_lying = first.1 == second.1;
    let across = if is_lying { (0.0, -1.0) } else { (-1.0, 0.0) };
    let Some(lies) = lies(kind) else {
        return Vec::new();
    };
    let mut hand = hand(kind, Pen::new(point(first), along, across), &[], &nets);
    // How far the legs go in, on each side.
    let [start, end] = lies.leads;
    hand.pen.lead(nets[0], &[(0.0, 0.0), (start, 0.0)]);
    hand.pen.lead(nets[1], &[(end, 0.0), (6.0, 0.0)]);
    hand.draw(&lies.strokes, None);
    *pen = hand.pen;
    hand.written
}

/// Draws a part whose legs are always at the same places, from where its row
/// starts. `along` is 1 when the board is on its left, and `legs` has the one
/// at each place.
pub(crate) fn placed(
    kind: Kind,
    fixed: &Fixed,
    at: Spot,
    along: f64,
    legs: &[Reach],
    nets: &[usize],
) -> (Vec<Stroke>, Vec<Written>) {
    let mut hand = hand(
        kind,
        Pen::new(point(at), (along, 0.0), (0.0, 1.0)),
        legs,
        nets,
    );
    let own = fixed.legs.iter().zip(legs);
    hand.swapped = own.map(|(slot, reach)| slot.leg != reach.leg).collect();
    hand.draw(&fixed.strokes, Some(fixed));
    (hand.pen.strokes, hand.written)
}

/// Draws a sign at the end of a pin that faces `face`.
pub(crate) fn flag(sign: Sign, net: usize, name: &str, at: Spot, face: Spot) -> Flag {
    let start = point(at);
    let mut pen = Pen::new(start, (1.0, 0.0), (0.0, 1.0));
    let mut texts = Vec::new();
    let mut write = |x: f64, y: f64| {
        texts.push(Text {
            at: Point::new(start.x + x, start.y + y),
            anchor: Anchor::Middle,
            size: PIN,
            tone: Tone::Plain,
            text: name.to_owned(),
        });
    };
    let (side, end) = (f64::from(face.0), f64::from(face.1));
    let area = match sign {
        Sign::Open => {
            pen.circle((0.0, 0.0), 0.25, Fill::Page);
            [(-0.3, -0.3), (0.3, 0.3)]
        }
        Sign::Name if face.0 != 0 => {
            let long = width(name, PIN);
            let tip = side * (long + 1.9);
            pen.lead(net, &[(0.0, 0.0), (side * 0.4, 0.0)]);
            let sheet = [
                (side * 0.4, 0.0),
                (side, -0.75),
                (tip, -0.75),
                (tip, 0.75),
                (side, 0.75),
            ];
            pen.body(&sheet, Fill::Name);
            write(side * (1.2 + long / 2.0), 0.0);
            [(0.0, -0.8), (side * (long + 2.2), 0.8)]
        }
        Sign::Name => {
            let half = width(name, PIN) / 2.0 + 0.4;
            pen.lead(net, &[(0.0, 0.0), (0.0, end)]);
            pen.rectangle((-half, end), (half, end * 2.6), Fill::Name);
            write(0.0, end * 1.8);
            [(-half - 0.1, 0.0), (half + 0.1, end * 2.6)]
        }
        Sign::Ground | Sign::Supply => {
            // From the side of a pin it goes out first, and then ground goes
            // down and the supply up.
            let x = side;
            let own = if sign == Sign::Ground { 1.0 } else { -1.0 };
            let way = if face.0 == 0 { end } else { own };
            pen.lead(net, &[(0.0, 0.0), (x, 0.0), (x, way)]);
            if sign == Sign::Ground {
                for (n, half) in [(0.0, 1.0), (1.0, 0.62), (2.0, 0.25)] {
                    let y = way * (1.0 + 0.4 * n);
                    pen.wide(&[(x - half, y), (x + half, y)]);
                }
                [(x - 1.0, 0.0), (x + 1.0, way * 1.9)]
            } else {
                pen.wide(&[(x - 0.8, way), (x + 0.8, way)]);
                write(x, way * 1.95);
                [(x - 1.0, 0.0), (x + 1.0, way * 2.6)]
            }
        }
    };
    Flag {
        net,
        sign,
        at: start,
        area: Area::between(pen.point(area[0]), pen.point(area[1])),
        strokes: pen.strokes,
        texts,
    }
}
