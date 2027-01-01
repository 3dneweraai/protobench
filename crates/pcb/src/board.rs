//! A board: what is on it, where, and the copper between.

use std::collections::BTreeMap;

use protobench_project::Project;
use protobench_schematic::kicad::{self, Circuit, Piece};

use crate::{
    check,
    footprint::{Footprint, Pad},
    place::{self, Ground, Item, Spot},
    print::{self, Word},
    route::{Job, Laid, Post, Router, THIN, Track, Via, WIDE},
    shape::{Area, At, Length, MM},
};

/// The board of the bench under this one, from its first pin: `y` down.
const UNO: Area = Area {
    from: At::new(-279_400, -508_000),
    to: At::new(406_400, 25_400),
};
/// Its plug for USB, made of metal, and the one for a supply. They are as high
/// as the sockets, so nothing of this board may touch them.
const SHUT: [Area; 2] = [
    Area {
        from: At::new(-279_400, -420_000),
        to: At::new(-175_000, -290_000),
    },
    Area {
        from: At::new(-279_400, -103_000),
        to: At::new(-146_000, 0),
    },
];
/// How much larger than that a board is tried: to the right, up, and down.
/// Factories ask the least for one of up to 100 mm at each side.
const LARGER: [(Length, Length, Length); 8] = [
    (0, 0, 0),
    (0, 127_000, 0),
    (152_400, 0, 0),
    (0, 254_000, 0),
    (152_400, 127_000, 0),
    (0, 254_000, 203_200),
    (304_800, 127_000, 0),
    (304_800, 254_000, 203_200),
];
/// How much of a board its parts can take before it is not worth a try.
const FULL: f64 = 0.72;
/// How many ways of placing the parts are tried on a board of each size.
const TRIES: u32 = 3;

/// Something on a board.
#[derive(Debug, Clone)]
pub struct Placed {
    /// What it is.
    pub piece: Piece,
    /// Where it is.
    pub spot: Spot,
    pub(crate) footprint: Footprint,
}

/// Two things that have to be joined, and are not: what a person ends by hand.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Open {
    /// What KiCad calls the net.
    pub net: String,
    /// A part and the number of its pad.
    pub from: (String, String),
    /// Another, which it does not reach.
    pub to: (String, String),
}

/// A board made of a project.
#[derive(Debug, Clone)]
pub struct Board {
    /// How large it is and where, from the first pin of the Arduino.
    pub area: Area,
    /// What is on it, the pins that go in the Arduino first.
    pub placed: Vec<Placed>,
    /// Its copper.
    pub tracks: Vec<Track>,
    /// The holes that join its sides.
    pub vias: Vec<Via>,
    /// What is still to be joined. A board is only done with none.
    pub open: Vec<Open>,
    /// What each net is called.
    pub nets: Vec<String>,
    /// What is told of it: see [`Note`].
    pub notes: Vec<Note>,
    pub(crate) words: Vec<Word>,
    /// Where there is no copper on the back.
    pub(crate) shut: Vec<Area>,
    /// The circuit it was made of, and its schematic.
    pub circuit: Circuit,
    /// What the project is called.
    pub name: String,
}

/// What a person has to know of a board before it is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Note {
    /// It has a jumper and a terminal for a supply of motors.
    OwnSupply,
    /// It has a relay, and nothing on it is for the voltage of a house.
    NoMains,
    /// It is larger than what factories ask the least for.
    Large,
}

impl Note {
    /// What a person is told of it, in English and in Portuguese.
    pub fn words(self) -> [&'static str; 2] {
        match self {
            Self::OwnSupply => [
                "Motors: with the jumper JP1 on, the Uno feeds them, as on the bench. A motor that \
                 stalls takes more than an Uno gives: take the jumper off and join a supply of 5 V \
                 to the terminal J1. Never both at once.",
                "Motores: com o jumper JP1 no lugar, o Uno os alimenta, como na bancada. Um motor \
                 travado puxa mais do que o Uno fornece: tire o jumper e ligue uma fonte de 5 V no \
                 borne J1. Nunca os dois ao mesmo tempo.",
            ],
            Self::NoMains => [
                "Relay: nothing on this board is far enough apart for the voltage of a house. Never \
                 join a socket or a lamp of the house to it.",
                "Relé: nada nesta placa tem a distância que a tensão da rede elétrica exige. Nunca \
                 ligue nela uma tomada ou uma lâmpada da casa.",
            ],
            Self::Large => [
                "Size: over 100 × 100 mm factories ask for much more.",
                "Tamanho: acima de 100 × 100 mm as fábricas cobram bem mais.",
            ],
        }
    }
}

