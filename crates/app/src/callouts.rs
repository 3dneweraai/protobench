//! Names around something, each tied to its point by a line, where none of
//! them covers another.
//!
//! The points go in one row, or in two on both sides of what they are of, and
//! each name goes out of it on the side of its point. In a row the names keep
//! the order of the points, so that no two lines cross, and each is as near
//! to its point as the others let it be.

use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

/// The room between two names, and between them and what they are around.
const GAP: f32 = 3.0;
const AWAY: f32 = 12.0;

/// A point to be named: where it is, how large its name is, and in which of
/// the two rows it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Point {
    pub(crate) at: Pos2,
    pub(crate) size: Vec2,
    pub(crate) is_far: bool,
}

/// Where each name goes, in the order of the points, around `body` and inside
/// `room`.
pub(crate) fn around(points: &[Point], body: Rect, room: Rect) -> Vec<Rect> {
    let all = Rect::from_points(&points.iter().map(|point| point.at).collect::<Vec<_>>());
    let is_level = all.width() >= all.height();
    let along = |at: Pos2| if is_level { at.x } else { at.y };
    let across = |at: Pos2| if is_level { at.y } else { at.x };
    let middle = |is_far: bool| {
        let row = points.iter().filter(|point| point.is_far == is_far);
        let (sum, count) = row.fold((0.0, 0.0_f32), |(sum, count), point| {
            (sum + across(point.at), count + 1.0)
        });
        (count > 0.0).then(|| sum / count)
    };
    // Of two rows, the one that is higher, or more to the left, goes that
    // way. One alone goes to the side it is on.
    let rows = (middle(false), middle(true));
    let goes_back = |is_far: bool| match rows {
        (Some(near), Some(far)) => (near < far) != is_far,
        (near, far) => near.or(far).unwrap_or_default() < across(body.center()),
    };
    let whole = body.union(all);
    let mut names = vec![Rect::NOTHING; points.len()];
    for back in [true, false] {
        let on_side = points.iter().enumerate();
        let mut row: Vec<(usize, &Point)> = on_side
            .filter(|(_, point)| goes_back(point.is_far) == back)
            .collect();
        row.sort_by(|a, b| along(a.1.at).total_cmp(&along(b.1.at)));
        let long = |size: Vec2| if is_level { size.x } else { size.y };
        let deep = |size: Vec2| if is_level { size.y } else { size.x };
        let (first, last) = (along(room.min), along(room.max));
        let total: f32 = row.iter().map(|(_, point)| long(point.size) + GAP).sum();
        let lines = lines(total, last - first);
        let step = row.iter().map(|(_, p)| deep(p.size)).fold(0.0, f32::max) + GAP;
        let mut out = AWAY;
        for line in 0..lines {
            let these: Vec<_> = row.iter().skip(line).step_by(lines).collect();
            let wanted = these.iter().map(|(_, p)| (along(p.at), long(p.size)));
            let places = apart(&wanted.collect::<Vec<_>>(), first, last);
            for ((n, point), place) in these.into_iter().zip(places) {
                let deep = deep(point.size);
                let across = if back {
                    (across(whole.min) - out - deep).max(across(room.min))
                } else {
                    (across(whole.max) + out).min(across(room.max) - deep)
                };
                let corner = if is_level {
                    pos2(place, across)
                } else {
                    pos2(across, place)
                };
                names[*n] = Rect::from_min_size(corner, point.size);
            }
            out += step;
        }
    }
    names
}

/// In how many lines names go that are so long together.
fn lines(total: f32, room: f32) -> usize {
    let mut lines = 1_u8;
    while f32::from(lines) * room < total && lines < 4 {
        lines += 1;
    }
    usize::from(lines)
}

/// Where names start on a line, each with the middle it would have and how
/// long it is: in their order, with room between them, moved as little as can
/// be, and from `first` to `last` when they all fit there.
fn apart(wanted: &[(f32, f32)], first: f32, last: f32) -> Vec<f32> {
    // With what goes before each one taken off, they only have not to go
    // back: those that would are joined in one group, at its mean.
    let mut before = 0.0;
    let mut offsets = Vec::with_capacity(wanted.len());
    let mut groups: Vec<(f32, f32)> = Vec::new();
    for (middle, long) in wanted {
        offsets.push(before);
        let mut group = (middle - long / 2.0 - before, 1.0);
        while let Some((sum, count)) = groups.last().copied() {
            if sum / count <= group.0 / group.1 {
                break;
            }
            groups.pop();
            group = (group.0 + sum, group.1 + count);
        }
        groups.push(group);
        before += long + GAP;
    }
    let most = (last - (before - GAP).max(0.0)).max(first);
    let mut starts = Vec::with_capacity(wanted.len());
    for (sum, count) in groups {
        let start = (sum / count).clamp(first, most);
        let mut left = count;
        while left > 0.5 {
            starts.push(start);
            left -= 1.0;
        }
    }
    starts.iter().zip(offsets).map(|(at, by)| at + by).collect()
}

