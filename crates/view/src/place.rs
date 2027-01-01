//! Where things are on the desk.

use glam::Vec3;
use protobench_library::Holes;
use protobench_project::{Board, COLUMNS, Kind, Terminal};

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

/// A point on a board beside the breadboard, in mils from its own bottom left
/// corner. They all end where the Uno does, and the breadboard stays where it
/// is: one that is wider goes on to the left.
pub(crate) fn beside(on: Board, [x, y]: [u16; 2]) -> Vec3 {
    let [uno, wide] = [Board::default(), on].map(|board| f32::from(board.package().size[0]));
    board(uno - wide + f32::from(x), f32::from(y))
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

/// The top of a hole of the breadboard. A pin is where the board has it:
/// [`place_on`] knows, and here it is taken for one of an Uno. The scene knows
/// where loose legs are.
pub fn terminal(terminal: Terminal) -> Vec3 {
    let hole = |x: f32, z: f32| BREADBOARD + Vec3::new(x, BREADBOARD_TOP, z);
    match terminal {
        // Wherever its part is: the scene knows.
        Terminal::Loose(_) => Vec3::ZERO,
        Terminal::Hole { row: r, column: c } => hole(column(c), row(r)),
        Terminal::Rail {
            top,
            plus,
            column: c,
        } => hole(column(c), rail(top, plus)),
        pin => on_header(Board::default(), pin).unwrap_or_default(),
    }
}

/// The top of a pin of a board that is beside the breadboard.
fn on_header(board: Board, pin: Terminal) -> Option<Vec3> {
    let pin = board.package().pin(&pin.to_string())?;
    Some(beside(board, pin.at).with_y(HEADER_TOP))
}

/// The top of a hole, or of a pin of this board: of one that stands on the
/// breadboard it is where the pin goes through the board.
pub fn place_on(board: Board, at: Terminal) -> Vec3 {
    if let Some(hole) = board.seat(at) {
        return terminal(hole) + Vec3::Y * top_of(board);
    }
    let pin = at.is_on_board().then(|| on_header(board, at)).flatten();
    pin.unwrap_or_else(|| terminal(at))
}

/// How high the top of a board is over the holes it stands in.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn top_of(board: Board) -> f32 {
    board.package().top as f32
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

/// How the legs of a part go into a breadboard.
fn holes(kind: Kind) -> &'static Holes {
    &kind.package().stands.holes
}

/// How many legs a part has: a few.
fn count(kind: Kind) -> u8 {
    u8::try_from(kind.legs().len()).unwrap_or(u8::MAX)
}

/// Whether what is held over a point goes in the breadboard, and not on the
/// desk beside it.
pub fn is_over_breadboard(point: Vec3) -> bool {
    let at = point - BREADBOARD;
    let edge = 3.0;
    (-edge..BREADBOARD_SIZE.0 + edge).contains(&at.x)
        && (-edge..BREADBOARD_SIZE.1 + edge).contains(&at.z)
}

/// The holes for the legs of a part held over a point, turned by quarters: with
/// 0 its second leg is to the right, with 1 it is at the back. `None` away from
/// the breadboard.
pub fn legs(kind: Kind, over: Vec3, turn: u8) -> Option<Vec<Terminal>> {
    let at = over - BREADBOARD;
    if !is_over_breadboard(over) {
        return None;
    }
    let mut holes = match holes(kind) {
        Holes::Pair(span) => pair(*span, at, turn)?.to_vec(),
        Holes::Gap => {
            // Its legs only reach across the gap.
            let first = near_column(at.x - PITCH, COLUMNS - 2);
            vec![hole(4, first), hole(5, first + 2)]
        }
        Holes::Row => {
            let count = count(kind);
            let wide = f32::from(count - 1) * PITCH;
            let first = near_column(at.x - wide / 2.0, COLUMNS + 1 - count);
            let apart = |r: &u8| (row(*r) - at.z).abs();
            let row = (0..10).min_by(|a, b| apart(a).total_cmp(&apart(b)))?;
            (0..count).map(|n| hole(row, first + n)).collect()
        }
        Holes::Across(front, back) => {
            let last = front.iter().chain(back).copied().max()?;
            let wide = f32::from(last) * PITCH;
            let first = near_column(at.x - wide / 2.0, COLUMNS - last);
            let is_turned = turn % 4 >= 2;
            let place = |n: &u8, is_front: bool| {
                // Half a turn swaps the sides, and left and right.
                let column = if is_turned { last - n } else { *n };
                hole(if is_front == is_turned { 7 } else { 3 }, first + column)
            };
            let front = front.iter().map(|n| place(n, true));
            return Some(front.chain(back.iter().map(|n| place(n, false))).collect());
        }
        Holes::Chip => {
            let side = count(kind) / 2;
            let wide = f32::from(side - 1) * PITCH;
            let first = near_column(at.x - wide / 2.0, COLUMNS + 1 - side);
            let is_turned = turn % 4 >= 2;
            let place = |n: u8| {
                // The far side is counted from the right.
                let is_front = n < side;
                let column = if is_front { n } else { 2 * side - 1 - n };
                // Half a turn swaps the sides, and left and right.
                let column = if is_turned { side - 1 - column } else { column };
                hole(if is_front == is_turned { 5 } else { 4 }, first + column)
            };
            return Some((0..2 * side).map(place).collect());
        }
    };
    if turn % 4 >= 2 {
        holes.reverse();
    }
    Some(holes)
}

