//! Where the things on a cable stand: on the desk, in front of the breadboard.
//!
//! What goes in the breadboard has to fit there. What stands beside it does not
//! have to be in front of its own holes: it takes the nearest free place, and
//! its cable is as long as it has to be.

use glam::{Vec2, Vec3};
use protobench_project::{Kind, Part};

use crate::{
    Body,
    place::{BREADBOARD, BREADBOARD_SIZE, terminal},
};

/// How far in front of the breadboard the first row stands.
const AWAY: f32 = 21.0;
/// Between two of them.
const GAP: f32 = 1.5;
/// How fine places are tried, sideways and to the front.
const STEP: Vec2 = Vec2::new(2.0, 6.0);
/// In front of the board there are wires: only when there is no better place.
const BEFORE_BOARD: f32 = 74.0;

/// Half the room something takes on the desk, with what turns on it, and how
/// tall it is. `None` for what goes in the breadboard.
fn room(kind: Kind) -> Option<Vec3> {
    Some(match kind {
        Kind::MotionSensor { .. } => Vec3::new(16.0, 17.0, 12.0),
        Kind::Servo => Vec3::new(20.0, 30.0, 12.0),
        Kind::Motor => Vec3::new(17.5, 31.0, 17.5),
        Kind::Lcd => Vec3::new(40.0, 13.7, 22.5),
        Kind::Oled => Vec3::new(13.7, 7.0, 16.5),
        Kind::Encoder { .. } => Vec3::new(9.5, 26.0, 20.5),
        Kind::Keypad => Vec3::new(34.5, 2.1, 46.0),
        Kind::Ws2812 => Vec3::new(25.5, 3.2, 12.6),
        _ => return None,
    })
}

/// A step on the desk, as it is after so many quarters of a turn: one to the
/// right goes to the back, as the second leg of a part does.
pub(crate) fn quarter(by: Vec3, turn: u8) -> Vec3 {
    match turn % 4 {
        0 => by,
        1 => Vec3::new(by.z, by.y, -by.x),
        2 => Vec3::new(-by.x, by.y, -by.z),
        _ => Vec3::new(-by.z, by.y, by.x),
    }
}

/// The room something takes when it stands there, turned by so many quarters.
pub(crate) fn taken(kind: Kind, stand: Vec3, turn: u8) -> Option<Body> {
    let half = quarter(room(kind)?, turn).abs();
    Some(Body {
        min: stand - half.with_y(0.0),
        max: stand + half,
    })
}

fn overlap(a: &Body, b: &Body) -> bool {
    let deep = a.max.min(b.max) - a.min.max(b.min);
    deep.x > -GAP && deep.z > -GAP
}

/// The free place nearest to its holes, for something turned by so many
/// quarters.
pub(crate) fn spot(kind: Kind, legs: &[Vec3], turn: u8, others: &[Body]) -> Vec3 {
    let center = (legs[0] + legs[legs.len() - 1]) / 2.0;
    let first = Vec3::new(center.x, 0.0, BREADBOARD.z + BREADBOARD_SIZE.1 + AWAY);
    let mut best = (f32::INFINITY, first);
    for row in 0..=16_u8 {
        for column in -60..=60_i8 {
            let aside = Vec2::new(f32::from(column), f32::from(row)) * STEP;
            let stand = first + Vec3::new(aside.x, 0.0, aside.y);
            let Some(body) = taken(kind, stand, turn) else {
                return first;
            };
            let before_board = if body.min.x < BEFORE_BOARD { 60.0 } else { 0.0 };
            // Farther than that it is out of sight, behind the panels.
            let far_right = if body.max.x > 172.0 { 60.0 } else { 0.0 };
            let cost = aside.x.abs() + aside.y * 1.2 + before_board + far_right;
            if cost < best.0 && !others.iter().any(|other| overlap(&body, other)) {
                best = (cost, stand);
            }
        }
    }
    best.1
}

/// As far as things on the desk go: where wires can reach.
const DESK: Body = Body {
    min: Vec3::new(-20.0, 0.0, -27.0),
    max: Vec3::new(196.0, 100.0, 128.0),
};
/// Where what is on a cable can stand, which goes farther to the front.
const REACH: Body = Body {
    min: DESK.min,
    max: Vec3::new(196.0, 100.0, 190.0),
};
/// How high the legs of a part start when they touch the desk.
const LEGS: f32 = 2.2;
/// From something on a cable to the end of its cable.
const CABLE: f32 = 38.0;

