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
        // Those it can be over, and one more all around.
        let corner = |x: f32, z: f32| cell_at(Vec2::new(x, z));
        let low = corner(body.min.x - margin - CELL, body.min.z - margin - CELL);
        let high = corner(body.max.x + margin + CELL, body.max.z + margin + CELL);
        let lines = (low / WIDE..=high / WIDE).map(|z| z * WIDE);
        for cell in lines.flat_map(|line| line + low % WIDE..=line + high % WIDE) {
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

/// How many wires there are in a cell and around it. Those that go sideways are
/// counted first, and then those that go to the front or to the back.
#[derive(Clone, Copy, Default)]
struct Near {
    here: [u16; 2],
    /// Two and three cells to a side of one that goes that way.
    two_off: [u16; 2],
    three_off: [u16; 2],
    /// In the eight cells that touch it.
    around: u16,
}

/// Which wires go through each cell, and which way.
struct Traffic {
    /// How much of the cost of meeting them counts.
    weight: f32,
    cells: Vec<Near>,
}

impl Traffic {
    fn new() -> Self {
        Self {
            weight: 1.0,
            cells: vec![Near::default(); WIDE * DEEP],
        }
    }

    /// Puts a wire there, or takes it away.
    fn count(&mut self, path: &[usize], is_there: bool) {
        let by = |count: &mut u16| {
            *count = if is_there { *count + 1 } else { *count - 1 };
        };
        for (n, &cell) in path.iter().enumerate() {
            let way = |a: usize, b: usize| (0..4).find(|w| step(a, *w) == Some(b));
            let next = path.get(n + 1).and_then(|next| way(cell, *next));
            let last = n.checked_sub(1).and_then(|p| way(path[p], cell));
            let way = next.or(last).unwrap_or(0);
            by(&mut self.cells[cell].here[way % 2]);
            for side in [(way + 1) % 4, (way + 3) % 4] {
                let two = step(cell, side).and_then(|c| step(c, side));
                if let Some(two) = two {
                    by(&mut self.cells[two].two_off[way % 2]);
                }
                if let Some(three) = two.and_then(|c| step(c, side)) {
                    by(&mut self.cells[three].three_off[way % 2]);
                }
            }
            for way in 0..4 {
                let side = step(cell, way);
                let corner = side.and_then(|c| step(c, (way + 1) % 4));
                for touched in [side, corner].into_iter().flatten() {
                    by(&mut self.cells[touched].around);
                }
            }
        }
    }
}

/// A state that no way got to yet.
const NOBODY: u32 = u32::MAX;

/// Looks for ways, one after another, over the same desk.
struct Search<'a> {
    ground: &'a Ground,
    /// The middle of every cell.
    middles: Vec<Vec2>,
    /// What it costs to be in a cell having come by each of the four ways, and
    /// from where: a state is four times the cell, and the way.
    best: Vec<f32>,
    before: Vec<u32>,
    /// The states with something in them, to be emptied after.
    seen: Vec<u32>,
    /// By what it costs at best, in thousandths, and then by state.
    queue: BinaryHeap<Reverse<(u64, u32)>>,
}

impl<'a> Search<'a> {
    fn new(ground: &'a Ground) -> Self {
        Self {
            ground,
            middles: (0..WIDE * DEEP).map(middle).collect(),
            best: vec![f32::INFINITY; WIDE * DEEP * 4],
            before: vec![NOBODY; WIDE * DEEP * 4],
            seen: Vec::new(),
            queue: BinaryHeap::new(),
        }
    }

    fn reach(&mut self, state: usize, cost: f32, before: u32, at_best: f32) {
        // In thousandths, so they sort. There are fewer than a hundred
        // thousand states.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (key, own) = ((at_best * 1e3) as u64, state as u32);
        if self.best[state].is_infinite() {
            self.seen.push(own);
        }
        self.best[state] = cost;
        self.before[state] = before;
        self.queue.push(Reverse((key, own)));
    }

