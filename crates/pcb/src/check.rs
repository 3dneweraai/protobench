//! A second look at a board, by code that shares nothing with what laid its
//! copper: what is joined is found again from the shapes alone.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    board::{Board, Open},
    route::{Side, VIA, VIA_HOLE},
    shape::{Blob, Length, mm},
};

/// The rules of a board, in tenths of a micrometer: what KiCad is told to hold
/// it to, and what the cheapest service of each factory takes.
#[derive(Debug, Clone, Copy)]
pub struct Rules {
    /// Between copper of two nets.
    pub clear: Length,
    /// The thinnest track.
    pub track: Length,
    /// The copper around a hole.
    pub ring: Length,
    /// Between two holes.
    pub holes: Length,
    /// From copper to the edge of the board.
    pub edge: Length,
    /// The smallest hole.
    pub hole: Length,
}

/// The ones every board is held to.
pub const RULES: Rules = Rules {
    clear: 2_000,
    track: 3_000,
    ring: 2_000,
    holes: 5_000,
    edge: 5_000,
    hole: 4_000,
};

/// Less than anything a factory sees, in millimeters.
const NONE: f64 = 1e-6;

/// A piece of copper.
#[derive(Debug, Clone)]
struct Metal {
    net: Option<usize>,
    /// Whether it is on each of the sides, the front first.
    sides: [bool; 2],
    shape: Blob,
    what: What,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    /// The pad of a part, both by their index.
    Pad(usize, usize),
    Track(usize),
    Via(usize),
}

/// All the copper of a board.
fn metal(board: &Board) -> Vec<Metal> {
    let mut all = Vec::new();
    for (n, placed) in board.placed.iter().enumerate() {
        for (m, pad) in placed.footprint.pads.iter().enumerate() {
            all.push(Metal {
                net: board.net_of(placed, pad).filter(|_| pad.is_plated),
                sides: [true; 2],
                shape: pad.blob(placed.on(pad.at), placed.turn(pad)),
                what: What::Pad(n, m),
            });
        }
    }
    for (n, track) in board.tracks.iter().enumerate() {
        all.push(Metal {
            net: Some(track.net),
            sides: [track.side == Side::Front, track.side == Side::Back],
            shape: Blob::line(track.from, track.to, track.width),
            what: What::Track(n),
        });
    }
    for (n, via) in board.vias.iter().enumerate() {
        all.push(Metal {
            net: Some(via.net),
            sides: [true; 2],
            shape: Blob::round(via.at, VIA),
            what: What::Via(n),
        });
    }
    all
}

impl Metal {
    fn meets_a_side_of(&self, other: &Self) -> bool {
        self.sides
            .iter()
            .zip(other.sides)
            .any(|(one, two)| *one && two)
    }
}

/// Whether two shapes may be nearer than so much, by the rectangles they are
/// in.
fn is_near([a, b, c, d]: [f64; 4], other: [f64; 4], far: f64) -> bool {
    let [left, top, right, bottom] = other;
    a <= right + far && left <= c + far && b <= bottom + far && top <= d + far
}

/// What is wrong with the copper of a board: pairs of things that are too near
/// to each other, and what is too near to the edge. Empty for a good one.
pub fn problems(board: &Board) -> Vec<String> {
    let nets = |net: Option<usize>| net.and_then(|n| board.nets.get(n)).map_or("", |n| &n[..]);
    let all = metal(board);
    let told = |metal: &Metal| match metal.what {
        What::Pad(part, pad) => {
            let placed = &board.placed[part];
            let number = &placed.footprint.pads[pad].number;
            format!("pad {number} of {}", placed.piece.reference)
        }
        What::Track(_) => format!("a track of {}", nets(metal.net)),
        What::Via(_) => format!("a hole of {}", nets(metal.net)),
    };
    let mut found = Vec::new();
    for (one, other, far) in near(&all) {
        let (one, other) = (told(&all[one]), told(&all[other]));
        found.push(format!("{one} is {far:.3} mm from {other}"));
    }
    let room = board.area.grown(-RULES.edge);
    let (from, to) = (room.from.point(), room.to.point());
    for metal in &all {
        let [left, top, right, bottom] = metal.shape.limits();
        let is_in = left >= from.0 - NONE
            && top >= from.1 - NONE
            && right <= to.0 + NONE
            && bottom <= to.1 + NONE;
        if !is_in {
            found.push(format!("{} is at the edge", told(metal)));
        }
        let shut = board.shut.iter().map(|shut| shut.blob());
        let is_back = !matches!(metal.what, What::Track(_)) || metal.sides[1];
        if is_back
            && shut
                .into_iter()
                .any(|shut| shut.far_from(&metal.shape) <= 0.0)
        {
            found.push(format!("{} is over a plug of the Arduino", told(metal)));
        }
    }
    found.extend(holes(board));
    found
}