/// The holes for the legs of a part whose first leg goes in a column, lying
/// along a row where it lies along one: what [`legs`] gives it when it is held
/// over the middle of them, unturned. `None` where it does not fit.
pub fn fit(kind: Kind, row: u8, column: u8) -> Option<Vec<Terminal>> {
    let at = |row: u8, column: u8| (1..=COLUMNS).contains(&column).then(|| hole(row, column));
    let along = |row: u8, steps: &[u8]| -> Option<Vec<Terminal>> {
        let holes = steps.iter().map(|n| at(row, column.checked_add(*n)?));
        holes.collect()
    };
    if row >= 10 {
        return None;
    }
    match holes(kind) {
        Holes::Pair(span) => along(row, &[0, *span]),
        // Its legs only reach across the gap.
        Holes::Gap => {
            let mut holes = along(4, &[0])?;
            holes.extend(along(5, &[2])?);
            Some(holes)
        }
        Holes::Row => along(row, &(0..count(kind)).collect::<Vec<_>>()),
        Holes::Across(front, back) => {
            let mut holes = along(3, front)?;
            holes.extend(along(7, back)?);
            Some(holes)
        }
        // Around against the clock: those behind are counted from the right.
        Holes::Chip => {
            let side = count(kind) / 2;
            let front: Vec<u8> = (0..side).collect();
            let back: Vec<u8> = (0..side).rev().collect();
            let mut holes = along(4, &front)?;
            holes.extend(along(5, &back)?);
            Some(holes)
        }
    }
}

/// The holes for a part of two legs standing across the gap of the breadboard
/// in a column, its first leg behind: the way a resistor takes the least room.
/// `None` for what does not reach across.
pub fn fit_across(kind: Kind, column: u8) -> Option<Vec<Terminal>> {
    let reaches = matches!(holes(kind), Holes::Pair(span) if *span >= 3);
    let inside = (1..=COLUMNS).contains(&column);
    (reaches && inside).then(|| vec![hole(5, column), hole(4, column)])
}

/// The pins of a board for the legs of a part held over a point of its
/// headers: an LED fits in two of them, side by side. None of a board that
/// stands on the breadboard.
pub fn pins(board: Board, kind: Kind, over: Vec3, turn: u8) -> Option<Vec<Terminal>> {
    let (count, step) = match holes(kind) {
        Holes::Pair(span) => (2, f32::from(*span) * PITCH),
        Holes::Row if !kind.stands_apart() => (count(kind), PITCH),
        _ => return None,
    };
    let all = board_pins(board);
    let from = |(_, start): &(Terminal, Vec3)| -> Option<(Vec<Terminal>, f32)> {
        let start = *start;
        let leg = |n: u8| {
            let at = start + Vec3::X * step * f32::from(n);
            let pin = all.iter().find(|(_, pin)| pin.distance(at) < 0.3);
            pin.map(|(pin, _)| *pin)
        };
        let legs: Vec<Terminal> = (0..count).map(leg).collect::<Option<_>>()?;
        let middle = start + Vec3::X * step * f32::from(count - 1) / 2.0;
        let away = (middle - over).with_y(0.0).abs();
        (away.x < 6.0 && away.z < 3.5).then_some((legs, away.x))
    };
    let near = all.iter().filter_map(from);
    let (mut legs, _) = near.min_by(|a, b| a.1.total_cmp(&b.1))?;
    if turn % 4 >= 2 {
        legs.reverse();
    }
    Some(legs)
}

/// Every pin of the headers of a board that a project can use, and its top.
/// None of one that stands on the breadboard: its pins are in the holes.
pub(crate) fn board_pins(board: Board) -> Vec<(Terminal, Vec3)> {
    if board.is_on_breadboard() {
        return Vec::new();
    }
    let used = board.package().pins.iter().filter(|pin| pin.is_used());
    used.filter_map(|pin| {
        let top = beside(board, pin.at).with_y(HEADER_TOP);
        Some((Terminal::parse(&pin.name)?, top))
    })
    .collect()
}

