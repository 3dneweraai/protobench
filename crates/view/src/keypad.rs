//! A membrane keypad of four rows of four keys, lying on the desk.

use glam::{Quat, Vec3};
use protobench_project::Keys;

use crate::{Body, Ray, Scene, decal::Tag, mesh::Paint, scene::BLACK};

/// How far behind where it stands its cable ends.
const REACH: f32 = 46.0;
/// Half of its sheet, across and along, and how thick it is.
const HALF: (f32, f32) = (34.5, 38.0);
const SHEET: f32 = 0.9;
/// The top of its keys, half of one, and from one to the next.
const TOP: f32 = 2.1;
const KEY: (f32, f32) = (6.2, 5.4);
const PITCH: (f32, f32) = (15.5, 16.0);

impl Scene {
    /// The keypad with its keys up and its tail coming out behind, to the
    /// plug its cable ends in. Each key goes down by itself.
    pub(crate) fn keypad(&mut self, legs: &[Vec3], stand: Vec3) -> Body {
        let colors = [
            0x6b_3f_22, 0xd8_3a_34, 0xe8_75_2f, 0xe0_a5_26, 0x3a_a8_61, 0x3f_7f_d9, 0xb4_5b_d0,
            0x8a_8d_93,
        ];
        self.cable(legs, &colors, stand, REACH);
        let flat = Quat::IDENTITY;
        let sheet = Paint::new(0x1d_1e_22, 0.38);
        let middle = stand + Vec3::Y * SHEET * 0.5;
        let half = Vec3::new(HALF.0, SHEET * 0.5, HALF.1);
        self.mesh.block_at(middle, half, 0.2, flat, &sheet);

        // Its tail: eight tracks of silver in a clear strip, and the plug.
        let clear = Paint::new(0xd9_dc_d6, 0.3);
        let long = (REACH - 3.0 - HALF.1) * 0.5;
        let tail = stand + Vec3::new(0.0, 0.3, -HALF.1 - long);
        self.mesh
            .block_at(tail, Vec3::new(10.2, 0.12, long), 0.0, flat, &clear);
        let plug = stand + Vec3::new(0.0, 1.8, 1.5 - REACH);
        let black = Paint::new(BLACK, 0.55);
        self.mesh
            .block_at(plug, Vec3::new(10.2, 1.6, 1.5), 0.2, flat, &black);

        let first = self.buttons;
        self.buttons += Keys::COUNT;
        for (key, name) in Keys::NAMES.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let (row, column) = ((key / Keys::ACROSS) as f32, (key % Keys::ACROSS) as f32);
            let at = stand + Vec3::new((column - 1.5) * PITCH.0, 0.0, (row - 1.5) * PITCH.1 + 1.0);
            // Numbers are blue, and what is not a number is red.
            let mut dome = if name.is_ascii_digit() {
                Paint::new(0x2a_5d_b0, 0.45)
            } else {
                Paint::new(0xc8_3a_34, 0.45)
            };
            dome.button = Some(first + key);
            let tall = (TOP - SHEET) * 0.5;
            let half = Vec3::new(KEY.0, tall, KEY.1);
            self.mesh
                .block_at(at + Vec3::Y * (SHEET + tall), half, 0.35, flat, &dome);
            // What is printed on it.
            let mut ink = Paint::new(0xff_ff_ff, 0.45);
            ink.button = dome.button;
            let inside = Vec3::new(KEY.0 - 0.35, 0.0, KEY.1 - 0.35);
            let corner = at + Vec3::Y * (TOP + 0.02) - inside;
            let (right, down) = (Vec3::X * inside.x * 2.0, Vec3::Z * inside.z * 2.0);
            let corners = [corner, corner + down, corner + down + right, corner + right];
            #[allow(clippy::cast_possible_truncation)]
            let uvs = Tag::Keypad.key(key as u16);
            self.mesh.face_with(&corners, &uvs, &ink);
            self.key_bodies.push(Body {
                min: at - Vec3::new(KEY.0, 0.0, KEY.1),
                max: at + Vec3::new(KEY.0, TOP, KEY.1),
            });
        }

        Body {
            min: stand - Vec3::new(HALF.0, 0.0, REACH),
            max: stand + Vec3::new(HALF.0, TOP, HALF.1),
        }
    }

    /// The key of a keypad a ray meets, counted as they are printed. `None`
    /// between two keys, and for what is no keypad.
    pub fn key_at(&self, part: usize, ray: &Ray) -> Option<usize> {
        let first = (*self.keys_of.get(part)?)?;
        let keys = self.key_bodies.get(first..first + Keys::COUNT)?;
        let met = keys.iter().enumerate();
        let met = met.filter_map(|(key, body)| Some((key, body.hit(ray)?)));
        met.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(key, _)| key)
    }
}
