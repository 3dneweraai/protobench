//! Lengths, places and the shapes copper has, and how far one is from another.

/// A length, in tenths of a micrometer: whole numbers, so that what is written
/// is what was measured.
pub type Length = i32;

/// A millimeter.
pub const MM: Length = 10_000;

/// A length in millimeters.
pub(crate) fn mm(length: Length) -> f64 {
    f64::from(length) / f64::from(MM)
}

/// The length nearest to so many millimeters.
pub(crate) fn length(millimeters: f64) -> Length {
    let all = (millimeters * f64::from(MM)).round();
    let most = f64::from(Length::MAX);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "it is whole, and held to what fits"
    )]
    let whole = all.clamp(-most, most) as Length;
    whole
}

/// A length in millimeters, as every one of our files writes it.
pub(crate) fn told(length: Length) -> String {
    let sign = if length < 0 { "-" } else { "" };
    let (whole, rest) = (length.abs() / MM, length.abs() % MM);
    let text = format!("{sign}{whole}.{rest:04}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

/// A place on the board, `y` down, as it is seen from above.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct At {
    /// To the right.
    pub x: Length,
    /// Down.
    pub y: Length,
}

impl At {
    /// A place.
    pub const fn new(x: Length, y: Length) -> Self {
        Self { x, y }
    }

    pub(crate) fn plus(self, by: Self) -> Self {
        Self::new(self.x + by.x, self.y + by.y)
    }

    /// Turned around the origin, by quarters of a turn to the left, as KiCad
    /// turns a footprint.
    pub(crate) fn turned(self, quarters: u8) -> Self {
        let mut at = self;
        for _ in 0..quarters % 4 {
            at = Self::new(at.y, -at.x);
        }
        at
    }

    pub(crate) fn point(self) -> (f64, f64) {
        (mm(self.x), mm(self.y))
    }

    pub(crate) fn far_from(self, other: Self) -> f64 {
        let ((x, y), (u, v)) = (self.point(), other.point());
        (x - u).hypot(y - v)
    }
}

/// A rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    /// Its corner at the left and at the top.
    pub from: At,
    /// The one across it.
    pub to: At,
}

impl Area {
    /// The one between two corners, whichever they are.
    pub fn between(one: At, other: At) -> Self {
        Self {
            from: At::new(one.x.min(other.x), one.y.min(other.y)),
            to: At::new(one.x.max(other.x), one.y.max(other.y)),
        }
    }

    /// The one that holds both.
    #[must_use]
    pub fn with(self, other: Self) -> Self {
        let one = Self::between(self.from, other.from);
        let last = Self::between(self.to, other.to);
        Self {
            from: one.from,
            to: last.to,
        }
    }

    /// How wide it is.
    pub fn width(self) -> Length {
        self.to.x - self.from.x
    }

    /// How high it is.
    pub fn height(self) -> Length {
        self.to.y - self.from.y
    }

    pub(crate) fn middle(self) -> At {
        let half = |one: Length, other: Length| one + (other - one) / 2;
        At::new(half(self.from.x, self.to.x), half(self.from.y, self.to.y))
    }

    pub(crate) fn moved(self, by: At) -> Self {
        Self {
            from: self.from.plus(by),
            to: self.to.plus(by),
        }
    }

    pub(crate) fn turned(self, quarters: u8) -> Self {
        Self::between(self.from.turned(quarters), self.to.turned(quarters))
    }

    /// Larger by so much at each side, or smaller.
    pub(crate) fn grown(self, by: Length) -> Self {
        Self {
            from: At::new(self.from.x - by, self.from.y - by),
            to: At::new(self.to.x + by, self.to.y + by),
        }
    }

    pub(crate) fn holds(self, other: Self) -> bool {
        self.from.x <= other.from.x
            && self.from.y <= other.from.y
            && self.to.x >= other.to.x
            && self.to.y >= other.to.y
    }

    /// The sides of what both have in common, none below zero.
    pub(crate) fn shared(self, other: Self) -> (Length, Length) {
        let side = |from: Length, to: Length| (to - from).max(0);
        (
            side(self.from.x.max(other.from.x), self.to.x.min(other.to.x)),
            side(self.from.y.max(other.from.y), self.to.y.min(other.to.y)),
        )
    }