/// Where the legs of a part are when it lies on the desk at `stand`. What is
/// on a cable is turned whole, cable and all, by who draws it.
pub(crate) fn loose_legs(kind: Kind, stand: Vec3, turn: u8) -> Vec<Vec3> {
    // As they are in a breadboard, taken from there.
    let middle = BREADBOARD + Vec3::new(BREADBOARD_SIZE.0, 0.0, BREADBOARD_SIZE.1) / 2.0;
    let turn = if kind.stands_apart() { 0 } else { turn };
    let holes = crate::place::legs(kind, middle, turn).unwrap_or_default();
    let holes: Vec<Vec3> = holes.iter().map(|hole| terminal(*hole)).collect();
    let low = holes.iter().copied().fold(Vec3::INFINITY, Vec3::min);
    let high = holes.iter().copied().fold(Vec3::NEG_INFINITY, Vec3::max);
    let back = if kind.stands_apart() { CABLE } else { 0.0 };
    let to = (stand - Vec3::Z * back - (low + high) / 2.0).with_y(0.0);
    holes.iter().map(|hole| (hole + to).with_y(LEGS)).collect()
}

/// The free place on the desk nearest to `want`, for something that takes the
/// room `foot` around itself.
pub(crate) fn free(foot: &Body, want: Vec3, others: &[Body]) -> Vec3 {
    free_on(&DESK, foot, want, others)
}

/// The same, on that much of the desk.
fn free_on(desk: &Body, foot: &Body, want: Vec3, others: &[Body]) -> Vec3 {
    let (low, high) = (desk.min - foot.min, desk.max - foot.max);
    let want = want.clamp(low.with_y(0.0), high.max(low).with_y(0.0));
    let mut best = (f32::INFINITY, want);
    for deep in -50..=50_i8 {
        for aside in -70..=70_i8 {
            let by = Vec3::new(f32::from(aside), 0.0, f32::from(deep)) * 2.0;
            let stand = want + by;
            let far = by.length();
            let is_out = stand.x < low.x || stand.x > high.x || stand.z < low.z || stand.z > high.z;
            if far >= best.0 || is_out && far > 0.0 {
                continue;
            }
            let body = Body {
                min: foot.min + stand,
                max: foot.max + stand,
            };
            if !others.iter().any(|other| overlap(&body, other)) {
                best = (far, stand);
            }
        }
    }
    best.1
}

/// Something that stands on the desk, for it to be moved with others.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Foot {
    /// The room it takes, where it is.
    pub body: Body,
    /// Whether its legs lie there with it, plugged in nothing.
    pub is_loose: bool,
}

/// Whether all of these are on the desk, and clear of `others`, once each is
/// moved `by` that much.
pub fn have_room(feet: &[Foot], by: Vec3, others: &[Body]) -> bool {
    feet.iter().all(|foot| {
        let desk = if foot.is_loose { &DESK } else { &REACH };
        let body = Body {
            min: foot.body.min + by,
            max: foot.body.max + by,
        };
        // At the very edge it is still on it.
        let (low, high) = (desk.min - 0.01, desk.max + 0.01);
        let is_out =
            body.min.x < low.x || body.max.x > high.x || body.min.z < low.z || body.max.z > high.z;
        !is_out && !others.iter().any(|other| overlap(&body, other))
    })
}

/// How far these move, all by the same, to be where there is room for every
/// one of them: as near as there is to `want`, `None` when there is none
/// around.
pub fn slide(feet: &[Foot], want: Vec3, others: &[Body]) -> Option<Vec3> {
    let (mut low, mut high) = (Vec3::NEG_INFINITY, Vec3::INFINITY);
    for foot in feet {
        let desk = if foot.is_loose { &DESK } else { &REACH };
        low = low.max(desk.min - foot.body.min);
        high = high.min(desk.max - foot.body.max);
    }
    let want = want.max(low).min(high).with_y(0.0);
    let mut best: Option<(f32, Vec3)> = None;
    for deep in -50..=50_i8 {
        for aside in -70..=70_i8 {
            let more = Vec3::new(f32::from(aside), 0.0, f32::from(deep)) * 2.0;
            let far = more.length();
            if best.is_some_and(|(least, _)| far >= least) {
                continue;
            }
            if have_room(feet, want + more, others) {
                best = Some((far, want + more));
            }
        }
    }
    best.map(|(_, by)| by)
}

