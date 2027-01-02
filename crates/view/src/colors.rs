//! What a display in colours shows.
//!
//! As with the other displays, its dots are not in the mesh. They are too many
//! for bits among the values of a frame: each display has a layer of a texture,
//! written again only when what it shows is another thing.

use protobench_project::Picture;

/// How many of them show what is drawn on them.
pub(crate) const MAX_PICTURES: usize = 4;
/// The most dots one has from one side to the other.
pub(crate) const SIDE: u16 = protobench_library::SIDE;
/// Where their glass starts in the decals, past the displays of dots that
/// shine. The shader has the same number.
pub(crate) const FIRST: f32 = 30.0;

/// Where a point of the glass is for the shader: which display, and how far
/// across and down, from 0 to 1. A point a hair outside is still its own.
pub(crate) fn on_glass(picture: usize, across: f32, down: f32) -> [f32; 2] {
    #[allow(clippy::cast_precision_loss)]
    let first = FIRST + 2.0 * picture as f32;
    [first + 0.5 + across, down]
}

/// The same point on one that shows nothing, if it is a point of one.
pub(crate) fn blank(uv: [f32; 2]) -> Option<[f32; 2]> {
    let across = (uv[0] - FIRST) % 2.0 - 0.5;
    (uv[0] >= FIRST).then(|| on_glass(MAX_PICTURES, across, uv[1]))
}

/// How many dots each has across and down, and how bright its light is.
pub(crate) fn sizes(pictures: &[Picture]) -> [[f32; 4]; MAX_PICTURES] {
    let mut all = [[0.0; 4]; MAX_PICTURES];
    for (told, picture) in all.iter_mut().zip(pictures) {
        // A few hundred at most.
        #[allow(clippy::cast_precision_loss)]
        let [across, down] = [picture.across(), picture.down()].map(|side| side as f32);
        *told = [across, down, picture.brightness(), 0.0];
    }
    all
}

/// The dots as a texture takes them.
pub(crate) fn pixels(picture: &Picture) -> Vec<u8> {
    let dots = picture.dots();
    dots.flat_map(|[red, green, blue]| [red, green, blue, 0xff])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_carried_shows_nothing_and_the_rest_stays() {
        for other in [
            crate::lcd::on_glass(crate::lcd::MAX_SCREENS, 1.0, 0.5),
            crate::oled::on_glass(crate::oled::MAX_PANELS, 1.0, 0.5),
        ] {
            assert_eq!(blank(other), None);
        }
        let same = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-5;
        for (picture, across) in [(0, 0.25), (3, 1.0), (1, 0.0)] {
            let carried = crate::lcd::blank(on_glass(picture, across, 0.5));
            assert!(same(carried, on_glass(MAX_PICTURES, across, 0.5)));
        }
    }

    #[test]
    fn one_in_the_dark_has_its_size_and_no_light() {
        let told = sizes(&[Picture::dark(128, 160)]);
        assert_eq!(
            told,
            [[128.0, 160.0, 0.0, 0.0], [0.0; 4], [0.0; 4], [0.0; 4]]
        );
        // Nothing it was told to show: all the light would come through.
        assert_eq!(pixels(&Picture::dark(2, 1)), [0xff; 8]);
    }
}