    pub(crate) fn meets(self, other: Self) -> bool {
        let (wide, high) = self.shared(other);
        wide > 0 && high > 0
    }

    /// As a shape with corners.
    pub(crate) fn blob(self) -> Blob {
        let (one, other) = (self.from.point(), self.to.point());
        Blob {
            points: vec![one, (other.0, one.1), other, (one.0, other.1)],
            around: 0.0,
        }
    }
}

/// All that is no farther than some distance from a point, a line or a
/// rectangle, in millimeters: any pad, track, hole or line there is.
#[derive(Debug, Clone, PartialEq)]
pub struct Blob {
    /// One point, the two ends of a line, or the corners of a rectangle.
    pub points: Vec<(f64, f64)>,
    /// How far around them it goes.
    pub around: f64,
}

impl Blob {
    /// A round one.
    pub(crate) fn round(at: At, diameter: Length) -> Self {
        Self {
            points: vec![at.point()],
            around: mm(diameter) / 2.0,
        }
    }

    /// A line with round ends.
    pub(crate) fn line(one: At, other: At, width: Length) -> Self {
        Self {
            points: vec![one.point(), other.point()],
            around: mm(width) / 2.0,
        }
    }

    /// The rectangle it is in: its left, top, right and bottom.
    pub(crate) fn limits(&self) -> [f64; 4] {
        let start = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        self.points.iter().fold(start, |[a, b, c, d], (x, y)| {
            let by = self.around;
            [a.min(x - by), b.min(y - by), c.max(x + by), d.max(y + by)]
        })
    }

    /// Its edge, as points one after another, to be painted.
    pub fn outline(&self) -> Vec<(f64, f64)> {
        /// Of a whole turn.
        const STEPS: f64 = 24.0;
        let turn = std::f64::consts::TAU;
        let mut points = self.points.clone();
        if self.around <= 0.0 {
            return points;
        }
        let twice: f64 = self.sides().map(|[(a, b), (c, d)]| a * d - c * b).sum();
        if twice < 0.0 {
            points.reverse();
        }
        let count = points.len();
        let way = |one: (f64, f64), other: (f64, f64)| (other.1 - one.1).atan2(other.0 - one.0);
        let mut edge = Vec::new();
        for (n, (x, y)) in points.iter().copied().enumerate() {
            let (before, after) = (points[(n + count - 1) % count], points[(n + 1) % count]);
            // Around a corner, from out of one side to out of the next.
            let (from, by) = if count == 1 {
                (0.0, turn)
            } else {
                let from = way(before, (x, y));
                let by = (way((x, y), after) - from).rem_euclid(turn);
                (from - turn / 4.0, by)
            };
            let steps = (by / turn * STEPS).ceil().max(1.0);
            let mut step = 0.0;
            while step <= steps {
                let angle = from + by * step / steps;
                edge.push((x + self.around * angle.cos(), y + self.around * angle.sin()));
                step += 1.0;
            }
        }
        edge
    }

    /// The lines it goes around: one that starts where it ends, for a point.
    fn sides(&self) -> impl Iterator<Item = [(f64, f64); 2]> {
        let count = self.points.len();
        let sides = if count > 2 { count } else { 1 };
        let start = self.points.iter().zip(self.points.iter().cycle().skip(1));
        start.take(sides).map(|(one, other)| [*one, *other])
    }

    /// Whether a point is inside of its corners.
    fn is_around(&self, (x, y): (f64, f64)) -> bool {
        if self.points.len() < 3 {
            return false;
        }
        let side = |[(a, b), (c, d)]: [(f64, f64); 2]| (c - a) * (y - b) - (d - b) * (x - a);
        let (mut is_left, mut is_right) = (true, true);
        for side in self.sides().map(side) {
            is_left &= side >= 0.0;
            is_right &= side <= 0.0;
        }
        is_left || is_right
    }

    /// How far it is from a point: zero inside of it.
    pub(crate) fn far_from_point(&self, at: (f64, f64)) -> f64 {
        if self.is_around(at) {
            return 0.0;
        }
        let far = self.sides().map(|side| from_line(at, side));
        (far.fold(f64::MAX, f64::min) - self.around).max(0.0)
    }

