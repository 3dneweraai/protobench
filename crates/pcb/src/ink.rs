//! What each layer of a board is made of: the one place every file and every
//! picture of it comes from, so all of them are the same board.

use crate::{
    board::Board,
    font,
    footprint::{Form, Mark, Stroke, blob},
    print,
    route::{Side, VIA, VIA_HOLE},
    shape::{Area, At, Blob, Length, MM},
};

/// A layer of a board, in the order they are told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    /// Copper, on a side.
    Copper(Side),
    /// Where the varnish leaves the copper bare to be soldered.
    Mask(Side),
    /// What is printed.
    Print(Side),
    /// The edge the board is cut along.
    Edge,
}

/// All of them.
pub const LAYERS: [Layer; 7] = [
    Layer::Copper(Side::Front),
    Layer::Copper(Side::Back),
    Layer::Mask(Side::Front),
    Layer::Mask(Side::Back),
    Layer::Print(Side::Front),
    Layer::Print(Side::Back),
    Layer::Edge,
];

/// What copper is there for, as a Gerber says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Use {
    /// A pad: its part and its number.
    Pad(String, String),
    Via,
    Track,
    Other,
}

/// Something on a layer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ink {
    /// A whole shape: as wide and as high as `size`, as it is there.
    Flash {
        at: At,
        size: At,
        form: Form,
        what: Use,
        net: Option<usize>,
    },
    /// A line.
    Line(Stroke, Use, Option<usize>),
    /// An area that is full.
    Full(Vec<At>),
}

/// How thick the line of the edge is drawn. It is cut along its middle.
pub(crate) const CUT: Length = 1_000;
/// Where the first pin of the Arduino is on the sheet: every file has the board
/// at the same place, near the middle of an A4.
pub(crate) const SHEET: At = At::new(127 * MM, 1_143_000);
/// How round the corners of a board are.
const ROUND: Length = 2 * MM;

/// The line around a board, with round corners.
pub(crate) fn edge(board: Area) -> Vec<Mark> {
    let Area { from, to } = board;
    // How far the middle of a quarter of a circle is from its corner, by each
    // side: 1 less half of the root of 2.
    let far = ROUND * 2_929 / 10_000;
    let mut all = Vec::new();
    let corners = [
        (from, At::new(1, 1)),
        (At::new(to.x, from.y), At::new(-1, 1)),
        (to, At::new(-1, -1)),
        (At::new(from.x, to.y), At::new(1, -1)),
    ];
    let mut ends = Vec::new();
    for (n, (corner, way)) in corners.into_iter().enumerate() {
        let on = |x: Length, y: Length| At::new(corner.x + way.x * x, corner.y + way.y * y);
        let (across, down) = (on(ROUND, 0), on(0, ROUND));
        // Around as a clock goes.
        let (one, other) = if n % 2 == 0 {
            (down, across)
        } else {
            (across, down)
        };
        all.push(Mark::Arc(one, on(far, far), other));
        ends.push((one, other));
    }
    let next = ends.iter().cycle().skip(1);
    all.extend(
        ends.iter()
            .zip(next)
            .map(|(one, other)| Mark::Line(one.1, other.0)),
    );
    all
}

impl Board {
    /// All that is on a layer.
    pub(crate) fn ink(&self, layer: Layer) -> Vec<Ink> {
        let mut all = Vec::new();
        match layer {
            Layer::Edge => {
                let line = |mark| Stroke { mark, width: CUT };
                let lines = edge(self.area).into_iter().map(line);
                all.extend(lines.map(|line| Ink::Line(line, Use::Other, None)));
            }
            Layer::Copper(_) | Layer::Mask(_) => {
                let is_copper = matches!(layer, Layer::Copper(_));
                for placed in &self.placed {
                    for pad in &placed.footprint.pads {
                        let size = if placed.turn(pad).is_multiple_of(2) {
                            pad.size
                        } else {
                            At::new(pad.size.y, pad.size.x)
                        };
                        // One with no copper around its hole has none to show.
                        if is_copper && !pad.is_plated && pad.size == pad.hole {
                            continue;
                        }
                        let number = pad.number.clone();
                        all.push(Ink::Flash {
                            at: placed.on(pad.at),
                            size,
                            form: pad.form,
                            what: Use::Pad(placed.piece.reference.clone(), number),
                            net: self.net_of(placed, pad),
                        });
                    }
                }
                let Layer::Copper(side) = layer else {
                    return all;
                };
                for via in &self.vias {
                    all.push(Ink::Flash {
                        at: via.at,
                        size: At::new(VIA, VIA),
                        form: Form::Oval,
                        what: Use::Via,
                        net: Some(via.net),
                    });
                }
                for track in self.tracks.iter().filter(|track| track.side == side) {
                    let mark = Mark::Line(track.from, track.to);
                    let line = Stroke {
                        mark,
                        width: track.width,
                    };
                    all.push(Ink::Line(line, Use::Track, Some(track.net)));
                }
            }
            Layer::Print(side) => {
                if side == Side::Front {
                    for placed in &self.placed {
                        let drawn = print::drawn(placed).into_iter();
                        all.extend(drawn.map(|line| Ink::Line(line, Use::Other, None)));
                        for area in &placed.footprint.filled {
                            all.push(Ink::Full(area.iter().map(|at| placed.on(*at)).collect()));
                        }
                    }
                }
                for word in self.words.iter().filter(|word| word.side == side) {
                    for (one, other) in &word.lines {
                        let mark = Mark::Line(*one, *other);
                        let line = Stroke {
                            mark,
                            width: font::THICK,
                        };
                        all.push(Ink::Line(line, Use::Other, None));
                    }
                }
            }
        }
        all
    }

    /// The shapes of a layer, in millimeters, to be painted: `y` down, seen
    /// from the front.
    pub fn shapes(&self, layer: Layer) -> Vec<Blob> {
        let mut all = Vec::new();
        for ink in self.ink(layer) {
            match ink {
                Ink::Flash { at, size, form, .. } => all.push(blob(at, size, form)),
                Ink::Line(line, ..) => all.extend(line.blobs()),
                Ink::Full(points) => all.push(Blob {
                    points: points.into_iter().map(At::point).collect(),
                    around: 0.0,
                }),
            }
        }
        all
    }

    /// The holes, in millimeters.
    pub fn holes(&self) -> Vec<Blob> {
        let vias = self.vias.iter().map(|via| Blob::round(via.at, VIA_HOLE));
        self.drilled()
            .into_iter()
            .map(|hole| blob(hole.at, hole.size, Form::Oval))
            .chain(vias)
            .collect()
    }

    /// The holes of the pads.
    pub(crate) fn drilled(&self) -> Vec<Hole> {
        let mut all = Vec::new();
        for placed in &self.placed {
            for pad in &placed.footprint.pads {
                let is_across = placed.turn(pad).is_multiple_of(2);
                let hole = pad.hole;
                all.push(Hole {
                    at: placed.on(pad.at),
                    size: if is_across {
                        hole
                    } else {
                        At::new(hole.y, hole.x)
                    },
                    is_plated: pad.is_plated,
                });
            }
        }
        all
    }
}

/// A hole that a part goes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hole {
    pub(crate) at: At,
    pub(crate) size: At,
    pub(crate) is_plated: bool,
}
