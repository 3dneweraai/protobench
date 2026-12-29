//! A chip in a package with two rows of legs.

use glam::{Quat, Vec3};

use crate::{Body, Scene, decal::Tag, mesh::Paint, scene::LEAD};

impl Scene {
    /// A 74HC595, in its package of sixteen legs: the first eight on one side
    /// and the others coming back on the other, as a chip counts them.
    pub(crate) fn shift_register(&mut self, legs: &[Vec3]) -> Body {
        let side = legs.len() / 2;
        // From pin 1 to the last of its side; pin 1 is on the near side when
        // that goes to the right.
        let along = (legs[side - 1] - legs[0]).with_y(0.0).normalize_or(Vec3::X);
        let front = Vec3::new(-along.z, 0.0, along.x);
        let turn = Quat::from_rotation_y((-along.z).atan2(along.x));
        let center = (legs[0] + legs[side]) / 2.0;
        let at =
            |right: f32, up: f32, near: f32| center + along * right + Vec3::Y * up + front * near;

        // It rests on the shoulders of its legs, half a millimeter up.
        #[allow(clippy::cast_precision_loss)]
        let long = (side as f32 - 1.0) * 1.27 + 0.76;
        let top = 2.2;
        let body = Paint::new(0x2a_2b_2e, 0.62);
        // Two halves, each drafted away from the seam the legs come out of.
        for (up, half, wide, bevel) in [
            (top + 0.65, 1.05, 3.3, 0.3),
            (top - 0.9, 0.8, 3.3, 0.3),
            (top - 0.2, 0.3, 3.42, 0.05),
        ] {
            let half = Vec3::new(long + (wide - 3.3), half, wide);
            self.mesh
                .block_at(at(0.0, up, 0.0), half, bevel, turn, &body);
        }
        let corner = at(-(long - 0.3), top + 1.712, -3.0);
        let (right, down) = (along * (long - 0.3) * 2.0, front * 6.0);
        self.tag(Tag::ShiftRegister, corner, right, down, 0.6);

        let lead = Paint::metal(LEAD, 0.32);
        for (n, &leg) in legs.iter().enumerate() {
            // Out of the body, down to the board, and thin into the hole.
            let out = if n < side { front } else { -front };
            let shoulder = leg + Vec3::Y * (top - 0.2) - out * 0.3;
            let half = Vec3::new(0.7, 0.13, 0.42);
            self.mesh.block_at(shoulder, half, 0.05, turn, &lead);
            let half = Vec3::new(0.7, 1.0, 0.13);
            self.mesh
                .block_at(leg + Vec3::Y * 1.0, half, 0.05, turn, &lead);
            let half = Vec3::new(0.24, 1.3, 0.12);
            self.mesh
                .block_at(leg - Vec3::Y * 1.2, half, 0.03, turn, &lead);
        }
        let reach = along.abs() * long + front.abs() * 4.0;
        Body {
            min: center - reach,
            max: center + reach + Vec3::Y * (top + 1.7),
        }
    }
}
