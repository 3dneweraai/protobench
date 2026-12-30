//! How each part looks: the symbols of the IEC, which are the ones of the
//! Brazilian standard too.

use protobench_project::Kind;

use crate::{
    Anchor, Area, Fill, Flag, PEN, Point, Shape, Sign, Stroke, Text, Tone,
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

/// Draws a part of two legs from its first to its second, six apart. Its other
/// side, where light comes in and goes out, is up when it lies and on the left
/// when it stands.
pub(crate) fn plain(kind: Kind, [first, second]: [Spot; 2], nets: [usize; 2], pen: &mut Pen) {
    let step = |from: i32, to: i32| f64::from((to - from).signum());
    let along = (step(first.0, second.0), step(first.1, second.1));
    let is_lying = first.1 == second.1;
    let across = if is_lying { (0.0, -1.0) } else { (-1.0, 0.0) };
    *pen = Pen::new(point(first), along, across);
    // How far the legs go in, on each side.
    let (start, end) = match kind {
        Kind::Led { .. } | Kind::Diode => (2.1, 3.8),
        Kind::Capacitor { .. } | Kind::Electrolytic { .. } => (2.65, 3.35),
        Kind::Button | Kind::Switch { .. } | Kind::Motor | Kind::Buzzer | Kind::PassiveBuzzer => {
            (1.6, 4.4)
        }
        _ => (1.3, 4.7),
    };
    pen.lead(nets[0], &[(0.0, 0.0), (start, 0.0)]);
    pen.lead(nets[1], &[(end, 0.0), (6.0, 0.0)]);
    match kind {
        Kind::Led { .. } | Kind::Diode => {
            let fill = match kind {
                Kind::Led { color } => Fill::Light(color),
                _ => Fill::Body,
            };
            pen.body(&[(2.1, 1.0), (2.1, -1.0), (3.8, 0.0)], fill);
            pen.wide(&[(3.8, 1.0), (3.8, -1.0)]);
            if matches!(kind, Kind::Led { .. }) {
                pen.ray((2.9, 1.2), (3.75, 2.05));
                pen.ray((3.9, 1.2), (4.75, 2.05));
            }
        }
        Kind::Capacitor { .. } => {
            pen.wide(&[(2.65, 1.0), (2.65, -1.0)]);
            pen.wide(&[(3.35, 1.0), (3.35, -1.0)]);
        }
        Kind::Electrolytic { .. } => {
            pen.wide(&[(2.65, 1.0), (2.65, -1.0)]);
            let bent = [-1.0, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75, 1.0];
            pen.wide(&bent.map(|across: f64| (3.35 + 0.45 * across * across, across)));
            pen.plus((1.9, 0.7));
        }
        Kind::Button => {
            pen.circle((1.8, 0.0), 0.2, Fill::Page);
            pen.circle((4.2, 0.0), 0.2, Fill::Page);
            pen.line(&[(1.5, 0.65), (4.5, 0.65)]);
            pen.line(&[(3.0, 0.65), (3.0, 1.4)]);
            pen.line(&[(2.4, 1.4), (3.6, 1.4)]);
        }
        Kind::Switch { closed } => {
            pen.circle((1.8, 0.0), 0.2, Fill::Page);
            pen.circle((4.2, 0.0), 0.2, Fill::Page);
            pen.line(&[(1.98, 0.08), (4.1, if closed { 0.2 } else { 1.3 })]);
        }
        Kind::Motor => pen.circle((3.0, 0.0), 1.4, Fill::Body),
        Kind::Buzzer | Kind::PassiveBuzzer => {
            pen.circle((3.0, 0.0), 1.4, Fill::Body);
            // A loudspeaker, upright whichever way the part is.
            let mut sound = Pen::new(pen.point((3.0, 0.0)), (1.0, 0.0), (0.0, 1.0));
            let horn = [
                (-0.8, -0.35),
                (-0.3, -0.35),
                (0.3, -0.85),
                (0.3, 0.85),
                (-0.3, 0.35),
                (-0.8, 0.35),
            ];
            sound.body(&horn, Fill::Empty);
            sound.line(&[(0.7, -0.45), (0.85, 0.0), (0.7, 0.45)]);
            pen.strokes.append(&mut sound.strokes);
            pen.plus((1.0, 0.8));
        }
        _ => {
            pen.rectangle((1.3, 0.75), (4.7, -0.75), Fill::Body);
            if matches!(kind, Kind::LightSensor { .. }) {
                pen.ray((1.4, 1.95), (2.25, 1.05));
                pen.ray((2.6, 1.95), (3.45, 1.05));
            }
            if matches!(kind, Kind::TemperatureSensor { .. }) {
                pen.line(&[(1.5, -1.2), (2.1, -1.2), (4.1, 1.2)]);
            }
        }
    }
}

/// Draws a potentiometer from the end of its slider. The slider comes in from
/// the side of the board, and `along` is 1 when that is the left.
pub(crate) fn potentiometer(at: Spot, along: f64, nets: [usize; 3]) -> Vec<Stroke> {
    let mut pen = Pen::new(point(at), (along, 0.0), (0.0, 1.0));
    let [slider, high, low] = nets;
    pen.lead(high, &[(3.0, -3.0), (3.0, -1.7)]);
    pen.lead(low, &[(3.0, 3.0), (3.0, 1.7)]);
    pen.rectangle((2.25, -1.7), (3.75, 1.7), Fill::Body);
    pen.lead(slider, &[(0.0, 0.0), (1.7, 0.0)]);
    pen.body(&[(1.55, -0.4), (2.2, 0.0), (1.55, 0.4)], Fill::Ink);
    pen.strokes
}

/// Draws a transistor from the end of its base, in the same way.
pub(crate) fn transistor(at: Spot, along: f64, nets: [usize; 3]) -> Vec<Stroke> {
    let mut pen = Pen::new(point(at), (along, 0.0), (0.0, 1.0));
    let [base, collector, emitter] = nets;
    pen.circle((2.4, 0.0), 1.75, Fill::Body);
    pen.lead(base, &[(0.0, 0.0), (1.7, 0.0)]);
    pen.lead(collector, &[(1.7, -0.45), (3.0, -1.4), (3.0, -3.0)]);
    pen.lead(emitter, &[(1.7, 0.45), (3.0, 1.4), (3.0, 3.0)]);
    pen.wide(&[(1.7, -1.0), (1.7, 1.0)]);
    // The way the current goes: out of its emitter.
    pen.body(&[(2.95, 1.36), (2.25, 1.28), (2.63, 0.74)], Fill::Ink);
    pen.strokes
}

/// Draws a relay from its left when `along` is 1: its coil, and the contact
/// it pulls. `down` says whether the leg in the middle goes down, and `rests`
/// is -1 when the contact rests on the one at the top, or 1.
pub(crate) fn relay(at: Spot, along: f64, nets: [usize; 5], down: bool, rests: f64) -> Vec<Stroke> {
    let mut pen = Pen::new(point(at), (along, 0.0), (0.0, 1.0));
    let [high, low, common, first, second] = nets;
    pen.rectangle((0.0, -3.0), (8.0, 3.0), Fill::Body);
    pen.lead(high, &[(2.0, -4.0), (2.0, -1.4)]);
    pen.lead(low, &[(2.0, 4.0), (2.0, 1.4)]);
    pen.rectangle((1.0, -1.4), (3.0, 1.4), Fill::Page);
    pen.line(&[(1.0, 0.7), (3.0, -0.7)]);
    let side = if down { 1.0 } else { -1.0 };
    pen.lead(common, &[(5.0, 4.0 * side), (5.0, 0.0)]);
    pen.lead(first, &[(9.0, -2.0), (6.3, -2.0), (6.3, -1.5)]);
    pen.lead(second, &[(9.0, 2.0), (6.3, 2.0), (6.3, 1.5)]);
    pen.line(&[(5.0, 0.0), (6.5, 1.55 * rests)]);
    pen.circle((5.0, 0.0), 0.16, Fill::Ink);
    // What the coil pulls.
    pen.line(&[(3.3, 0.0), (3.7, 0.0)]);
    pen.line(&[(4.1, 0.0), (4.5, 0.0)]);
    pen.strokes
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
