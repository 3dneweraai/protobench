//! What joins a part to the rest: its loose legs, and its cable.

use glam::{Quat, Vec3};
use protobench_project::Kind;

use crate::{
    Body, Scene,
    desk::quarter,
    mesh::Paint,
    place::{BREADBOARD, BREADBOARD_SIZE, Spread, spread},
    scene::{BLACK, LEAD},
};

/// Which way a row of legs looks: to the front when it goes from left to right.
struct Way {
    along: Vec3,
    front: Vec3,
}

impl Way {
    fn of(from: Vec3, to: Vec3) -> Self {
        let along = (to - from).with_y(0.0).normalize_or(Vec3::X);
        Self {
            along,
            front: Vec3::new(-along.z, 0.0, along.x),
        }
    }
}

/// The end of a loose leg, over the desk.
const TIP: f32 = 0.75;

fn middle(legs: &[Vec3]) -> Vec3 {
    (legs[0] + legs[legs.len() - 1]) / 2.0
}

/// How far from what it goes around a cable lies.
const CLEAR: f32 = 9.0;

/// The way of a thread of a cable that ends beside what it is of, or in front
/// of it: past a corner of it, and in from outside, never over its face.
/// `aside` is how far the thread is from the middle of the cable, which comes
/// from `from`, and `over` how much higher it goes for what is in between.
fn around(
    own: &Body,
    from: f32,
    start: Vec3,
    [aside, over]: [f32; 2],
    end: Vec3,
    out: Vec3,
) -> Vec<Vec3> {
    // By the side its end is on; in front, by the one it comes from.
    let is_beside = out.x.abs() > 0.5;
    let is_left = if is_beside {
        out.x < 0.0
    } else {
        from * 2.0 < own.min.x + own.max.x
    };
    let (edge, side) = if is_left {
        (own.min.x, -1.0)
    } else {
        (own.max.x, 1.0)
    };
    // The threads stay side by side, in the order they left in.
    let x = edge + side * CLEAR + aside;
    let last = if is_beside {
        end.z - CLEAR
    } else {
        own.max.z + CLEAR + side * aside
    };
    let mut way = vec![
        start,
        start + Vec3::new(0.0, 5.0 + over, 3.0),
        Vec3::new(x, 10.0 + over, own.min.z.min(last - 4.0)),
        Vec3::new(x, 5.0 + over, last),
        end + out * 4.0,
        end,
    ];
    // Its corners are cut, and cut again, until it bends as a cable does.
    for _ in 0..3 {
        let cut = way
            .windows(2)
            .flat_map(|pair| [0.25, 0.75].map(|part| pair[0].lerp(pair[1], part)));
        let mut soft = vec![start];
        soft.extend(cut);
        soft.push(end);
        way = soft;
    }
    way
}

impl Scene {
    /// The legs of a part that lies on the desk, bent out from under it to where
    /// wires can hold on to them. Answers their ends.
    pub(crate) fn tips(&mut self, kind: Kind, legs: &[Vec3], body: &Body) -> Vec<Vec3> {
        let low = legs.iter().copied().fold(Vec3::INFINITY, Vec3::min);
        let high = legs.iter().copied().fold(Vec3::NEG_INFINITY, Vec3::max);
        let center = (low + high) / 2.0;
        let way = Way::of(legs[0], legs[legs.len() - 1]);
        // How far the part goes from its middle, along a direction.
        let edge = |to: Vec3| {
            let far = (body.max - center).max(center - body.min);
            (to.abs() * far).element_sum()
        };
        let fan = |rank: usize, count: usize| -> f32 {
            #[allow(clippy::cast_precision_loss)]
            let from_middle = rank as f32 - (count as f32 - 1.0) / 2.0;
            from_middle * 5.4
        };
        let end = |n: usize| {
            let leg = legs[n];
            if kind.stands_apart() {
                return leg - Vec3::Z * 7.0 + Vec3::X * (fan(n, legs.len()) - (leg.x - center.x));
            }
            match spread(kind) {
                Spread::Apart => {
                    let out = if n == 0 { -way.along } else { way.along };
                    center + out * (edge(out) + 5.0).max(leg.distance(center) + 4.0)
                }
                Spread::Front => {
                    center + way.along * fan(n, legs.len()) + way.front * (edge(way.front) + 5.0)
                }
                Spread::Both => {
                    let same = |other: &&Vec3| (other.z - leg.z).abs() < 0.1;
                    let count = legs.iter().filter(same).count();
                    let before = |other: &&Vec3| same(other) && other.x < leg.x - 0.1;
                    let rank = legs.iter().filter(before).count();
                    let out = Vec3::Z * (leg.z - center.z).signum();
                    center + Vec3::X * fan(rank, count) + out * (edge(out) + 5.0)
                }
            }
        };
        let ends: Vec<Vec3> = (0..legs.len()).map(|n| end(n).with_y(TIP)).collect();
        let lead = Paint::metal(LEAD, 0.35);
        for (leg, tip) in legs.iter().zip(&ends) {
            self.mesh.tube(&[leg.with_y(0.5), *tip], 0.3, 10, &lead);
            // An eye at the end, to see where to hold.
            self.mesh.post(tip.with_y(0.35), 1.15, 0.8, 0.2, &lead);
        }
        ends
    }