/// The making of a board, a little at a time: a window goes on being drawn
/// meanwhile.
#[derive(Debug, Clone)]
pub struct Making {
    name: String,
    circuit: Circuit,
    footprints: Vec<Footprint>,
    nets: Vec<String>,
    /// The net of each pad of each footprint.
    of_pad: Vec<Vec<Option<usize>>>,
    widths: Vec<Length>,
    /// The boards to try, the last one first.
    tries: Vec<(Area, u32)>,
    now: Option<(Area, Vec<Spot>, Router)>,
    /// The best one so far, with something still open.
    best: Option<Board>,
    /// Which try it is, and of how many.
    count: (usize, usize),
}

/// Makes the board of a project, whatever it takes. `None` for one with
/// nothing on the bench, or that is not sound.
pub fn make(project: &Project) -> Option<Board> {
    let mut making = Making::new(project)?;
    loop {
        if let Some(board) = making.step() {
            return Some(board);
        }
    }
}

/// Whether a project on this board can be made one that stands on it: the
/// headers of an Uno are where they are laid for, and no other has them there.
pub fn stands_on(board: protobench_project::Board) -> bool {
    board.is_usual()
}

impl Making {
    /// Starts one. `None` for a project with nothing on the bench, that is not
    /// sound, or that is on a board it could not stand on.
    pub fn new(project: &Project) -> Option<Self> {
        if !stands_on(project.board) {
            return None;
        }
        let circuit = kicad::circuit(project)?;
        let read = |piece: &Piece| Footprint::read(kicad::footprint(piece.footprint)?);
        let footprints: Option<Vec<Footprint>> = circuit.pieces.iter().map(read).collect();
        let footprints = footprints?;
        let mut nets: Vec<String> = Vec::new();
        let mut index: BTreeMap<&str, usize> = BTreeMap::new();
        let mut of_pad = Vec::new();
        for (piece, footprint) in circuit.pieces.iter().zip(&footprints) {
            let mut own = |pad: &Pad| {
                let net = piece.pads.iter().find(|own| own.number == pad.number)?;
                let next = nets.len();
                let n = *index.entry(&net.net).or_insert(next);
                if n == next {
                    nets.push(net.net.clone());
                }
                Some(n)
            };
            of_pad.push(footprint.pads.iter().map(&mut own).collect());
        }
        let widths = nets.iter().map(|net| width(&circuit.pieces, net)).collect();
        let mut making = Self {
            name: project.name.clone(),
            circuit,
            footprints,
            nets,
            of_pad,
            widths,
            tries: Vec::new(),
            now: None,
            best: None,
            count: (0, 0),
        };
        making.tries = making.boards();
        making.count.1 = making.tries.len();
        Some(making)
    }

    /// How far it is, from zero to one.
    pub fn done(&self) -> f32 {
        let part = |n: usize| f32::from(u16::try_from(n).unwrap_or(u16::MAX));
        let now = self.now.as_ref().map_or(0.0, |(.., router)| router.done());
        // Most boards are made at the first try.
        let tried = part(self.count.0.saturating_sub(1));
        (1.0 - 0.3 / (1.0 + tried)).min(1.0) * now.max(0.05)
    }

    /// The boards worth a try, the first one last.
    fn boards(&self) -> Vec<(Area, u32)> {
        let taken: f64 = self
            .items()
            .iter()
            .map(|item| square(item.room.grown(2_500)))
            .sum();
        let mut all = Vec::new();
        for (right, up, down) in LARGER {
            let mut area = UNO;
            area.to.x += right;
            area.from.y -= up;
            area.to.y += down;
            let pins: f64 = self.footprints[0]
                .rooms
                .iter()
                .map(|room| square(*room))
                .sum();
            if taken <= (square(area) - pins) * FULL {
                all.extend((0..TRIES).map(|seed| (area, seed)));
            }
        }
        all.reverse();
        all
    }

