//! The board: the size, the shape and the pins of an Arduino Uno R3, with our
//! name on it.

use glam::{Quat, Vec2, Vec3};

use crate::{
    Lamp, Scene,
    decal::{self, BOARD_SHEET, Tag},
    mesh::Paint,
    place::{BOARD_TOP, HEADER_TOP, board},
    scene::{BLACK, BOARD_LED, LEAD, SCREWS, light},
};

/// How thick the board is.
const THICK: f32 = 1.6;
/// The radius of the holes for screws.
pub(crate) const SCREW: f32 = 1.6;

/// Its outline, in mils, counterclockwise from the bottom left.
const OUTLINE: [(f32, f32); 9] = [
    (0.0, 0.0),
    (2_600.0, 0.0),
    (2_600.0, 100.0),
    (2_700.0, 200.0),
    (2_700.0, 1_490.0),
    (2_600.0, 1_590.0),
    (2_600.0, 2_040.0),
    (2_540.0, 2_100.0),
    (0.0, 2_100.0),
];

/// The two sides of a rounded shape, as an outline for a prism.
fn stadium(center: Vec3, half: f32, radius: f32) -> Vec<Vec2> {
    (0..24_u8)
        .map(|n| {
            let angle = (f32::from(n) + 0.5) / 24.0 * std::f32::consts::TAU;
            let side = half.copysign(angle.cos());
            Vec2::new(
                center.x + side + angle.cos() * radius,
                center.z + angle.sin() * radius,
            )
        })
        .collect()
}

impl Scene {
    pub(crate) fn board(&mut self) {
        self.slab();
        for (x, y, count, names) in [
            (740.0, 2_000.0, 10, Tag::HighNames),
            (1_800.0, 2_000.0, 8, Tag::LowNames),
            (1_100.0, 100.0, 8, Tag::PowerNames),
            (2_000.0, 100.0, 6, Tag::AnalogNames),
        ] {
            self.header(x, y, count);
            // The names on both sides, for a person to read from either.
            let white = Paint::new(0xff_ff_ff, 0.55);
            for n in 0..count {
                let foot = board(x + f32::from(n) * 100.0, y) + Vec3::Y * 0.15;
                for side in [1.0, -1.0] {
                    let left = foot + Vec3::new(-1.27 * side, 0.0, 1.29 * side);
                    let right = left + Vec3::X * 2.54 * side;
                    let up = Vec3::Y * 8.2;
                    let corners = [left + up, left, right, right + up];
                    self.mesh.face_with(&corners, &names.pin(n), &white);
                }
            }
        }
        self.usb();
        self.jack();
        self.chip();
        self.power();
        self.clock();
        self.small_parts();
        self.board_leds();
    }

    /// A printed label: `right` and `down` are its sides, from its top left.
    pub(crate) fn tag(&mut self, tag: Tag, corner: Vec3, right: Vec3, down: Vec3, rough: f32) {
        let corners = [corner, corner + down, corner + down + right, corner + right];
        let paint = Paint::new(0xff_ff_ff, rough);
        self.mesh.face_with(&corners, &tag.uvs(), &paint);
    }

    fn block(&mut self, center: Vec3, half: Vec3, bevel: f32, paint: &Paint) {
        self.mesh
            .block_at(center, half, bevel, Quat::IDENTITY, paint);
    }

