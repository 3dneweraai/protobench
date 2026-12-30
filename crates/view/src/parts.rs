//! The parts that are more than two legs and a body.

use glam::{Quat, Vec2, Vec3};
use protobench_project::{Kind, LedColor};

use crate::{
    Body, Lamp, Scene,
    decal::Tag,
    desk::quarter,
    mesh::Paint,
    place::{BREADBOARD, BREADBOARD_SIZE, Spread, spread},
    scene::{BLACK, LEAD, light},
};

/// Which way a row of legs looks: to the front when it goes from left to right.
struct Way {
    along: Vec3,
    front: Vec3,
    turn: Quat,
}

impl Way {
    fn of(from: Vec3, to: Vec3) -> Self {
        let along = (to - from).with_y(0.0).normalize_or(Vec3::X);
        Self {
            along,
            front: Vec3::new(-along.z, 0.0, along.x),
            turn: Quat::from_rotation_y((-along.z).atan2(along.x)),
        }
    }

    /// So much to the right, up and to the front of a point.
    fn at(&self, from: Vec3, right: f32, up: f32, front: f32) -> Vec3 {
        from + self.along * right + Vec3::Y * up + self.front * front
    }

    /// The space of a box around a point of the desk, whichever way it looks.
    fn body(&self, center: Vec3, half: Vec3) -> Body {
        let reach = self.along.abs() * half.x + self.front.abs() * half.z;
        Body {
            min: center - reach,
            max: center + reach + Vec3::Y * half.y,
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
    /// Straight legs, up to a height over the holes.
    pub(crate) fn pins(&mut self, legs: &[Vec3], height: f32) {
        let lead = Paint::metal(LEAD, 0.35);
        for &leg in legs {
            let path = [leg - Vec3::Y * 2.0, leg + Vec3::Y * height];
            self.mesh.tube(&path, 0.27, 10, &lead);
        }
    }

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

    pub(crate) fn potentiometer(&mut self, legs: &[Vec3]) -> Body {
        let (way, center) = (Way::of(legs[0], legs[2]), middle(legs));
        self.pins(legs, 1.2);
        let blue = Paint::new(0x1f_5f_b4, 0.42);
        let body = way.at(center, 0.0, 3.4, 0.0);
        self.mesh
            .block_at(body, Vec3::new(4.75, 2.4, 4.75), 0.35, way.turn, &blue);
        // The knob, which turns, with a line that says where to.
        let pivot = way.at(center, 0.0, 5.8, 0.0);
        let spinner = self.spinner(pivot);
        let mut white = Paint::new(0xe9_e7_e0, 0.5);
        white.spinner = Some(spinner);
        let mut dark = Paint::new(0x24_25_28, 0.5);
        dark.spinner = Some(spinner);
        self.mesh.post(pivot, 3.7, 1.3, 0.3, &white);
        let line = pivot + Vec3::new(0.0, 1.33, -1.3);
        let half = Vec3::new(0.38, 0.05, 2.0);
        self.mesh.block_at(line, half, 0.0, Quat::IDENTITY, &dark);
        way.body(center, Vec3::new(4.75, 7.3, 4.75))
    }

    pub(crate) fn ceramic(&mut self, legs: &[Vec3]) -> Body {
        let (way, center) = (Way::of(legs[0], legs[1]), middle(legs));
        let lead = Paint::metal(LEAD, 0.35);
        for (leg, side) in [(legs[0], -1.0), (legs[1], 1.0)] {
            let path = [
                leg - Vec3::Y * 2.0,
                leg + Vec3::Y * 1.4,
                way.at(center, side * 1.5, 3.4, 0.0),
            ];
            self.mesh.tube(&path, 0.25, 10, &lead);
        }
        let clay = Paint::new(0xcf_85_33, 0.5);
        let shape = [
            (0.0, 0.0),
            (0.05, 1.9),
            (0.5, 2.7),
            (1.5, 2.7),
            (1.95, 1.9),
            (2.0, 0.0),
        ];
        let back = way.at(center, 0.0, 5.2, -1.0);
        self.mesh.lathe(back, way.front, &shape, 28, &clay);
        way.body(center, Vec3::new(2.7, 7.9, 1.0))
    }

    pub(crate) fn electrolytic(&mut self, legs: &[Vec3], farads: f64) -> Body {
        let (way, center) = (Way::of(legs[0], legs[1]), middle(legs));
        // Ten times the capacitance takes about twice the room.
        #[allow(clippy::cast_possible_truncation)]
        let size = (farads * 1e6).max(1.0).log10() as f32;
        let (radius, height) = (2.0 + size * 0.75, 6.0 + size * 1.7);
        self.pins(legs, 1.0);
        let foot = center + Vec3::Y * 0.9;
        let sleeve = Paint::new(0x20_2b_4a, 0.38);
        let shape = [
            (0.0, 0.0),
            (0.0, radius - 0.3),
            (0.3, radius),
            (0.9, radius),
            (1.2, radius - 0.18),
            (1.5, radius),
            (height - 0.4, radius),
            (height, radius - 0.35),
        ];
        self.mesh.lathe(foot, Vec3::Y, &shape, 32, &sleeve);
        let lid = [(height - 0.02, radius - 0.35), (height - 0.12, 0.0)];
        let steel = Paint::metal(0xcf_d2_d5, 0.34);
        self.mesh.lathe(foot, Vec3::Y, &lid, 32, &steel);
        // The stripe, with its minus signs, is on the negative side.
        let pale = Paint::new(0xc9_d2_e2, 0.45);
        let side = way.at(foot, radius - 0.02, height / 2.0 + 0.4, 0.0);
        let half = Vec3::new(0.05, height / 2.0 - 1.1, 0.85);
        self.mesh.block_at(side, half, 0.0, way.turn, &pale);
        let marks = Paint::new(0x20_2b_4a, 0.5);
        for n in [-0.5, 0.5] {
            let at = way.at(side, 0.05, n * height * 0.4, 0.0);
            let half = Vec3::new(0.03, 0.18, 0.5);
            self.mesh.block_at(at, half, 0.0, way.turn, &marks);
        }
        way.body(center, Vec3::new(radius, height + 0.9, radius))
    }

    pub(crate) fn transistor(&mut self, legs: &[Vec3]) -> Body {
        let (way, center) = (Way::of(legs[0], legs[2]), middle(legs));
        let lead = Paint::metal(LEAD, 0.35);
        for (leg, side) in legs.iter().zip([-1.0, 0.0, 1.0]) {
            let path = [
                *leg - Vec3::Y * 2.0,
                *leg + Vec3::Y * 1.2,
                way.at(center, side * 1.27, 3.4, 0.0),
                way.at(center, side * 1.27, 4.2, 0.0),
            ];
            self.mesh.tube(&path, 0.24, 10, &lead);
        }
        // Half round behind, and flat in front.
        let mut outline: Vec<Vec2> = Vec::new();
        for n in 0..=16_u8 {
            let angle = std::f32::consts::PI * (1.0 + f32::from(n) / 16.0);
            outline.push(Vec2::new(angle.cos() * 2.35, angle.sin() * 2.35));
        }
        outline.push(Vec2::new(2.35, 1.1));
        outline.push(Vec2::new(-2.35, 1.1));
        let placed = outline.iter().map(|p| {
            let at = way.at(center, p.x, 0.0, p.y);
            Vec2::new(at.x, at.z)
        });
        let placed: Vec<Vec2> = placed.collect();
        let black = Paint::new(0x22_23_26, 0.55);
        let low = center.y + 3.8;
        self.mesh.prism(&placed, low, low + 4.8, 0.2, &black);
        let corner = way.at(center, -2.0, 8.0, 1.12);
        let down = -Vec3::Y * 2.6;
        self.tag(Tag::Transistor, corner, way.along * 4.0, down, 0.55);
        way.body(center, Vec3::new(2.6, 8.6, 2.0))
    }

    pub(crate) fn thermistor(&mut self, legs: &[Vec3]) -> Body {
        let (way, center) = (Way::of(legs[0], legs[1]), middle(legs));
        let lead = Paint::metal(LEAD, 0.35);
        for (leg, side) in [(legs[0], -1.0), (legs[1], 1.0)] {
            let path = [
                leg - Vec3::Y * 2.0,
                leg + Vec3::Y * 1.0,
                way.at(center, side * 0.7, 4.6, 0.0),
            ];
            self.mesh.tube(&path, 0.22, 10, &lead);
        }
        let green = Paint::new(0x1f_4d_3a, 0.3);
        let shape = [
            (0.0, 0.0),
            (0.3, 1.2),
            (1.3, 1.9),
            (2.4, 1.9),
            (3.5, 1.3),
            (4.0, 0.0),
        ];
        let base = way.at(center, 0.0, 4.0, 0.0);
        self.mesh.lathe(base, Vec3::Y, &shape, 24, &green);
        way.body(center, Vec3::new(1.9, 8.0, 1.9))
    }

    pub(crate) fn ranger(&mut self, legs: &[Vec3]) -> Body {
        let (way, center) = (Way::of(legs[0], legs[3]), middle(legs));
        self.pins(legs, 4.0);
        let board = Paint::new(0x1c_58_a8, 0.4);
        let middle = way.at(center, 0.0, 13.0, 0.0);
        self.mesh
            .block_at(middle, Vec3::new(22.5, 10.0, 0.8), 0.1, way.turn, &board);
        let black = Paint::new(BLACK, 0.55);
        let strip = way.at(center, 0.0, 4.2, 0.6);
        self.mesh
            .block_at(strip, Vec3::new(5.1, 1.3, 1.3), 0.15, way.turn, &black);
        // The mouth and the ear.
        let steel = Paint::metal(0xd2_d5_d8, 0.28);
        let mesh = Paint::metal(0x5a_5d_62, 0.6);
        for side in [-13.0, 13.0] {
            let base = way.at(middle, side, 0.0, 0.8);
            let can = [
                (0.0, 8.0),
                (11.4, 8.0),
                (12.0, 7.6),
                (12.0, 6.7),
                (11.2, 6.6),
            ];
            self.mesh.lathe(base, way.front, &can, 40, &steel);
            self.mesh
                .lathe(base, way.front, &[(11.2, 6.7), (11.25, 0.0)], 40, &mesh);
            for ring in [1.8, 3.6, 5.4] {
                let ridge = [(11.2, ring), (11.4, ring - 0.2), (11.2, ring - 0.4)];
                self.mesh.lathe(base, way.front, &ridge, 32, &steel);
            }
        }
        let corner = way.at(middle, -4.6, 8.6, 0.83);
        let down = -Vec3::Y * 2.4;
        self.tag(Tag::Ranger, corner, way.along * 9.2, down, 0.4);
        let can = way.at(middle, 0.0, 2.2, 1.6);
        self.mesh
            .block_at(can, Vec3::new(3.6, 1.6, 1.0), 0.6, way.turn, &steel);
        // Deeper in front, where the cans are.
        let half = Vec3::new(22.5, 23.0, 7.0);
        way.body(way.at(center, 0.0, 0.0, 6.0), half)
    }

    /// A sensor of temperature and humidity, standing on its four legs with
    /// its grid to the front: the small blue one, or the taller white one,
    /// which has a tab with a hole to hang it by.
    pub(crate) fn dht(&mut self, legs: &[Vec3], is_fine: bool) -> Body {
        let (way, center) = (Way::of(legs[0], legs[3]), middle(legs));
        self.pins(legs, 3.5);
        // Half as wide and as deep as it is, and how tall.
        let (color, wide, tall, deep) = if is_fine {
            (0xec_ec_e6, 7.55, 20.0, 3.85)
        } else {
            (0x2f_86_d1, 7.75, 12.0, 2.75)
        };
        let shell = Paint::new(color, 0.5);
        let low = 3.0;
        let body = way.at(center, 0.0, low + tall / 2.0, 0.0);
        let half = Vec3::new(wide, tall / 2.0, deep);
        self.mesh.block_at(body, half, 0.5, way.turn, &shell);
        // The grid the air comes in by.
        let dark = Paint::new(if is_fine { 0x8d_8f_8c } else { 0x12_3c_66 }, 0.8);
        let (rows, columns, slot) = if is_fine {
            (7_u8, 4_u8, Vec3::new(1.15, 0.5, 0.05))
        } else {
            (4, 5, Vec3::new(0.75, 0.75, 0.05))
        };
        for row in 0..rows {
            for column in 0..columns {
                let across = (f32::from(column) + 0.5) / f32::from(columns) - 0.5;
                let up = (f32::from(row) + 0.5) / f32::from(rows) - 0.5;
                let at = way.at(body, across * wide * 1.7, up * tall * 0.8, deep);
                self.mesh.block_at(at, slot, 0.0, way.turn, &dark);
            }
        }
        let mut top = low + tall;
        if is_fine {
            let tab = way.at(center, 0.0, top + 2.4, -deep + 0.9);
            let half = Vec3::new(4.2, 2.6, 0.9);
            self.mesh.block_at(tab, half, 0.4, way.turn, &shell);
            let hole = way.at(tab, 0.0, 0.2, 0.86);
            let disc = [(0.0, 1.45), (0.06, 1.45), (0.07, 0.0)];
            self.mesh
                .lathe(hole, way.front, &disc, 24, &Paint::new(BLACK, 0.8));
            top += 5.0;
        }
        way.body(center.with_y(0.0), Vec3::new(wide, top, deep))
    }

    pub(crate) fn rgb(&mut self, legs: &[Vec3]) -> Body {
        let (way, center) = (Way::of(legs[0], legs[3]), middle(legs));
        let base = way.at(center, 0.0, 4.4, 0.0);
        let lead = Paint::metal(LEAD, 0.35);
        for (leg, side) in legs.iter().zip([-1.8, -0.6, 0.6, 1.8]) {
            let path = [
                *leg - Vec3::Y * 2.0,
                *leg + Vec3::Y * 1.0,
                way.at(base, side, -1.2, 0.0),
                way.at(base, side, 0.2, 0.0),
            ];
            self.mesh.tube(&path, 0.25, 10, &lead);
        }
        let mut milk = Paint::new(0xdf_e2_e8, 0.3);
        milk.lamp = Some(self.lamps.len());
        milk.lamps = 3;
        self.dome(base, &milk);
        for color in [LedColor::Red, LedColor::Green, LedColor::Blue] {
            self.lamps.push(Lamp {
                at: base + Vec3::Y * 5.0,
                // Three of them in one: each a part of the light.
                color: light(color) * 0.6,
                reach: 13.0,
            });
        }
        way.body(center, Vec3::new(3.2, 12.6, 2.9))
    }

    /// The body of an LED of 5 mm, standing on its rim.
    pub(crate) fn dome(&mut self, base: Vec3, paint: &Paint) {
        let mut shape = vec![(0.0, 0.0), (0.0, 2.9), (1.0, 2.9), (1.0, 2.5), (5.6, 2.5)];
        for step in 1..=8_u8 {
            let angle = f32::from(step) / 8.0 * std::f32::consts::FRAC_PI_2;
            shape.push((5.6 + 2.5 * angle.sin(), 2.5 * angle.cos()));
        }
        self.mesh.lathe(base, Vec3::Y, &shape, 32, paint);
    }

    /// Its legs are the five in front, from left to right, then the five behind.
    pub(crate) fn digit(&mut self, legs: &[Vec3]) -> Body {
        let way = Way::of(legs[0], legs[4]);
        let center = (legs[2] + legs[7]) / 2.0;
        self.pins(legs, 1.0);
        let black = Paint::new(0x1d_1e_21, 0.45);
        let body = way.at(center, 0.0, 4.6, 0.0);
        self.mesh
            .block_at(body, Vec3::new(6.35, 4.0, 9.5), 0.2, way.turn, &black);
        let face = Paint::new(0x2b_2c_30, 0.6);
        let top = way.at(center, 0.0, 8.6, 0.0);
        self.mesh
            .block_at(top, Vec3::new(6.0, 0.06, 9.1), 0.0, way.turn, &face);
        let (flat, tall) = (Vec3::new(2.45, 0.08, 0.6), Vec3::new(0.6, 0.08, 2.3));
        for (right, front, half) in [
            (0.0, -5.6, flat),
            (3.1, -2.8, tall),
            (3.1, 2.8, tall),
            (0.0, 5.6, flat),
            (-3.1, 2.8, tall),
            (-3.1, -2.8, tall),
            (0.0, 0.0, flat),
            (5.0, 6.0, Vec3::new(0.6, 0.08, 0.6)),
        ] {
            let mut paint = Paint::new(0x4c_30_2e, 0.35);
            paint.lamp = Some(self.lamps.len());
            let at = way.at(top, right, 0.1, front);
            self.mesh.block_at(at, half, 0.0, way.turn, &paint);
            self.lamps.push(Lamp {
                at: at + Vec3::Y * 0.4,
                color: light(LedColor::Red),
                reach: 3.6,
            });
        }
        way.body(center, Vec3::new(6.35, 8.8, 9.5))
    }

    pub(crate) fn relay(&mut self, legs: &[Vec3]) -> Body {
        let way = Way::of(legs[0], legs[1]);
        let center = (legs[0] + legs[4]) / 2.0;
        self.pins(legs, 0.8);
        let blue = Paint::new(0x1d_5c_b5, 0.36);
        let body = way.at(center, 0.0, 8.2, 0.0);
        self.mesh
            .block_at(body, Vec3::new(9.5, 7.6, 7.8), 0.4, way.turn, &blue);
        let corner = way.at(center, -8.0, 15.82, -4.0);
        self.tag(Tag::Relay, corner, way.along * 16.0, way.front * 8.0, 0.36);
        way.body(center, Vec3::new(9.5, 15.8, 7.8))
    }

    /// A thing that moves around the vertical at a point.
    pub(crate) fn spinner(&mut self, pivot: Vec3) -> usize {
        self.spinners.push(pivot);
        self.spinners.len() - 1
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

    pub(crate) fn motion(&mut self, legs: &[Vec3], stand: Vec3) -> Body {
        self.cable(legs, &[0xd8_3a_34, 0xe0_a5_26, 0x2b_2d_31], stand, 10.0);
        let green = Paint::new(0x1f_6b_45, 0.45);
        let half = Vec3::new(16.0, 0.8, 12.0);
        self.mesh
            .block_at(stand + Vec3::Y * 4.0, half, 0.1, Quat::IDENTITY, &green);
        let black = Paint::new(BLACK, 0.55);
        for (x, z) in [(-13.5, -9.5), (13.5, -9.5), (-13.5, 9.5), (13.5, 9.5)] {
            self.mesh
                .post(stand + Vec3::new(x, 0.0, z), 1.6, 3.2, 0.1, &black);
        }
        let white = Paint::new(0xee_ee_ea, 0.32);
        let base = [(0.0, 11.6), (2.4, 11.6), (2.4, 11.0)];
        let foot = stand + Vec3::Y * 4.8;
        self.mesh.lathe(foot, Vec3::Y, &base, 40, &white);
        // Many flat faces: each looks somewhere.
        let mut shape = Vec::new();
        for step in 0..=6_u8 {
            let angle = f32::from(step) / 6.0 * std::f32::consts::FRAC_PI_2;
            shape.push((2.4 + 9.4 * angle.sin(), 11.0 * angle.cos()));
        }
        self.mesh.lathe(foot, Vec3::Y, &shape, 14, &white);
        Body {
            min: stand - Vec3::new(16.0, 0.0, 12.0),
            max: stand + Vec3::new(16.0, 17.0, 12.0),
        }
    }

    pub(crate) fn servo(&mut self, legs: &[Vec3], stand: Vec3) -> Body {
        self.cable(legs, &[0x6b_3f_22, 0xd8_3a_34, 0xe8_85_2f], stand, 6.0);
        let blue = Paint::new(0x24_63_c4, 0.3);
        let half = Vec3::new(11.4, 11.0, 6.0);
        self.mesh
            .block_at(stand + Vec3::Y * 11.0, half, 0.4, Quat::IDENTITY, &blue);
        let ears = Vec3::new(16.2, 1.25, 6.0);
        self.mesh
            .block_at(stand + Vec3::Y * 17.0, ears, 0.2, Quat::IDENTITY, &blue);
        let shaft = stand + Vec3::new(-5.4, 22.0, 0.0);
        self.mesh.post(shaft, 5.9, 4.4, 0.4, &blue);
        self.mesh
            .post(shaft + Vec3::new(6.6, 0.0, 0.0), 2.8, 4.4, 0.3, &blue);
        // The horn, which turns.
        let pivot = shaft + Vec3::Y * 4.4;
        let mut white = Paint::new(0xf0_ef_ea, 0.4);
        white.spinner = Some(self.spinner(pivot));
        self.mesh.post(pivot, 3.4, 3.6, 0.3, &white);
        let arm = pivot + Vec3::new(8.0, 2.6, 0.0);
        self.mesh
            .block_at(arm, Vec3::new(8.6, 0.8, 1.9), 0.5, Quat::IDENTITY, &white);
        let mut red = Paint::new(0xe0_40_36, 0.4);
        red.spinner = white.spinner;
        let tip = pivot + Vec3::new(14.6, 3.45, 0.0);
        self.mesh.post(tip, 1.1, 0.3, 0.05, &red);
        Body {
            min: stand - Vec3::new(16.2, 0.0, 6.0),
            max: stand + Vec3::new(16.2, 30.0, 6.0),
        }
    }

    pub(crate) fn motor(&mut self, legs: &[Vec3], stand: Vec3) -> Body {
        self.cable(legs, &[0xd8_3a_34, 0x2b_2d_31], stand, 9.0);
        let white = Paint::new(0xe8_e6_df, 0.5);
        self.mesh.post(stand, 9.4, 5.0, 0.5, &white);
        let steel = Paint::metal(0xcd_d0_d4, 0.3);
        self.mesh
            .post(stand + Vec3::Y * 5.0, 9.7, 18.0, 0.9, &steel);
        self.mesh
            .post(stand + Vec3::Y * 23.0, 3.0, 1.6, 0.2, &steel);
        let pivot = stand + Vec3::Y * 24.6;
        let spinner = self.spinner(pivot);
        let mut axle = Paint::metal(0xb8_bb_c0, 0.3);
        axle.spinner = Some(spinner);
        self.mesh.post(pivot, 0.9, 5.0, 0.1, &axle);
        let mut orange = Paint::new(0xf0_7a_22, 0.35);
        orange.spinner = Some(spinner);
        let hub = pivot + Vec3::Y * 2.0;
        self.mesh.post(hub, 2.7, 3.4, 0.6, &orange);
        for blade in 0..3_u8 {
            let turn = Quat::from_rotation_y(f32::from(blade) * std::f32::consts::TAU / 3.0);
            let pitch = Quat::from_rotation_x(0.42);
            let at = hub + Vec3::Y * 1.7 + turn * Vec3::X * 9.0;
            let half = Vec3::new(7.4, 0.3, 2.9);
            self.mesh.block_at(at, half, 0.25, turn * pitch, &orange);
        }
        Body {
            min: stand - Vec3::new(11.0, 0.0, 11.0),
            max: stand + Vec3::new(11.0, 30.5, 11.0),
        }
    }
}
