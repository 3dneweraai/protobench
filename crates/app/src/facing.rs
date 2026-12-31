//! Which side a part is put down facing, when nobody said.
//!
//! [`best`] is given the bench, a part, the holes under the pointer and where
//! the camera looks from, and answers a turn and the legs. It tries every way
//! the part goes there, leaves out those that do not fit, and adds up, for
//! each of the others:
//!
//! 1. **Polarity.** The legs that want the positive side on what is positive,
//!    those that want the negative one on what is not: a point is known by the
//!    wires that tie it to 5V, to a pin or to GND, or by what is past one
//!    resistor or switch from it. It weighs the most: the wrong way around a
//!    part does not work at all, and facing away it only reads worse.
//! 2. **The front.** What has something to read, to turn or to look out of
//!    shows it to where the camera looks from.
//! 3. **What it covers.** Of what is left, the side where its body, and the
//!    name over it, hide the least of the other parts and of the wires.
//!
//! The side chosen last gets a little on top, so that under a hand that moves
//! by a hair a part does not go back and forth: another side has to be clearly
//! better. Between equals the first one wins, which is the way a part comes.
//!
//! Only the two ways around in the same holes are tried, and the four quarters
//! of what stands on the desk: a quarter of a turn in the breadboard is other
//! holes, and other holes are for a hand to choose.

use glam::Vec3;
use protobench_project::{Kind, Project, Terminal};
use protobench_view::{Body, Ghost, legs, place};

use crate::carry::{middle, turned};

/// What each reason is worth. One leg that is known to be right outweighs the
/// front, and the front all that a part can cover.
const POLARITY: f32 = 15.0;
const FRONT: f32 = 2.0;
const COVER: f32 = 0.5;
/// The most that covering things takes away.
const HIDDEN: f32 = 1.0;
/// What the side chosen last has on top of the others.
const LAST: f32 = 0.4;
/// Less than this is the same.
const SAME: f32 = 1e-3;
/// How tall the name over a part is, in millimeters of what is behind it.
const NAME: f32 = 4.0;
/// How many pieces a wire is looked at in.
const PIECES: u8 = 12;

/// The bench a side is chosen on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bench<'a> {
    pub(crate) project: &'a Project,
    /// The room each part takes, in their order; `None` for one that is
    /// nowhere yet.
    pub(crate) bodies: &'a [Option<Body>],
    /// Where the camera looks from, around the bench: 0 is from the front.
    pub(crate) yaw: f32,
    /// The part it is about, by index, when it is already on the bench.
    pub(crate) moving: Option<usize>,
}

/// Where a part would go.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Over<'a> {
    /// In these holes, or pins, one way around.
    Holes(&'a [Terminal]),
    /// On the desk, with its legs loose.
    Desk,
}

/// A way to put a part down.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Way {
    /// In quarters: of its legs, or on the desk for what is on a cable.
    pub(crate) turn: u8,
    /// Whether the cable of what is on one goes in end for end.
    pub(crate) flip: bool,
    /// None on the desk.
    pub(crate) legs: Vec<Terminal>,
}

/// The side a part reads best from, of those that fit. `last` is the turn and
/// the flip chosen before, if any. `None` when it fits no way.
pub(crate) fn best(
    bench: &Bench<'_>,
    kind: Kind,
    over: Over<'_>,
    last: Option<(u8, bool)>,
) -> Option<Way> {
    let mut found: Option<(f32, Way)> = None;
    for way in ways(kind, over) {
        let mut score = FRONT * front(kind, way.turn, bench.yaw);
        if !way.legs.is_empty() {
            if bench.project.takes(kind, &way.legs, bench.moving).is_err() {
                continue;
            }
            if !kind.stands_apart() {
                let ghost = Ghost::new(kind, &way.legs, true, &[]);
                if ghost.is_inside(in_the_way(bench)) {
                    continue;
                }
                score -= covered(bench, &way.legs, &ghost.body);
            }
            score += POLARITY * polarity(bench, kind, &way.legs);
        }
        if last == Some((way.turn, way.flip)) {
            score += LAST;
        }
        if found.as_ref().is_none_or(|(most, _)| score > most + SAME) {
            found = Some((score, way));
        }
    }
    found.map(|(_, way)| way)
}

/// The same part in the same place, end for end: each leg where the one across
/// from it was.
pub(crate) fn flipped(kind: Kind, now: &[Terminal]) -> Vec<Terminal> {
    // Those with legs on two sides are not the same from both ends.
    let half = matches!(kind, Kind::SevenSegment | Kind::Relay | Kind::ShiftRegister)
        .then(|| legs(kind, middle(now), turned(kind, now) + 2))
        .flatten();
    half.unwrap_or_else(|| now.iter().rev().copied().collect())
}

