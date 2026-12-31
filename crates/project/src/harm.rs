//! What too much current does to things as they run: how hot each of them got.
//! It is only told, for the bench to show: nothing here changes the circuit.

use protobench_contracts::{State, Unfit};
use protobench_core::Tally;

use crate::{
    Built, Did, Kind, Project, Reversed, Terminal,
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

/// How hot each thing on the bench is. It is of the bench, and goes back in
/// time with it.
#[derive(Debug, Default)]
pub(crate) struct Harms {
    parts: Vec<f64>,
    pins: Vec<f64>,
    wires: Vec<f64>,
    /// The most each part took since it began to warm: amperes, or the volts
    /// of a capacitor the wrong way around.
    took: Vec<f64>,
    /// What each of the pins is.
    names: Vec<Terminal>,
    /// The wires between 5 V and ground.
    shorting: Vec<usize>,
    /// Those that take what goes through each part, when it shorts the supply.
    through: Vec<Vec<usize>>,
}

impl State for Harms {
    fn save(&self, to: &mut Vec<u8>) {
        let Self {
            parts,
            pins,
            wires,
            took,
            // Of the project, which stays as it is while there is a bench.
            names: _,
            shorting: _,
            through: _,
        } = self;
        for heats in [parts, pins, wires, took] {
            State::save(&heats[..], to);
        }
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        let Self {
            parts,
            pins,
            wires,
            took,
            ..
        } = self;
        for heats in [parts, pins, wires, took] {
            State::restore(&mut heats[..], from)?;
        }
        Ok(())
    }
}

/// What too much does to a part, if anything does.
fn hurts(kind: Kind) -> Option<Hurt> {
    Some(match kind {
        kind if kind.package().reversed == Some(Reversed::Bursts) => Hurt::Swells,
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
    if kind.package().limits.by_heat {
        return (squared(steady(way) / limit) - 1.0).max(0.0);
    }
    // For as much of the time as it is over.
    let share = way.over.as_secs_f64() / span;
    if share > RUSH {
        (squared(way.most / limit) - 1.0).max(0.0) * share
    } else {
        0.0
    }
}

/// What a part took that way, to tell against what it stands.
fn takes(kind: Kind, way: &Tally) -> f64 {
    if kind.package().limits.by_heat {
        steady(way)
    } else {
        way.most
    }
}

fn squared(value: f64) -> f64 {
    value * value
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
    /// All of it cold.
    pub(crate) fn new(project: &Project, pins: impl Iterator<Item = Terminal>) -> Self {
        let names: Vec<_> = pins.collect();
        // What has a limit of its own is lost before its wires are.
        let through = project.parts.iter().enumerate().map(|(n, part)| {
            if part.kind.limit().is_none() {
                around(project, n)
            } else {
                Vec::new()
            }
        });
        Self {
            parts: vec![0.0; project.parts.len()],
            pins: vec![0.0; names.len()],
            wires: vec![0.0; project.wires.len()],
            took: vec![0.0; project.parts.len()],
            names,
            shorting: shorting(project),
            through: through.collect(),
        }
    }

    /// Another part was put in the place of one that burned: it is cold.
    pub(crate) fn replaced(&mut self, part: usize) {
        if let Some(heat) = self.parts.get_mut(part) {
            *heat = 0.0;
        }
        self.burned(part, 0.0);
    }

    /// A part burned, by this much.
    pub(crate) fn burned(&mut self, part: usize, by: f64) {
        if let Some(took) = self.took.get_mut(part) {
            *took = by;
        }
    }

    /// The most a part took since it began to warm.
    pub(crate) fn took(&self, part: usize) -> f64 {
        self.took.get(part).copied().unwrap_or_default()
    }

    /// Takes note of a step that went by. `volts` is what is across each part
    /// now.
    fn note(
        &mut self,
        kind: impl Fn(usize) -> Option<Kind>,
        volts: impl Fn(usize) -> f64,
        did: &Did,
    ) {
        let spans = did.parts.iter().map(|part| part.all.span);
        let span = spans.fold(did.led.span, Ord::max);
        let seconds = span.as_secs_f64();
        let mut shorts = None;
        let parts = self.parts.iter_mut().zip(&mut self.took);
        for (n, ((heat, took), did)) in parts.zip(&did.parts).enumerate() {
            let Some(kind) = kind(n) else {
                continue;
            };
            let (rate, most) = if kind.package().reversed == Some(Reversed::Bursts) {
                let back = -volts(n);
                (f64::from(u8::from(back > REVERSED)) / SWELLS, back)
            } else {
                let excess = did.ways.iter().map(|way| excess(kind, way));
                let most = did.ways.iter().map(|way| takes(kind, way));
                let rate = (excess.fold(0.0, f64::max) * WARMS).min(FASTEST);
                (rate, most.fold(0.0, f64::max))
            };
            if rate > 0.0 {
                *took = if *heat > 0.0 { took.max(most) } else { most };
            }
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
        for (heat, did) in self.pins.iter_mut().zip(&did.pins) {
            let over = did.current.over.as_secs_f64();
            let is_over = over > did.current.span.as_secs_f64() * RUSH;
            *heat = after(*heat, f64::from(u8::from(is_over)) / GLOWS, seconds);
        }
        // Those that short the supply, by themselves or through a part.
        let through = shorts.and_then(|part| self.through.get(part));
        for (n, heat) in self.wires.iter_mut().enumerate() {
            let is_hot = self.shorting.contains(&n) || through.is_some_and(|all| all.contains(&n));
            *heat = after(*heat, f64::from(u8::from(is_hot)) / GLOWS, seconds);
        }
    }
}

impl Built {
    /// Warms what took too much in a step, and cools the rest.
    pub(crate) fn warm(&mut self, did: &Did) {
        let mut harms = std::mem::take(&mut self.harms);
        harms.note(|part| self.kind(part), |part| self.voltage(part), did);
        self.harms = harms;
    }

    /// What is hot now, or burnt. Nothing, on a bench where all is well. It is
    /// as of the last step that was counted: see [`Built::did`].
    pub fn harms(&self) -> Vec<Harm> {
        let harm = |what, hurt, heat: f64, is_burnt| {
            (heat > 0.0 || is_burnt).then_some(Harm {
                what,
                hurt,
                heat,
                is_burnt,
            })
        };
        let parts = self.harms.parts.iter().enumerate();
        let parts = parts.filter_map(|(n, heat)| {
            let hurt = hurts(self.kind(n)?)?;
            harm(Suffers::Part(n), hurt, *heat, self.is_burnt(n))
        });
        let wires = self.harms.wires.iter().enumerate();
        let wires = wires.filter_map(|(n, heat)| harm(Suffers::Wire(n), Hurt::Glows, *heat, false));
        let pins = self.harms.names.iter().zip(&self.harms.pins);
        let pins =
            pins.filter_map(|(pin, heat)| harm(Suffers::Pin(*pin), Hurt::Glows, *heat, false));
        parts.chain(wires).chain(pins).collect()
    }

    /// The parts that take no more, and are not burnt yet: for who lets parts
    /// burn to open them, with [`Built::burn`].
    pub fn lost(&self) -> Vec<usize> {
        let parts = 0..self.harms.parts.len();
        let lost = parts.filter(|part| self.is_lost(*part) && !self.is_burnt(*part));
        lost.collect()
    }

    /// Whether a part took all it could: the real one no longer works.
    pub fn is_lost(&self, part: usize) -> bool {
        self.harms.parts.get(part).is_some_and(|heat| *heat >= 1.0)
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
        let kind = Kind::ours("resistor").with("ohms", 50.0);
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
        let red = Kind::ours("led").with_chosen("color", "red");
        assert!(excess(red, &pulsed(1)) > 1.0);
        assert!(excess(red, &Tally::default()).abs() < 1e-9);
        assert!(excess(Kind::ours("motor"), &pulsed(8)).abs() < 1e-9);
    }

    #[test]
    fn a_heat_stays_between_none_and_all() {
        assert!((after(0.9, 1.0, 5.0) - 1.0).abs() < 1e-9);
        assert!(after(0.1, 0.0, 5.0).abs() < 1e-9);
    }
}
