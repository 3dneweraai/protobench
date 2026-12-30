//! Where the wires go.
//!
//! They are there to be read, like the lines of a diagram: straight, with
//! right angles, apart from each other. Each looks for the cheapest way over
//! the desk, on a grid as fine as half the distance between two holes. Going
//! far costs, and so do turning,
//! hiding the board or a part, and lying over holes. Being beside another wire
//! is a little cheaper, so they gather in lanes; lying on one costs a lot, and
//! crossing one costs enough to go around. After all have a way, each looks
//! again now that it knows the others, until nobody finds a better one.
//!
//! The same project always gives the same wires.

use std::{cmp::Reverse, collections::BinaryHeap};

use glam::{Vec2, Vec3};

use crate::{
    Body,
    place::{BREADBOARD, BREADBOARD_SIZE, BREADBOARD_TOP, PITCH, column, row},
};

/// The side of a cell.
const CELL: f32 = PITCH / 2.0;
const WIDE: usize = 178;
const DEEP: usize = 130;
/// Cells from the corner of the grid to hole `e1`, so holes fall on cells.
const TO_E1: (f32, f32) = (90.0, 49.0);
/// A wire's radius, insulation and all.
pub(crate) const RADIUS: f32 = 0.62;
/// How much of the pin shows between the hole and the insulation, for the hole
/// to be seen.
pub(crate) const BARE: f32 = 1.6;
/// How steeply a wire comes down or climbs.
const SLOPE: f32 = 1.3;
/// How much of the cost of meeting another wire counts, each time every wire
/// looks for a better way. Little at first: all take the way they would like,
/// and those that can give way do as it grows.
const ROUNDS: [f32; 8] = [0.05, 0.12, 0.25, 0.5, 1.0, 1.0, 1.0, 1.0];

/// The four ways out of a cell, each a quarter turn from the last.
const WAYS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

const TURN: [f32; 3] = [0.0, 9.0, 400.0];
const LIE_ON: f32 = 200.0;
const CROSS: f32 = 42.0;
const TOO_CLOSE: f32 = 14.0;
/// Beside another with only one cell between: it fits, but reads less well.
const CLOSE: f32 = 1.2;
/// The least a step can cost, for the search to know how far it is at best.
const CHEAPEST: f32 = 0.75;

/// What is on the desk, as wires see it.
pub(crate) struct Ground {
    /// The top of what is there.
    height: Vec<f32>,
    /// What a step there costs.
    cost: Vec<f32>,
}

#[allow(clippy::cast_precision_loss)]
fn middle(cell: usize) -> Vec2 {
    let e1 = Vec2::new(BREADBOARD.x + column(1), BREADBOARD.z + row(4));
    let at = Vec2::new((cell % WIDE) as f32, (cell / WIDE) as f32);
    e1 + (at - Vec2::from(TO_E1)) * CELL
}

fn cell_at(point: Vec2) -> usize {
    let at = (point - middle(0)) / CELL;
    // Clamped to the grid, which is small.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let index = |x: f32, limit: usize| x.round().clamp(0.0, (limit - 1) as f32) as usize;
    index(at.y, DEEP) * WIDE + index(at.x, WIDE)
}

fn step(cell: usize, way: usize) -> Option<usize> {
    let (dx, dz) = WAYS[way];
    let x = (cell % WIDE).checked_add_signed(dx as isize)?;
    let z = (cell / WIDE).checked_add_signed(dz as isize)?;
    (x < WIDE && z < DEEP).then_some(z * WIDE + x)
}

fn turn(from: usize, to: usize) -> usize {
    let apart = from.abs_diff(to);
    apart.min(4 - apart)
}

impl Ground {
    /// An empty desk, with the breadboard on it or not.
    pub(crate) fn new(breadboard: bool) -> Self {
        let mut ground = Self {
            height: vec![0.0; WIDE * DEEP],
            cost: vec![1.0; WIDE * DEEP],
        };
        if !breadboard {
            return ground;
        }
        let size = Vec3::new(BREADBOARD_SIZE.0, BREADBOARD_TOP, BREADBOARD_SIZE.1);
        let breadboard = Body {
            min: BREADBOARD,
            max: BREADBOARD + size,
        };
        ground.cover(&breadboard, 0.7, 1.5);
        for r in 0..10 {
            for c in 1..=protobench_project::COLUMNS {
                let hole = Vec2::new(BREADBOARD.x + column(c), BREADBOARD.z + row(r));
                // Between the holes is better than over them.
                ground.cost[cell_at(hole)] = 2.1;
            }
        }
        ground
    }

