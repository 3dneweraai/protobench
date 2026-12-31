//! How easy a bench is to read, in numbers a person can check on it.

use protobench_project::Project;
use protobench_view::Scene;

use crate::place::{Area, Point, crosses, flat, hundredths};

/// What an arrangement takes. The less the better, and the first ones matter
/// the most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Measure {
    /// How many wires there are.
    pub wires: usize,
    /// How many times one goes over another.
    pub crossings: usize,
    /// How long they are together, in millimeters.
    pub length: u32,
}

/// Measures the wires as they are drawn, not as straight lines. `scene` is of
/// the same project: finding a way for every wire is slow, and whoever shows a
/// project has done it already.
pub fn measure(project: &Project, scene: &Scene) -> Measure {
    let paths = (0..project.wires.len()).filter_map(|wire| scene.wire_path(wire));
    let (mut lines, mut length) = (Vec::new(), 0);
    for path in paths {
        for step in path.windows(2) {
            let by = (step[1] - step[0]).length();
            length += u32::try_from(hundredths(by)).unwrap_or(0);
        }
        lines.push(corners(path.iter().map(|at| flat(*at))));
    }
    let mut crossings = 0;
    for (n, one) in lines.iter().enumerate() {
        for other in &lines[..n] {
            for a in one.windows(2) {
                let is_met = |b: &&[Point]| crosses((a[0], a[1]), (b[0], b[1]));
                crossings += other.windows(2).filter(is_met).count();
            }
        }
    }
    Measure {
        wires: project.wires.len(),
        crossings,
        length: length / 100,
    }
}

/// How much of each part is behind another, in thousandths, from where a bench
/// is first seen. Motors and displays that stand apart have only a cable there.
pub(crate) fn hidden(project: &Project, scene: &Scene) -> Vec<i64> {
    let parts = scene.bodies.iter().zip(&project.parts);
    let there = parts.filter(|(_, part)| !part.kind.stands_apart() || part.is_loose());
    let areas: Vec<Area> = there.map(|(body, _)| Area::of(body, body.min.y)).collect();
    let most = |area: &Area| areas.iter().map(|front| area.hidden_by(front)).max();
    areas.iter().filter_map(most).collect()
}

/// A path from above, with no more points than it takes: two that meet in the
/// middle of a straight stretch have to be seen to cross.
fn corners(path: impl Iterator<Item = Point>) -> Vec<Point> {
    let mut corners: Vec<Point> = Vec::new();
    for at in path {
        if corners.last() == Some(&at) {
            continue;
        }
        if let [.., before, last] = corners[..] {
            let is_along = |a: i32, b: i32, c: i32| (a <= b && b <= c) || (a >= b && b >= c);
            let is_straight = (before.x == last.x && last.x == at.x
                || before.z == last.z && last.z == at.z)
                && is_along(before.x, last.x, at.x)
                && is_along(before.z, last.z, at.z);
            if is_straight {
                corners.pop();
            }
        }
        corners.push(at);
    }
    corners
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_straight_stretch_is_one_line() {
        let at = |x, z| Point { x, z };
        let path = [at(0, 0), at(5, 0), at(5, 0), at(9, 0), at(9, 4), at(9, 1)];
        let corners = corners(path.into_iter());
        assert_eq!(corners, [at(0, 0), at(9, 0), at(9, 4), at(9, 1)]);
    }
}
