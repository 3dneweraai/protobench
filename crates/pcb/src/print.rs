//! What is printed on a board besides the drawing of each part: what it is
//! called, what goes in each pin of a cable, and what has to be known before
//! it is used.

use protobench_schematic::kicad::Piece;

use crate::{
    board::{Board, Note, Placed},
    font,
    footprint::{Footprint, Stroke},
    route::{Side, VIA},
    shape::{Area, At, Blob, Length, MM},
};

/// What is left between a letter and anything else that is printed, or a pad.
const APART: Length = 2_000;

/// Words on a board.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Word {
    /// Their lines, where they are, as seen through the board from the front.
    pub(crate) lines: Vec<(At, At)>,
    pub(crate) side: Side,
    /// The part they are of, by its index.
    pub(crate) of: Option<usize>,
}

/// Where words go on a part, before it is turned.
struct Label<'a> {
    text: &'a str,
    middle: At,
    quarters: u8,
}

/// What is told of each pin a person plugs something in.
fn labels<'a>(piece: &'a Piece, footprint: &Footprint) -> Vec<Label<'a>> {
    let (library, _) = piece.footprint.split_once(':').unwrap_or_default();
    let is_header = library.starts_with("Connector_Pin");
    let is_terminal = library.starts_with("TerminalBlock");
    let is_module = library == "Protobench" && piece.is_told && piece.reference != "A1";
    if piece.library == "Jumper" || !(is_header || is_terminal || is_module) {
        return Vec::new();
    }
    let top = footprint
        .rooms
        .iter()
        .map(|room| room.from.y)
        .min()
        .unwrap_or(0);
    let mut all = Vec::new();
    for pad in &footprint.pads {
        let own = piece.pads.iter().find(|own| own.number == pad.number);
        let Some(text) = own.map(|own| &own.leg[..]).filter(|text| !text.is_empty()) else {
            continue;
        };
        let half = font::width(text) / 2;
        let (middle, quarters) = if is_header {
            (At::new(pad.at.x + 20_000 + half, pad.at.y), 0)
        } else if is_terminal {
            (At::new(pad.at.x, top - 8_000), 0)
        } else {
            (At::new(pad.at.x, pad.at.y + 18_000 + half), 1)
        };
        all.push(Label {
            text,
            middle,
            quarters,
        });
    }
    all
}

/// The room of words around their middle.
fn taken(text: &str, middle: At, quarters: u8) -> Area {
    let half = At::new(
        font::width(text) / 2,
        Length::midpoint(font::HIGH, font::THICK),
    );
    let own = Area::between(At::new(-half.x, -half.y), half);
    own.turned(quarters).moved(middle)
}

/// The room a part takes on a board, with what is told of its pins.
pub(crate) fn room(piece: &Piece, footprint: &Footprint) -> Area {
    let labels = labels(piece, footprint);
    let labels = labels
        .iter()
        .map(|label| taken(label.text, label.middle, label.quarters));
    let letters = footprint.letters.iter().map(|letter| letter.room());
    let all = footprint
        .rooms
        .iter()
        .copied()
        .chain(labels)
        .chain(letters)
        .reduce(Area::with);
    all.unwrap_or(Area::between(At::default(), At::default()))
}

/// What is there already, on one side.
struct Taken {
    board: Area,
    shapes: Vec<(Blob, [f64; 4])>,
}

impl Taken {
    fn add(&mut self, shape: Blob) {
        let limits = shape.limits();
        self.shapes.push((shape, limits));
    }

    /// Whether nothing is where an area is.
    fn is_free(&self, area: Area) -> bool {
        let area = area.grown(APART);
        if !self.board.grown(-APART).holds(area) {
            return false;
        }
        let blob = area.blob();
        let [left, top, right, bottom] = blob.limits();
        self.shapes.iter().all(|(shape, [a, b, c, d])| {
            *a > right || *c < left || *b > bottom || *d < top || shape.far_from(&blob) > 0.0
        })
    }

    /// Prints words, if there is room for them.
    fn word(&mut self, text: &str, middle: At, quarters: u8) -> Option<Vec<(At, At)>> {
        // Read from below or from the right, and from nowhere else.
        let quarters = quarters % 2;
        let area = taken(text, middle, quarters);
        if !self.is_free(area) {
            return None;
        }
        self.add(area.blob());
        let on = |at: At| at.turned(quarters).plus(middle);
        let lines = font::lines(text).into_iter();
        Some(lines.map(|(one, other)| (on(one), on(other))).collect())
    }
}

/// The lines that are printed of a part, where it is.
pub(crate) fn drawn(placed: &Placed) -> Vec<Stroke> {
    let printed = placed.footprint.printed.iter();
    let on = |stroke: &Stroke| Stroke {
        mark: stroke.mark.placed(placed.spot.at, placed.spot.quarters),
        width: stroke.width,
    };
    let letters = placed.footprint.letters.iter();
    let letters = letters.flat_map(|own| own.placed(placed.spot.at, placed.spot.quarters));
    printed.map(on).chain(letters).collect()
}