    fn slab(&mut self) {
        let low = BOARD_TOP - THICK;
        let edge: Vec<Vec3> = OUTLINE.iter().map(|(x, y)| board(*x, *y)).collect();
        // Fiberglass between the two green sides.
        let glass = Paint::new(0xa9_9a_62, 0.7);
        let middle = board(1_350.0, 1_050.0);
        for n in 0..edge.len() {
            let (a, b) = (edge[n], edge[(n + 1) % edge.len()]);
            let side = [a.with_y(low), b.with_y(low), b, a];
            self.mesh.face(&side, &glass);
            for (y, flip) in [(BOARD_TOP, false), (low, true)] {
                let mut fan = [middle, a, b].map(|p| p.with_y(y));
                if flip {
                    fan.reverse();
                }
                let uvs = fan.map(|p| BOARD_SHEET.uv(Vec2::new(p.x, p.z)));
                self.mesh
                    .face_with(&fan, &uvs, &Paint::new(0xff_ff_ff, 0.36));
            }
        }
        for (x, y) in SCREWS {
            // The wall of the hole, which looks inward.
            let wall = [(THICK, SCREW), (0.0, SCREW)];
            let foot = board(x, y).with_y(low);
            self.mesh.lathe(foot, Vec3::Y, &wall, 28, &glass);
        }
        // Rubber feet, away from the holes.
        for (x, y) in [
            (200.0, 700.0),
            (200.0, 1_250.0),
            (2_500.0, 650.0),
            (2_450.0, 1_800.0),
        ] {
            let foot = board(x, y).with_y(0.0);
            self.mesh
                .post(foot, 3.2, low, 0.3, &Paint::new(0x2a_2b_2d, 0.8));
        }
    }

