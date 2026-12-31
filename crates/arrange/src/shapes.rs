//! Every way a part goes in the breadboard, the same ones a hand finds: all
//! columns, all rows, both ways around, along a row or from the front to the
//! back. And how well each reads by itself, whatever is around it.

use std::mem::discriminant;

use glam::Vec3;
use protobench_project::{Kind, Terminal};
use protobench_view::{Ghost, fit_across, legs, place};

use crate::place::{Area, PITCH, Point, WIDE, flat, hole, point, points, strip, terminal};

/// Where a leg is that is in no hole.
pub(crate) const NOWHERE: usize = usize::MAX;

/// One place for a part.
#[derive(Debug, Clone)]
pub(crate) struct Choice {
    /// The hole of each leg.
    pub(crate) holes: Vec<usize>,
    /// The strip of each leg.
    pub(crate) strips: Vec<usize>,
    /// The hole and the strip of each leg with no name. It has the strip to
    /// itself: whatever goes there is joined to the part.
    pub(crate) twins: Vec<(usize, usize)>,
    /// What it takes of the breadboard, or what its cable does.
    pub(crate) area: Area,
    pub(crate) is_cable: bool,
    /// The holes that are under it.
    pub(crate) covers: Vec<usize>,
    /// How well it reads: the less the better.
    pub(crate) style: i64,
    /// Those that are the same but for the column have the same number, and
    /// come one after the other.
    pub(crate) shape: usize,
}

/// What a row costs for something that lies along it, from `a` to `j`. The
/// middle ones leave holes on both sides, those by the gap hide it, and those
/// at the edges hide the rails.
const ROWS: [i64; 10] = [400, 100, 0, 0, 250, 250, 0, 0, 100, 400];
/// The first columns are the nearest to the board.
const COLUMN: i64 = 30;
const EDGE: i64 = 100;
/// Short legs have to be bent to go from front to back.
const BENT_LEGS: i64 = 300;
/// The + on the right.
const REVERSED: i64 = 800;
const BACK: i64 = 15_000;
/// Digits that stand on their heads: no wire is worth it.
const UPSIDE_DOWN: i64 = 1_000_000;
const CABLE_REVERSED: i64 = 300;
const CABLE_ROW: i64 = 150;
/// A cable that starts on the far half covers all of the near one.
const CABLE_FAR: i64 = 3_000;
/// A cable goes from its holes to the front edge of the breadboard, as wide as
/// this on each side.
const CABLE_SIDE: i32 = 140;
const FRONT_EDGE: i32 = 5_390;
const CABLE_TALL: i32 = 700;

/// Whether one side of it is the one to look at.
pub(crate) fn has_front(kind: Kind) -> bool {
    kind.stands_apart()
        || matches!(
            kind,
            Kind::DistanceSensor { .. }
                | Kind::Dht11 { .. }
                | Kind::Dht22 { .. }
                | Kind::SevenSegment
                | Kind::Transistor
                | Kind::Relay
                | Kind::ShiftRegister
        )
}

/// Whether it has a + and a −.
fn is_polar(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Led { .. }
            | Kind::Diode
            | Kind::Electrolytic { .. }
            | Kind::Buzzer
            | Kind::PassiveBuzzer
    )
}

/// Every choice of a kind of part.
pub(crate) fn choices(kind: Kind) -> Vec<Choice> {
    let middle = place(Terminal::Hole { row: 0, column: 15 });
    let mut found: Vec<(Vec<Terminal>, Option<Vec3>, u8)> = Vec::new();
    for turn in 0..4 {
        for step in 0..=240_u8 {
            // From behind the breadboard to in front of it, a little aside so
            // that no two columns are as near.
            let z = f32::from(step) * 0.25 - 3.0;
            let over = Vec3::new(middle.x + 0.6, middle.y, z);
            let Some(holes) = legs(kind, over, turn) else {
                continue;
            };
            let is_joined = |n: usize| holes[n + 1..].iter().any(|leg| leg.is_joined_to(holes[n]));
            let is_known = found.iter().any(|(known, ..)| *known == holes);
            if !is_known && !(0..holes.len()).any(is_joined) {
                found.push((holes, Some(over), turn));
            }
        }
    }
    // Bent to stand in the two holes by the gap, the way an assistant puts it
    // and with the least room of all.
    if let Some(holes) = fit_across(kind, 15) {
        let back = holes.iter().rev().copied().collect();
        for (holes, turn) in [(back, 1), (holes, 3)] {
            if found.iter().all(|(known, ..)| *known != holes) {
                found.push((holes, None, turn));
            }
        }
    }
    let mut all = Vec::new();
    let points = points();
    for (shape, (legs, over, turn)) in found.into_iter().enumerate() {
        let start = all.len();
        all.extend(along(kind, &legs, over, turn));
        for choice in &mut all[start..] {
            choice.shape = shape;
            choice.covers = covers(&choice.area, &points);
        }
    }
    all
}