    /// All but the pins of the Arduino, to be placed.
    fn items(&self) -> Vec<Item> {
        let all = self
            .circuit
            .pieces
            .iter()
            .zip(&self.footprints)
            .zip(&self.of_pad);
        let item = |((piece, footprint), nets): ((&Piece, &Footprint), &Vec<Option<usize>>)| {
            let pads = footprint.pads.iter().zip(nets);
            Item {
                room: print::room(piece, footprint),
                pads: pads
                    .filter_map(|(pad, net)| Some((pad.at, (*net)?)))
                    .collect(),
                front: front(piece),
            }
        };
        all.skip(1).map(item).collect()
    }

    fn ground(&self, board: Area) -> Ground {
        let weight = |net: &String| match &net[..] {
            _ if net.starts_with("unconnected") => 0.0,
            // They go everywhere, whatever is done.
            "GND" | "+5V" => 0.5,
            _ => 1.0,
        };
        let pads = self.footprints[0].pads.iter().zip(&self.of_pad[0]);
        Ground {
            board,
            taken: self.footprints[0].rooms.clone(),
            shut: SHUT.to_vec(),
            pads: pads
                .filter_map(|(pad, net)| Some((pad.at, (*net)?)))
                .collect(),
            weights: self.nets.iter().map(weight).collect(),
        }
    }

    /// Does a little of it. The board, once it is done, or once nothing else
    /// is worth a try: then some of it is still open.
    pub fn step(&mut self) -> Option<Board> {
        if let Some((area, spots, router)) = &mut self.now {
            if !router.step() {
                return None;
            }
            let laid = router.laid().cloned().unwrap_or_default();
            let (area, spots) = (*area, std::mem::take(spots));
            self.now = None;
            let board = self.board(area, spots, laid);
            if board.open.is_empty() {
                return Some(board);
            }
            let is_better = |best: &Board| board.open.len() < best.open.len();
            if self.best.as_ref().is_none_or(is_better) {
                self.best = Some(board);
            }
            return None;
        }
        let Some((area, seed)) = self.tries.pop() else {
            return Some(self.best.take().unwrap_or_else(|| self.in_rows()));
        };
        self.count.0 += 1;
        let mut spots = vec![Spot::default()];
        if let Some(placed) = place::place(&self.items(), &self.ground(area), seed) {
            spots.extend(placed);
            let job = Job {
                board: area,
                posts: posts(&self.footprints, &self.of_pad, &spots),
                shut: SHUT.to_vec(),
                widths: self.widths.clone(),
            };
            self.now = Some((area, spots, Router::new(job)));
        }
        None
    }

    /// The parts at the side of the pins, with no copper, for what fits in no
    /// board: a person places them.
    fn in_rows(&self) -> Board {
        let (placed, area) = place::rows(&self.items(), &self.ground(UNO));
        let mut spots = vec![Spot::default()];
        spots.extend(placed);
        self.board(area, spots, Laid::default())
    }

    fn board(&self, area: Area, spots: Vec<Spot>, laid: Laid) -> Board {
        let pieces = self.circuit.pieces.iter().zip(&self.footprints).zip(spots);
        let placed = pieces.map(|((piece, footprint), spot)| Placed {
            piece: piece.clone(),
            spot,
            footprint: footprint.clone(),
        });
        let mut notes = Vec::new();
        if self
            .circuit
            .pieces
            .iter()
            .any(|piece| piece.library == "Jumper")
        {
            notes.push(Note::OwnSupply);
        }
        if self
            .circuit
            .pieces
            .iter()
            .any(|piece| piece.library == "Relay")
        {
            notes.push(Note::NoMains);
        }
        if area.width() > 100 * MM || area.height() > 100 * MM {
            notes.push(Note::Large);
        }
        let mut board = Board {
            area,
            placed: placed.collect(),
            tracks: laid.tracks,
            vias: laid.vias,
            open: Vec::new(),
            nets: self.nets.clone(),
            notes,
            words: Vec::new(),
            shut: SHUT.to_vec(),
            circuit: self.circuit.clone(),
            name: self.name.clone(),
        };
        // What the router says of itself is not asked: what is there is looked
        // at again, and what is too near to something else is taken away.
        check::keep_sound(&mut board);
        board.open = check::open(&board);
        board.words = print::words(&board);
        board
    }
}

