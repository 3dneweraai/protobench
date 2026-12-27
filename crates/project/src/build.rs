use std::{collections::HashMap, fmt};

use protobench_contracts::{Ampere, DiodeModel, Element, Hertz, NodeId, Ohm, PinId, Volt};
use protobench_core::{Bench, BenchError, EngineId, NetId, PartId};
use protobench_engine_avr::{Atmega328p, FlashError, pb, pc, pd};
use protobench_parts::Load;

use crate::{Kind, LedColor, Project, Terminal};

/// The board's crystal.
const CLOCK: u64 = 16_000_000;
const SUPPLY: Volt = Volt(5.0);
/// From the regulator or the ground plane to a header.
const RAIL: Ohm = Ohm(0.05);
/// A button's contact, closed and open.
const CLOSED: Ohm = Ohm(0.1);
const OPEN: Ohm = Ohm(1e10);
/// The board's own LED, on pin 13, and its resistor.
const BOARD_LED: LedColor = LedColor::Yellow;
const BOARD_LED_RESISTOR: Ohm = Ohm(1_000.0);

/// A project ready to run.
#[derive(Debug)]
pub struct Built {
    /// The bench.
    pub bench: Bench,
    /// The board's microcontroller.
    pub chip: EngineId,
    /// Each part of the project, in its order.
    pub parts: Vec<PartId>,
    /// The LED soldered to the board.
    pub board_led: PartId,
    nets: HashMap<Terminal, NetId>,
}

impl Built {
    /// The net a terminal is on. `None` when nothing is plugged in there.
    pub fn net(&self, terminal: Terminal) -> Option<NetId> {
        self.nets.get(&strip(terminal)).copied()
    }

    /// Presses or lets go of a button.
    pub fn press(&mut self, button: PartId, pressed: bool) -> Result<(), BenchError> {
        let to = if pressed { CLOSED } else { OPEN };
        self.bench.set_resistance(button, to)
    }

    /// Sets a switch or a light sensor as it is now, with everything running.
    pub fn set(&mut self, part: PartId, kind: Kind) -> Result<(), BenchError> {
        match set_to(kind) {
            Some(resistance) => self.bench.set_resistance(part, resistance),
            None => Ok(()),
        }
    }
}

