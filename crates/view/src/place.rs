//! Where things are on the desk.

use glam::Vec3;
use protobench_project::{COLUMNS, Kind, Terminal};

/// The board, as wide and as deep as an Uno.
pub(crate) const BOARD: (f32, f32) = (68.6, 53.3);
/// Top of the board's surface, on its feet.
pub(crate) const BOARD_TOP: f32 = 5.0;
/// Top of the headers.
pub(crate) const HEADER_TOP: f32 = BOARD_TOP + 8.5;

/// The breadboard's corner, size and top.
pub(crate) const BREADBOARD: Vec3 = Vec3::new(84.0, 0.0, -0.6);
pub(crate) const BREADBOARD_SIZE: (f32, f32) = (83.5, 54.5);
pub(crate) const BREADBOARD_TOP: f32 = 8.5;

pub(crate) const PITCH: f32 = 2.54;

/// A point on the board from its drawing, in mils from the bottom left corner.
pub(crate) fn board(x: f32, y: f32) -> Vec3 {
    Vec3::new(x * 0.0254, BOARD_TOP, BOARD.1 - y * 0.0254)
}

/// Depth of a breadboard row from its top edge: rows count from `a`.
pub(crate) fn row(row: u8) -> f32 {
    let from_gap = if row < 5 {
        3.81 + f32::from(4 - row) * PITCH
    } else {
        -3.81 - f32::from(row - 5) * PITCH
    };
    BREADBOARD_SIZE.1 / 2.0 + from_gap
}

/// Depth of a rail from the breadboard's top edge.
pub(crate) fn rail(top: bool, plus: bool) -> f32 {
    let from_edge = if plus == top { 3.2 } else { 3.2 + PITCH };
    if top {
        from_edge
    } else {
        BREADBOARD_SIZE.1 - from_edge
    }
}

pub(crate) fn column(column: u8) -> f32 {
    4.92 + f32::from(column.saturating_sub(1)) * PITCH
}

/// The top of the hole a terminal is.
pub(crate) fn terminal(terminal: Terminal) -> Vec3 {
    let header = |x: f32, y: f32| board(x, y).with_y(HEADER_TOP);
    let hole = |x: f32, z: f32| BREADBOARD + Vec3::new(x, BREADBOARD_TOP, z);
    match terminal {
        Terminal::Digital(n @ 0..8) => header(2500.0 - f32::from(n) * 100.0, 2000.0),
        Terminal::Digital(n) => header(1640.0 - f32::from(n - 8) * 100.0, 2000.0),
        Terminal::Analog(n) => header(2000.0 + f32::from(n) * 100.0, 100.0),
        Terminal::Ground => header(1600.0, 100.0),
        Terminal::Five => header(1500.0, 100.0),
        Terminal::Hole { row: r, column: c } => hole(column(c), row(r)),
        Terminal::Rail {
            top,
            plus,
            column: c,
        } => hole(column(c), rail(top, plus)),
    }
}

/// The hole of the breadboard nearest to a point on its top, if it is close.
pub(crate) fn hole_at(point: Vec3) -> Option<Terminal> {
    let at = point - BREADBOARD;
    let rows = (0..10).map(|r| (self::row(r), None, r));
    let rails = [(true, true), (true, false), (false, true), (false, false)]
        .map(|side| (rail(side.0, side.1), Some(side), 0));
    let near = |a: f32, b: f32| (a - b).abs() <= PITCH / 2.0;
    let column = (1..=protobench_project::COLUMNS).find(|c| near(self::column(*c), at.x))?;
    let (_, rail, row) = rows.chain(rails).find(|(z, ..)| near(*z, at.z))?;
    Some(match rail {
        Some((top, plus)) => Terminal::Rail { top, plus, column },
        None => Terminal::Hole { row, column },
    })
}

/// How far apart the legs of a part go, in holes.
pub fn span(kind: Kind) -> u8 {
    match kind {
        Kind::Led { .. } | Kind::LightSensor { .. } => 1,
        Kind::Switch { .. } => 2,
        Kind::Diode | Kind::Buzzer | Kind::Button => 3,
        Kind::Resistor { .. } => 4,
    }
}

