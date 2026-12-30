//! What too much current does to things as they run: how hot each of them got.
//! It is only told, for the bench to show: nothing here changes the circuit.

use protobench_core::Tally;

use crate::{
    Built, Did, Kind, Project, Terminal,
    findings::{joining, shorting},
    record::{REVERSED, RUSH, SHORTS, steady},
};

/// How fast something warms for each time over what it stands, and no faster
/// than the second: there is time to see it. Then how fast it cools, all by
/// the second.
const WARMS: f64 = 0.25;
const FASTEST: f64 = 0.8;
const COOLS: f64 = 0.35;
/// A capacitor the wrong way around takes this long to give in, in seconds,
/// and a pin or a wire to glow.
const SWELLS: f64 = 3.0;
const GLOWS: f64 = 0.4;

/// What too much does to something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hurt {
    /// It shines too bright, and then goes dark and smokes: an LED.
    Glares,
    /// It goes dark and smokes.
    Chars,
    /// Its top swells: an electrolytic capacitor the wrong way around.
    Swells,
    /// It glows: a pin, or a wire.
    Glows,
}

/// What suffers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suffers {
    /// A part of the project, by index.
    Part(usize),
    /// A wire of the project, by index.
    Wire(usize),
    /// A pin of the board.
    Pin(Terminal),
}

/// Something that takes too much, or that did and is still hot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Harm {
    /// What.
    pub what: Suffers,
    /// What it does to it.
    pub hurt: Hurt,
    /// How far it went, from 0 to 1. At 1 the real one is lost.
    pub heat: f64,
    /// Whether it burned here too: it is of no use, hot or cold.
    pub is_burnt: bool,
}

/// How hot each thing on the bench is, step after step.
#[derive(Debug, Clone, Default)]
pub struct Harms {
    parts: Vec<f64>,
    burnt: Vec<bool>,
    pins: Vec<(Terminal, f64)>,
    wires: Vec<f64>,
    /// The wires between 5 V and ground, once they were looked for.
    shorting: Option<Vec<usize>>,
    /// Those that take what goes through a part that shorts the supply, which
    /// it was.
    through: Option<(usize, Vec<usize>)>,
}

/// What too much does to a part, if anything does.
fn hurts(kind: Kind) -> Option<Hurt> {
    Some(match kind {
        Kind::Electrolytic { .. } => Hurt::Swells,
        kind if kind.lights() > 0 => Hurt::Glares,
        kind => return kind.limit().map(|_| Hurt::Chars),
    })
}

/// How many times over what it stands a part warms, 0 when it does not.
fn excess(kind: Kind, way: &Tally) -> f64 {
    let Some(limit) = kind.limit() else {
        return 0.0;
    };
    let span = way.span.as_secs_f64();
    if span <= 0.0 {
        return 0.0;
    }
    if matches!(kind, Kind::Resistor { .. }) {
        return ((steady(way) / limit).powi(2) - 1.0).max(0.0);
    }
    // For as much of the time as it is over.
    let share = way.over.as_secs_f64() / span;
    if share > RUSH {
        ((way.most / limit).powi(2) - 1.0).max(0.0) * share
    } else {
        0.0
    }
}

/// A heat a while later.
fn after(heat: f64, rate: f64, seconds: f64) -> f64 {
    if rate > 0.0 {
        (heat + rate * seconds).min(1.0)
    } else {
        (heat - COOLS * seconds).max(0.0)
    }
}

impl Harms {
    /// Takes note of a step that went by: `did` is what was counted in it.
    /// Of another circuit, there are others.
    pub fn note(&mut self, project: &Project, built: &Built, did: &Did) {
        self.parts.resize(project.parts.len(), 0.0);
        self.burnt.clear();
        self.burnt
            .extend((0..project.parts.len()).map(|part| built.is_burnt(part)));
        let mut seconds = did.led.span.as_secs_f64();
        let mut shorts = None;
        let parts = project.parts.iter().zip(&did.parts).enumerate();
        for (heat, (n, (part, did))) in self.parts.iter_mut().zip(parts) {
            seconds = seconds.max(did.all.span.as_secs_f64());
            let kind = part.kind;
            let rate = if matches!(kind, Kind::Electrolytic { .. }) {
                f64::from(u8::from(built.voltage(n) < -REVERSED)) / SWELLS
            } else {
                let excess = did.ways.iter().map(|way| excess(kind, way));
                (excess.fold(0.0, f64::max) * WARMS).min(FASTEST)
            };
            *heat = after(*heat, rate, seconds);
            // What has no limit of its own is watched for more than the board
            // gives.
            let is_short = |way: &Tally| {
                let span = way.span.as_secs_f64();
                span > 0.0 && way.over.as_secs_f64() > span * SHORTS
            };
            if kind.limit().is_none() && did.ways.iter().any(is_short) {
                shorts = shorts.or(Some(n));
            }
        }
        self.pins.resize(did.pins.len(), (Terminal::Ground, 0.0));
        for ((pin, heat), did) in self.pins.iter_mut().zip(&did.pins) {
            *pin = did.pin;
            let over = did.current.over.as_secs_f64();
            let is_over = over > did.current.span.as_secs_f64() * RUSH;
            *heat = after(*heat, f64::from(u8::from(is_over)) / GLOWS, seconds);
        }
        self.wires(project, shorts, seconds);
    }