    /// A cable from a row of holes to something on the desk, that ends `reach`
    /// behind its middle, or beside it or in front when it is turned. It goes
    /// over whatever stands between.
    pub(crate) fn cable(&mut self, legs: &[Vec3], colors: &[u32], stand: Vec3, reach: f32) {
        let center = middle(legs);
        let is_loose = self.is_loose;
        let edge = if is_loose {
            stand.z - reach
        } else {
            BREADBOARD.z + BREADBOARD_SIZE.1
        };
        let (facing, own) = (self.facing, self.own);
        let bend = |leg: Vec3, over: f32| -> Vec<Vec3> {
            let aside = (leg.x - center.x) * 0.55;
            if let Some(own) = &own {
                let end = stand + quarter(Vec3::new(aside, 3.0, -reach), facing);
                let out = quarter(-Vec3::Z, facing);
                return around(own, center.x, leg + Vec3::Y * 8.0, [aside, over], end, out);
            }
            let end = Vec3::new(stand.x + aside, 3.0, stand.z - reach);
            let start = leg + Vec3::Y * 8.0;
            let lying = leg.with_y(1.3) + Vec3::Z * 7.0;
            let bends = if is_loose {
                [lying, lying + Vec3::Z * 6.0, end - Vec3::Z * 7.0, end]
            } else {
                [
                    start,
                    start + Vec3::new(0.0, 6.5 + over, 2.0),
                    Vec3::new(end.x, 14.0 + over, end.z - 5.0),
                    end,
                ]
            };
            let point = |n: u8| {
                let t = f32::from(n) / 28.0;
                let mut points = bends;
                for left in (1..points.len()).rev() {
                    for n in 0..left {
                        points[n] = points[n].lerp(points[n + 1], t);
                    }
                }
                points[0]
            };
            (0..=28).map(point).collect()
        };
        let is_blocked = |over: f32| {
            legs.iter().any(|leg| {
                bend(*leg, over).iter().any(|at| {
                    let near = Vec3::splat(1.0);
                    let inside =
                        |b: &Body| at.cmpgt(b.min - near).all() && at.cmplt(b.max + near).all();
                    self.desk.iter().any(inside)
                })
            })
        };
        let over = (0..12_u8).map(|n| f32::from(n) * 6.0);
        let over = over.clone().find(|over| !is_blocked(*over)).unwrap_or(0.0);

        let black = Paint::new(BLACK, 0.55);
        let mut paths = Vec::new();
        for (leg, color) in legs.iter().zip(colors) {
            let (plug, half) = if is_loose {
                let half = Vec3::new(1.2, 1.2, 3.6);
                (leg.with_y(1.3) + Vec3::Z * 3.6, half)
            } else {
                self.pins(&[*leg], 1.0);
                (*leg + Vec3::Y * 4.6, Vec3::new(1.2, 3.6, 1.2))
            };
            self.mesh.block_at(plug, half, 0.15, Quat::IDENTITY, &black);
            let path = bend(*leg, if is_loose { 0.0 } else { over });
            self.mesh.tube(&path, 0.6, 10, &Paint::new(*color, 0.45));
            paths.push(path);
        }
        self.threads = paths;
        self.after_cable = self.mesh.vertices.len();
        let wide = Vec3::new(1.4, 0.0, 1.4);
        self.cables.push(Body {
            min: legs[0].min(legs[legs.len() - 1]) - wide,
            max: (legs[0].max(legs[legs.len() - 1]) + wide)
                .with_z(edge)
                .with_y(center.y + 7.0),
        });
    }
}