/// Whether a part looks and works the same from both ends, plugged where it
/// is plugged: there is no side to choose.
pub(crate) fn is_the_same_around(kind: Kind) -> bool {
    matches!(kind, Kind::Button)
}

/// Every way a part goes there, the way it comes first.
fn ways(kind: Kind, over: Over<'_>) -> Vec<Way> {
    let quarters = |flip: bool, legs: &[Terminal]| {
        let legs = legs.to_vec();
        (0..4).map(move |turn| Way {
            turn,
            flip,
            legs: legs.clone(),
        })
    };
    let now = match over {
        Over::Desk => return quarters(false, &[]).collect(),
        Over::Holes(now) => now,
    };
    let turn = turned(kind, now);
    let back = flipped(kind, now);
    if kind.stands_apart() {
        // Which way its cable goes in, and which way it stands at the end of
        // it, are apart from each other.
        let (straight, back) = if turn < 2 {
            (now, &back[..])
        } else {
            (&back[..], now)
        };
        return quarters(false, straight)
            .chain(quarters(true, back))
            .collect();
    }
    let way = |turn: u8, legs: Vec<Terminal>| Way {
        turn: turn % 4,
        flip: false,
        legs,
    };
    vec![way(turn, now.to_vec()), way(turn + 2, back)]
}

/// What a part cannot be inside of: the others, and a board that stands on the
/// breadboard.
fn in_the_way<'a>(bench: &Bench<'a>) -> impl Iterator<Item = Body> + use<'a> {
    let moving = bench.moving;
    let parts = bench.project.parts.iter().zip(bench.bodies).enumerate();
    parts
        .filter(move |(n, (part, _))| {
            Some(*n) != moving && !part.kind.stands_apart() && !part.is_loose()
        })
        .filter_map(|(_, (_, body))| *body)
        .chain(protobench_view::standing(bench.project.board))
}

/// How much of the front of a part shows, from 1 when it faces the camera to
/// -1 when its back does. Nothing for what is the same from every side.
fn front(kind: Kind, turn: u8, yaw: f32) -> f32 {
    let has_one = kind.stands_apart()
        || matches!(
            kind,
            Kind::DistanceSensor { .. }
                | Kind::Dht11 { .. }
                | Kind::Dht22 { .. }
                | Kind::SevenSegment
                | Kind::Transistor
                | Kind::Relay
                | Kind::ShiftRegister
        );
    if has_one {
        (yaw - f32::from(turn) * std::f32::consts::FRAC_PI_2).cos()
    } else {
        0.0
    }
}

/// How much of the other parts and of the wires a part would hide: its body,
/// and as far behind it, away from the camera, as it is tall.
fn covered(bench: &Bench<'_>, legs: &[Terminal], body: &Body) -> f32 {
    let base = legs.first().map_or(0.0, |leg| place(*leg).y);
    let tall = (body.max.y - base).max(0.0) + NAME;
    let away = Vec3::new(-bench.yaw.sin(), 0.0, -bench.yaw.cos()) * tall;
    let (low, high) = (body.min.min(body.min + away), body.max.max(body.max + away));
    let bodies = bench.bodies.iter().enumerate();
    let bodies = bodies.filter(|(n, _)| Some(*n) != bench.moving);
    let parts = bodies.filter_map(|(_, other)| other.as_ref()).map(|other| {
        let both = (high.min(other.max) - low.max(other.min)).max(Vec3::ZERO);
        let whole = other.max - other.min;
        both.x * both.z / (whole.x * whole.z).max(1.0)
    });
    let is_on = |end: &Terminal| !matches!(end, Terminal::Loose(_));
    let wires = bench.project.wires.iter();
    let wires = wires.filter(|wire| is_on(&wire.from) && is_on(&wire.to));
    let wires = wires.map(|wire| {
        let (from, to) = (place(wire.from), place(wire.to));
        let hidden = (0..=PIECES).filter(|n| {
            let at = from.lerp(to, f32::from(*n) / f32::from(PIECES));
            (low.x..=high.x).contains(&at.x) && (low.z..=high.z).contains(&at.z)
        });
        hidden.map(|_| 1.0 / f32::from(PIECES + 1)).sum::<f32>()
    });
    (COVER * parts.chain(wires).sum::<f32>()).min(HIDDEN)
}