/// The same holes in every column a hand can put them in, held over a point,
/// or in every one across the gap.
fn along(kind: Kind, base: &[Terminal], over: Option<Vec3>, turn: u8) -> Vec<Choice> {
    let holes: Vec<usize> = base.iter().filter_map(|leg| hole(*leg)).collect();
    let columns = holes.iter().map(|hole| hole % WIDE);
    let (Some(low), Some(high)) = (columns.clone().min(), columns.max()) else {
        return Vec::new();
    };
    if holes.len() != base.len() {
        return Vec::new();
    }
    let points: Vec<Point> = base.iter().map(|leg| point(*leg)).collect();
    let is_cable = kind.stands_apart();
    let area = if is_cable {
        cable(&points)
    } else {
        Area::of(&Ghost::new(kind, base, true, &[]).body, middle_height())
    };
    let style = style(kind, &holes, &points, turn);
    let mut all = Vec::new();
    for column in 0..WIDE - (high - low) {
        let moved: Vec<usize> = holes.iter().map(|hole| hole - low + column).collect();
        let by = steps(low, column);
        // Some do not go in the first or the last column.
        let there = over.map(|over| over + (place(terminal(moved[0])) - place(base[0])));
        let hand = there.map_or_else(
            || Some(moved.iter().map(|hole| terminal(*hole)).collect()),
            |there| legs(kind, there, turn),
        );
        let hand = hand.unwrap_or_default();
        if !hand
            .iter()
            .map(|leg| hole(*leg))
            .eq(moved.iter().map(|n| Some(*n)))
        {
            continue;
        }
        let area = area.moved(by * PITCH, 0);
        let is_edge = column == 0 || column + high - low + 1 == WIDE;
        all.push(Choice {
            strips: moved.iter().map(|hole| strip(*hole)).collect(),
            twins: twins(kind, &hand),
            holes: moved,
            area,
            is_cable,
            covers: Vec::new(),
            style: style + COLUMN * i64::from(steps(0, column + 1)) + i64::from(is_edge) * EDGE,
            shape: 0,
        });
    }
    all
}

/// The hole and the strip of each leg with no name.
fn twins(kind: Kind, legs: &[Terminal]) -> Vec<(usize, usize)> {
    let twins = kind.twins(legs).into_iter().flatten().filter_map(hole);
    twins.map(|hole| (hole, strip(hole))).collect()
}

/// The top of the breadboard, where parts start.
fn middle_height() -> f32 {
    place(Terminal::Hole { row: 0, column: 1 }).y
}

/// From one column to another, a few dozen at most.
fn steps(from: usize, to: usize) -> i32 {
    let far = i32::try_from(from.abs_diff(to)).unwrap_or(0);
    if from > to { -far } else { far }
}

/// The holes under something, of all there are.
fn covers(area: &Area, points: &[Point]) -> Vec<usize> {
    let under = points.iter().enumerate().filter(|(_, at)| area.has(**at));
    under.map(|(hole, _)| hole).collect()
}

/// What a cable covers on its way to the front.
fn cable(points: &[Point]) -> Area {
    let low = |of: fn(&Point) -> i32| points.iter().map(of).min().unwrap_or(0);
    let high = |of: fn(&Point) -> i32| points.iter().map(of).max().unwrap_or(0);
    Area {
        low: Point {
            x: low(|p| p.x) - CABLE_SIDE,
            z: low(|p| p.z) - CABLE_SIDE,
        },
        high: Point {
            x: high(|p| p.x) + CABLE_SIDE,
            z: FRONT_EDGE,
        },
        tall: CABLE_TALL,
    }
}

