//! What a small display of dots that shine by themselves shows.
//!
//! As with the display of characters, its dots are not in the mesh: the glass
//! is one face, and the shader lights each dot from a bit.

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
    /// How many dots it has across and down: 128 by 64 at most.
    pub size: [u8; 2],
    /// How bright they shine, from 0 to 1.
    pub level: f32,
}

/// Where a point of the glass is for the shader: which display, and how far
/// across and down, from 0 to 1. Each has half of nothing at either side: a
/// point at its very edge, taken a hair outside, is still its own.
pub(crate) fn on_glass(panel: usize, across: f32, down: f32) -> [f32; 2] {
    #[allow(clippy::cast_precision_loss)]
    let first = FIRST + 2.0 * panel as f32;
    [first + 0.5 + across, down]
}

/// The same point on one that shows nothing, if it is a point of one.
pub(crate) fn blank(uv: [f32; 2]) -> Option<[f32; 2]> {
    let across = (uv[0] - FIRST) % 2.0 - 0.5;
    (uv[0] >= FIRST).then(|| on_glass(MAX_PANELS, across, uv[1]))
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