/// Where the line from a point ends, at the name it is of.
pub(crate) fn end(name: Rect, at: Pos2) -> Pos2 {
    let near = at.clamp(name.min, name.max);
    let level = pos2(name.center().x, near.y);
    let upright = pos2(near.x, name.center().y);
    // At the middle of the side that looks at the point.
    let is_over = near.x == at.x && name.width() >= name.height();
    if is_over || (near.y - at.y).abs() >= (near.x - at.x).abs() {
        level
    } else {
        upright
    }
}

/// How large a name is with the room around its text.
pub(crate) fn padded(text: Vec2) -> Vec2 {
    text + vec2(8.0, 4.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Rect = Rect {
        min: pos2(8.0, 8.0),
        max: pos2(382.0, 752.0),
    };

    fn point(x: f32, y: f32, long: f32, is_far: bool) -> Point {
        Point {
            at: pos2(x, y),
            size: vec2(long, 16.0),
            is_far,
        }
    }

    fn check(points: &[Point], body: Rect, room: Rect) -> Vec<Rect> {
        let names = around(points, body, room);
        assert_eq!(names.len(), points.len());
        for (n, name) in names.iter().enumerate() {
            assert!(room.expand(0.1).contains_rect(*name), "{name} in {room}");
            assert_eq!(name.size(), points[n].size);
            for other in &names[..n] {
                let common = name.intersect(*other);
                assert!(!common.is_positive(), "{name} over {other}");
            }
            for point in points {
                assert!(!name.contains(point.at), "{name} over a point");
            }
        }
        names
    }

    /// The sixteen legs of a chip, turned a little, that far apart.
    fn chip(from: Pos2, step: f32, tilt: f32) -> (Vec<Point>, Rect) {
        let mut points = Vec::new();
        for is_far in [false, true] {
            for n in 0..8_u8 {
                let x = f32::from(n) * step;
                let y = if is_far { 0.0 } else { step * 3.0 } + x * tilt;
                points.push(point(from.x + x, from.y + y, 34.0, is_far));
            }
        }
        let at: Vec<Pos2> = points.iter().map(|point| point.at).collect();
        (points, Rect::from_points(&at).shrink(2.0))
    }

    #[test]
    fn the_names_of_a_chip_cover_nothing_of_each_other() {
        for (from, step, tilt) in [
            (pos2(120.0, 300.0), 14.0, 0.0),
            (pos2(120.0, 300.0), 14.0, 0.4),
            (pos2(20.0, 200.0), 5.0, -0.3),
            (pos2(300.0, 500.0), 9.0, 0.2),
        ] {
            let (points, body) = chip(from, step, tilt);
            let names = check(&points, body, ROOM);
            // Those of the row behind are over it, and the others under it.
            for (point, name) in points.iter().zip(&names) {
                assert_eq!(name.center().y < body.center().y, point.is_far);
            }
            // In the order of the legs.
            assert!(names[..8].is_sorted_by(|a, b| a.min.x < b.min.x));
        }
    }

    #[test]
    fn one_row_goes_to_its_side_and_an_upright_one_beside() {
        let body = Rect::from_min_max(pos2(90.0, 100.0), pos2(150.0, 180.0));
        let row: Vec<Point> = [100.0, 110.0, 120.0]
            .map(|x| point(x, 190.0, 40.0, false))
            .to_vec();
        let names = check(&row, body, ROOM);
        assert!(names.iter().all(|name| name.min.y > 190.0));
        let upright: Vec<Point> = [100.0, 108.0, 116.0]
            .map(|y| point(160.0, y, 40.0, false))
            .to_vec();
        let names = check(&upright, body, ROOM);
        assert!(names.iter().all(|name| name.min.x > 160.0));
    }

    #[test]
    fn what_is_apart_already_stays_right_at_its_point() {
        let body = Rect::from_min_max(pos2(50.0, 100.0), pos2(350.0, 180.0));
        let row = [60.0, 200.0, 340.0].map(|x| point(x, 190.0, 40.0, false));
        let names = check(&row, body, ROOM);
        for (point, name) in row.iter().zip(names) {
            assert!((name.center().x - point.at.x).abs() < 0.01);
        }
    }

    #[test]
    fn what_does_not_fit_in_a_line_goes_in_two() {
        let body = Rect::from_min_max(pos2(100.0, 100.0), pos2(200.0, 180.0));
        let row: Vec<Point> = (0..10_u8)
            .map(|n| point(100.0 + f32::from(n) * 10.0, 190.0, 60.0, false))
            .collect();
        let names = check(&row, body, ROOM);
        let tops = names.iter().map(|name| name.min.y);
        let (low, high) = tops.fold((f32::MAX, 0.0_f32), |(low, high), y| {
            (low.min(y), high.max(y))
        });
        assert!(high > low);
        assert_eq!(around(&[], body, ROOM), []);
    }

    #[test]
    fn a_line_ends_at_the_side_that_looks_at_the_point() {
        let name = Rect::from_min_size(pos2(100.0, 100.0), vec2(40.0, 16.0));
        assert_eq!(end(name, pos2(110.0, 60.0)), pos2(120.0, 100.0));
        assert_eq!(end(name, pos2(110.0, 160.0)), pos2(120.0, 116.0));
        assert_eq!(end(name, pos2(20.0, 108.0)), pos2(100.0, 108.0));
    }
}
