//! A rotary encoder on its module, a KY-040, lying on the desk with its
//! knob up.

use glam::{Quat, Vec3};

use crate::{
    Body, Scene,
    decal::Tag,
    mesh::Paint,
    scene::{BLACK, LEAD},
};

/// How far behind where it stands its cable ends.
const REACH: f32 = 20.5;
/// The top of its board, and of its knob.
const BOARD: f32 = 2.4;
const TOP: f32 = 26.0;
/// Half of its board, across and along.
const HALF: (f32, f32) = (9.5, 13.0);

impl Scene {
    /// The module with its five pins coming out behind, flat, as they are
    /// soldered, and the plugs of its cable on them. Its knob turns, and
    /// goes down when it is pressed.
    pub(crate) fn encoder(&mut self, legs: &[Vec3], stand: Vec3) -> Body {
        let colors = [0x2b_2d_31, 0xd8_3a_34, 0xe8_e6_df, 0x3a_a8_61, 0xe0_a5_26];
        self.cable(legs, &colors, stand, REACH);
        let flat = Quat::IDENTITY;
        let black = Paint::new(BLACK, 0.55);
        let steel = Paint::metal(LEAD, 0.35);

        // The board, on the points of its solder.
        let board = Paint::new(0x17_18_1b, 0.45);
        let half = Vec3::new(HALF.0, 0.8, HALF.1);
        self.mesh
            .block_at(stand + Vec3::Y * (BOARD - 0.8), half, 0.1, flat, &board);
        for (x, z) in [(-7.0, -10.5), (7.0, -10.5), (-7.0, 10.5), (7.0, 10.5)] {
            self.mesh
                .post(stand + Vec3::new(x, 0.0, z), 1.0, 0.8, 0.1, &steel);
        }
        // Its pins, bent to come out flat, and what is plugged on them.
        let row = stand + Vec3::new(0.0, BOARD + 1.27, -11.7);
        self.mesh
            .block_at(row, Vec3::new(6.35, 1.27, 1.27), 0.15, flat, &black);
        for pin in 0..5_u8 {
            let at = row + Vec3::X * (f32::from(pin) - 2.0) * 2.54;
            self.mesh.tube(&[at, at - Vec3::Z * 3.0], 0.32, 8, &steel);
            let plug = at - Vec3::Z * 5.3;
            self.mesh
                .block_at(plug, Vec3::new(1.2, 1.25, 3.5), 0.2, flat, &black);
        }
        let corner = stand + Vec3::new(-6.35, BOARD + 0.03, -10.1);
        self.tag(Tag::KnobNames, corner, Vec3::X * 12.7, Vec3::Z * 1.6, 0.45);

        // The encoder itself: a steel box, and the bushing its shaft comes
        // out of.
        let middle = stand + Vec3::new(0.0, BOARD, 2.5);
        let can = Paint::metal(0xc6_c8_cb, 0.4);
        self.mesh.block_at(
            middle + Vec3::Y * 3.25,
            Vec3::new(6.0, 3.25, 6.2),
            0.3,
            flat,
            &can,
        );
        self.mesh.post(middle + Vec3::Y * 6.5, 3.5, 5.0, 0.3, &can);

        // The knob, which turns and is pressed, with a line that says where
        // to.
        let pivot = middle + Vec3::Y * 11.5;
        let spinner = self.spinner(pivot);
        let button = self.buttons;
        self.buttons += 1;
        let moved = |mut paint: Paint| {
            (paint.spinner, paint.button) = (Some(spinner), Some(button));
            paint
        };
        self.mesh.post(pivot, 3.0, 2.0, 0.0, &moved(can));
        let knob = pivot + Vec3::Y * 1.6;
        let tall = stand.y + TOP - knob.y;
        let dark = moved(Paint::new(0x26_27_2b, 0.42));
        self.mesh.post(knob, 7.4, tall, 0.9, &dark);
        let white = moved(Paint::new(0xee_ec_e6, 0.5));
        let line = knob + Vec3::new(0.0, tall + 0.03, -3.6);
        self.mesh
            .block_at(line, Vec3::new(0.5, 0.05, 3.0), 0.0, flat, &white);
        // And down its side, to be seen from beside.
        let side = knob + Vec3::new(0.0, tall * 0.5, -7.42);
        self.mesh.block_at(
            side,
            Vec3::new(0.5, tall * 0.5 - 1.0, 0.05),
            0.0,
            flat,
            &white,
        );

        Body {
            min: stand - Vec3::new(HALF.0, 0.0, REACH),
            max: stand + Vec3::new(HALF.0, TOP, HALF.1),
        }
    }
}
