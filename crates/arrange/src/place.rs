//! Holes, strips and points by number, for a search that looks at millions of
//! them. Lengths are in hundredths of a millimeter and whole, so that every
//! computer finds the same.

use glam::Vec3;
use protobench_project::{Board, COLUMNS, Terminal};
use protobench_view::{Body, place, place_on};

/// Columns, as they are counted here.
pub(crate) const WIDE: usize = COLUMNS as usize;
/// Every hole: ten rows, then the four rails.
pub(crate) const HOLES: usize = 14 * WIDE;
/// Every strip of metal: each column on both sides of the gap, then the rails.
pub(crate) const STRIPS: usize = 2 * WIDE + 4;
/// From one hole to the next.
pub(crate) const PITCH: i32 = 254;
/// The rails, in the order they are counted in.
const RAILS: [(bool, bool); 4] = [(true, true), (true, false), (false, true), (false, false)];

/// A point of the desk, seen from above.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Point {
    pub(crate) x: i32,
    pub(crate) z: i32,
}

impl Point {
    pub(crate) fn plus(self, x: i32, z: i32) -> Self {
        Self {
            x: self.x + x,
            z: self.z + z,
        }
    }

    /// How far a wire goes from one to the other, by right angles.
    pub(crate) fn far(self, other: Self) -> i64 {
        i64::from(self.x.abs_diff(other.x)) + i64::from(self.z.abs_diff(other.z))
    }
}

/// The room something takes, seen from above, and how tall it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Area {
    pub(crate) low: Point,
    pub(crate) high: Point,
    pub(crate) tall: i32,
}

impl Area {
    /// Of a body that stands at a height, in millimeters.
    pub(crate) fn of(body: &Body, floor: f32) -> Self {
        Self {
            low: flat(body.min),
            high: flat(body.max),
            tall: hundredths(body.max.y - floor),
        }
    }

    pub(crate) fn moved(self, x: i32, z: i32) -> Self {
        Self {
            low: self.low.plus(x, z),
            high: self.high.plus(x, z),
            tall: self.tall,
        }
    }

    /// How deep two are in each other, sideways and to the front. Less than
    /// nothing is how far apart they are.
    pub(crate) fn overlap(&self, other: &Self) -> (i32, i32) {
        (
            self.high.x.min(other.high.x) - self.low.x.max(other.low.x),
            self.high.z.min(other.high.z) - self.low.z.max(other.low.z),
        )
    }

    /// How much of it is behind another, in thousandths, from where a bench is
    /// first seen: from in front, as high as it is far, and a little to the
    /// left. From there what is in front covers as much of the desk behind it
    /// as it is tall.
    pub(crate) fn hidden_by(&self, front: &Self) -> i64 {
        let middle = |area: &Self| area.low.z.midpoint(area.high.z);
        // What is nearer shows farther to the right.
        let aside = (middle(front) - middle(self)) / 3;
        if front.high.z <= self.high.z {
            return 0;
        }
        let shown = |area: &Self, aside: i32| Self {
            low: area.low.plus(aside, -area.tall),
            high: area.high.plus(aside, 0),
            tall: 0,
        };
        let (own, front) = (shown(self, 0), shown(front, aside));
        let (x, z) = own.overlap(&front);
        if x <= 0 || z <= 0 {
            return 0;
        }
        let of = |x: i32, z: i32| i64::from(x) * i64::from(z);
        let whole = of(own.high.x - own.low.x, own.high.z - own.low.z);
        of(x, z) * 1_000 / whole.max(1)
    }

    pub(crate) fn has(&self, at: Point) -> bool {
        (self.low.x + 1..self.high.x).contains(&at.x)
            && (self.low.z + 1..self.high.z).contains(&at.z)
    }

    /// Whether a straight line goes over it, and not just by its edge.
    pub(crate) fn is_under(&self, from: Point, to: Point) -> bool {
        const EDGE: i32 = 60;
        let (low, high) = (self.low.plus(EDGE, EDGE), self.high.plus(-EDGE, -EDGE));
        if low.x >= high.x
            || low.z >= high.z
            || from.x.max(to.x) <= low.x
            || from.x.min(to.x) >= high.x
            || from.z.max(to.z) <= low.z
            || from.z.min(to.z) >= high.z
        {
            return false;
        }
        let corners = [
            low,
            high,
            Point {
                x: low.x,
                z: high.z,
            },
            Point {
                x: high.x,
                z: low.z,
            },
        ];
        let sides = corners.map(|corner| side(from, to, corner));
        !sides.iter().all(|side| *side > 0) && !sides.iter().all(|side| *side < 0)
    }
}

/// Which side of a line a point is on.
fn side(from: Point, to: Point, at: Point) -> i64 {
    let by = |a: i32, b: i32| i64::from(b) - i64::from(a);
    (by(from.x, to.x) * by(from.z, at.z) - by(from.z, to.z) * by(from.x, at.x)).signum()
}