/// Which way the end of each leg goes when they are loose.
pub(crate) enum Spread {
    /// The two of them apart from each other.
    Apart,
    /// All to the front, side by side.
    Front,
    /// To the front and to the back.
    Both,
}

pub(crate) fn spread(kind: Kind) -> Spread {
    match holes(kind) {
        Holes::Pair(_) | Holes::Gap => Spread::Apart,
        Holes::Row => Spread::Front,
        Holes::Across(..) | Holes::Chip => Spread::Both,
    }
}

fn hole(row: u8, column: u8) -> Terminal {
    Terminal::Hole { row, column }
}

/// The column nearest to a point, up to `last`.
fn near_column(x: f32, last: u8) -> u8 {
    // Clamped to the breadboard, so it fits.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let column = ((x - column(1)) / PITCH + 1.0)
        .round()
        .clamp(1.0, f32::from(last)) as u8;
    column
}

/// Two holes `span` apart, from left to right or from front to back.
fn pair(span: u8, at: Vec3, turn: u8) -> Option<[Terminal; 2]> {
    let on = |line: Option<(bool, bool)>, row: u8, column: u8| match line {
        Some((top, plus)) => Terminal::Rail { top, plus, column },
        None => hole(row, column),
    };
    let rows = (0..10).map(|r| (row(r), None, r));
    let rails = [(true, true), (true, false), (false, true), (false, false)]
        .map(|side| (rail(side.0, side.1), Some(side), 0));
    let lines: Vec<_> = rows.chain(rails).collect();
    let apart = f32::from(span) * PITCH;
    if turn.is_multiple_of(2) {
        let by =
            |a: &&(f32, _, _), b: &&(f32, _, _)| (a.0 - at.z).abs().total_cmp(&(b.0 - at.z).abs());
        let (_, line, row) = lines.iter().min_by(by).copied()?;
        let first = near_column(at.x - apart / 2.0, COLUMNS - span);
        return Some([on(line, row, first), on(line, row, first + span)]);
    }
    // From front to back only the gap and the way to a rail part two holes. The
    // nearest such pair wins: legs bend a little.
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
    Some([on(a.1, a.2, column), on(b.1, b.2, column)])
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
    fn the_pins_of_a_board_are_where_its_folder_has_them() {
        let uno = Board::default();
        for (name, x, y) in [
            ("D0", 2_500.0, 2_000.0),
            ("D7", 1_800.0, 2_000.0),
            ("D8", 1_640.0, 2_000.0),
            ("D13", 1_140.0, 2_000.0),
            ("GND3", 1_040.0, 2_000.0),
            ("3V3", 1_400.0, 100.0),
            ("5V", 1_500.0, 100.0),
            ("GND", 1_600.0, 100.0),
            ("GND2", 1_700.0, 100.0),
            ("A0", 2_000.0, 100.0),
            ("A5", 2_500.0, 100.0),
        ] {
            let pin = Terminal::parse(name).unwrap();
            let there = board(x, y).with_y(HEADER_TOP);
            assert!(place_on(uno, pin).distance(there) < 1e-3, "{name}");
            assert_eq!(terminal(pin), place_on(uno, pin), "{name}");
        }
        assert_eq!(board_pins(uno).len(), 24);
        // Those of a Nano are in the holes.
        assert_eq!(board_pins(Board::named("nano").unwrap()), []);
    }

    #[test]
    fn parts_snap_to_holes_they_fit() {
        let name = |t: Terminal| t.to_string();
        let over = |a: &str, b: &str| {
            let at = |n| terminal(Terminal::parse(n).unwrap());
            (at(a) + at(b)) / 2.0 + Vec3::new(0.4, 0.0, -0.5)
        };
        let resistor = Kind::ours("resistor").with("ohms", 220.0);
        let snapped = |kind, at, turn| {
            let all = legs(kind, at, turn).unwrap();
            all.into_iter().map(name).collect::<Vec<_>>()
        };
        assert_eq!(snapped(resistor, over("c8", "c12"), 0), ["c8", "c12"]);
        assert_eq!(snapped(resistor, over("c8", "c12"), 2), ["c12", "c8"]);
        let led = Kind::ours("led").with_chosen("color", "red");
        assert_eq!(snapped(led, over("d12", "d13"), 0), ["d12", "d13"]);
        assert_eq!(snapped(led, over("a12", "B+12"), 1), ["B+12", "a12"]);
        assert_eq!(
            snapped(Kind::ours("button"), over("e20", "f22"), 0),
            ["e20", "f22"]
        );
        assert_eq!(
            snapped(Kind::ours("button"), over("a20", "a22"), 2),
            ["f22", "e20"]
        );
        // Its four legs are always in the breadboard.
        assert_eq!(
            snapped(Kind::ours("button"), over("e1", "f1"), 0),
            ["e1", "f3"]
        );
        assert_eq!(
            snapped(Kind::ours("button"), over("e30", "f30"), 0),
            ["e28", "f30"]
        );
        assert_eq!(
            snapped(Kind::ours("transistor"), over("c8", "c10"), 0),
            ["c8", "c9", "c10"]
        );
        assert_eq!(
            snapped(Kind::ours("relay"), over("d14", "h20"), 2),
            ["h20", "h14", "d20", "d17", "d14"]
        );
        // A chip sits over the gap wherever it is held, pin 1 in front on
        // the left and the last one behind it.
        let chip = [
            "e10", "e11", "e12", "e13", "e14", "e15", "e16", "e17", "f17", "f16", "f15", "f14",
            "f13", "f12", "f11", "f10",
        ];
        assert_eq!(
            snapped(Kind::ours("shift_register"), over("b13", "b14"), 0),
            chip
        );
        let turned = snapped(Kind::ours("shift_register"), over("h13", "h14"), 2);
        assert_eq!(turned[..8], chip[8..]);
        assert_eq!(turned[8..], chip[..8]);
        let at_the_end = snapped(Kind::ours("shift_register"), over("e29", "e30"), 0);
        assert_eq!(
            (at_the_end[0].as_str(), at_the_end[8].as_str()),
            ("e23", "f30")
        );
        assert_eq!(legs(led, Vec3::new(20.0, 8.0, 20.0), 0), None);
    }

    #[test]
    fn a_part_fits_where_a_hand_would_put_it() {
        // One of each way legs go in.
        let kinds = [
            Kind::ours("resistor").with("ohms", 1.0),
            Kind::ours("led").with_chosen("color", "red"),
            Kind::ours("diode"),
            Kind::ours("switch").with("closed", 0.0),
            Kind::ours("button"),
            Kind::ours("motor"),
            Kind::ours("transistor"),
            Kind::ours("rgb_led"),
            Kind::ours("seven_segment"),
            Kind::ours("relay"),
            Kind::ours("shift_register"),
        ];
        for kind in kinds {
            let mut fitted = 0;
            for (row, column) in (0..10).flat_map(|row| (1..=COLUMNS).map(move |c| (row, c))) {
                let Some(holes) = fit(kind, row, column) else {
                    continue;
                };
                fitted += 1;
                let sum: Vec3 = holes.iter().map(|hole| terminal(*hole)).sum();
                #[allow(clippy::cast_precision_loss)]
                let middle = sum / holes.len() as f32;
                assert_eq!(
                    legs(kind, middle, 0),
                    Some(holes),
                    "{kind:?} at {row} {column}"
                );
            }
            assert!(fitted > 20, "{kind:?}");
        }
    }

    #[test]
    fn an_led_fits_in_the_pins_of_the_board() {
        let led = Kind::ours("led").with_chosen("color", "red");
        let at = |name| terminal(Terminal::parse(name).unwrap());
        let over = (at("D13") + at("GND3")) / 2.0 + Vec3::new(0.5, -3.0, 1.0);
        let names = |turn| {
            let all = pins(Board::default(), led, over, turn).unwrap();
            all.iter().map(ToString::to_string).collect::<Vec<_>>()
        };
        assert_eq!(names(0), ["GND3", "D13"]);
        assert_eq!(names(2), ["D13", "GND3"]);
        assert_eq!(
            pins(Board::default(), led, Vec3::new(30.0, 0.0, 25.0), 0),
            None
        );
        assert_eq!(pins(Board::default(), Kind::ours("relay"), over, 0), None);
    }

    #[test]
    fn wherever_a_part_is_held_its_legs_are_not_joined() {
        let kinds = [
            Kind::ours("resistor").with("ohms", 1.0),
            Kind::ours("diode"),
            Kind::ours("button"),
            Kind::ours("switch").with("closed", 0.0),
            Kind::ours("light_sensor").with("light", 0.5),
            Kind::ours("buzzer"),
            Kind::ours("passive_buzzer"),
            Kind::ours("rgb_led"),
            Kind::ours("seven_segment"),
            Kind::ours("relay"),
            Kind::ours("shift_register"),
        ];
        for kind in kinds {
            for turn in 0..4 {
                for x in 0..45_u8 {
                    for z in 0..30_u8 {
                        let at = Vec3::new(f32::from(x) * 2.0, 0.0, f32::from(z) * 2.0);
                        let Some(all) = legs(kind, BREADBOARD + at, turn) else {
                            continue;
                        };
                        let [a, b] = [all[0], all[1]];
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