    /// Puts something on it. Passing over costs `cost` a step.
    pub(crate) fn cover(&mut self, body: &Body, margin: f32, cost: f32) {
        for cell in 0..self.height.len() {
            let at = middle(cell);
            let inside = at.x > body.min.x - margin
                && at.x < body.max.x + margin
                && at.y > body.min.z - margin
                && at.y < body.max.z + margin;
            if inside {
                self.height[cell] = self.height[cell].max(body.max.y);
                self.cost[cell] = self.cost[cell].max(cost);
            }
        }
    }

    /// The highest thing a wire over `point` would touch.
    fn under(&self, point: Vec2) -> f32 {
        let around = [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (0.0, 0.0)];
        around.into_iter().fold(0.0_f32, |top, (x, z)| {
            let cell = cell_at(point + Vec2::new(x, z) * CELL * 0.6);
            top.max(self.height[cell])
        })
    }
}

/// Which wires go through each cell, and which way.
struct Traffic {
    /// How much of the cost of meeting them counts.
    weight: f32,
    cells: Vec<Vec<(usize, usize)>>,
}

impl Traffic {
    fn new() -> Self {
        Self {
            weight: 1.0,
            cells: vec![Vec::new(); WIDE * DEEP],
        }
    }

    fn add(&mut self, wire: usize, path: &[usize]) {
        for (n, &cell) in path.iter().enumerate() {
            let way = |a: usize, b: usize| (0..4).find(|w| step(a, *w) == Some(b));
            let next = path.get(n + 1).and_then(|next| way(cell, *next));
            let last = n.checked_sub(1).and_then(|p| way(path[p], cell));
            self.cells[cell].push((wire, next.or(last).unwrap_or(0)));
        }
    }

    fn remove(&mut self, wire: usize) {
        for cell in &mut self.cells {
            cell.retain(|(w, _)| *w != wire);
        }
    }

    /// What it costs to step into `to`, going `way`, for the wires already
    /// there.
    fn cost(&self, to: usize, way: usize) -> f32 {
        let there = self.cells[to].iter();
        let cost = there.map(|(_, other)| match turn(way, *other) {
            1 => CROSS,
            _ => LIE_ON,
        });
        cost.sum()
    }

    /// Whether another wire is in a cell that touches this one.
    fn near(&self, cell: usize) -> bool {
        let taken = |c: usize| !self.cells[c].is_empty();
        (0..4).any(|way| {
            let side = step(cell, way);
            let corner = side.and_then(|c| step(c, (way + 1) % 4));
            side.is_some_and(taken) || corner.is_some_and(taken)
        })
    }

    /// Whether another wire is `distance` cells to a side, along `way`.
    fn beside(&self, cell: usize, way: usize, distance: usize) -> bool {
        [(way + 1) % 4, (way + 3) % 4].into_iter().any(|side| {
            let mut at = Some(cell);
            for _ in 0..distance {
                at = at.and_then(|c| step(c, side));
            }
            at.is_some_and(|c| {
                let along = |(_, other): &(usize, usize)| turn(way, *other) != 1;
                self.cells[c].iter().any(along)
            })
        })
    }
}

