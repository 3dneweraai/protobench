//! A stick of eight WS2812 lights, lying on the desk with its lights up.

use glam::{Quat, Vec3};
use protobench_project::{LedColor, Pixels};

use crate::{
    Body, Scene,
    mesh::Paint,
    scene::{BLACK, LEAD, Lamp, light},
};

/// How far behind where it stands its cable ends.
const REACH: f32 = 12.6;
/// Half of its board, across and along, and how thick it is.
const HALF: (f32, f32) = (25.5, 5.1);
const BOARD: f32 = 1.6;
/// From one light to the next, and how tall one is.
const PITCH: f32 = 6.35;
const TALL: f32 = 1.6;

impl Scene {
    /// The stick with its three pins coming out behind, flat, and the plugs
    /// of its cable on them. The first light is the one on the left.
    pub(crate) fn strip(&mut self, legs: &[Vec3], stand: Vec3) -> Body {
        let colors = [0xd8_3a_34, 0x3a_a8_61, 0x2b_2d_31];
        self.cable(legs, &colors, stand, REACH);
        let flat = Quat::IDENTITY;
        let black = Paint::new(BLACK, 0.55);
        let steel = Paint::metal(LEAD, 0.35);

        let board = Paint::new(0x15_16_19, 0.45);
        let half = Vec3::new(HALF.0, BOARD * 0.5, HALF.1);
        self.mesh
            .block_at(stand + Vec3::Y * BOARD * 0.5, half, 0.1, flat, &board);
        // Its pins, bent to come out flat, and what is plugged on them.
        let row = stand + Vec3::new(0.0, BOARD + 1.27, 1.3 - HALF.1);
        self.mesh
            .block_at(row, Vec3::new(3.81, 1.27, 1.27), 0.15, flat, &black);
        for pin in 0..3_u8 {
            let at = row + Vec3::X * (f32::from(pin) - 1.0) * 2.54;
            self.mesh.tube(&[at, at - Vec3::Z * 3.0], 0.32, 8, &steel);
            let plug = at - Vec3::Z * 5.3;
            self.mesh
                .block_at(plug, Vec3::new(1.2, 1.25, 3.5), 0.2, flat, &black);
        }

        // Each light: a white case of 5 mm, the window the light comes out
        // of, and the little capacitor beside it.
        let case = Paint::new(0xe9_e9_e4, 0.5);
        let brown = Paint::new(0x8a_6a_48, 0.5);
        for n in 0..Pixels::COUNT {
            #[allow(clippy::cast_precision_loss)]
            let aside = (n as f32 - 3.5) * PITCH;
            let at = stand + Vec3::new(aside, BOARD, 1.6);
            self.mesh.block_at(
                at + Vec3::Y * TALL * 0.5,
                Vec3::new(2.5, TALL * 0.5, 2.5),
                0.15,
                flat,
                &case,
            );
            // Dark inside while it is off, so that its color is its own.
            let mut window = Paint::new(0x34_36_3a, 0.25);
            window.lamp = Some(self.lamps.len());
            window.lamps = 3;
            self.mesh
                .post(at + Vec3::Y * (TALL - 0.2), 2.1, 0.24, 0.0, &window);
            for color in [LedColor::Red, LedColor::Green, LedColor::Blue] {
                self.lamps.push(Lamp {
                    at: at + Vec3::Y * (TALL + 1.0),
                    // Three of them in one: each a part of the light.
                    color: light(color) * 0.9,
                    reach: 8.0,
                });
            }
            let beside = at + Vec3::new(0.0, 0.3, -3.6);
            self.mesh
                .block_at(beside, Vec3::new(0.8, 0.3, 0.4), 0.05, flat, &brown);
        }

        Body {
            min: stand - Vec3::new(HALF.0, 0.0, REACH),
            max: stand + Vec3::new(HALF.0, BOARD + TALL, HALF.1),
        }
    }
}
