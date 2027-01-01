//! A side of a board as a picture.

use std::fmt::Write as _;

use crate::{board::Board, ink::Layer, route::Side, shape::mm};

/// The colors of a board: its varnish, the copper under it, the copper with
/// none over it, what is printed, and a hole.
pub const GREEN: [u8; 3] = [15, 81, 50];
const UNDER: [u8; 3] = [29, 122, 76];
const GOLD: [u8; 3] = [217, 180, 91];
const WHITE: [u8; 3] = [244, 244, 239];
const HOLE: [u8; 3] = [27, 27, 27];

/// How round the corners of a board are in a picture, in millimeters.
pub const CORNER: f64 = 2.0;

/// Something to be painted: its color, and its edge.
pub type Painted = ([u8; 3], Vec<(f64, f64)>);

impl Board {
    /// All that is seen on one side of it, what is over the rest last. It is
    /// in millimeters from the corner at the left and at the top, as it is
    /// seen with that side up.
    pub fn painted(&self, side: Side) -> Vec<Painted> {
        let (left, top) = self.area.from.point();
        let wide = mm(self.area.width());
        let place = |(x, y): (f64, f64)| match side {
            Side::Front => (x - left, y - top),
            // It is turned over to be seen.
            Side::Back => (wide - (x - left), y - top),
        };
        let layers = [
            (self.shapes(Layer::Copper(side)), UNDER),
            (self.shapes(Layer::Mask(side)), GOLD),
            (self.shapes(Layer::Print(side)), WHITE),
            (self.holes(), HOLE),
        ];
        let all = layers.into_iter().flat_map(|(shapes, color)| {
            shapes
                .into_iter()
                .map(move |shape| (color, shape.outline()))
        });
        all.map(|(color, edge)| (color, edge.into_iter().map(place).collect()))
            .collect()
    }

    /// One side of it as an SVG, as it is seen with that side up.
    pub fn svg(&self, side: Side) -> String {
        let (wide, high) = self.size();
        let shade = |[red, green, blue]: [u8; 3]| format!("#{red:02x}{green:02x}{blue:02x}");
        // Printed at its real size, it is a paper to hold the parts against.
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {wide:.2} {high:.2}\" \
             width=\"{wide:.2}mm\" height=\"{high:.2}mm\">\n\
             <rect width=\"{wide:.2}\" height=\"{high:.2}\" rx=\"{CORNER}\" fill=\"{}\"/>\n",
            shade(GREEN)
        );
        for (color, edge) in self.painted(side) {
            let points: Vec<String> = edge.iter().map(|(x, y)| format!("{x:.2} {y:.2}")).collect();
            let path = points.join("L");
            let _ = writeln!(out, "<path d=\"M{path}Z\" fill=\"{}\"/>", shade(color));
        }
        out.push_str("</svg>\n");
        out
    }
}