/// The cheapest way from one cell to another.
fn search(ground: &Ground, traffic: &Traffic, from: usize, to: usize) -> (Vec<usize>, f32) {
    // In thousandths, so they sort.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let key = |cost: f32| (cost * 1e3) as u64;
    let far = |cell: usize| {
        let apart = (middle(cell) - middle(to)).abs() / CELL;
        (apart.x + apart.y) * CHEAPEST
    };
    let mut best = vec![f32::INFINITY; WIDE * DEEP * 4];
    let mut before = vec![usize::MAX; WIDE * DEEP * 4];
    let mut queue = BinaryHeap::new();
    for way in 0..4 {
        best[from * 4 + way] = 0.0;
        queue.push(Reverse((key(far(from)), from * 4 + way)));
    }
    let mut end = None;
    while let Some(Reverse((reached, state))) = queue.pop() {
        let (cell, way) = (state / 4, state % 4);
        if cell == to {
            end = Some(state);
            break;
        }
        if reached > key(best[state] + far(cell)) {
            continue;
        }
        for next_way in 0..4 {
            let Some(next) = step(cell, next_way) else {
                continue;
            };
            let mut here = if next == to { 1.0 } else { ground.cost[next] };
            if traffic.beside(next, next_way, 3) && ground.cost[next] < 2.0 {
                here *= CHEAPEST;
            }
            let mut cost = best[state] + here + TURN[turn(way, next_way)];
            if next != to {
                cost += traffic.cost(next, next_way) * traffic.weight;
                if traffic.near(next) {
                    cost += TOO_CLOSE;
                } else if traffic.beside(next, next_way, 2) {
                    cost += CLOSE;
                }
            }
            let there = next * 4 + next_way;
            if cost < best[there] {
                best[there] = cost;
                before[there] = state;
                queue.push(Reverse((key(cost + far(next)), there)));
            }
        }
    }
    // Every cell can be reached: at worst the way is expensive.
    let Some(mut state) = end else {
        return (vec![from, to], f32::INFINITY);
    };
    let cost = best[state];
    let mut path = vec![state / 4];
    while before[state] != usize::MAX {
        state = before[state];
        path.push(state / 4);
    }
    path.reverse();
    (path, cost)
}

/// The path of every wire, from the top of one hole to the top of the other.
pub(crate) fn route(ground: &mut Ground, ends: &[(Vec3, Vec3)]) -> Vec<Vec<Vec3>> {
    let flat = |p: Vec3| Vec2::new(p.x, p.z);
    for (from, to) in ends {
        for end in [from, to] {
            // Room for the pin that goes in there.
            let cell = cell_at(flat(*end));
            ground.cost[cell] = ground.cost[cell].max(14.0);
        }
    }
    let mut order: Vec<usize> = (0..ends.len()).collect();
    let length = |n: usize| ends[n].0.distance(ends[n].1);
    order.sort_by(|a, b| length(*a).total_cmp(&length(*b)));

    let mut traffic = Traffic::new();
    let mut paths = vec![Vec::new(); ends.len()];
    for (round, weight) in ROUNDS.into_iter().enumerate() {
        traffic.weight = weight;
        let mut settled = true;
        for &wire in &order {
            traffic.remove(wire);
            let (from, to) = ends[wire];
            let (path, _) = search(ground, &traffic, cell_at(flat(from)), cell_at(flat(to)));
            settled &= path == paths[wire];
            traffic.add(wire, &path);
            paths[wire] = path;
        }
        if settled && round > 0 && weight >= 1.0 {
            break;
        }
    }

    let mut done: Vec<Vec<Vec3>> = vec![Vec::new(); ends.len()];
    for &wire in &order {
        let corners = corners(&paths[wire], ends[wire]);
        done[wire] = lay(ground, &rounded(&corners), ends[wire], &done);
    }
    done
}

/// Only the points where the way bends, with the exact ends.
fn corners(path: &[usize], (from, to): (Vec3, Vec3)) -> Vec<Vec2> {
    let mut points = vec![Vec2::new(from.x, from.z)];
    for three in path.windows(3) {
        let [a, b, c] = [middle(three[0]), middle(three[1]), middle(three[2])];
        if (b - a).normalize().dot((c - b).normalize()) < 0.999 {
            points.push(b);
        }
    }
    points.push(Vec2::new(to.x, to.z));
    // An end is not quite on its cell: the first stretch keeps its direction.
    let count = points.len();
    if count > 2 {
        for (end, next, after) in [
            (0, 1, path.get(1)),
            (count - 1, count - 2, path.iter().rev().nth(1)),
        ] {
            let cell = if end == 0 {
                path[0]
            } else {
                path[path.len() - 1]
            };
            let Some(after) = after else { continue };
            let way = (middle(*after) - middle(cell)).abs();
            if way.x < 0.1 {
                points[next].x = points[end].x;
            } else if way.y < 0.1 {
                points[next].y = points[end].y;
            }
        }
    }
    points
}

