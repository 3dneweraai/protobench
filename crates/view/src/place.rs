//! Where things are on the desk.

use glam::Vec3;
use protobench_project::Terminal;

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
}