/// Where a part that stands on the desk goes when it is wanted at a point of
/// it: the free place nearest to there, and the room it takes. `None` for one
/// that stands in the breadboard.
pub fn stand_near(
    kind: Kind,
    is_loose: bool,
    turn: u8,
    want: Vec3,
    others: &[Body],
) -> Option<(Vec3, Body)> {
    let (desk, foot) = if is_loose {
        (&DESK, crate::scene::footprint(kind, turn))
    } else {
        (&REACH, taken(kind, Vec3::ZERO, turn)?)
    };
    let at = free_on(desk, &foot, want.with_y(0.0), others);
    let body = Body {
        min: foot.min + at,
        max: foot.max + at,
    };
    Some((at, body))
}

/// How far something moves aside, at most, to be turned.
const ASIDE: f32 = 45.0;

/// Where something on a cable stands once it is turned to so many quarters: as
/// near as there is room to where it stood, `None` when there is none around.
/// `beside` is the room already taken on the desk.
pub fn turned_at(kind: Kind, stood: [f64; 2], turn: u8, beside: &[Body]) -> Option<[f64; 2]> {
    let foot = taken(kind, Vec3::ZERO, turn)?;
    #[allow(clippy::cast_possible_truncation)]
    let want = Vec3::new(stood[0] as f32, 0.0, stood[1] as f32);
    let stand = free_on(&REACH, &foot, want, beside);
    let body = Body {
        min: foot.min + stand,
        max: foot.max + stand,
    };
    let fits = !beside.iter().any(|other| overlap(&body, other));
    (fits && stand.distance(want) <= ASIDE).then(|| [f64::from(stand.x), f64::from(stand.z)])
}

/// Something on the desk: where it stands, and the room it takes.
pub(crate) type Standing = Option<(Vec3, Body)>;

/// Where each part stands, in order; `None` for those that do not. Where a
/// person left it, or else the nearest free place. `fixed` is what never moves,
/// and what is locked has its place before all else.
pub(crate) fn arrange(parts: &[Part], fixed: &[Body]) -> Vec<Standing> {
    let mut stands: Vec<Standing> = vec![None; parts.len()];
    let mut others = fixed.to_vec();
    #[allow(clippy::cast_possible_truncation)]
    let left = |part: &Part| part.stand.map(|[x, z]| Vec3::new(x as f32, 0.0, z as f32));
    // First those somebody left somewhere, and of them the ones that are
    // locked there.
    let turn = |part: &Part| match (part.stand, part.locked) {
        (Some(_), true) => 0,
        (Some(_), false) => 1,
        (None, _) => 2,
    };
    for now in 0..=2 {
        for (part, stand) in parts.iter().zip(&mut stands) {
            if turn(part) != now {
                continue;
            }
            let found = if part.is_loose() {
                let foot = crate::scene::footprint(part.kind, part.turn);
                let first = Vec3::new(BREADBOARD.x + 40.0, 0.0, 80.0);
                let at = free(&foot, left(part).unwrap_or(first), &others);
                let body = Body {
                    min: foot.min + at,
                    max: foot.max + at,
                };
                Some((at, body))
            } else if part.kind.stands_apart() {
                let legs: Vec<Vec3> = part.legs.iter().map(|leg| terminal(*leg)).collect();
                let at = left(part).unwrap_or_else(|| spot(part.kind, &legs, part.turn, &others));
                taken(part.kind, at, part.turn).map(|body| (at, body))
            } else {
                None
            };
            others.extend(found.map(|(_, body)| body));
            *stand = found;
        }
    }
    stands
}

#[cfg(test)]
mod tests {
    use protobench_project::Terminal;

    use super::*;

    fn part(kind: Kind, first: u8) -> Part {
        let count = kind.legs().len();
        let legs = (0..count).map(|n| Terminal::Hole {
            row: 0,
            column: first + u8::try_from(n).unwrap(),
        });
        Part {
            id: format!("M{first}"),
            kind,
            legs: legs.collect(),
            stand: None,
            turn: 0,
            name: None,
            locked: false,
            notes: Vec::new(),
        }
    }