/// What is wrong with the holes of a board: those that are too near to each
/// other, and those with too little copper around them. The hole of a part can
/// be no less than its maker has it, and one that no factory takes is told of
/// the same.
fn holes(board: &Board) -> Vec<String> {
    let mut found = Vec::new();
    let mut holes: Vec<(Blob, String)> = Vec::new();
    for placed in &board.placed {
        for pad in &placed.footprint.pads {
            let told = format!("pad {} of {}", pad.number, placed.piece.reference);
            let ring = (pad.size.x - pad.hole.x).min(pad.size.y - pad.hole.y) / 2;
            if pad.is_plated && ring < RULES.ring {
                found.push(format!("{told} has {:.3} mm around its hole", mm(ring)));
            }
            let hole = pad.hole_blob(placed.on(pad.at), placed.turn(pad));
            holes.push((hole, format!("the hole of {told}")));
        }
    }
    for via in &board.vias {
        holes.push((Blob::round(via.at, VIA_HOLE), "a hole".to_owned()));
    }
    for (n, (hole, told)) in holes.iter().enumerate() {
        for (other, other_told) in &holes[..n] {
            if hole.far_from(other) < mm(RULES.holes) - NONE {
                found.push(format!("{told} is too near to {other_told}"));
            }
        }
    }
    found
}

/// The pairs of two nets that are nearer than the rules let them be, and how
/// near.
fn near(all: &[Metal]) -> Vec<(usize, usize, f64)> {
    let limits: Vec<[f64; 4]> = all.iter().map(|metal| metal.shape.limits()).collect();
    let least = mm(RULES.clear);
    let mut found = Vec::new();
    for (n, one) in all.iter().enumerate() {
        for (m, other) in all[..n].iter().enumerate() {
            let is_one = one.net.is_some() && one.net == other.net;
            // What is inside of one part is as its maker has it.
            let is_own = matches!(
                (one.what, other.what),
                (What::Pad(a, _), What::Pad(b, _)) if a == b
            );
            if is_one || is_own || !one.meets_a_side_of(other) {
                continue;
            }
            if !is_near(limits[n], limits[m], least) {
                continue;
            }
            let far = one.shape.far_from(&other.shape);
            if far < least - NONE {
                found.push((n, m, far));
            }
        }
    }
    found
}

/// Takes away the copper of the nets that are too near to something, so that
/// what is left can be trusted. The router leaves none: this is for the day it
/// does.
pub(crate) fn keep_sound(board: &mut Board) {
    let all = metal(board);
    let mut bad: BTreeSet<usize> = BTreeSet::new();
    for (one, other, _) in near(&all) {
        // One of the two is a track or a hole, and either is enough.
        let nets = [&all[one], &all[other]].map(|metal| match metal.what {
            What::Pad(..) => None,
            _ => metal.net,
        });
        if !nets.iter().flatten().any(|net| bad.contains(net)) {
            bad.extend(nets.iter().flatten().next());
        }
    }
    board.tracks.retain(|track| !bad.contains(&track.net));
    board.vias.retain(|via| !bad.contains(&via.net));
}

/// The one a group goes by, from any that is in it.
fn first(group: &mut [usize], mut n: usize) -> usize {
    while group[n] != n {
        group[n] = group[group[n]];
        n = group[n];
    }
    n
}

/// What has to be joined and is not, by the shapes of the copper alone.
pub fn open(board: &Board) -> Vec<Open> {
    let all = metal(board);
    let limits: Vec<[f64; 4]> = all.iter().map(|metal| metal.shape.limits()).collect();
    // Each piece of copper goes with those it touches.
    let mut group: Vec<usize> = (0..all.len()).collect();
    for (n, one) in all.iter().enumerate() {
        for (m, other) in all[..n].iter().enumerate() {
            let is_joined = one.net.is_some()
                && one.net == other.net
                && one.meets_a_side_of(other)
                && is_near(limits[n], limits[m], 0.0)
                && one.shape.far_from(&other.shape) <= 0.0;
            if is_joined {
                let (one, other) = (first(&mut group, n), first(&mut group, m));
                group[one] = other;
            }
        }
    }
    let mut pads: BTreeMap<usize, Vec<(usize, usize, usize)>> = BTreeMap::new();
    for (n, metal) in all.iter().enumerate() {
        if let (Some(net), What::Pad(part, pad)) = (metal.net, metal.what) {
            let own = first(&mut group, n);
            pads.entry(net).or_default().push((own, part, pad));
        }
    }
    let mut found = Vec::new();
    for (net, pads) in pads {
        let told = |(_, part, pad): (usize, usize, usize)| {
            let placed = &board.placed[part];
            let number = placed.footprint.pads[pad].number.clone();
            (placed.piece.reference.clone(), number)
        };
        // One of each group is told, from the first of the net.
        let mut seen = BTreeSet::new();
        let from = pads[0];
        for pad in pads {
            if seen.insert(pad.0) && pad.0 != from.0 {
                found.push(Open {
                    net: board.nets[net].clone(),
                    from: told(from),
                    to: told(pad),
                });
            }
        }
    }
    found
}
