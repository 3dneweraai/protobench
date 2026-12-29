//! A display of two lines of sixteen characters, lying on the desk, and the
//! dots on its glass.
//!
//! The dots are not in the mesh: the glass is one face, and the shader draws
//! each dot from a bit, so that what is written changes with no new mesh.

use glam::{Quat, Vec3};

use crate::{
    Body, Scene,
    mesh::Paint,
    scene::{BLACK, LEAD},
};

/// How many displays show what is written on them. One more is drawn with
/// its light on and nothing on it.
pub(crate) const MAX_SCREENS: usize = 4;

/// What a display shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dots {
    /// A bit for each dot that is dark: bit `x + 80 × y`, counting from the
    /// lowest bit of the first word, is the one `x` from the left and `y`
    /// from the top. A character is 5 wide and 8 tall.
    pub dark: [u32; 40],
    /// Whether the light behind the glass is on.
    pub is_lit: bool,
}

/// The glass, in dots from one to the next: 0.6 mm. What is written takes
/// the middle of it, 95 by 17, as the shader knows.
const GLASS: (f32, f32) = (107.0, 25.0);
const PITCH: f32 = 0.6;

/// Where a point of the glass is for the shader: which display, and how far
/// across and down, from 0 to 1.
fn on_glass(screen: usize, across: f32, down: f32) -> [f32; 2] {
    #[allow(clippy::cast_precision_loss)]
    let first = 2.0 + 2.0 * screen as f32;
    [first + across, down]
}

/// The same point on a display that shows nothing: one being carried.
pub(crate) fn blank(uv: [f32; 2]) -> [f32; 2] {
    if uv[0] < 2.0 {
        return uv;
    }
    if let Some(dark) = crate::oled::blank(uv) {
        return dark;
    }
    let across = (uv[0] - 2.0) % 2.0;
    on_glass(MAX_SCREENS, across, uv[1])
}

impl Scene {
    /// The module face up, as it lies when it hangs from its cable: the
    /// adapter is on its back, and its four pins come out behind.
    pub(crate) fn lcd(&mut self, legs: &[Vec3], stand: Vec3) -> Body {
        let colors = [0x2b_2d_31, 0xd8_3a_34, 0x3f_7f_d9, 0x3a_a8_61];
        self.cable(legs, &colors, stand, 21.0);
        let flat = Quat::IDENTITY;
        let black = Paint::new(BLACK, 0.55);
        let steel = Paint::metal(LEAD, 0.35);

        // The adapter, and the housing of its pins.
        let adapter = stand + Vec3::new(0.0, 3.6, -8.5);
        self.mesh
            .block_at(adapter, Vec3::new(20.75, 0.8, 9.5), 0.1, flat, &black);
        let pins = stand + Vec3::new(0.0, 3.0, -20.0);
        self.mesh
            .block_at(pins, Vec3::new(5.2, 1.3, 2.5), 0.15, flat, &black);

        // The board, on four feet, with a ring around each of its holes.
        let green = Paint::new(0x1f_6b_45, 0.45);
        let board = stand + Vec3::Y * 5.8;
        self.mesh
            .block_at(board, Vec3::new(40.0, 0.8, 18.0), 0.1, flat, &green);
        let nylon = Paint::new(0xe8_e6_df, 0.5);
        for (x, z) in [(-37.5, -15.5), (37.5, -15.5), (-37.5, 15.5), (37.5, 15.5)] {
            let foot = stand + Vec3::new(x, 0.0, z);
            self.mesh.post(foot, 1.9, 5.0, 0.2, &nylon);
            self.mesh.post(foot + Vec3::Y * 6.6, 2.2, 0.06, 0.0, &steel);
            self.mesh.post(foot + Vec3::Y * 6.6, 1.3, 0.1, 0.0, &black);
        }
        // Where the sixteen pins of the display are soldered.
        for pin in 0..16_u8 {
            let at = stand + Vec3::new(-32.0 + f32::from(pin) * 2.54, 6.6, -16.4);
            self.mesh.post(at, 0.75, 0.35, 0.2, &steel);
        }

        // The frame that holds the glass, and the glass in it.
        let frame = Paint::new(0x18_19_1b, 0.5);
        let top = 13.6;
        let middle = stand + Vec3::Y * (6.6 + top) / 2.0;
        let half = Vec3::new(35.6, (top - 6.6) / 2.0, 12.1);
        self.mesh.block_at(middle, half, 0.5, flat, &frame);
        let (wide, deep) = (GLASS.0 * PITCH / 2.0, GLASS.1 * PITCH / 2.0);
        let screen = self.screens;
        self.screens += 1;
        let corner = |right: f32, front: f32| {
            let at = stand + Vec3::new(right * wide, top + 0.03, front * deep);
            (at, on_glass(screen, right * 0.5 + 0.5, front * 0.5 + 0.5))
        };
        let corners = [
            corner(-1.0, -1.0),
            corner(-1.0, 1.0),
            corner(1.0, 1.0),
            corner(1.0, -1.0),
        ];
        // What reflects on it is soft: it is not a mirror.
        let glass = Paint::new(0x74_80_4a, 0.42);
        self.mesh
            .face_with(&corners.map(|c| c.0), &corners.map(|c| c.1), &glass);

        Body {
            min: stand - Vec3::new(40.0, 0.0, 22.5),
            max: stand + Vec3::new(40.0, top, 18.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_carried_shows_nothing_and_the_rest_stays() {
        let same = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-6;
        assert!(same(blank([0.25, 0.5]), [0.25, 0.5]));
        for (screen, across) in [(0, 0.25), (2, 1.0), (3, 0.0)] {
            let carried = blank(on_glass(screen, across, 0.5));
            assert!(same(carried, on_glass(MAX_SCREENS, across, 0.5)));
        }
    }
}