impl Board {
    /// Whether every connection of the project is there: only then is it for a
    /// factory.
    pub fn is_done(&self) -> bool {
        self.open.is_empty()
    }

    /// Its width and height, in millimeters.
    pub fn size(&self) -> (f64, f64) {
        use crate::shape::mm;
        (mm(self.area.width()), mm(self.area.height()))
    }

    /// The nets that are laid thick.
    pub(crate) fn wide(&self) -> impl Iterator<Item = &String> {
        let nets = self.nets.iter();
        nets.filter(|net| width(&self.circuit.pieces, net) == WIDE)
    }

    /// The net of a pad.
    pub(crate) fn net_of(&self, placed: &Placed, pad: &Pad) -> Option<usize> {
        let own = placed
            .piece
            .pads
            .iter()
            .find(|own| own.number == pad.number)?;
        self.nets.iter().position(|net| *net == own.net)
    }
}

impl Placed {
    /// Where a place of its footprint is on the board.
    pub(crate) fn on(&self, at: At) -> At {
        at.turned(self.spot.quarters).plus(self.spot.at)
    }

    /// The quarters a pad is turned by on the board.
    pub(crate) fn turn(&self, pad: &Pad) -> u8 {
        (pad.quarters + self.spot.quarters) % 4
    }
}

/// The pads and the holes of all that is placed.
fn posts(footprints: &[Footprint], nets: &[Vec<Option<usize>>], spots: &[Spot]) -> Vec<Post> {
    let mut all = Vec::new();
    for ((footprint, nets), spot) in footprints.iter().zip(nets).zip(spots) {
        for (pad, net) in footprint.pads.iter().zip(nets) {
            let at = pad.at.turned(spot.quarters).plus(spot.at);
            let turn = pad.quarters + spot.quarters;
            all.push(Post {
                at,
                shape: pad.blob(at, turn),
                hole: pad.hole_blob(at, turn),
                net: net.filter(|_| pad.is_plated),
            });
        }
    }
    all
}

/// How thick the copper of a net is. What a pin of the Arduino is on carries
/// no more than it gives, 40 mA; what feeds a motor carries what it takes.
fn width(pieces: &[Piece], net: &str) -> Length {
    if matches!(net, "GND" | "+5V") {
        return WIDE;
    }
    let on = |piece: &&Piece| piece.pads.iter().any(|pad| pad.net == net && pad.is_joined);
    let is_large = |piece: &Piece| {
        matches!(
            piece.library,
            "Motor" | "Relay" | "Transistor_BJT" | "Jumper"
        ) || piece.footprint.starts_with("TerminalBlock")
            || piece.pads.iter().any(|pad| pad.net == net && pad.is_heavy)
    };
    let (board, parts) = pieces
        .split_first()
        .map_or((None, pieces), |(b, p)| (Some(b), p));
    let is_signal = board.is_some_and(|board| {
        let number = |pad: &kicad::Pad| pad.number.parse().unwrap_or(0);
        let mut pads = board.pads.iter().filter(|pad| pad.net == net);
        pads.any(|pad| (9..=28).contains(&number(pad)))
    });
    if !is_signal && parts.iter().filter(on).any(is_large) {
        WIDE
    } else {
        THIN
    }
}

/// The side of a part that looks out of the board: where its cable comes from,
/// or where it looks to.
fn front(piece: &Piece) -> Option<u8> {
    let (library, name) = piece.footprint.split_once(':')?;
    if piece.library == "Jumper" {
        None
    } else if library.starts_with("Connector_PinHeader") {
        Some(2)
    } else if library.starts_with("TerminalBlock") || name.ends_with("_Upright") {
        Some(3)
    } else {
        None
    }
}

/// How large an area is, in square millimeters.
fn square(area: Area) -> f64 {
    use crate::shape::mm;
    mm(area.width()) * mm(area.height())
}