/// Whether two straight wires cross.
pub(crate) fn crosses(a: (Point, Point), b: (Point, Point)) -> bool {
    // Most are nowhere near each other, and that is quick to tell.
    let is_past = |a: (i32, i32), b: (i32, i32)| a.0.max(a.1) <= b.0.min(b.1);
    let is_apart = |a, b| is_past(a, b) || is_past(b, a);
    if is_apart((a.0.x, a.1.x), (b.0.x, b.1.x)) || is_apart((a.0.z, a.1.z), (b.0.z, b.1.z)) {
        return false;
    }
    side(a.0, a.1, b.0) * side(a.0, a.1, b.1) < 0 && side(b.0, b.1, a.0) * side(b.0, b.1, a.1) < 0
}

/// About the way a wire takes, in straight stretches from above.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Course {
    points: [Point; 4],
    count: usize,
}

/// Right of the board, where the wires that leave it are all out.
const OUTSIDE: i32 = 7_000;
/// The back row of pins and the front one are on each side of this.
const MIDDLE: i32 = 2_700;
/// What is behind this is reached from behind.
const BEHIND: i32 = 3_150;

impl Course {
    /// Between two ends, and whether each is a pin of the board.
    ///
    /// A wire is drawn with right angles, and lanes. From the pins at the back
    /// it goes out behind the board or over it, and from those in front, out
    /// in front. The pin that is farthest from that side takes the lane that is
    /// farthest out, and so those from pins side by side only cross when what
    /// they go to is the other way around.
    pub(crate) fn new(from: Point, to: Point, is_pin: [bool; 2]) -> Self {
        let (pin, end) = match is_pin {
            [true, false] => (from, to),
            [false, true] => (to, from),
            _ => return Self::through(&[from, to]),
        };
        if end.x < OUTSIDE {
            return Self::through(&[pin, end]);
        }
        let far = OUTSIDE - pin.x;
        let at = |x, z| Point { x, z };
        if pin.z > MIDDLE {
            let lane = 5_600 + far / 4;
            Self::through(&[pin, at(pin.x, lane), at(OUTSIDE, lane), end])
        } else if end.z < BEHIND {
            let lane = -300 - far / 4;
            Self::through(&[pin, at(pin.x, lane), at(end.x, lane), end])
        } else {
            let lane = 600 + far * 3 / 5;
            Self::through(&[pin, at(pin.x, lane), at(OUTSIDE, lane), end])
        }
    }

    fn through(all: &[Point]) -> Self {
        let mut points = [Point::default(); 4];
        points[..all.len()].copy_from_slice(all);
        Self {
            points,
            count: all.len(),
        }
    }

    fn lines(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.points[..self.count]
            .windows(2)
            .map(|two| (two[0], two[1]))
    }

    /// How many times it crosses another.
    pub(crate) fn crossings(&self, other: &Self) -> i64 {
        let met = |one| other.lines().filter(move |its| crosses(one, *its)).count();
        i64::try_from(self.lines().map(met).sum::<usize>()).unwrap_or(0)
    }

    /// Whether it goes over something.
    pub(crate) fn is_over(&self, area: &Area) -> bool {
        self.lines().any(|(from, to)| area.is_under(from, to))
    }
}

/// Millimeters, as they are counted here.
pub(crate) fn hundredths(millimeters: f32) -> i32 {
    // All of the desk is a few hundred millimeters.
    #[allow(clippy::cast_possible_truncation)]
    let whole = (millimeters * 100.0).round() as i32;
    whole
}

/// A point from above.
pub(crate) fn flat(at: Vec3) -> Point {
    Point {
        x: hundredths(at.x),
        z: hundredths(at.z),
    }
}

/// The number of a hole, for what is one.
pub(crate) fn hole(terminal: Terminal) -> Option<usize> {
    let (line, column) = match terminal {
        Terminal::Hole { row, column } => (usize::from(row), column),
        Terminal::Rail { top, plus, column } => {
            let rail = RAILS.iter().position(|rail| *rail == (top, plus))?;
            (10 + rail, column)
        }
        _ => return None,
    };
    let column = usize::from(column).checked_sub(1)?;
    (line < 14 && column < WIDE).then_some(line * WIDE + column)
}

/// The hole that has a number.
pub(crate) fn terminal(hole: usize) -> Terminal {
    // Below thirty, and below ten: both fit.
    let column = u8::try_from(hole % WIDE + 1).unwrap_or(1);
    let line = hole / WIDE;
    match line.checked_sub(10).and_then(|rail| RAILS.get(rail)) {
        Some(&(top, plus)) => Terminal::Rail { top, plus, column },
        None => Terminal::Hole {
            row: u8::try_from(line).unwrap_or(0),
            column,
        },
    }
}

/// The strip a hole is on.
pub(crate) fn strip(hole: usize) -> usize {
    match hole / WIDE {
        0..5 => hole % WIDE,
        5..10 => WIDE + hole % WIDE,
        line => 2 * WIDE + line - 10,
    }
}