    /// The cheapest way from one cell to another.
    fn way(&mut self, traffic: &Traffic, from: usize, to: usize) -> Vec<usize> {
        for state in self.seen.drain(..) {
            self.best[state as usize] = f32::INFINITY;
            self.before[state as usize] = NOBODY;
        }
        self.queue.clear();
        let goal = self.middles[to];
        let far = |at: Vec2| {
            let apart = (at - goal).abs() / CELL;
            (apart.x + apart.y) * CHEAPEST
        };
        let start = far(self.middles[from]);
        for way in 0..4 {
            self.reach(from * 4 + way, 0.0, NOBODY, start);
        }
        let mut end = None;
        while let Some(Reverse((reached, own))) = self.queue.pop() {
            let state = own as usize;
            let (cell, way) = (state / 4, state % 4);
            if cell == to {
                end = Some(state);
                break;
            }
            let so_far = self.best[state];
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let is_old = reached > ((so_far + far(self.middles[cell])) * 1e3) as u64;
            if is_old {
                continue;
            }
            for next_way in 0..4 {
                let Some(next) = step(cell, next_way) else {
                    continue;
                };
                let (near, along) = (&traffic.cells[next], next_way % 2);
                let bare = self.ground.cost[next];
                let mut here = if next == to { 1.0 } else { bare };
                if near.three_off[along] > 0 && bare < 2.0 {
                    here *= CHEAPEST;
                }
                let mut cost = so_far + here + TURN[turn(way, next_way)];
                if next != to {
                    let met = f32::from(near.here[1 - along]) * CROSS
                        + f32::from(near.here[along]) * LIE_ON;
                    cost += met * traffic.weight;
                    if near.around > 0 {
                        cost += TOO_CLOSE;
                    } else if near.two_off[along] > 0 {
                        cost += CLOSE;
                    }
                }
                let there = next * 4 + next_way;
                if cost < self.best[there] {
                    self.reach(there, cost, own, cost + far(self.middles[next]));
                }
            }
        }
        // Every cell can be reached: at worst the way is expensive.
        let Some(mut state) = end else {
            return vec![from, to];
        };
        let mut path = vec![state / 4];
        while self.before[state] != NOBODY {
            state = self.before[state] as usize;
            path.push(state / 4);
        }
        path.reverse();
        path
    }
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
    let mut search = Search::new(ground);
    let mut paths: Vec<Vec<usize>> = vec![Vec::new(); ends.len()];
    // How many wires in a row found again the way they had, with the cost of
    // meeting others at its whole: once all did, none would find another.
    let mut settled = 0;
    'rounds: for weight in ROUNDS {
        let is_whole = weight >= 1.0 && traffic.weight >= 1.0;
        traffic.weight = weight;
        for &wire in &order {
            traffic.count(&paths[wire], false);
            let (from, to) = ends[wire];
            let path = search.way(&traffic, cell_at(flat(from)), cell_at(flat(to)));
            let is_same = path == paths[wire];
            traffic.count(&path, true);
            paths[wire] = path;
            settled = if is_same { settled + 1 } else { 0 };
            if is_whole && settled >= order.len() {
                break 'rounds;
            }
        }
    }

    let mut done: Vec<Vec<Vec3>> = vec![Vec::new(); ends.len()];
    let mut laid = Laid(vec![Vec::new(); WIDE * DEEP]);
    for &wire in &order {
        let corners = corners(&paths[wire], ends[wire]);
        done[wire] = lay(ground, &rounded(&corners), ends[wire], &laid);
        laid.add(&done[wire]);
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

/// The points of the wires that are there already, by cell.
struct Laid(Vec<Vec<Vec3>>);

impl Laid {
    fn add(&mut self, path: &[Vec3]) {
        for at in path {
            self.0[cell_at(Vec2::new(at.x, at.z))].push(*at);
        }
    }

    /// How high a wire has to be to go over those at a point.
    fn over(&self, point: Vec2) -> f32 {
        let cell = cell_at(point);
        let (x, z) = (cell % WIDE, cell / WIDE);
        let lines = z.saturating_sub(2)..=(z + 2).min(DEEP - 1);
        let cells = lines.flat_map(|z| {
            let line = x.saturating_sub(2)..=(x + 2).min(WIDE - 1);
            line.map(move |x| z * WIDE + x)
        });
        let there = cells.flat_map(|cell| &self.0[cell]);
        let met = there.filter(|at| Vec2::new(at.x, at.z).distance(point) < 2.2 * RADIUS);
        met.fold(0.0, |top, at| top.max(at.y + 2.15 * RADIUS))
    }
}

/// Lays a wire on what is under it: out of one hole, down to rest, over what
/// it has to cross, and up into the other.
fn lay(ground: &Ground, way: &[Vec2], (from, to): (Vec3, Vec3), others: &Laid) -> Vec<Vec3> {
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
            let mut rest = (ground.under(*point) + RADIUS + 0.12).max(others.over(*point));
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
    fn a_wire_is_counted_where_it_goes_and_beside_it_until_it_is_taken_away() {
        let cell = |x: usize, z: usize| z * WIDE + x;
        // In the corner of the desk, where there is less around it.
        let path: Vec<usize> = (0..6).map(|x| cell(x, 1)).collect();
        let mut traffic = Traffic::new();
        traffic.count(&path, true);
        assert_eq!(traffic.cells[cell(3, 1)].here, [1, 0]);
        assert_eq!(traffic.cells[cell(3, 3)].two_off, [1, 0]);
        assert_eq!(traffic.cells[cell(3, 4)].three_off, [1, 0]);
        assert_eq!(traffic.cells[cell(3, 0)].around, 3);
        assert_eq!(traffic.cells[cell(3, 5)].around, 0);
        traffic.count(&path, false);
        let is_empty = |near: &Near| near.here == [0; 2] && near.around == 0;
        assert!(traffic.cells.iter().all(is_empty));
    }

    #[test]
    fn a_wire_over_another_is_as_high_as_looking_at_all_of_them_tells() {
        let wire = &wires(&[("a3", "j28")])[0];
        let mut laid = Laid(vec![Vec::new(); WIDE * DEEP]);
        laid.add(wire);
        let start = hole("a1");
        for n in 0..400_u16 {
            let (x, z) = (f32::from(n % 20) * 3.7, f32::from(n / 20) * -1.3);
            let point = Vec2::new(start.x + x, start.z + z);
            let met = wire.iter().filter(|at| {
                let at = Vec2::new(at.x, at.z);
                at.distance(point) < 2.2 * RADIUS
            });
            let top = met.fold(0.0_f32, |top, at| top.max(at.y + 2.15 * RADIUS));
            assert!((laid.over(point) - top).abs() < 1e-6, "{point}");
        }
    }

    #[test]
    fn the_same_ends_give_the_same_wires() {
        let names = [("D8", "a8"), ("D2", "a20"), ("GND", "B-3"), ("A0", "j9")];
        assert_eq!(wires(&names), wires(&names));
    }
}