/// The words of a board, each where it is over nothing.
pub(crate) fn words(board: &Board) -> Vec<Word> {
    let mut sides = [(); 2].map(|()| Taken {
        board: board.area,
        shapes: Vec::new(),
    });
    for placed in &board.placed {
        for pad in &placed.footprint.pads {
            for side in &mut sides {
                side.add(pad.blob(placed.on(pad.at), placed.turn(pad)));
            }
        }
        for shape in drawn(placed).iter().flat_map(Stroke::blobs) {
            sides[0].add(shape);
        }
        for area in &placed.footprint.filled {
            let points = area.iter().map(|at| placed.on(*at).point()).collect();
            sides[0].add(Blob {
                points,
                around: 0.0,
            });
        }
    }
    for via in &board.vias {
        for side in &mut sides {
            side.add(Blob::round(via.at, VIA));
        }
    }
    let [front, back] = &mut sides;

    let mut words = Vec::new();
    for (n, placed) in board.placed.iter().enumerate() {
        for label in labels(&placed.piece, &placed.footprint) {
            let quarters = label.quarters + placed.spot.quarters;
            if let Some(lines) = front.word(label.text, placed.on(label.middle), quarters) {
                words.push(Word {
                    lines,
                    side: Side::Front,
                    of: Some(n),
                });
            }
        }
    }
    for (n, placed) in board.placed.iter().enumerate().skip(1) {
        let own = &placed.piece;
        let both = format!("{} {}", own.reference, own.value);
        let room = room(own, &placed.footprint);
        let room = room.turned(placed.spot.quarters).moved(placed.spot.at);
        let texts = [both.trim_end(), &own.reference];
        let found = texts.iter().find_map(|text| {
            let mut places = around(text, room);
            places.find_map(|(at, quarters)| front.word(text, at, quarters))
        });
        words.extend(found.map(|lines| Word {
            lines,
            side: Side::Front,
            of: Some(n),
        }));
    }

    // On the back, where nothing but pads is in the way.
    let mut last = board.area.from.y;
    for text in told(board) {
        let found = lines_down(&text, board.area, last)
            .find_map(|(at, quarters)| back.word(&text, at, quarters).map(|lines| (lines, at)));
        if let Some((lines, at)) = found {
            last = at.y;
            // Seen from the back, so from right to left.
            let turned = |own: At| At::new(2 * at.x - own.x, own.y);
            let lines = lines
                .iter()
                .map(|(one, other)| (turned(*one), turned(*other)));
            words.push(Word {
                lines: lines.collect(),
                side: Side::Back,
                of: None,
            });
        }
    }
    words
}

/// What is told on the back of a board, what matters most first.
fn told(board: &Board) -> Vec<String> {
    let mut all = Vec::new();
    if board.notes.contains(&Note::NoMains) {
        all.push("LOW VOLTAGE ONLY. NO MAINS!".to_owned());
    }
    if board.notes.contains(&Note::OwnSupply) {
        // They are of no part of the bench, as the Arduino, whose name is
        // none of these.
        let name = |is_jumper: bool| {
            let own = board.placed.iter().map(|placed| &placed.piece);
            let mut own = own.filter(|own| own.part.is_none() && own.reference.starts_with('J'));
            let own = own.find(|own| own.reference.starts_with("JP") == is_jumper);
            own.map_or("", |own| &own.reference[..])
        };
        let (jumper, terminal) = (name(true), name(false));
        let terminal = if terminal.is_empty() {
            "THE TERMINAL"
        } else {
            terminal
        };
        all.push(format!("{jumper} ON: MOTORS FED BY THE UNO"));
        all.push(format!("{jumper} OFF: BY 5V AT {terminal}"));
    }
    all.push(board.name.chars().take(28).collect());
    all.push("MADE WITH PROTOBENCH".to_owned());
    all
}

/// Where the words of a part may go, the best place first: in the middle of
/// it, and then along each of its sides.
fn around(text: &str, room: Area) -> impl Iterator<Item = (At, u8)> {
    let middle = room.middle();
    let high = Length::midpoint(font::HIGH, font::THICK) + APART;
    let mut all = vec![(middle, 0), (middle, 1)];
    let half = font::width(text) / 2;
    for by in [0, -1, 1, -2, 2, -3, 3] {
        let by = by * MM;
        // Outside of its room, and then inside of it.
        for out in [high, -high] {
            all.extend([
                (At::new(middle.x + by, room.from.y - out), 0),
                (At::new(middle.x + by, room.to.y + out), 0),
                (At::new(room.from.x - out, middle.y + by), 1),
                (At::new(room.to.x + out, middle.y + by), 1),
            ]);
        }
        all.push((At::new(room.to.x + half + APART, middle.y + by), 0));
        all.push((At::new(room.from.x - half - APART, middle.y + by), 0));
    }
    all.into_iter()
}

/// Where a line of words may go on the back, from some height down.
fn lines_down(text: &str, board: Area, from: Length) -> impl Iterator<Item = (At, u8)> {
    const DOWN: Length = 19_000;
    let half = font::width(text) / 2;
    let rows = (board.height() / DOWN).max(1);
    let first = (from - board.from.y) / DOWN;
    (0..rows).flat_map(move |row| {
        let y = board.from.y + ((first + 1 + row) % rows) * DOWN + DOWN / 2;
        let steps = 0..=((board.width() - 2 * half).max(0) / (2 * MM));
        steps.map(move |step| (At::new(board.from.x + half + step * 2 * MM, y), 0))
    })
}
