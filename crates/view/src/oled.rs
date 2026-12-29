//! A small display of dots that shine by themselves, lying on the desk.
//!
//! As with the display of characters, its dots are not in the mesh: the glass
//! is one face, and the shader lights each dot from a bit.

use glam::{Quat, Vec3};

use crate::{
    Body, Scene,
    decal::Tag,
    mesh::Paint,
    scene::{BLACK, LEAD},
};

/// How many of them show what is drawn on them.
pub(crate) const MAX_PANELS: usize = 2;
/// Where their glass starts in the decals, past the displays of characters.
const FIRST: f32 = 20.0;

/// What such a display shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glow {
    /// A bit for each dot that shines: bit `x + 128 × y`, counting from the
    /// lowest bit of the first word, is the one `x` from the left and `y`
    /// from the top.
    pub lit: [u32; 256],
    /// How bright they shine, from 0 to 1.
    pub level: f32,
}

/// Where a point of the glass is for the shader: which display, and how far
/// across and down, from 0 to 1. Each has half of nothing at either side: a
/// point at its very edge, taken a hair outside, is still its own.
fn on_glass(panel: usize, across: f32, down: f32) -> [f32; 2] {
    #[allow(clippy::cast_precision_loss)]
    let first = FIRST + 2.0 * panel as f32;
    [first + 0.5 + across, down]
}

/// The same point on one that shows nothing, if it is a point of one.
pub(crate) fn blank(uv: [f32; 2]) -> Option<[f32; 2]> {
    let across = (uv[0] - FIRST) % 2.0 - 0.5;
    (uv[0] >= FIRST).then(|| on_glass(MAX_PANELS, across, uv[1]))
}

/// How far behind where it stands its cable ends.
const REACH: f32 = 16.5;
/// The top of its board, and of the glass on it.
const BOARD: f32 = 5.5;
const TOP: f32 = 7.0;
/// Half of what shines: 21.74 by 10.86 mm.
const SHINES: (f32, f32) = (10.87, 5.43);

impl Scene {
    /// The module face up, as it lies when it hangs from its cable, with its
    /// four pins coming out behind.
    pub(crate) fn oled(&mut self, legs: &[Vec3], stand: Vec3) -> Body {
        let colors = [0x2b_2d_31, 0xd8_3a_34, 0x3a_a8_61, 0x3f_7f_d9];
        self.cable(legs, &colors, stand, REACH);
        let flat = Quat::IDENTITY;
        let black = Paint::new(BLACK, 0.55);
        let steel = Paint::metal(LEAD, 0.35);

        let pins = stand + Vec3::new(0.0, 3.0, -14.0);
        self.mesh
            .block_at(pins, Vec3::new(5.2, 1.3, 2.5), 0.15, flat, &black);

        // The board, on four feet, with a ring around each of its holes.
        let blue = Paint::new(0x1c_4f_a0, 0.4);
        let board = stand + Vec3::Y * 4.9;
        self.mesh
            .block_at(board, Vec3::new(13.7, 0.6, 13.9), 0.1, flat, &blue);
        let nylon = Paint::new(0xe8_e6_df, 0.5);
        for (x, z) in [(-11.4, -11.6), (11.4, -11.6), (-11.4, 11.6), (11.4, 11.6)] {
            let foot = stand + Vec3::new(x, 0.0, z);
            self.mesh.post(foot, 1.5, 4.3, 0.2, &nylon);
            self.mesh
                .post(foot + Vec3::Y * BOARD, 1.7, 0.05, 0.0, &steel);
            self.mesh
                .post(foot + Vec3::Y * BOARD, 1.0, 0.08, 0.0, &black);
        }
        // Where its four pins are soldered, and their names.
        for pin in 0..4_u8 {
            let at = stand + Vec3::new(-3.81 + f32::from(pin) * 2.54, BOARD, -12.6);
            self.mesh.post(at, 0.7, 0.35, 0.2, &steel);
        }
        let corner = stand + Vec3::new(-5.08, BOARD + 0.03, -11.6);
        self.tag(Tag::OledNames, corner, Vec3::X * 10.16, Vec3::Z * 1.6, 0.4);

        // The glass is black all over: what shines is a part of it.
        let glass = Paint::new(0x07_08_0a, 0.12);
        let pane = stand + Vec3::new(0.0, f32::midpoint(BOARD, TOP), 1.3);
        let half = Vec3::new(13.35, (TOP - BOARD) / 2.0, 9.4);
        self.mesh.block_at(pane, half, 0.15, flat, &glass);
        let panel = self.panels;
        self.panels += 1;
        let middle = stand + Vec3::new(0.0, TOP + 0.03, -0.9);
        let corner = |right: f32, front: f32| {
            let at = middle + Vec3::new(right * SHINES.0, 0.0, front * SHINES.1);
            (at, on_glass(panel, right * 0.5 + 0.5, front * 0.5 + 0.5))
        };
        let corners = [
            corner(-1.0, -1.0),
            corner(-1.0, 1.0),
            corner(1.0, 1.0),
            corner(1.0, -1.0),
        ];
        self.mesh
            .face_with(&corners.map(|c| c.0), &corners.map(|c| c.1), &glass);

        Body {
            min: stand - Vec3::new(13.7, 0.0, REACH),
            max: stand + Vec3::new(13.7, TOP, 13.9),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_carried_shows_nothing_and_the_rest_stays() {
        assert_eq!(blank([0.25, 0.5]), None);
        assert_eq!(blank([11.5, 0.5]), None);
        let same = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-6;
        for (panel, across) in [(0, 0.25), (1, 1.0), (1, 0.0)] {
            let carried = blank(on_glass(panel, across, 0.5)).expect("it is a point of one");
            assert!(same(carried, on_glass(MAX_PANELS, across, 0.5)));
        }
    }
}