    /// A row of sockets, the first at `x`, `y` mils.
    fn header(&mut self, x: f32, y: f32, count: u16) {
        let black = Paint::new(BLACK, 0.55);
        for n in 0..count {
            let foot = board(x + f32::from(n) * 100.0, y);
            // One housing a pin: the grooves between them are what tells them
            // apart from the side.
            let half = Vec3::new(1.27, 0.0, 1.27);
            let top = (foot + half).with_y(HEADER_TOP);
            self.mesh.block(foot - half, top, 0.14, &black);
            let at = foot.with_y(HEADER_TOP + 0.02);
            for (half, color, lift) in [(0.72, 0x0b_0b_0c, 0.0), (0.40, 0x8a_6f_38, 0.01)] {
                let square = [(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (1.0, -1.0)];
                let corners = square.map(|(a, b)| at + Vec3::new(a * half, lift, b * half));
                self.mesh.face(&corners, &Paint::new(color, 0.7));
            }
        }
    }

    fn usb(&mut self) {
        let shell = Paint::metal(0xc8_cb_ce, 0.30);
        let dark = Paint::new(0x0c_0c_0d, 0.9);
        let at = board(0.0, 1_500.0);
        let (min, max) = (Vec3::new(-6.0, 0.0, -6.0), Vec3::new(9.8, 10.9, 6.0));
        self.mesh.block(at + min, at + max, 0.45, &shell);
        // The lip around the mouth.
        let (min, max) = (Vec3::new(-6.35, 0.0, -6.1), Vec3::new(-5.7, 11.0, 6.1));
        self.mesh.block(at + min, at + max, 0.2, &shell);
        // Where the shell is folded and where its springs are.
        let top = at + Vec3::new(-5.7, 10.92, -6.0);
        self.tag(Tag::UsbTop, top, Vec3::X * 15.3, Vec3::Z * 12.0, 0.3);
        for side in [-1.0, 1.0] {
            let slot = at + Vec3::new(1.2, 5.6, side * 6.0);
            self.block(slot, Vec3::new(2.6, 0.75, 0.03), 0.0, &dark);
        }
        let front = at.x - 6.37;
        let face = |x: f32, low: f32, high: f32, half: f32| {
            [
                Vec3::new(x, at.y + low, at.z - half),
                Vec3::new(x, at.y + low, at.z + half),
                Vec3::new(x, at.y + high, at.z + half),
                Vec3::new(x, at.y + high, at.z - half),
            ]
        };
        self.mesh.face(&face(front, 1.5, 9.4, 4.3), &dark);
        // The tongue, and its contacts.
        let white = Paint::new(0xec_ea_e4, 0.5);
        self.block(
            at + Vec3::new(-6.2, 5.4, 0.0),
            Vec3::new(0.22, 1.6, 2.8),
            0.1,
            &white,
        );
        let gold = Paint::metal(0xdc_b4_5e, 0.3);
        for (y, z) in [(6.6, -1.25), (6.6, 1.25), (4.2, -1.25), (4.2, 1.25)] {
            let contact = at + Vec3::new(-6.44, y, z);
            self.block(contact, Vec3::new(0.02, 0.2, 0.5), 0.0, &gold);
        }
    }

    fn jack(&mut self) {
        let black = Paint::new(BLACK, 0.48);
        let at = board(0.0, 300.0);
        // A box behind, a barrel in front.
        let (min, max) = (Vec3::new(1.5, 0.0, -4.5), Vec3::new(11.6, 10.6, 4.5));
        self.mesh.block(at + min, at + max, 0.5, &black);
        let (min, max) = (Vec3::new(-1.9, 0.0, -4.5), Vec3::new(1.4, 10.9, 4.5));
        self.mesh.block(at + min, at + max, 0.7, &black);
        let front = at + Vec3::new(-1.9, 6.2, 0.0);
        let mouth = Paint::new(0x05_05_06, 0.9);
        let ring = [(0.0, 3.9), (0.25, 3.7), (0.25, 3.2), (0.02, 3.2)];
        self.mesh.lathe(front, -Vec3::X, &ring, 36, &black);
        let hole = [(0.03, 3.2), (0.03, 0.0)];
        self.mesh.lathe(front, -Vec3::X, &hole, 36, &mouth);
        let pin = [(0.0, 1.05), (0.5, 1.05), (0.7, 0.8), (0.7, 0.0)];
        let steel = Paint::metal(0xc8_cb_ce, 0.3);
        self.mesh.lathe(front, -Vec3::X, &pin, 24, &steel);
        // Its three legs, soldered behind and beside.
        for (x, z) in [(11.9, 0.0), (6.0, 4.75)] {
            let leg = at + Vec3::new(x, 0.35, z);
            self.block(
                leg,
                Vec3::new(0.6, 0.35, 0.6),
                0.1,
                &Paint::metal(LEAD, 0.4),
            );
        }
    }

    fn chip(&mut self) {
        let center = board(1_830.0, 730.0);
        let socket = Paint::new(0x20_21_24, 0.55);
        self.block(
            center + Vec3::Y * 2.0,
            Vec3::new(18.0, 2.0, 4.6),
            0.2,
            &socket,
        );
        let top = center + Vec3::Y * 6.0;
        let body = Paint::new(0x2a_2b_2e, 0.62);
        // Two halves, each drafted away from the seam the legs come out of.
        self.block(top + Vec3::Y * 0.65, Vec3::new(17.4, 1.05, 3.3), 0.3, &body);
        self.block(top - Vec3::Y * 0.9, Vec3::new(17.4, 0.8, 3.3), 0.3, &body);
        self.block(top - Vec3::Y * 0.2, Vec3::new(17.5, 0.3, 3.42), 0.05, &body);
        let corner = top + Vec3::new(-17.1, 1.712, -3.0);
        self.tag(Tag::Chip, corner, Vec3::X * 34.2, Vec3::Z * 6.0, 0.6);

        let lead = Paint::metal(LEAD, 0.32);
        for n in 0..14_u8 {
            let x = (f32::from(n) - 6.5) * 2.54;
            for side in [-1.0, 1.0] {
                let shoulder = top + Vec3::new(x, -0.2, side * 3.75);
                self.block(shoulder, Vec3::new(0.7, 0.13, 0.42), 0.05, &lead);
                let bend = shoulder + Vec3::new(0.0, -0.75, side * 0.36);
                self.block(bend, Vec3::new(0.7, 0.8, 0.13), 0.05, &lead);
                let leg = shoulder + Vec3::new(0.0, -1.8, side * 0.36);
                self.block(leg, Vec3::new(0.24, 0.5, 0.12), 0.03, &lead);
            }
        }
    }

    /// Between the jack and the pins: diode, capacitors, regulator, and what
    /// picks the source.
    fn power(&mut self) {
        let base = Paint::new(BLACK, 0.6);
        let can = Paint::metal(0xcd_cf_d2, 0.36);
        for y in [600.0, 340.0] {
            let at = board(690.0, y);
            // Two of the corners of the base are cut, on the positive side.
            let outline = [
                (-3.2, -3.2),
                (2.2, -3.2),
                (3.2, -2.2),
                (3.2, 2.2),
                (2.2, 3.2),
                (-3.2, 3.2),
            ];
            let outline = outline.map(|(x, z)| Vec2::new(at.x + x, at.z + z));
            self.mesh.prism(&outline, at.y, at.y + 0.9, 0.12, &base);
            let shape = [
                (0.0, 3.0),
                (0.7, 3.0),
                (0.95, 2.82),
                (1.2, 3.0),
                (4.7, 3.0),
                (5.0, 2.8),
                (5.0, 0.0),
            ];
            let foot = at + Vec3::Y * 0.8;
            self.mesh.lathe(foot, Vec3::Y, &shape, 36, &can);
            let top = foot + Vec3::new(-2.75, 5.02, -2.75);
            self.tag(Tag::Can, top, Vec3::X * 5.5, Vec3::Z * 5.5, 0.4);
        }

        let plastic = Paint::new(0x26_27_2a, 0.6);
        let lead = Paint::metal(LEAD, 0.38);
        // The regulator: three legs toward the pins, a wide tab behind.
        let at = board(970.0, 440.0);
        self.block(at + Vec3::Y * 0.9, Vec3::new(3.2, 0.8, 1.7), 0.18, &plastic);
        let corner = at + Vec3::new(-3.0, 1.712, -1.5);
        self.tag(Tag::Regulator, corner, Vec3::X * 6.0, Vec3::Z * 3.0, 0.6);
        // What picks between USB and the jack: eight legs.
        let at = board(980.0, 650.0);
        self.block(
            at + Vec3::Y * 0.85,
            Vec3::new(2.45, 0.7, 1.95),
            0.15,
            &plastic,
        );
        for n in 0..4_u8 {
            for side in [-1.0, 1.0] {
                let leg = at + Vec3::new((f32::from(n) - 1.5) * 1.27, 0.25, side * 2.5);
                self.block(leg, Vec3::new(0.21, 0.2, 0.55), 0.05, &lead);
            }
        }
        // The diode, its band where the current comes out.
        let at = board(455.0, 800.0);
        self.block(at + Vec3::Y * 1.1, Vec3::new(2.2, 1.0, 1.3), 0.25, &plastic);
        self.block(
            at + Vec3::new(1.35, 1.1, 0.0),
            Vec3::new(0.32, 1.02, 1.32),
            0.2,
            &Paint::new(0xd8_d9_da, 0.5),
        );
        for side in [-1.0, 1.0] {
            let leg = at + Vec3::new(side * 2.35, 0.35, 0.0);
            self.block(leg, Vec3::new(0.35, 0.35, 0.75), 0.1, &lead);
        }
        // The fuse of the USB.
        let at = board(485.0, 1_290.0);
        self.block(
            at + Vec3::Y * 0.5,
            Vec3::new(1.7, 0.45, 1.55),
            0.1,
            &Paint::new(0x2f_6b_45, 0.45),
        );
        for side in [-1.0, 1.0] {
            let end = at + Vec3::new(side * 1.95, 0.5, 0.0);
            self.block(end, Vec3::new(0.32, 0.48, 1.6), 0.1, &lead);
        }
    }

    /// The crystal, and the chip it keeps in step.
    fn clock(&mut self) {
        let steel = Paint::metal(0xd3_d5_d8, 0.24);
        let at = board(850.0, 1_230.0);
        // A lip at the foot, then the can.
        let lip = stadium(at, 2.9, 2.1);
        self.mesh.prism(&lip, at.y, at.y + 0.5, 0.1, &steel);
        let can = stadium(at, 2.8, 1.75);
        self.mesh.prism(&can, at.y + 0.4, at.y + 3.4, 0.35, &steel);
        let corner = at + Vec3::new(-3.6, 3.412, -1.1);
        self.tag(Tag::Crystal, corner, Vec3::X * 7.2, Vec3::Z * 2.2, 0.3);

        let at = board(840.0, 1_600.0);
        let plastic = Paint::new(0x26_27_2a, 0.6);
        self.block(at + Vec3::Y * 0.5, Vec3::new(2.5, 0.45, 2.5), 0.1, &plastic);
        let corner = at + Vec3::new(-2.3, 0.962, -2.3);
        self.tag(Tag::UsbChip, corner, Vec3::X * 4.6, Vec3::Z * 4.6, 0.6);
        let lead = Paint::metal(LEAD, 0.38);
        for n in 0..8_u8 {
            let along = (f32::from(n) - 3.5) * 0.6;
            for (x, z, wide, deep) in [
                (along, 2.7, 0.14, 0.28),
                (along, -2.7, 0.14, 0.28),
                (2.7, along, 0.28, 0.14),
                (-2.7, along, 0.28, 0.14),
            ] {
                let leg = at + Vec3::new(x, 0.12, z);
                self.block(leg, Vec3::new(wide, 0.1, deep), 0.0, &lead);
            }
        }
    }

    fn small_parts(&mut self) {
        let lead = Paint::metal(LEAD, 0.36);
        for (x, y, resistor) in decal::TINY {
            let at = board(x, y);
            let (body, height) = if resistor {
                (Paint::new(0x1c_1d_1f, 0.5), 0.24)
            } else {
                (Paint::new(0xb0_92_68, 0.55), 0.34)
            };
            let half = Vec3::new(0.52, height, 0.40);
            self.block(at + Vec3::Y * (height + 0.05), half, 0.04, &body);
            for side in [-1.0, 1.0] {
                let end = at + Vec3::new(side * 0.66, height + 0.04, 0.0);
                self.block(end, Vec3::new(0.17, height, 0.42), 0.05, &lead);
            }
        }
        // The programming pins.
        for n in 0..6_u8 {
            let at = board(
                2_600.0 - f32::from(n % 2) * 100.0,
                1_200.0 - f32::from(n / 2) * 100.0,
            );
            let base = Vec3::new(1.26, 1.25, 1.26);
            self.block(at + Vec3::Y * 1.25, base, 0.3, &Paint::new(BLACK, 0.55));
            let gold = Paint::metal(0xdc_b4_5e, 0.28);
            let half = Vec3::new(0.32, 4.2, 0.32);
            self.block(at + Vec3::Y * 4.2, half, 0.14, &gold);
        }
        // Reset.
        let at = board(230.0, 1_950.0);
        let black = Paint::new(BLACK, 0.5);
        self.block(at + Vec3::Y * 1.4, Vec3::new(3.0, 1.4, 3.0), 0.2, &black);
        let plate = Paint::metal(0xd0_d2_d4, 0.3);
        self.block(at + Vec3::Y * 2.95, Vec3::new(3.0, 0.18, 3.0), 0.1, &plate);
        for (x, z) in [(-2.2, -2.2), (2.2, -2.2), (-2.2, 2.2), (2.2, 2.2)] {
            self.mesh
                .post(at + Vec3::new(x, 3.1, z), 0.42, 0.2, 0.08, &black);
        }
        let cap = Paint::new(0xb4_3a_33, 0.45);
        self.mesh.post(at + Vec3::Y * 3.1, 1.7, 1.25, 0.2, &cap);
    }

    fn board_leds(&mut self) {
        let lead = Paint::metal(LEAD, 0.36);
        for (x, y, color, lamp) in [
            (1_100.0, 1_660.0, 0xe8_dc_a8, true),
            (1_100.0, 1_540.0, 0xe4_de_c4, false),
            (1_100.0, 1_470.0, 0xe4_de_c4, false),
            // This one is always lit: a board on the desk has power.
            (2_480.0, 1_640.0, 0x7d_ff_9a, false),
        ] {
            let at = board(x, y);
            let mut paint = Paint::new(color, 0.3);
            paint.lamp = lamp.then_some(BOARD_LED);
            self.block(
                at + Vec3::Y * 0.45,
                Vec3::new(0.55, 0.38, 0.42),
                0.12,
                &paint,
            );
            for side in [-1.0, 1.0] {
                let end = at + Vec3::new(side * 0.72, 0.2, 0.0);
                self.block(end, Vec3::new(0.2, 0.18, 0.42), 0.05, &lead);
            }
            if lamp {
                self.lamps.push(Lamp {
                    of: None,
                    at: at + Vec3::Y * 0.9,
                    color: light(protobench_project::LedColor::Yellow),
                    reach: 3.2,
                });
            }
        }
    }
}