/// The holes for the legs of a part held over a point, turned by quarters: with
/// 0 its second leg is to the right, with 1 it is at the back. `None` away from
/// the breadboard.
pub fn legs(kind: Kind, over: Vec3, turn: u8) -> Option<[Terminal; 2]> {
    let at = over - BREADBOARD;
    let edge = 3.0;
    let inside = (-edge..BREADBOARD_SIZE.0 + edge).contains(&at.x)
        && (-edge..BREADBOARD_SIZE.1 + edge).contains(&at.z);
    if !inside {
        return None;
    }
    let near_column = |x: f32, last: u8| {
        // Clamped to the breadboard, so it fits.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let column = ((x - column(1)) / PITCH + 1.0)
            .round()
            .clamp(1.0, f32::from(last)) as u8;
        column
    };
    let on = |line: Option<(bool, bool)>, row: u8, column: u8| match line {
        Some((top, plus)) => Terminal::Rail { top, plus, column },
        None => Terminal::Hole { row, column },
    };
    if matches!(kind, Kind::Button) {
        // Its legs only reach across the gap.
        let column = near_column(at.x, COLUMNS - 1).max(2);
        let holes = [4, 5].map(|row| Terminal::Hole { row, column });
        return Some(if turn % 4 < 2 {
            holes
        } else {
            [holes[1], holes[0]]
        });
    }
    let rows = (0..10).map(|r| (row(r), None, r));
    let rails = [(true, true), (true, false), (false, true), (false, false)]
        .map(|side| (rail(side.0, side.1), Some(side), 0));
    let lines: Vec<_> = rows.chain(rails).collect();
    let apart = f32::from(span(kind)) * PITCH;
    let nearest = |z: f32| {
        let by = |a: &&(f32, _, _), b: &&(f32, _, _)| (a.0 - z).abs().total_cmp(&(b.0 - z).abs());
        lines.iter().min_by(by).copied()
    };
    let holes = if turn.is_multiple_of(2) {
        let (_, line, row) = nearest(at.z)?;
        let first = near_column(at.x - apart / 2.0, COLUMNS - span(kind));
        [on(line, row, first), on(line, row, first + span(kind))]
    } else {
        // From front to back only the gap and the way to a rail part two holes.
        // The nearest such pair wins: legs bend a little.
        let column = near_column(at.x, COLUMNS);
        let pairs = lines
            .iter()
            .flat_map(|a| lines.iter().map(move |b| (*a, *b)));
        let miss = |(a, b): &((f32, _, _), (f32, _, _))| {
            let stretch = ((a.0 - b.0) - apart).abs();
            stretch * 0.3 + (f32::midpoint(a.0, b.0) - at.z).abs()
        };
        let joined = |(a, b): &((f32, _, u8), (f32, _, u8))| {
            on(a.1, a.2, column).is_joined_to(on(b.1, b.2, column))
        };
        let (a, b) = pairs
            .filter(|pair| !joined(pair) && pair.0.0 - pair.1.0 > PITCH * 0.9)
            .min_by(|a, b| miss(a).total_cmp(&miss(b)))?;
        [on(a.1, a.2, column), on(b.1, b.2, column)]
    };
    Some(if turn % 4 < 2 {
        holes
    } else {
        [holes[1], holes[0]]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holes_are_a_tenth_of_an_inch_apart() {
        let at = |name| terminal(Terminal::parse(name).unwrap());
        assert!((at("a1").distance(at("a2")) - PITCH).abs() < 1e-3);
        assert!((at("a1").distance(at("b1")) - PITCH).abs() < 1e-3);
        assert!((at("e1").distance(at("f1")) - 3.0 * PITCH).abs() < 1e-3);
        assert!((at("D7").distance(at("D8")) - 1.6 * PITCH).abs() < 1e-3);
        for name in ["a1", "e30", "f7", "j12", "T+4", "T-4", "B+30", "B-1"] {
            let hole = Terminal::parse(name).unwrap();
            assert_eq!(hole_at(terminal(hole)), Some(hole));
        }
        // Row a is the one closest to the person.
        assert!(at("a1").z > at("j1").z && at("B-1").z > at("a1").z);
    }

    #[test]
    fn parts_snap_to_holes_they_fit() {
        let name = |t: Terminal| t.to_string();
        let over = |a: &str, b: &str| {
            let at = |n| terminal(Terminal::parse(n).unwrap());
            (at(a) + at(b)) / 2.0 + Vec3::new(0.4, 0.0, -0.5)
        };
        let resistor = Kind::Resistor { ohms: 220.0 };
        let snapped = |kind, at, turn| legs(kind, at, turn).unwrap().map(name);
        assert_eq!(snapped(resistor, over("c8", "c12"), 0), ["c8", "c12"]);
        assert_eq!(snapped(resistor, over("c8", "c12"), 2), ["c12", "c8"]);
        let led = Kind::Led {
            color: protobench_project::LedColor::Red,
        };
        assert_eq!(snapped(led, over("d12", "d13"), 0), ["d12", "d13"]);
        assert_eq!(snapped(led, over("a12", "B+12"), 1), ["B+12", "a12"]);
        assert_eq!(snapped(Kind::Button, over("e20", "f20"), 0), ["e20", "f20"]);
        assert_eq!(legs(led, Vec3::new(20.0, 8.0, 20.0), 0), None);
    }

    #[test]
    fn wherever_a_part_is_held_its_legs_are_not_joined() {
        let kinds = [
            Kind::Resistor { ohms: 1.0 },
            Kind::Diode,
            Kind::Button,
            Kind::Switch { closed: false },
            Kind::LightSensor { light: 0.5 },
            Kind::Buzzer,
        ];
        for kind in kinds {
            for turn in 0..4 {
                for x in 0..45_u8 {
                    for z in 0..30_u8 {
                        let at = Vec3::new(f32::from(x) * 2.0, 0.0, f32::from(z) * 2.0);
                        let Some([a, b]) = legs(kind, BREADBOARD + at, turn) else {
                            continue;
                        };
                        let rail = |t| matches!(t, Terminal::Rail { .. });
                        // Along a rail both holes are the same line, and the
                        // project refuses it.
                        assert!(!a.is_joined_to(b) || rail(a) && rail(b), "{a} {b}");
                    }
                }
            }
        }
    }
}