/// How well a part reads there, in whatever column.
fn style(kind: Kind, holes: &[usize], points: &[Point], turn: u8) -> i64 {
    let line = holes[0] / WIDE;
    let is_along = holes.iter().all(|hole| hole / WIDE == line);
    let is_turned = turn >= 2;
    let mut style = 0;
    if is_along {
        style += ROWS.get(line).copied().unwrap_or(0);
        style += i64::from(is_turned && is_polar(kind)) * REVERSED;
    } else if let ([a, b], false) = (points, kind == Kind::Button) {
        // How far apart its legs are when it lies along a row.
        let span = legs(kind, place(terminal(holes[0])), 0)
            .and_then(|legs| Some(point(*legs.first()?).far(point(*legs.last()?))))
            .unwrap_or(0);
        style += (a.far(*b) - span).abs();
        style += i64::from(span < 3 * i64::from(PITCH)) * BENT_LEGS;
    }
    if kind.stands_apart() {
        style += i64::from(is_turned) * CABLE_REVERSED;
        style += CABLE_ROW * i64::from(steps(0, line));
        style += i64::from(line >= 5) * CABLE_FAR;
    } else if is_turned && has_front(kind) {
        style += if kind == Kind::SevenSegment {
            UPSIDE_DOWN
        } else {
            BACK
        };
    }
    style
}

/// A part that stays where it is.
pub(crate) fn stays(kind: Kind, legs: &[Terminal], body: Area) -> Choice {
    let holes: Vec<usize> = legs
        .iter()
        .map(|leg| hole(*leg).unwrap_or(NOWHERE))
        .collect();
    let is_in = holes.iter().any(|hole| *hole != NOWHERE);
    let is_cable = kind.stands_apart() && is_in;
    let points: Vec<Point> = legs.iter().map(|leg| flat(place(*leg))).collect();
    let area = if is_cable { cable(&points) } else { body };
    Choice {
        strips: holes
            .iter()
            .map(|hole| {
                if *hole == NOWHERE {
                    NOWHERE
                } else {
                    strip(*hole)
                }
            })
            .collect(),
        twins: twins(kind, legs),
        holes,
        area,
        is_cable,
        covers: covers(&area, &crate::place::points()),
        style: 0,
        shape: 0,
    }
}

/// Whether two parts are of the same kind, whatever their values.
pub(crate) fn is_alike(a: Kind, b: Kind) -> bool {
    discriminant(&a) == discriminant(&b)
}

#[cfg(test)]
mod tests {
    use protobench_project::LedColor;

    use super::*;

    #[test]
    fn a_part_goes_where_a_hand_puts_it_and_nowhere_else() {
        let resistor = choices(Kind::Resistor { ohms: 220.0 });
        // Along ten rows, both ways around, in 26 columns; the rest is from
        // the front to the back.
        let is_along = |choice: &&Choice| choice.holes[0] / WIDE == choice.holes[1] / WIDE;
        assert_eq!(resistor.iter().filter(is_along).count(), 520);
        let across = |choice: &&Choice| choice.holes == [5 * WIDE, 4 * WIDE];
        assert_eq!(resistor.iter().filter(across).count(), 1);
        for choice in &resistor {
            assert_ne!(choice.strips[0], choice.strips[1]);
        }
        // From any column that has another two to its right, and only over
        // the gap.
        assert_eq!(choices(Kind::Button).len(), 2 * 28);
        assert_eq!(choices(Kind::ShiftRegister).len(), 2 * 23);
    }

    #[test]
    fn choices_that_only_differ_by_the_column_come_in_order() {
        for kind in [
            Kind::Led {
                color: LedColor::Red,
            },
            Kind::Transistor,
            Kind::Keypad,
        ] {
            let all = choices(kind);
            for (one, next) in all.iter().zip(&all[1..]) {
                if one.shape == next.shape {
                    let moved: Vec<usize> = one.holes.iter().map(|hole| hole + 1).collect();
                    assert_eq!(moved, next.holes, "{kind:?}");
                    assert_eq!(one.area.moved(PITCH, 0), next.area, "{kind:?}");
                }
            }
        }
    }

    #[test]
    fn a_front_is_to_the_front_and_a_cable_leaves_by_the_near_half() {
        let best = |kind: Kind| {
            let best = choices(kind).into_iter().min_by_key(|choice| choice.style);
            best.unwrap()
                .holes
                .iter()
                .map(|hole| terminal(*hole))
                .collect::<Vec<_>>()
        };
        let front = |kind: Kind| best(kind)[0].to_string();
        assert_eq!(front(Kind::ShiftRegister), "e2");
        assert_eq!(front(Kind::Lcd), "b2");
        assert_eq!(front(Kind::SevenSegment), "d2");
    }
}