/// The same way with its corners rounded, as points close together.
fn rounded(corners: &[Vec2]) -> Vec<Vec2> {
    const BEND: f32 = 2.6;
    const APART: f32 = 0.5;
    let mut points = vec![corners[0]];
    let line = |points: &mut Vec<Vec2>, to: Vec2| {
        let from = points[points.len() - 1];
        let length = from.distance(to);
        // Hundreds at most.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = (length / APART).ceil() as u16;
        for n in 1..=count {
            points.push(from.lerp(to, f32::from(n) / f32::from(count)));
        }
    };
    for three in corners.windows(3) {
        let [a, b, c] = [three[0], three[1], three[2]];
        let room = (a.distance(b) / 2.0).min(b.distance(c) / 2.0).min(BEND);
        let (into, out) = (
            b + (a - b).normalize_or_zero() * room,
            b + (c - b).normalize_or_zero() * room,
        );
        line(&mut points, into);
        for n in 1..=8_u8 {
            let t = f32::from(n) / 8.0;
            points.push(into.lerp(b, t).lerp(b.lerp(out, t), t));
        }
    }
    line(&mut points, corners[corners.len() - 1]);
    points
}

/// Lays a wire on what is under it: out of one hole, down to rest, over what
/// it has to cross, and up into the other.
fn lay(ground: &Ground, way: &[Vec2], (from, to): (Vec3, Vec3), others: &[Vec<Vec3>]) -> Vec<Vec3> {
    let mut along = vec![0.0];
    for pair in way.windows(2) {
        along.push(along[along.len() - 1] + pair[0].distance(pair[1]));
    }
    let length = along[along.len() - 1];
    // How far it stands out of its hole before it bends.
    let rise = (length * 0.16).clamp(2.6, 3.8);
    let bend = rise.min(length / 3.0);
    let mut height: Vec<f32> = way
        .iter()
        .zip(&along)
        .map(|(point, &s)| {
            let mut rest = ground.under(*point) + RADIUS + 0.12;
            for other in others.iter().flatten() {
                if Vec2::new(other.x, other.z).distance(*point) < 2.2 * RADIUS {
                    rest = rest.max(other.y + 2.15 * RADIUS);
                }
            }
            // The ends have a part of their own under them: their header.
            let near = s.min(length - s);
            if near < 2.0 {
                let end = if s < length / 2.0 { from } else { to };
                rest = rest.min(end.y + rise);
            }
            rest
        })
        .collect();
    let last = height.len() - 1;
    height[0] = from.y + rise;
    height[last] = to.y + rise;
    // No steeper than a wire likes, in either direction.
    for n in 1..=last {
        let fall = (along[n] - along[n - 1]) * SLOPE;
        height[n] = height[n].max(height[n - 1] - fall);
    }
    for n in (0..last).rev() {
        let fall = (along[n + 1] - along[n]) * SLOPE;
        height[n] = height[n].max(height[n + 1] - fall);
    }
    // Rounded where it bends. Taking the highest point nearby first keeps the
    // mean from going lower than it must.
    let around = |n: usize, reach: usize| n.saturating_sub(reach)..=(n + reach).min(last);
    let highest: Vec<f32> = (0..=last)
        .map(|n| height[around(n, 6)].iter().copied().fold(0.0, f32::max))
        .collect();
    height = highest;
    for _ in 0..3 {
        height = (0..=last)
            .map(|n| {
                let near = &height[around(n, 2)];
                #[allow(clippy::cast_precision_loss)]
                let count = near.len() as f32;
                near.iter().sum::<f32>() / count
            })
            .collect();
    }
    way.iter()
        .zip(along)
        .zip(height)
        .map(|((point, s), y)| {
            // A quarter of a circle out of the hole, so it leaves straight up.
            let (near, end) = if s < length / 2.0 {
                (s, from)
            } else {
                (length - s, to)
            };
            let turned = (near / bend).min(1.0);
            let round = (1.0 - (1.0 - turned) * (1.0 - turned)).max(0.0).sqrt();
            let start = end.y + BARE;
            Vec3::new(point.x, start + (y - start) * round, point.y)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hole(name: &str) -> Vec3 {
        crate::place::terminal(protobench_project::Terminal::parse(name).unwrap())
    }

    fn wires(names: &[(&str, &str)]) -> Vec<Vec<Vec3>> {
        let ends: Vec<_> = names.iter().map(|(a, b)| (hole(a), hole(b))).collect();
        route(&mut Ground::new(true), &ends)
    }

    fn closest(a: &[Vec3], b: &[Vec3]) -> f32 {
        let apart = a.iter().flat_map(|p| b.iter().map(|q| p.distance(*q)));
        apart.fold(f32::INFINITY, f32::min)
    }

    #[test]
    fn holes_fall_on_cells() {
        for name in ["a1", "e30", "f17", "j30"] {
            let at = hole(name);
            let at = Vec2::new(at.x, at.z);
            assert!(middle(cell_at(at)).distance(at) < 0.01, "{name}");
        }
    }

    #[test]
    fn a_wire_goes_from_hole_to_hole_and_rests_on_the_way() {
        let wire = &wires(&[("a3", "a28")])[0];
        assert!(wire[0].distance(hole("a3")) < BARE + 0.1);
        assert!(wire[wire.len() - 1].distance(hole("a28")) < BARE + 0.1);
        let middle = wire[wire.len() / 2];
        assert!((middle.y - BREADBOARD_TOP - RADIUS).abs() < 0.3, "{middle}");
        for pair in wire.windows(2) {
            assert!(pair[0].distance(pair[1]) < 1.6);
        }
    }

    #[test]
    fn wires_side_by_side_do_not_touch_or_cross() {
        let names = [("a2", "a25"), ("a3", "a26"), ("a4", "a27"), ("a5", "a28")];
        let wires = wires(&names);
        for (n, one) in wires.iter().enumerate() {
            for other in &wires[n + 1..] {
                let apart = closest(one, other);
                assert!(apart > 2.0 * RADIUS * 0.95, "{apart} mm");
            }
        }
    }

    #[test]
    fn from_above_wires_only_meet_where_they_cross() {
        let texts = [
            include_str!("../../../examples/crossing/crossing.json"),
            include_str!("../../../examples/safe/safe.json"),
        ];
        for text in texts {
            let scene = crate::Scene::new(&protobench_project::Project::read(text).unwrap());
            let paths: Vec<_> = (0..).map_while(|n| scene.wire_path(n)).collect();
            assert!(paths.len() > 8);
            let flat = |p: &Vec3| Vec2::new(p.x, p.z);
            for (n, one) in paths.iter().enumerate() {
                for other in &paths[n + 1..] {
                    let is_over = |p: &Vec3| {
                        let mut near = other.iter().map(|q| flat(q).distance(flat(p)));
                        near.any(|apart| apart < RADIUS)
                    };
                    // How far one goes with the other under it, all of it.
                    let steps = one.windows(2).filter(|pair| is_over(&pair[0]));
                    let along = steps.map(|pair| flat(&pair[0]).distance(flat(&pair[1])));
                    let along: f32 = along.sum();
                    assert!(along < 8.0, "wire {n}: {along} mm");
                }
            }
        }
    }

    #[test]
    fn a_wire_goes_around_a_part() {
        let mut ground = Ground::new(true);
        let part = Body {
            min: hole("a12") - Vec3::new(1.0, 0.0, 6.0),
            max: hole("a18") + Vec3::new(1.0, 9.0, 6.0),
        };
        ground.cover(&part, 1.0, 30.0);
        let wire = &route(&mut ground, &[(hole("a5"), hole("a25"))])[0];
        for point in wire {
            let inside = point.cmpgt(part.min).all() && point.cmplt(part.max).all();
            assert!(!inside, "{point}");
        }
        let top = wire.iter().fold(0.0_f32, |top, p| top.max(p.y));
        assert!(top < part.max.y, "over it, at {top}, and not around");
    }

    #[test]
    fn the_same_ends_give_the_same_wires() {
        let names = [("D8", "a8"), ("D2", "a20"), ("GND", "B-3"), ("A0", "j9")];
        assert_eq!(wires(&names), wires(&names));
    }
}