    /// Warms the wires that short the supply, by themselves or through a part.
    fn wires(&mut self, project: &Project, shorts: Option<usize>, seconds: f64) {
        self.wires.resize(project.wires.len(), 0.0);
        let shorting = self.shorting.get_or_insert_with(|| shorting(project));
        match shorts {
            Some(part) if self.through.as_ref().is_none_or(|(was, _)| *was != part) => {
                self.through = Some((part, around(project, part)));
            }
            Some(_) => {}
            None => self.through = None,
        }
        let through = self.through.as_ref().map(|(_, wires)| wires);
        for (n, heat) in self.wires.iter_mut().enumerate() {
            let is_hot = shorting.contains(&n) || through.is_some_and(|all| all.contains(&n));
            *heat = after(*heat, f64::from(u8::from(is_hot)) / GLOWS, seconds);
        }
    }

    /// What is hot now. Nothing, on a bench where all is well.
    pub fn all(&self, project: &Project) -> Vec<Harm> {
        let burnt = |part: usize| self.burnt.get(part) == Some(&true);
        let harm = |what, hurt, heat: f64| {
            let is_burnt = matches!(what, Suffers::Part(part) if burnt(part));
            (heat > 0.0 || is_burnt).then_some(Harm {
                what,
                hurt,
                heat,
                is_burnt,
            })
        };
        let parts = project.parts.iter().zip(&self.parts).enumerate();
        let parts =
            parts.filter_map(|(n, (part, heat))| harm(Suffers::Part(n), hurts(part.kind)?, *heat));
        let wires = self.wires.iter().enumerate();
        let wires = wires.filter_map(|(n, heat)| harm(Suffers::Wire(n), Hurt::Glows, *heat));
        let pins = self.pins.iter();
        let pins = pins.filter_map(|(pin, heat)| harm(Suffers::Pin(*pin), Hurt::Glows, *heat));
        parts.chain(wires).chain(pins).collect()
    }

    /// The parts that take no more, and are not burnt yet: for who lets parts
    /// burn to open them, with [`Built::burn`].
    pub fn lost(&self) -> impl Iterator<Item = usize> {
        let burnt = |part: &usize| self.burnt.get(*part) == Some(&true);
        (0..self.parts.len()).filter(move |part| self.is_lost(*part) && !burnt(part))
    }

    /// Another part was put in the place of one that burned: it is cold.
    pub fn replaced(&mut self, part: usize) {
        if let Some(heat) = self.parts.get_mut(part) {
            *heat = 0.0;
        }
        if let Some(burnt) = self.burnt.get_mut(part) {
            *burnt = false;
        }
    }

    /// Whether a part took all it could: the real one no longer works.
    pub fn is_lost(&self, part: usize) -> bool {
        self.parts.get(part).is_some_and(|heat| *heat >= 1.0)
    }
}

/// The wires from 5 V to a part and from it to ground, whichever way around it
/// is.
fn around(project: &Project, part: usize) -> Vec<usize> {
    let Some(part) = project.parts.get(part) else {
        return Vec::new();
    };
    let (Some(first), Some(last)) = (part.legs.first(), part.legs.last()) else {
        return Vec::new();
    };
    let ways = [(*first, *last), (*last, *first)].into_iter();
    let mut ways = ways.filter_map(|(plus, minus)| {
        let mut wires = joining(project, Terminal::Five, plus)?;
        wires.extend(joining(project, minus, Terminal::Ground)?);
        Some(wires)
    });
    ways.next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Span;

    use super::*;

    #[test]
    fn what_goes_on_and_off_warms_by_its_average() {
        let kind = Kind::Resistor { ohms: 50.0 };
        // 100 mA, for so many of eight milliseconds: half a watt while on.
        let pulsed = |on: u32| Tally {
            span: Span::from_ms(8),
            on: Span::from_ms(on.into()),
            over: Span::from_ms(on.into()),
            most: 0.1,
            sum: 0.1 * f64::from(on) / 1e3,
            ..Tally::default()
        };
        assert!((excess(kind, &pulsed(8)) - 1.0).abs() < 1e-9);
        assert!(excess(kind, &pulsed(3)).abs() < 1e-9);
        // An LED does not stand as much, not even for a while.
        let red = Kind::Led {
            color: crate::LedColor::Red,
        };
        assert!(excess(red, &pulsed(1)) > 1.0);
        assert!(excess(red, &Tally::default()).abs() < 1e-9);
        assert!(excess(Kind::Motor, &pulsed(8)).abs() < 1e-9);
    }

    #[test]
    fn a_heat_stays_between_none_and_all() {
        assert!((after(0.9, 1.0, 5.0) - 1.0).abs() < 1e-9);
        assert!(after(0.1, 0.0, 5.0).abs() < 1e-9);
    }
}
