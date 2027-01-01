//! The dots on the glass of a display of characters.
//!
//! The dots are not in the mesh: the glass is one face, and the shader draws
//! each dot from a bit, so that what is written changes with no new mesh.

/// How many displays show what is written on them. One more is drawn with
/// its light on and nothing on it.
pub(crate) const MAX_SCREENS: usize = 4;

/// Words of 32 bits that hold the dots of one: 80 characters of 5 by 8.
pub(crate) const WORDS: usize = 100;

/// What a display shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dots {
    /// Characters in a line, and lines: 80 in all at most.
    pub size: [u8; 2],
    /// A bit for each dot that is dark: bit `x + y × 5 × characters in a line`,
    /// counting from the lowest bit of the first word, is the one `x` from the
    /// left and `y` from the top. A character is 5 wide and 8 tall.
    pub dark: [u32; WORDS],
    /// Whether the light behind the glass is on.
    pub is_lit: bool,
}

/// Where a point of the glass is for the shader: which display, and how far
/// across and down, from 0 to 1.
pub(crate) fn on_glass(screen: usize, across: f32, down: f32) -> [f32; 2] {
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