    #[test]
    fn side_by_side_in_the_breadboard_they_stand_apart_on_the_desk() {
        let motion = Kind::MotionSensor { moving: false };
        let mut parts = vec![
            part(Kind::Servo, 10),
            part(Kind::Motor, 13),
            part(motion, 15),
            part(Kind::Servo, 18),
            part(Kind::Motor, 21),
            part(Kind::Servo, 23),
        ];
        let apart = |parts: &[Part]| {
            let stands = arrange(parts, &[]);
            let bodies: Vec<Body> = stands.iter().map(|s| s.unwrap().1).collect();
            for (n, one) in bodies.iter().enumerate() {
                assert!(one.min.z > BREADBOARD.z + BREADBOARD_SIZE.1);
                for other in &bodies[n + 1..] {
                    assert!(!overlap(one, other), "{one:?} {other:?}");
                }
            }
            stands.iter().map(|s| s.unwrap().0).collect::<Vec<_>>()
        };
        let before = apart(&parts);
        // One left somewhere stays there, and the others make way.
        parts[5].stand = Some([130.0, 75.0]);
        let after = apart(&parts);
        assert_eq!(after[5], Vec3::new(130.0, 0.0, 75.0));
        assert_ne!(before, after);
        // Lying where another one is left, one that is locked does not move.
        let lying = |n: u16| Part {
            legs: vec![Terminal::Loose(2 * n + 1), Terminal::Loose(2 * n + 2)],
            stand: Some([130.0, 100.0]),
            ..part(Kind::Buzzer, 1)
        };
        let mut two = [lying(0), lying(1)];
        for locked in [0, 1] {
            two[locked].locked = true;
            let stands = arrange(&two, &[]);
            let at = |n: usize| stands[n].unwrap().0;
            assert_eq!(at(locked), Vec3::new(130.0, 0.0, 100.0));
            assert_ne!(at(1 - locked), at(locked));
            two[locked].locked = false;
        }
        // Turned a quarter it takes the room of its other side.
        let long = |turn: u8| {
            let mut display = part(Kind::Lcd, 13);
            display.turn = turn;
            let body = arrange(&[display], &[])[0].unwrap().1;
            body.max - body.min
        };
        assert_eq!(long(0), long(2));
        let off = (long(1).x - long(0).z)
            .abs()
            .max((long(1).z - long(0).x).abs());
        assert!(off < 1e-3, "{:?} against {:?}", long(1), long(0));
        // And it is turned about where it stood, or not at all.
        let at = [130.0, 75.0];
        assert_eq!(turned_at(Kind::Lcd, at, 1, &[]), Some(at));
        let wall = |x: f32| Body {
            min: Vec3::new(x, 0.0, -80.0),
            max: Vec3::new(x + 10.0, 20.0, 400.0),
        };
        let aside = turned_at(Kind::Lcd, at, 1, &[wall(150.0)]).unwrap();
        assert!(aside[0] < 130.0, "{aside:?}");
        let everywhere = Body {
            min: Vec3::splat(-900.0),
            max: Vec3::splat(900.0),
        };
        assert_eq!(turned_at(Kind::Lcd, at, 1, &[everywhere]), None);
        // Several move by the same: as far as wanted, or beside what is there.
        let feet = [130.0, 150.0].map(|x| Foot {
            body: taken(Kind::Oled, Vec3::new(x, 0.0, 90.0), 0).unwrap(),
            is_loose: false,
        });
        let want = Vec3::new(0.0, 0.0, 20.0);
        assert_eq!(slide(&feet, want, &[]), Some(want));
        let around = slide(&feet, want, &[feet[0].body]).unwrap();
        assert!(have_room(&feet, around, &[feet[0].body]));
        assert_ne!(around, Vec3::ZERO);
        assert_eq!(slide(&feet, want, &[everywhere]), None);
        // No farther than the desk goes.
        let edge = slide(&feet, Vec3::new(500.0, 0.0, 0.0), &[]).unwrap();
        assert!((feet[1].body.max.x + edge.x - REACH.max.x).abs() < 1e-3);
        // Alone, it is right in front of its holes.
        let alone = arrange(&[part(Kind::Motor, 13)], &[])[0].unwrap().0;
        let holes = terminal(Terminal::Hole { row: 0, column: 13 });
        assert!((alone.x - holes.x).abs() < 2.0);
    }
}