/// How well the legs of a part are on what they want, as far as it is known.
fn polarity(bench: &Bench<'_>, kind: Kind, legs: &[Terminal]) -> f32 {
    let wants = (0..legs.len()).map(|leg| want(kind, leg));
    let right = wants.zip(legs).map(|(want, at)| match want {
        0 => 0.0,
        want => f32::from(want) * level(bench, *at).unwrap_or(0.0),
    });
    let right = right.sum::<f32>();
    // Across a coil a diode goes against the current: it is there for what
    // comes back when the coil is let go.
    if kind == Kind::Diode && is_across_a_coil(bench, legs) {
        -right
    } else {
        right
    }
}

/// Which side a leg wants: 1 the positive one, -1 the negative one, 0 any.
fn want(kind: Kind, leg: usize) -> i8 {
    match (kind, leg) {
        // Turned up, it gives more.
        (Kind::Potentiometer { .. }, 0) | (Kind::Transistor, 2) => -1,
        (Kind::Potentiometer { .. }, 2) | (Kind::Transistor, 0) => 1,
        _ => match kind.legs().get(leg).copied() {
            Some("+" | "VCC") => 1,
            Some("-" | "GND") => -1,
            // Their other legs are where the current comes in.
            Some(_) if matches!(kind, Kind::RgbLed | Kind::SevenSegment) => 1,
            _ => 0,
        },
    }
}

/// How positive a point is, from -0.5 at GND to 0.5 at 5V: by what wires tie
/// it to, or else by what is past one part that lets current through both ways.
/// `None` when that does not tell, or tells two things.
fn level(bench: &Bench<'_>, at: Terminal) -> Option<f32> {
    let here = tied(bench.project, at);
    if let Some(level) = supply(&here) {
        return Some(level);
    }
    let parts = bench.project.parts.iter().enumerate();
    let past = parts
        .filter(|(n, part)| {
            Some(*n) != bench.moving
                && matches!(
                    part.kind,
                    Kind::Resistor { .. }
                        | Kind::Button
                        | Kind::Switch { .. }
                        | Kind::LightSensor { .. }
                        | Kind::TemperatureSensor { .. }
                )
        })
        .filter_map(|(_, part)| {
            let [a, b] = part.legs[..] else {
                return None;
            };
            let far = match (here.contains(&a.strip()), here.contains(&b.strip())) {
                (true, false) => b,
                (false, true) => a,
                _ => return None,
            };
            supply(&tied(bench.project, far))
        });
    let (low, high) = past.fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), level| {
        (low.min(level), high.max(level))
    });
    ((high - low).abs() < SAME).then_some(low)
}

/// What a group of points gives, when a pin of the board is among them.
fn supply(points: &[Terminal]) -> Option<f32> {
    let has = |wanted: fn(&Terminal) -> bool| points.iter().any(wanted);
    if has(|end| *end == Terminal::Ground) {
        Some(-0.5)
    } else if has(|end| *end == Terminal::Five) {
        Some(0.5)
    } else if has(|end| matches!(end, Terminal::Digital(_) | Terminal::Analog(_))) {
        // It goes up and down, but it is where current comes from.
        Some(0.2)
    } else {
        None
    }
}

/// Every point wires tie to this one, itself first, each as its strip. A pin of
/// a board that stands on the breadboard is tied to the holes of its column.
pub(crate) fn tied(project: &Project, at: Terminal) -> Vec<Terminal> {
    let mut all = vec![at.strip()];
    let wires = project.wires.iter().map(|wire| (wire.from, wire.to));
    let ties: Vec<_> = wires.chain(project.board.seats().iter().copied()).collect();
    let mut next = 0;
    while let Some(here) = all.get(next).copied() {
        next += 1;
        for (from, to) in &ties {
            let (from, to) = (from.strip(), to.strip());
            for (end, other) in [(from, to), (to, from)] {
                if end == here && !all.contains(&other) {
                    all.push(other);
                }
            }
        }
    }
    all
}

/// Whether these two legs are on the two ends of a motor, or of the coil of a
/// relay.
fn is_across_a_coil(bench: &Bench<'_>, legs: &[Terminal]) -> bool {
    let [a, b] = legs else {
        return false;
    };
    let [a, b] = [a, b].map(|leg| tied(bench.project, *leg));
    let parts = bench.project.parts.iter().enumerate();
    let mut coils = parts.filter(|(n, part)| {
        Some(*n) != bench.moving && matches!(part.kind, Kind::Motor | Kind::Relay)
    });
    coils.any(|(_, part)| {
        let [from, to, ..] = part.legs[..] else {
            return false;
        };
        let (from, to) = (from.strip(), to.strip());
        a.contains(&from) && b.contains(&to) || a.contains(&to) && b.contains(&from)
    })
}

#[cfg(test)]
mod tests;
