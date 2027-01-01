//! Where several parts go when they are moved together.
//!
//! They keep their arrangement: every leg moves by the same, and has to be
//! over a hole or a pin there. The two halves of the breadboard and its rails
//! are whole holes apart, so what is on one side of the gap fits on the other
//! too. What the breadboard joins between them stays joined, and nothing else
//! gets to be: a move that would make another circuit of them is none. And
//! what stands over the gap stays over it, for its legs only reach across.

use glam::Vec3;
use protobench_project::{COLUMNS, Project, Terminal};

use crate::place::{board_pins, hole_at, place_on, terminal};

/// How far from the middle of a hole a leg still goes in it, in millimeters.
const NEAR: f32 = 0.5;

/// A move of several parts.
#[derive(Debug, Clone, PartialEq)]
pub struct Shift {
    /// How far, on the desk.
    pub by: Vec3,
    /// Where the legs of each go, in the order they were given.
    pub legs: Vec<Vec<Terminal>>,
}

/// The move nearest to `want` that takes every leg to a hole or a pin.
/// Whether something is there already is not its business.
pub fn shift_to(legs: &[Vec<Terminal>], want: Vec3, on: &Project) -> Option<Shift> {
    first(legs, on, |by| Some(by.distance(want)))
}

/// Every move that takes each leg to a hole or a pin, the shortest first, and
/// none that leaves them where they are.
pub fn shifts(legs: &[Vec<Terminal>], on: &Project) -> Vec<Shift> {
    let far = |by: Vec3| Some(by.length()).filter(|far| *far > NEAR);
    ways(legs, on, far).collect()
}

/// The same, straight along `way`, of length 1, and as long as possible to
/// `far`: over the gap there is no hole, and it goes on to the next one.
pub fn shift_along(legs: &[Vec<Terminal>], way: Vec3, far: f32, on: &Project) -> Option<Shift> {
    first(legs, on, |by| {
        let along = by.dot(way);
        let aside = (by - way * along).length();
        // Of two as good, the shorter one.
        let cost = (along - far).abs() + along * 1e-3;
        (aside < NEAR && along > NEAR).then_some(cost)
    })
}

/// The hole or the pin at a point.
fn socket(at: Vec3, on: &Project, pins: &[(Terminal, Vec3)]) -> Option<Terminal> {
    let near = |end: Vec3| (end - at).with_y(0.0).length() < NEAR;
    let hole = on.breadboard.then(|| hole_at(at)).flatten();
    let hole = hole.filter(|hole| near(terminal(*hole)));
    let hole = hole.filter(|hole| !on.board.is_over(*hole));
    hole.or_else(|| {
        let pin = pins.iter().find(|(_, pin)| near(*pin));
        pin.map(|(pin, _)| *pin)
    })
}

/// The move that costs the least, of those every leg can make.
fn first(
    legs: &[Vec<Terminal>],
    on: &Project,
    cost: impl Fn(Vec3) -> Option<f32>,
) -> Option<Shift> {
    ways(legs, on, cost).next()
}

/// The moves every leg can make, the one that costs the least first.
fn ways(
    legs: &[Vec<Terminal>],
    on: &Project,
    cost: impl Fn(Vec3) -> Option<f32>,
) -> impl Iterator<Item = Shift> {
    let all: Vec<Terminal> = legs.iter().flatten().copied().collect();
    let places: Vec<Vec3> = all.iter().map(|leg| place_on(on.board, *leg)).collect();
    let start = places.first().copied();
    let pins = board_pins(on.board);
    let holes = (0..10).flat_map(|row| (1..=COLUMNS).map(move |column| (row, column)));
    let holes = holes.map(|(row, column)| Terminal::Hole { row, column });
    let sides = [(true, true), (true, false), (false, true), (false, false)];
    let rails = sides.into_iter().flat_map(|(top, plus)| {
        (1..=COLUMNS).map(move |column| Terminal::Rail { top, plus, column })
    });
    let ends = holes.chain(rails).filter(|_| on.breadboard);
    let mut ways: Vec<(f32, Vec3)> = ends
        .map(terminal)
        .chain(pins.iter().map(|(_, pin)| *pin))
        .filter_map(|end| {
            let by = (end - start?).with_y(0.0);
            Some((cost(by)?, by))
        })
        .collect();
    ways.sort_by(|a, b| a.0.total_cmp(&b.0));
    ways.into_iter().filter_map(move |(_, by)| {
        let there = places.iter().map(|leg| socket(*leg + by, on, &pins));
        let there: Vec<Terminal> = there.collect::<Option<_>>()?;
        if !are_joined_alike(&all, &there) {
            return None;
        }
        let mut left = there.into_iter();
        let there = legs
            .iter()
            .map(|one| left.by_ref().take(one.len()).collect());
        let there: Vec<Vec<Terminal>> = there.collect();
        let mut both = legs.iter().zip(&there);
        let stays = both.all(|(here, there)| !is_over_gap(here) || is_over_gap(there));
        stays.then_some(Shift { by, legs: there })
    })
}

/// Whether a part has legs on both sides of the gap of the breadboard.
fn is_over_gap(legs: &[Terminal]) -> bool {
    let on = |is_front: bool| {
        let mut legs = legs.iter();
        legs.any(|leg| matches!(leg, Terminal::Hole { row, .. } if (*row < 5) == is_front))
    };
    on(true) && on(false)
}