/// Which rail a strip is, as whether it is at the top and whether it is a red
/// one.
pub(crate) fn rail(strip: usize) -> Option<(bool, bool)> {
    RAILS.get(strip.checked_sub(2 * WIDE)?).copied()
}

/// The strip of a rail.
pub(crate) fn rail_strip(top: bool, plus: bool) -> usize {
    2 * WIDE + 2 * usize::from(!top) + usize::from(!plus)
}

/// Whether a strip is on the far half of the breadboard, beside row `j`.
pub(crate) fn is_far(strip: usize) -> bool {
    rail(strip).map_or(strip >= WIDE, |(top, _)| top)
}

/// The holes of a strip.
pub(crate) fn holes_of(strip: usize) -> impl Iterator<Item = usize> {
    let (first, step, count) = if strip < WIDE {
        (strip, WIDE, 5)
    } else if strip < 2 * WIDE {
        (4 * WIDE + strip, WIDE, 5)
    } else {
        ((strip - 2 * WIDE + 10) * WIDE, 1, WIDE)
    };
    (0..count).map(move |n| first + n * step)
}

/// Where every hole is.
pub(crate) fn points() -> Vec<Point> {
    (0..HOLES).map(|hole| point(terminal(hole))).collect()
}

/// Where a hole is.
pub(crate) fn point(terminal: Terminal) -> Point {
    flat(place(terminal))
}

/// Where a hole or a pin of this board is.
pub(crate) fn pin(on: Board, terminal: Terminal) -> Point {
    flat(place_on(on, terminal))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hole_has_a_number_and_is_on_its_strip() {
        for number in 0..HOLES {
            let at = terminal(number);
            assert_eq!(hole(at), Some(number), "{at}");
            assert!(holes_of(strip(number)).any(|other| other == number), "{at}");
            for other in holes_of(strip(number)) {
                assert!(terminal(other).is_joined_to(at), "{at}");
            }
            if let Some((top, plus)) = rail(strip(number)) {
                assert_eq!(rail_strip(top, plus), strip(number));
            }
        }
        let count: usize = (0..STRIPS).map(|strip| holes_of(strip).count()).sum();
        assert_eq!(count, HOLES);
        assert_eq!(hole(Terminal::Five), None);
        assert!(is_far(rail_strip(true, false)) && !is_far(rail_strip(false, false)));
        let next =
            |line: usize| point(terminal(line * WIDE + 1)).x - point(terminal(line * WIDE)).x;
        assert_eq!([next(0), next(9), next(13)], [PITCH; 3]);
    }

    #[test]
    fn what_is_tall_hides_what_is_low_behind_it_and_not_beside_it() {
        let part = |x: i32, z: i32, tall: i32| Area {
            low: Point { x, z },
            high: Point {
                x: x + 600,
                z: z + 600,
            },
            tall,
        };
        let (knob, button) = (part(0, 0, 1_000), part(300, -900, 300));
        assert!(button.hidden_by(&knob) > 600);
        assert_eq!(knob.hidden_by(&button), 0, "it is in front");
        assert_eq!(part(0, -2_200, 300).hidden_by(&knob), 0, "far behind");
        assert_eq!(part(700, 0, 300).hidden_by(&knob), 0, "beside it");
        // It is seen from the left, so it hides more of what is to the right.
        let (left, right) = (part(-400, -900, 300), part(400, -900, 300));
        assert!(left.hidden_by(&knob) < right.hidden_by(&knob));
        // Nothing hides behind what is flat.
        assert_eq!(button.hidden_by(&part(0, 0, 100)), 0);
    }

    #[test]
    fn lines_cross_and_go_over_things() {
        let at = |x, z| Point { x, z };
        let line = (at(0, 0), at(1_000, 1_000));
        assert!(crosses(line, (at(0, 1_000), at(1_000, 0))));
        assert!(!crosses(line, (at(0, 0), at(1_000, 0))));
        assert!(!crosses(line, (at(2_000, 0), at(1_100, 900))));
        // Straight ones too, that are as wide or as deep as nothing.
        let (along, across) = ((at(0, 500), at(1_000, 500)), (at(500, 0), at(500, 1_000)));
        assert!(crosses(along, across) && crosses(across, along));
        assert!(!crosses(along, (at(500, 500), at(500, 1_000))));
        let area = Area {
            low: at(300, 0),
            high: at(700, 400),
            tall: 0,
        };
        assert!(area.is_under(at(0, 200), at(1_000, 200)));
        assert!(!area.is_under(at(0, 390), at(1_000, 390)));
        assert!(!area.is_under(at(0, 500), at(1_000, 500)));
        assert!(!area.is_under(at(0, 900), at(1_000, 300)));
        assert!(area.has(at(500, 200)) && !area.has(at(300, 200)));
    }
}
