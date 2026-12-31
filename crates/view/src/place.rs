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

/// The top of the hole or the pin a terminal is. The scene knows where loose
/// legs are.
pub fn terminal(terminal: Terminal) -> Vec3 {
    let header = |x: f32, y: f32| board(x, y).with_y(HEADER_TOP);
    let hole = |x: f32, z: f32| BREADBOARD + Vec3::new(x, BREADBOARD_TOP, z);
    match terminal {
        Terminal::Digital(n @ 0..8) => header(2500.0 - f32::from(n) * 100.0, 2000.0),
        Terminal::Digital(n) => header(1640.0 - f32::from(n - 8) * 100.0, 2000.0),
        Terminal::Analog(n) => header(2000.0 + f32::from(n) * 100.0, 100.0),
        Terminal::Ground => header(1600.0, 100.0),
        Terminal::GroundAlso(3) => header(1040.0, 2000.0),
        Terminal::GroundAlso(_) => header(1700.0, 100.0),
        // Wherever its part is: the scene knows.
        Terminal::Loose(_) => Vec3::ZERO,
        Terminal::Five => header(1500.0, 100.0),
        Terminal::Three => header(1400.0, 100.0),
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

/// How the legs of a part go into a breadboard.
enum Layout {
    /// Two, so many holes apart, any way around.
    Pair(u8),
    /// Two, on both sides of the gap and two columns apart: opposite corners
    /// of a part of four legs.
    Gap,
    /// So many, side by side.
    Row(u8),
    /// On both sides of the gap: the columns of those in front and of those
    /// behind, counting from the left.
    Across(&'static [u8], &'static [u8]),
    /// A chip over the gap, so many legs on each side: the first in front on
    /// the left, and around against the clock, as a chip counts them.
    Chip(u8),
}

fn layout(kind: Kind) -> Layout {
    match kind {
        Kind::Led { .. }
        | Kind::LightSensor { .. }
        | Kind::TemperatureSensor { .. }
        | Kind::Electrolytic { .. } => Layout::Pair(1),
        Kind::Switch { .. } | Kind::Capacitor { .. } => Layout::Pair(2),
        Kind::Diode | Kind::Buzzer | Kind::PassiveBuzzer => Layout::Pair(3),
        Kind::Resistor { .. } => Layout::Pair(4),
        Kind::Button => Layout::Gap,
        Kind::Motor => Layout::Row(2),
        Kind::Potentiometer { .. }
        | Kind::Transistor
        | Kind::MotionSensor { .. }
        | Kind::Servo
        | Kind::Ws2812 => Layout::Row(3),
        Kind::DistanceSensor { .. }
        | Kind::RgbLed
        | Kind::Lcd
        | Kind::Oled
        | Kind::Dht11 { .. }
        | Kind::Dht22 { .. } => Layout::Row(4),
        Kind::Encoder { .. } => Layout::Row(5),
        Kind::Keypad => Layout::Row(8),
        Kind::SevenSegment => Layout::Across(&[0, 1, 2, 3, 4], &[0, 1, 2, 3, 4]),
        Kind::Relay => Layout::Across(&[0, 6], &[0, 3, 6]),
        Kind::ShiftRegister => Layout::Chip(8),
    }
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
    let mut holes = match layout(kind) {
        Layout::Pair(span) => pair(span, at, turn)?.to_vec(),
        Layout::Gap => {
            // Its legs only reach across the gap.
            let first = near_column(at.x - PITCH, COLUMNS - 2);
            vec![hole(4, first), hole(5, first + 2)]
        }
        Layout::Row(count) => {
            let wide = f32::from(count - 1) * PITCH;
            let first = near_column(at.x - wide / 2.0, COLUMNS + 1 - count);
            let apart = |r: &u8| (row(*r) - at.z).abs();
            let row = (0..10).min_by(|a, b| apart(a).total_cmp(&apart(b)))?;
            (0..count).map(|n| hole(row, first + n)).collect()
        }
        Layout::Across(front, back) => {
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
        Layout::Chip(side) => {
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
    match layout(kind) {
        Layout::Pair(span) => along(row, &[0, span]),
        // Its legs only reach across the gap.
        Layout::Gap => {
            let mut holes = along(4, &[0])?;
            holes.extend(along(5, &[2])?);
            Some(holes)
        }
        Layout::Row(count) => along(row, &(0..count).collect::<Vec<_>>()),
        Layout::Across(front, back) => {
            let mut holes = along(3, front)?;
            holes.extend(along(7, back)?);
            Some(holes)
        }
        // Around against the clock: those behind are counted from the right.
        Layout::Chip(side) => {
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
    let reaches = matches!(layout(kind), Layout::Pair(span) if span >= 3);
    let inside = (1..=COLUMNS).contains(&column);
    (reaches && inside).then(|| vec![hole(5, column), hole(4, column)])
}

/// The pins of the board for the legs of a part held over a point of the
/// headers: an LED fits in two of them, side by side.
pub fn pins(kind: Kind, over: Vec3, turn: u8) -> Option<Vec<Terminal>> {
    let (count, step) = match layout(kind) {
        Layout::Pair(span) => (2, f32::from(span) * PITCH),
        Layout::Row(count) if !kind.stands_apart() => (count, PITCH),
        _ => return None,
    };
    let all = board_pins();
    let from = |first: &Terminal| -> Option<(Vec<Terminal>, f32)> {
        let start = terminal(*first);
        let leg = |n: u8| {
            let at = start + Vec3::X * step * f32::from(n);
            all.iter()
                .copied()
                .find(|p| terminal(*p).distance(at) < 0.3)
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

/// Every pin of the board a project can use.
pub(crate) fn board_pins() -> Vec<Terminal> {
    let digital = (0..14).map(Terminal::Digital);
    let analog = (0..6).map(Terminal::Analog);
    let power = [
        Terminal::Five,
        Terminal::Ground,
        Terminal::GroundAlso(2),
        Terminal::GroundAlso(3),
    ];
    digital.chain(analog).chain(power).collect()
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
    match layout(kind) {
        Layout::Pair(_) | Layout::Gap => Spread::Apart,
        Layout::Row(_) => Spread::Front,
        Layout::Across(..) | Layout::Chip(_) => Spread::Both,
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
    fn parts_snap_to_holes_they_fit() {
        let name = |t: Terminal| t.to_string();
        let over = |a: &str, b: &str| {
            let at = |n| terminal(Terminal::parse(n).unwrap());
            (at(a) + at(b)) / 2.0 + Vec3::new(0.4, 0.0, -0.5)
        };
        let resistor = Kind::Resistor { ohms: 220.0 };
        let snapped = |kind, at, turn| {
            let all = legs(kind, at, turn).unwrap();
            all.into_iter().map(name).collect::<Vec<_>>()
        };
        assert_eq!(snapped(resistor, over("c8", "c12"), 0), ["c8", "c12"]);
        assert_eq!(snapped(resistor, over("c8", "c12"), 2), ["c12", "c8"]);
        let led = Kind::Led {
            color: protobench_project::LedColor::Red,
        };
        assert_eq!(snapped(led, over("d12", "d13"), 0), ["d12", "d13"]);
        assert_eq!(snapped(led, over("a12", "B+12"), 1), ["B+12", "a12"]);
        assert_eq!(snapped(Kind::Button, over("e20", "f22"), 0), ["e20", "f22"]);
        assert_eq!(snapped(Kind::Button, over("a20", "a22"), 2), ["f22", "e20"]);
        // Its four legs are always in the breadboard.
        assert_eq!(snapped(Kind::Button, over("e1", "f1"), 0), ["e1", "f3"]);
        assert_eq!(snapped(Kind::Button, over("e30", "f30"), 0), ["e28", "f30"]);
        assert_eq!(
            snapped(Kind::Transistor, over("c8", "c10"), 0),
            ["c8", "c9", "c10"]
        );
        assert_eq!(
            snapped(Kind::Relay, over("d14", "h20"), 2),
            ["h20", "h14", "d20", "d17", "d14"]
        );
        // A chip sits over the gap wherever it is held, pin 1 in front on
        // the left and the last one behind it.
        let chip = [
            "e10", "e11", "e12", "e13", "e14", "e15", "e16", "e17", "f17", "f16", "f15", "f14",
            "f13", "f12", "f11", "f10",
        ];
        assert_eq!(snapped(Kind::ShiftRegister, over("b13", "b14"), 0), chip);
        let turned = snapped(Kind::ShiftRegister, over("h13", "h14"), 2);
        assert_eq!(turned[..8], chip[8..]);
        assert_eq!(turned[8..], chip[..8]);
        let at_the_end = snapped(Kind::ShiftRegister, over("e29", "e30"), 0);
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
            Kind::Resistor { ohms: 1.0 },
            Kind::Led {
                color: protobench_project::LedColor::Red,
            },
            Kind::Diode,
            Kind::Switch { closed: false },
            Kind::Button,
            Kind::Motor,
            Kind::Transistor,
            Kind::RgbLed,
            Kind::SevenSegment,
            Kind::Relay,
            Kind::ShiftRegister,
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
        let led = Kind::Led {
            color: protobench_project::LedColor::Red,
        };
        let at = |name| terminal(Terminal::parse(name).unwrap());
        let over = (at("D13") + at("GND3")) / 2.0 + Vec3::new(0.5, -3.0, 1.0);
        let names = |turn| {
            let all = pins(led, over, turn).unwrap();
            all.iter().map(ToString::to_string).collect::<Vec<_>>()
        };
        assert_eq!(names(0), ["GND3", "D13"]);
        assert_eq!(names(2), ["D13", "GND3"]);
        assert_eq!(pins(led, Vec3::new(30.0, 0.0, 25.0), 0), None);
        assert_eq!(pins(Kind::Relay, over, 0), None);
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
            Kind::PassiveBuzzer,
            Kind::RgbLed,
            Kind::SevenSegment,
            Kind::Relay,
            Kind::ShiftRegister,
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