/// Whether the same legs are joined to each other here and there.
fn are_joined_alike(here: &[Terminal], there: &[Terminal]) -> bool {
    let both: Vec<_> = here.iter().zip(there).collect();
    both.iter().enumerate().all(|(n, (a, b))| {
        let others = both[n + 1..].iter();
        let mut others = others.map(|(c, d)| (a.is_joined_to(**c), b.is_joined_to(**d)));
        others.all(|(was, is)| was == is)
    })
}

#[cfg(test)]
mod tests {
    use protobench_project::Board;

    use super::*;
    use crate::place::PITCH;

    fn bench() -> Project {
        Project::empty("Bench", "main.c")
    }

    fn legs(parts: &[&[&str]]) -> Vec<Vec<Terminal>> {
        let end = |name: &&str| Terminal::parse(name).unwrap();
        let parts = parts.iter();
        parts.map(|part| part.iter().map(end).collect()).collect()
    }

    fn names(shift: Option<Shift>) -> Vec<Vec<String>> {
        let legs = shift.map(|shift| shift.legs).unwrap_or_default();
        let part = |legs: &Vec<Terminal>| legs.iter().map(ToString::to_string).collect();
        legs.iter().map(part).collect()
    }

    #[test]
    fn they_snap_to_the_nearest_holes_and_keep_their_arrangement() {
        let two = legs(&[&["c8", "c12"], &["d12", "d13"]]);
        let to = |columns: f32, rows: f32| {
            let want = Vec3::new(columns, 0.0, -rows) * PITCH;
            names(shift_to(&two, want, &bench()))
        };
        assert_eq!(to(0.3, 0.2), [["c8", "c12"], ["d12", "d13"]]);
        assert_eq!(to(4.8, -1.1), [["b13", "b17"], ["c17", "c18"]]);
        // Over the gap is the other side, as far apart as they were.
        assert_eq!(to(0.0, 6.0), [["g8", "g12"], ["h12", "h13"]]);
        // Past the end, they stop where they still fit.
        assert_eq!(to(40.0, 0.0), [["c25", "c29"], ["d29", "d30"]]);
        let mut bare = bench();
        bare.breadboard = false;
        assert_eq!(shift_to(&two, Vec3::X, &bare), None);
    }

    #[test]
    fn a_step_goes_on_over_the_gap_and_ends_with_the_holes() {
        let one = legs(&[&["e8", "e12"]]);
        let step = |legs: &[Vec<Terminal>], way: Vec3, holes: f32| {
            names(shift_along(legs, way, holes * PITCH, &bench()))
        };
        let back = -Vec3::Z;
        assert_eq!(step(&one, Vec3::X, 1.0), [["e9", "e13"]]);
        assert_eq!(step(&one, -Vec3::X, 5.0), [["e3", "e7"]]);
        assert_eq!(step(&one, -Vec3::X, 9.0), [["e1", "e5"]]);
        assert_eq!(step(&one, back, 1.0), [["f8", "f12"]]);
        assert_eq!(step(&one, -back, 1.0), [["d8", "d12"]]);
        let last = legs(&[&["c26", "c30"]]);
        assert_eq!(shift_along(&last, Vec3::X, PITCH, &bench()), None);
        // What stands over the gap only goes along it.
        let over = legs(&[&["e20", "f22"], &["b22", "b23"]]);
        assert_eq!(shift_along(&over, back, PITCH, &bench()), None);
        assert_eq!(step(&over, Vec3::X, 1.0), [["e21", "f23"], ["b23", "b24"]]);
    }

    #[test]
    fn what_is_joined_between_them_stays_joined() {
        // Three rows up `a` would be on one side of the gap and `e` on the
        // other: not joined any more.
        let two = legs(&[&["a8", "a12"], &["e12", "e13"]]);
        let up = shift_along(&two, -Vec3::Z, 3.0 * PITCH, &bench());
        assert_eq!(names(up), [["f8", "f12"], ["j12", "j13"]]);
    }

    #[test]
    fn along_the_pins_of_the_board_they_go_pin_by_pin() {
        let led = legs(&[&["GND3", "D13"]]);
        let step = shift_along(&led, Vec3::X, PITCH, &bench());
        assert_eq!(names(step), [["D13", "D12"]]);
    }

    #[test]
    fn every_place_they_fit_is_told_the_nearest_first() {
        let led = legs(&[&["a1", "a2"]]);
        let all = shifts(&led, &bench());
        // Not where they are.
        assert!(all.iter().all(|shift| shift.legs != led));
        let far: Vec<f32> = all.iter().map(|shift| shift.by.length()).collect();
        assert!(far.is_sorted(), "{far:?}");
        assert!((far[0] - PITCH).abs() < 0.01, "{far:?}");
        assert!(all.len() > 200);
        assert_eq!(shifts(&[], &bench()).len(), 0);
    }

    #[test]
    fn they_go_around_a_board_that_stands_on_the_breadboard() {
        let nano = bench().on(Board::named("nano").unwrap());
        let led = legs(&[&["b18", "b19"]]);
        // Rows a and b are free in front of it, but not beside its RST and its
        // VIN, which do nothing here.
        let left = |holes: f32| names(shift_to(&led, -Vec3::X * holes * PITCH, &nano));
        assert_eq!(left(10.0), [["b8", "b9"]]);
        assert_eq!(left(5.0), [["b11", "b12"]]);
        let all = shifts(&led, &nano);
        let mut to = all.iter().flat_map(|shift| shift.legs.iter().flatten());
        assert!(to.all(|hole| !nano.board.is_over(*hole)));
        // And it has no headers to go in.
        let on_board = |shift: &Shift| shift.legs.iter().flatten().any(|leg| leg.is_on_board());
        assert!(!all.iter().any(on_board));
        assert!(shifts(&led, &bench()).iter().any(on_board));
    }
}