/// A project that does not make a circuit.
#[derive(Debug)]
pub enum Problem {
    /// The program is too large for the chip.
    Flash(FlashError),
    /// The value of a part makes no sense.
    Value(String),
    /// The bench refused it.
    Bench(BenchError),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Flash(error) => write!(f, "{error}"),
            Self::Value(part) => write!(f, "{part} has an impossible value"),
            Self::Bench(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Problem {}

impl From<BenchError> for Problem {
    fn from(error: BenchError) -> Self {
        Self::Bench(error)
    }
}

/// The holes a breadboard joins inside, by the first of them: five in a column
/// on each side of the gap, and each rail from end to end.
pub(crate) fn strip(terminal: Terminal) -> Terminal {
    match terminal {
        Terminal::Hole { row, column } => Terminal::Hole {
            row: row / 5 * 5,
            column,
        },
        Terminal::Rail { top, plus, .. } => Terminal::Rail {
            top,
            plus,
            column: 1,
        },
        other => other,
    }
}

/// The chip's pin behind a pin of the board.
fn chip_pin(terminal: Terminal) -> Option<PinId> {
    match terminal {
        Terminal::Digital(n @ 0..8) => Some(pd(u16::from(n))),
        Terminal::Digital(n) => Some(pb(u16::from(n) - 8)),
        Terminal::Analog(n) => Some(pc(u16::from(n))),
        _ => None,
    }
}

/// A buzzer with its own oscillator takes about 25 mA at 5 V.
const BUZZER: Ohm = Ohm(200.0);
/// A 1N4148.
const SMALL_SIGNAL: DiodeModel = DiodeModel {
    saturation: Ampere(2.5e-9),
    emission: 1.75,
    series: Ohm(0.6),
};

/// The resistance of a part a person sets by hand.
fn set_to(kind: Kind) -> Option<Ohm> {
    match kind {
        Kind::Switch { closed } => Some(if closed { CLOSED } else { OPEN }),
        // 100 kΩ in the dark, 1 kΩ in the sun.
        Kind::LightSensor { light } => (0.0..=1.0)
            .contains(&light)
            .then(|| Ohm(1e5 * 10_f64.powf(-2.0 * light))),
        _ => None,
    }
}

const EMISSION: f64 = 2.0;
/// The current LEDs are rated at, in amperes.
const TEST: f64 = 0.020;

/// Typical LEDs of each color, fitted to their voltage at 20 mA.
fn led(color: LedColor) -> DiodeModel {
    let (volts, series) = match color {
        LedColor::Red => (1.8, 5.0),
        LedColor::Yellow => (2.0, 5.0),
        LedColor::Green => (2.1, 6.0),
        LedColor::Blue | LedColor::White => (3.0, 8.0),
    };
    let junction = volts - TEST * series;
    DiodeModel {
        saturation: Ampere(TEST * (-junction / (EMISSION * 0.025_852)).exp()),
        emission: EMISSION,
        series: Ohm(series),
    }
}

/// Nets being joined as wires are read.
#[derive(Default)]
struct Joined {
    index: HashMap<Terminal, usize>,
    parent: Vec<usize>,
}

impl Joined {
    fn of(&mut self, terminal: Terminal) -> usize {
        let next = self.parent.len();
        let mut at = *self.index.entry(strip(terminal)).or_insert(next);
        if at == next {
            self.parent.push(next);
        }
        while self.parent[at] != at {
            at = self.parent[at];
        }
        at
    }
}

/// Builds the bench of a project, with `program` in the chip's flash.
pub fn build(project: &Project, program: &[u16]) -> Result<Built, Problem> {
    let mut joined = Joined::default();
    for terminal in [Terminal::Ground, Terminal::Five, Terminal::Digital(13)] {
        joined.of(terminal);
    }
    for wire in &project.wires {
        let (a, b) = (joined.of(wire.from), joined.of(wire.to));
        joined.parent[a] = b;
    }
    for leg in project.parts.iter().flat_map(|p| p.legs) {
        joined.of(leg);
    }

    let mut bench = Bench::new();
    let mut made: HashMap<usize, NetId> = HashMap::new();
    let mut nets: HashMap<Terminal, NetId> = HashMap::new();
    // In order of name, so the same project always makes the same bench.
    let mut terminals: Vec<_> = joined.index.keys().copied().collect();
    terminals.sort_unstable();
    for &terminal in &terminals {
        let root = joined.of(terminal);
        let net = *made
            .entry(root)
            .or_insert_with(|| bench.net(terminal.to_string()));
        nets.insert(terminal, net);
    }
    let on = |terminal: Terminal| nets[&strip(terminal)];

    // 16 MHz is not zero.
    let clock = Hertz(std::num::NonZeroU64::new(CLOCK).unwrap_or(std::num::NonZeroU64::MIN));
    let chip = bench.add(Atmega328p::new(program, clock, SUPPLY).map_err(Problem::Flash)?);
    for (terminal, volts) in [(Terminal::Ground, Volt(0.0)), (Terminal::Five, SUPPLY)] {
        let rail = bench.add(Load::new(volts, RAIL));
        bench.connect(on(terminal), rail, Load::PIN)?;
    }
    for &terminal in &terminals {
        if let Some(pin) = chip_pin(terminal) {
            bench.connect(nets[&terminal], chip, pin)?;
        }
    }

    let resistor = |ohms| Element::Resistor {
        a: NodeId(0),
        b: NodeId(0),
        resistance: ohms,
    };
    let diode = |color| Element::Diode {
        anode: NodeId(0),
        cathode: NodeId(0),
        model: led(color),
    };
    let between = bench.net("board LED");
    bench.part(
        resistor(BOARD_LED_RESISTOR),
        on(Terminal::Digital(13)),
        between,
    )?;
    let board_led = bench.part(diode(BOARD_LED), between, on(Terminal::Ground))?;

    let mut parts = Vec::new();
    for part in &project.parts {
        let element = match part.kind {
            Kind::Resistor { ohms } if ohms.is_finite() && ohms > 0.0 => resistor(Ohm(ohms)),
            Kind::Resistor { .. } => return Err(Problem::Value(part.id.clone())),
            Kind::Led { color } => diode(color),
            Kind::Diode => Element::Diode {
                anode: NodeId(0),
                cathode: NodeId(0),
                model: SMALL_SIGNAL,
            },
            Kind::Button => resistor(OPEN),
            Kind::Buzzer => resistor(BUZZER),
            Kind::Switch { .. } | Kind::LightSensor { .. } => {
                resistor(set_to(part.kind).ok_or_else(|| Problem::Value(part.id.clone()))?)
            }
        };
        let [from, to] = part.legs;
        parts.push(bench.part(element, on(from), on(to))?);
    }
    Ok(Built {
        bench,
        chip,
        parts,
        board_led,
        nets,
    })
}