    /// How far it is from another: zero for two that touch.
    pub(crate) fn far_from(&self, other: &Self) -> f64 {
        let is_in = |one: &Self, other: &Self| {
            let first = one.points.first();
            first.is_some_and(|at| other.is_around(*at))
        };
        if is_in(self, other) || is_in(other, self) {
            return 0.0;
        }
        let mut least = f64::MAX;
        for one in self.sides() {
            for two in other.sides() {
                if is_crossed(one, two) {
                    return 0.0;
                }
                for (at, side) in [(one[0], two), (one[1], two), (two[0], one), (two[1], one)] {
                    least = least.min(from_line(at, side));
                }
            }
        }
        (least - self.around - other.around).max(0.0)
    }
}

/// How far a point is from a line between two others.
fn from_line(at: (f64, f64), [one, other]: [(f64, f64); 2]) -> f64 {
    let along = (other.0 - one.0, other.1 - one.1);
    let to = (at.0 - one.0, at.1 - one.1);
    let long = along.0 * along.0 + along.1 * along.1;
    let share = if long > 0.0 {
        ((to.0 * along.0 + to.1 * along.1) / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (to.0 - share * along.0).hypot(to.1 - share * along.1)
}

/// Whether two lines cross, each going through the other.
fn is_crossed([a, b]: [(f64, f64); 2], [c, d]: [(f64, f64); 2]) -> bool {
    let side = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64) -> At {
        At::new(length(x), length(y))
    }

    fn is_near(one: f64, other: f64) -> bool {
        (one - other).abs() < 1e-9
    }

    #[test]
    fn a_length_is_told_as_it_is() {
        for (value, text) in [
            (0.0, "0"),
            (-0.5, "-0.5"),
            (2.54, "2.54"),
            (-12.0, "-12"),
            (0.0001, "0.0001"),
            (100.0, "100"),
        ] {
            assert_eq!(told(length(value)), text);
        }
    }

    #[test]
    fn a_turn_is_to_the_left_as_it_is_seen() {
        let right = at(1.0, 0.0);
        assert_eq!(right.turned(1), at(0.0, -1.0));
        assert_eq!(right.turned(2), at(-1.0, 0.0));
        assert_eq!(right.turned(4), right);
    }

    #[test]
    fn how_far_one_shape_is_from_another() {
        let round = Blob::round(at(0.0, 0.0), length(2.0));
        let line = Blob::line(at(3.0, -5.0), at(3.0, 5.0), length(1.0));
        assert!(is_near(round.far_from(&line), 1.5));
        assert!(is_near(line.far_from(&round), 1.5));
        let area = Area::between(at(-1.0, 2.0), at(1.0, 4.0)).blob();
        assert!(is_near(area.far_from(&round), 1.0));
        assert!(is_near(area.far_from_point((0.0, 3.0)), 0.0));
        assert!(is_near(area.far_from_point((4.0, 8.0)), 5.0));
        // One inside of the other, and two that cross with no end in the other.
        let small = Blob::round(at(0.0, 3.0), length(0.1));
        assert!(is_near(area.far_from(&small), 0.0));
        let across = Blob::line(at(-5.0, 3.0), at(5.0, 3.0), length(0.1));
        assert!(is_near(area.far_from(&across), 0.0));
        assert!(is_near(line.far_from(&across), 0.0));
    }
    #[test]
    fn an_outline_goes_around_at_the_same_distance() {
        let corner = |x, y| At::new(x * MM, y * MM);
        let rectangle = Blob {
            around: 0.5,
            ..Area::between(corner(0, 0), corner(3, 2)).blob()
        };
        for blob in [
            Blob::round(corner(1, 1), 2 * MM),
            Blob::line(corner(0, 0), corner(3, 1), MM),
            rectangle,
        ] {
            let core = Blob {
                around: 0.0,
                ..blob.clone()
            };
            let edge = blob.outline();
            assert!(edge.len() > 20, "{}", edge.len());
            for at in &edge {
                assert!(
                    (core.far_from_point(*at) - blob.around).abs() < 1e-9,
                    "{at:?}"
                );
            }
            let [left, top, right, bottom] = blob.limits();
            for (x, y) in [(left, top), (right, bottom)] {
                let near = edge.iter().map(|at| (at.0 - x).abs().min((at.1 - y).abs()));
                assert!(near.fold(f64::MAX, f64::min) < 0.01);
            }
        }
    }
}
