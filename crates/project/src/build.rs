mod rewind;
mod tape;

pub(crate) use tape::Acts;
pub use tape::{Act, Found, Look, Past, Search, Sought};

use std::{collections::HashMap, fmt};

use protobench_contracts::{
    Ampere, DiodeModel, Element, Engine, EngineError, Farad, FieldModel, Henry, NodeId, Ohm, PinId,
    PinUse, Side, Span, Steering, Time, TransistorModel, Volt,
};
use protobench_core::{Bench, BenchError, EngineId, NetId, PartId, ProbeId};
use protobench_engine_avr::{AnyAvr, FlashError};
use protobench_engine_esp::ChipError;
use protobench_library::{Branch, Element as Is, How, OPEN, Reach};
use protobench_parts::{
    Asked, Hours, Keys, Knob, Line, Load, Panel, Pixels, Screen, Steps, Tone, UsbSerial, Works,
};

pub use protobench_parts::Moves;

use crate::{
    Board, Chip, Kind, LedColor, Part, Project, Terminal, chip, findings::given, harm::Harms,
    heed::Heeds, marks,
};

/// A project ready to run.
#[derive(Debug)]
pub struct Built {
    /// The bench.
    pub bench: Bench,
    /// The board on it.
    pub board: Board,
    /// The board's microcontroller.
    pub chip: EngineId,
    /// The LED soldered to the board.
    pub board_led: PartId,
    /// The board's serial port, as the computer at the other end of its USB
    /// cable has it: what the program prints, and a way to type to it.
    pub serial: Line,
    /// Each part of the project, in its order.
    parts: Vec<Made>,
    /// What a part takes from here on, while it is asked: kept so as not to
    /// make a list for each part each time.
    now: Vec<(usize, f64)>,
    nets: HashMap<Terminal, NetId>,
    /// The pins of the chip something is plugged into.
    pins: Vec<(Terminal, PinId)>,
    /// The watches on all of it.
    pub(crate) heeds: Heeds,
    /// How hot all of it is.
    pub(crate) harms: Harms,
    /// What feeds the 5 V of the board.
    supply: EngineId,
    /// What it remembers of its run, when it was asked to.
    tape: Option<Box<tape::Tape>>,
    /// All that was done to it since the power came, when it was asked to.
    log: Option<Box<tape::Log>>,
    /// What is inside each generator of the project, in its order.
    pub(crate) generators: Vec<EngineId>,
}

/// A part on the bench.
#[derive(Debug)]
struct Made {
    kind: Kind,
    /// Each of its branches. A transistor is one, and its second branch is the
    /// current into its base.
    branches: Vec<PartId>,
    /// The same by the place of each in its folder, and then what is inside it
    /// and no leg reaches.
    ways: Vec<Option<PartId>>,
    /// Its code, where it has any.
    works: Option<Box<dyn Works>>,
    /// The keys of a keypad that are held.
    keys: Option<Keys>,
    /// Whether a button is held.
    is_held: bool,
    /// Whether it burned, and lets nothing through.
    is_burnt: bool,
    /// What each of its legs is on.
    legs: Vec<NetId>,
    /// What drives its legs, if anything does.
    engine: Option<EngineId>,
}

/// The pin that is a leg of a part, of what drives its legs: the same number.
pub(crate) fn pin_of(leg: usize) -> PinId {
    PinId(u16::try_from(leg).unwrap_or(u16::MAX))
}

/// Why the code of a part goes no further.
fn broken(kind: Kind, error: EngineError) -> BenchError {
    let package = kind.package();
    let told = package.code.as_ref().and_then(|code| code.told_as.clone());
    BenchError::Engine {
        engine: told.unwrap_or_else(|| package.id.clone()),
        error,
    }
}

/// What a contact of a part is, held closed or let open.
fn contact(kind: Kind, branch: usize, is_closed: bool) -> Ohm {
    let way = kind.package().branches.get(branch);
    match way.map(|way| &way.is) {
        Some(Is::Ohms(ohms)) if is_closed => Ohm(ohms.with(&kind.settings())),
        _ => Ohm(OPEN),
    }
}

/// How often what moves is looked at.
const TICK: Span = Span::from_ms(1);

impl Built {
    /// The net a terminal is on. `None` when nothing is plugged in there.
    pub fn net(&self, terminal: Terminal) -> Option<NetId> {
        self.nets.get(&strip(terminal)).copied()
    }

    /// Watches a terminal from now on, for [`Bench::seen`] to tell what its
    /// voltage did. A pin of the chip can be watched with nothing plugged into
    /// it; `None` for a hole nothing is plugged in.
    pub fn watch(&mut self, terminal: Terminal) -> Option<ProbeId> {
        if let Some(net) = self.net(terminal) {
            return self.bench.watch_net(net).ok();
        }
        let pin = self.board.chip_pin(terminal)?;
        self.bench.watch_pin(self.chip, pin).ok()
    }

    /// What the 5 V of the board gives now to all that is joined to it, in
    /// amperes.
    pub(crate) fn supplied(&self) -> f64 {
        let given = self.bench.current(self.supply, Load::PIN);
        given.map_or(0.0, |i| i.0)
    }

    /// What a pin of the board gives now, in amperes: less than zero when it
    /// takes it in.
    pub(crate) fn given_by(&self, pin: Terminal) -> f64 {
        let pin = self.board.chip_pin(pin);
        let given = pin.and_then(|pin| self.bench.current(self.chip, pin));
        given.map_or(0.0, |i| i.0)
    }

    /// What the program does with a pin of the chip, since power came on.
    pub(crate) fn pin_use(&self, pin: PinId) -> PinUse {
        self.board.chip().pin_use(&self.bench, self.chip, pin)
    }

    /// The board's microcontroller, to look inside it: `None` of one that is
    /// no AVR, which nobody looks inside yet.
    pub fn avr(&self) -> Option<&AnyAvr> {
        self.bench.engine(self.chip)
    }

    /// The same, to tell it where to stop.
    pub fn avr_mut(&mut self) -> Option<&mut AnyAvr> {
        self.bench.engine_mut(self.chip)
    }

    /// Runs until the chip has done one instruction, or gone into the
    /// interrupt that comes before it. One that sleeps is waited for, until
    /// it wakes or `most` is over. A stop where it is now is passed.
    pub fn step(&mut self, most: Span) -> Result<(), BenchError> {
        let cycles = |built: &Self| built.avr().map(AnyAvr::cycles);
        if let Some(chip) = self.avr_mut() {
            chip.pass_stop();
        }
        let (before, until) = (cycles(self), self.bench.now() + most);
        while cycles(self) == before && self.bench.now() < until {
            // A timer may move a pin before the instruction is over.
            let next = self.avr().and_then(Engine::next_event);
            let next = next.map_or(until, |at| at.min(until));
            if next > self.bench.now() {
                self.run_until(next)?;
            } else {
                self.run_until(self.bench.now())?;
            }
        }
        Ok(())
    }

    /// Runs until `deadline`, or until the chip stops. Answers too whether the
    /// last it did was at the very instant it was at already.
    fn advance(&mut self, deadline: Time) -> (bool, Result<(), BenchError>) {
        if !self.board.is_usb_inside() {
            return self.go(deadline);
        }
        // What is typed is there at the instant it is, and this is called at
        // each: what is done to a bench is done between two runs.
        chip::carry(&mut self.bench, self.chip, &self.serial);
        let gone = self.go(deadline);
        chip::carry(&mut self.bench, self.chip, &self.serial);
        gone
    }

    /// The same, but for what goes by a cable to the chip itself.
    fn go(&mut self, deadline: Time) -> (bool, Result<(), BenchError>) {
        let moves = |made: &Made| made.works.as_ref().is_some_and(|works| works.is_restless());
        // At the instant it is at already nothing moves, and what there is to
        // do there is done all the same.
        if deadline <= self.bench.now() || !self.parts.iter().any(moves) {
            let from = self.bench.now();
            let ran = self.bench.run_until(deadline);
            return (self.bench.now() == from, ran);
        }
        while self.bench.now() < deadline {
            let from = self.bench.now();
            let to = (from + TICK).min(deadline);
            let ran = self.bench.run_until(to);
            if !matches!(ran, Ok(()) | Err(BenchError::Paused)) {
                return (false, ran);
            }
            // What moves went on for as long as there was.
            let to = self.bench.now();
            if to == from {
                return (true, ran);
            }
            let mut parts = 0..self.parts.len();
            let ticked = parts.try_for_each(|part| self.tick(part, to - from));
            if ticked.is_err() || ran.is_err() {
                return (false, ticked.and(ran));
            }
        }
        (false, Ok(()))
    }

    fn tick(&mut self, part: usize, span: Span) -> Result<(), BenchError> {
        let volts = self.voltage(part);
        let made = &mut self.parts[part];
        let Some(works) = made.works.as_mut().filter(|works| works.is_restless()) else {
            return Ok(());
        };
        self.now.clear();
        let passed = works.pass(span, volts, &mut self.now);
        passed.map_err(|error| broken(made.kind, error))?;
        for (branch, ohms) in &self.now {
            if let Some(branch) = made.branches.get(*branch) {
                self.bench.set_resistance(*branch, Ohm(*ohms))?;
            }
        }
        Ok(())
    }

    /// The current of each way through a part now, in the order of
    /// [`Kind::branches`].
    pub fn currents(&self, part: usize) -> Vec<f64> {
        let Some(made) = self.parts.get(part) else {
            return Vec::new();
        };
        let amps = |id| self.bench.part_current(id).map_or(0.0, |i| i.0);
        let given = |leg| {
            let current = self.bench.current(made.engine?, pin_of(leg));
            Some(current.map_or(0.0, |i| i.0))
        };
        let package = made.kind.package();
        let mut on_bench = made.branches.iter();
        let mut last = None;
        let ways = package.branches.iter().zip(&package.ends);
        let all = ways.filter_map(|(branch, &(from, to))| match branch.is {
            Is::Base => {
                let base = last.and_then(|id| self.bench.base_current(id));
                Some(base.map_or(0.0, |i| i.0))
            }
            // What it gives comes in by its supply; what it takes leaves by
            // its ground.
            Is::Pushes if package.legs[to].pushes => given(to).map(|i| i.max(0.0)),
            Is::Pushes => given(from).map(|i| (-i).max(0.0)),
            _ => {
                last = on_bench.next().copied();
                last.map(amps)
            }
        });
        all.collect()
    }

    /// The current of a part now: that of its first branch, or of all its
    /// lights, or all a chip takes in.
    pub fn current(&self, part: usize) -> f64 {
        let all = self.currents(part);
        let count = self.parts.get(part).map_or(1, |made| made.kind.taking());
        all.iter().take(count).sum()
    }

    /// The most current any branch with a limit takes now.
    pub fn worst(&self, part: usize) -> f64 {
        let Some(made) = self.parts.get(part) else {
            return 0.0;
        };
        let all = self.currents(part);
        let package = made.kind.package();
        // Any of its outputs, where it has them.
        let is_output = |way: &Branch| way.is == Is::Pushes || way.is.is_steered();
        let count = if package.branches.iter().any(is_output) {
            all.len()
        } else {
            package.lights.max(1)
        };
        all.iter()
            .take(count)
            .fold(0.0, |most, i| most.max(i.abs()))
    }

    /// What a part turned into heat since the start, in joules: all that was
    /// taken in by what is between its legs, and by what is inside it.
    pub(crate) fn heat(&self, part: usize) -> f64 {
        let ways = self.parts.get(part).into_iter().flat_map(|made| &made.ways);
        let taken = ways.flatten().filter_map(|way| self.bench.usage(*way));
        taken.map(|usage| usage.energy.0).sum()
    }

    /// The voltage across a part now: across its first branch.
    pub fn voltage(&self, part: usize) -> f64 {
        let first = self
            .parts
            .get(part)
            .and_then(|made| made.branches.first().copied());
        let volts = first.and_then(|first| self.bench.part_voltage(first));
        volts.map_or(0.0, |v| v.0)
    }

    /// The charge that went through each branch of a part since the start: over a
    /// stretch of time it gives the average current, with every pulse in it,
    /// however short.
    ///
    /// `None` for the base of a transistor, which nobody counts: take its
    /// current now.
    pub fn branch_charges(&self, part: usize) -> Vec<Option<f64>> {
        let Some(made) = self.parts.get(part) else {
            return Vec::new();
        };
        let charge = |id: &PartId| self.bench.usage(*id).map(|u| u.charge.0);
        let mut all: Vec<_> = made.branches.iter().map(charge).collect();
        all.resize(made.kind.branches().len(), None);
        all
    }

    /// The voltage across a part, added up since the start, in volts times
    /// seconds: over a stretch of time it gives the average of what
    /// [`Built::voltage`] tells of an instant.
    pub fn volt_seconds(&self, part: usize) -> f64 {
        let first = self
            .parts
            .get(part)
            .and_then(|made| made.branches.first().copied());
        let usage = first.and_then(|first| self.bench.usage(first));
        usage.map_or(0.0, |usage| usage.volt_seconds)
    }

    /// The charge that went through each light of a part since the start.
    pub fn charges(&self, part: usize) -> Vec<f64> {
        let Some(made) = self.parts.get(part) else {
            return Vec::new();
        };
        let lights = made.kind.package().shining.clone();
        let lights = made.branches.get(lights).unwrap_or_default().iter();
        let charge = |id: &PartId| self.bench.usage(*id).map_or(0.0, |u| u.charge.0);
        lights.map(charge).collect()
    }

    /// How many parts there are.
    pub(crate) fn part_count(&self) -> usize {
        self.parts.len()
    }

    /// How many legs a part has.
    pub(crate) fn leg_count(&self, part: usize) -> usize {
        self.parts.get(part).map_or(0, |made| made.legs.len())
    }

    /// The voltage of a leg of a part now. `None` while nothing holds it.
    pub(crate) fn leg_voltage(&self, part: usize, leg: usize) -> Option<f64> {
        let net = self.parts.get(part)?.legs.get(leg)?;
        self.bench.voltage(*net).map(|volts| volts.0)
    }

    /// What goes into the base of a transistor now, in amperes.
    pub(crate) fn base(&self, part: usize) -> f64 {
        let made = self.parts.get(part);
        let is_base = |way: &Branch| way.is == Is::Base;
        let made = made.filter(|made| made.kind.package().branches.iter().any(is_base));
        let base = made.and_then(|made| self.bench.base_current(*made.branches.first()?));
        base.map_or(0.0, |i| i.0)
    }

    /// Whether a part is closed now: a button or a key held, a switch left so,
    /// a relay pulled, or a motion sensor that sees something.
    pub(crate) fn is_closed(&self, part: usize) -> bool {
        let Some(made) = self.parts.get(part) else {
            return false;
        };
        let package = made.kind.package();
        if package.waits() {
            let told = package.outputs.first();
            return told.is_some_and(|leg| self.leg_voltage(part, *leg).is_some_and(|v| v > 2.5));
        }
        if package.is_moved(0) && package.is_contact() {
            return package.branches[0].closed.holds(&made.kind.settings());
        }
        let has_key = made.keys.is_some_and(|keys| keys.held().next().is_some());
        self.moves(part).is_pulled || has_key || made.is_held
    }

    /// Whether a button, or the one of an encoder, is held down.
    pub fn is_held(&self, part: usize) -> bool {
        self.parts.get(part).is_some_and(|made| made.is_held)
    }

    /// What moves in a part.
    pub fn moves(&self, part: usize) -> Moves {
        self.works(part).map_or_else(Moves::default, Works::moves)
    }

    /// The code of a part.
    fn works(&self, part: usize) -> Option<&dyn Works> {
        self.parts.get(part)?.works.as_deref()
    }

    /// The glass of a display: what it shows now.
    pub fn screen(&self, part: usize) -> Option<&Screen> {
        self.works(part)?.screen()
    }

    /// What went on on the wire of a sensor that is asked: how often it
    /// answered, and how often it could not.
    pub fn asked(&self, part: usize) -> Option<&Asked> {
        self.works(part)?.asked()
    }

    /// How the steps of a motor go, where it goes by steps.
    pub fn steps(&self, part: usize) -> Option<Steps> {
        self.works(part)?.steps()
    }

    /// The clock in a part, where it keeps the time.
    pub fn clock(&self, part: usize) -> Option<&Hours> {
        self.works(part)?.clock()
    }

    /// The keys of a keypad that are held down.
    pub fn keys(&self, part: usize) -> Option<Keys> {
        self.parts.get(part)?.keys
    }

    fn push_key(&mut self, part: usize, key: usize, pressed: bool) -> Result<(), BenchError> {
        let made = self.parts.get_mut(part).ok_or(BenchError::UnknownPin)?;
        let (Some(keys), Some(branch)) = (&mut made.keys, made.branches.get(key).copied()) else {
            return Err(BenchError::UnknownPin);
        };
        if !keys.press(key, pressed) {
            return Ok(());
        }
        let to = contact(made.kind, key, pressed);
        self.bench.set_resistance(branch, to)
    }

    /// The knob of an encoder: where it is, and whether it is turning.
    pub fn knob(&self, part: usize) -> Option<Knob> {
        self.works(part)?.knob()
    }

    /// The glass of a display of dots that shine: what it shows now.
    pub fn panel(&self, part: usize) -> Option<&Panel> {
        self.works(part)?.panel()
    }

    /// The lights of a strip: what each shows now.
    pub fn pixels(&self, part: usize) -> Option<&Pixels> {
        self.works(part)?.pixels()
    }

    /// What is read on the digits of a part, by the lights its code shows.
    pub fn written(&self, part: usize) -> Option<String> {
        let digits = &self.parts.get(part)?.kind.package().digits;
        let colors = self.pixels(part).filter(|_| !digits.is_empty())?.colors();
        let is_lit = |light: usize| colors.get(light).is_some_and(|color| *color != [0; 3]);
        Some(marks::text(digits, is_lit))
    }

    /// The note a passive buzzer is given: how the voltage across it goes up
    /// and down.
    pub fn tone(&self, part: usize) -> Option<&Tone> {
        self.works(part)?.tone()
    }

    /// The pin of the chip that gives or takes the most current now.
    pub fn busiest_pin(&self) -> Option<(Terminal, f64)> {
        let pins = self.pins.iter().map(|&(terminal, pin)| {
            let current = self.bench.current(self.chip, pin);
            (terminal, current.map_or(0.0, |i| i.0.abs()))
        });
        pins.max_by(|a, b| a.1.total_cmp(&b.1))
    }

    fn push(&mut self, button: usize, pressed: bool) -> Result<(), BenchError> {
        let button = self.parts.get_mut(button).ok_or(BenchError::UnknownPin)?;
        let branch = button.kind.package().presses.unwrap_or(0);
        let to = contact(button.kind, branch, pressed);
        let branch = button.branches.get(branch).copied();
        let branch = branch.ok_or(BenchError::UnknownPin)?;
        button.is_held = pressed;
        self.bench.set_resistance(branch, to)
    }

    /// Lets nothing through a part any more, or puts another in its place.
    /// Whether nothing goes through it is the answer.
    fn open(&mut self, part: usize, is_open: bool) -> Result<bool, BenchError> {
        let made = self.parts.get_mut(part).ok_or(BenchError::UnknownPin)?;
        if made.engine.is_some() {
            return Ok(false);
        }
        made.is_burnt = is_open;
        for branch in made.ways.clone().into_iter().flatten() {
            self.bench.set_open(branch, is_open)?;
        }
        Ok(is_open)
    }

    /// Burns a part, for having taken this much. Whether it burned is the
    /// answer.
    fn char(&mut self, part: usize, by: f64) -> Result<bool, BenchError> {
        let burned = self.open(part, true)?;
        if burned {
            self.harms.burned(part, by);
        }
        Ok(burned)
    }

    fn mend(&mut self, part: usize) -> Result<(), BenchError> {
        self.harms.replaced(part);
        self.open(part, false).map(drop)
    }

    /// Whether a part burned, and no other was put in its place.
    pub fn is_burnt(&self, part: usize) -> bool {
        self.parts.get(part).is_some_and(|made| made.is_burnt)
    }

    /// How many parts there are.
    pub(crate) fn count_parts(&self) -> usize {
        self.parts.len()
    }

    /// What burned a part, when it did: the most it took, in amperes, or the
    /// volts an electrolytic capacitor was held at the wrong way around. 0 when
    /// it burned with nothing seen to go through it.
    pub fn burnt_by(&self, part: usize) -> Option<f64> {
        self.is_burnt(part).then(|| self.harms.took(part))
    }

    fn turn(&mut self, part: usize, kind: Kind) -> Result<(), BenchError> {
        let now = self.bench.now();
        let made = self.parts.get_mut(part).ok_or(BenchError::UnknownPin)?;
        made.kind = kind;
        if let Some(works) = &mut made.works {
            works.reach(now);
            let set = works.set(&kind.for_code());
            set.map_err(|error| broken(made.kind, error))?;
        }
        let ways = made.ways.clone();
        let way = |n: usize| ways.get(n).copied().flatten();
        for (n, ohms) in kind.package().moved(&kind.settings()) {
            if let Some(branch) = way(n) {
                self.bench.set_resistance(branch, Ohm(ohms))?;
            }
        }
        for (n, volts) in kind.package().aims(&kind.settings()) {
            if let Some(branch) = way(n) {
                self.bench.set_aim(branch, Volt(volts))?;
            }
        }
        Ok(())
    }
}

/// A project that does not make a circuit.
#[derive(Debug)]
pub enum Problem {
    /// The program is too large for the chip.
    Flash(FlashError),
    /// The same, of a chip of Espressif.
    Chip(ChipError),
    /// It could not be on a table: see [`Project::check`].
    Unsound(String),
    /// Nothing is known of parts with these names, for their library is not at
    /// hand or has none by that name. Without them it is another circuit.
    Missing(Vec<String>),
    /// The bench refused it.
    Bench(BenchError),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Flash(error) => write!(f, "{error}"),
            Self::Chip(error) => write!(f, "{error}"),
            Self::Unsound(why) => f.write_str(why),
            Self::Missing(parts) => write!(
                f,
                "it has parts of a library that is not here: {}",
                parts.join(", ")
            ),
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
        // Joined inside the board.
        Terminal::GroundAlso(_) => Terminal::Ground,
        Terminal::FiveAlso(_) => Terminal::Five,
        other => other,
    }
}

/// The LED soldered to a board, which is like any other.
fn soldered(color: LedColor) -> Option<DiodeModel> {
    let led = Kind::new("led")?.with_chosen("color", color.word());
    match &led.package().branches[0].is {
        Is::Junction(junction) => junction.of(|name| led.chosen(name)).map(modelled),
        _ => None,
    }
}

fn modelled(diode: protobench_library::Diode) -> DiodeModel {
    let model = diode.model();
    DiodeModel {
        saturation: Ampere(model.saturation),
        emission: model.emission,
        series: Ohm(model.ohms),
    }
}

/// Nets being joined as wires are read.
#[derive(Debug, Default)]
pub(crate) struct Joined {
    index: HashMap<Terminal, usize>,
    parent: Vec<usize>,
}

impl Joined {
    /// What stands for all that is joined to a terminal.
    pub(crate) fn of(&mut self, terminal: Terminal) -> usize {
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

    /// Joins two terminals, and all that is joined to each.
    pub(crate) fn join(&mut self, one: Terminal, other: Terminal) {
        let (a, b) = (self.of(one), self.of(other));
        self.parent[a] = b;
    }
}

/// Builds the bench of a project, with `program` in the chip's flash.
pub fn build(project: &Project, program: &[u16]) -> Result<Built, Problem> {
    build_on(Bench::new(), project, program)
}

/// The same for a project with parts nothing is known of, which are there and
/// join nothing. It is for a window to show while their library comes: it is
/// another circuit, and time is not to go by on it. See [`Project::is_whole`].
pub fn build_to_see(project: &Project, program: &[u16]) -> Result<Built, Problem> {
    assemble(Bench::new(), project, program)
}

/// The same on an empty bench of one's own, such as one with another solver.
pub fn build_on(bench: Bench, project: &Project, program: &[u16]) -> Result<Built, Problem> {
    let unknown = project.unknown();
    if !unknown.is_empty() {
        return Err(Problem::Missing(unknown));
    }
    assemble(bench, project, program)
}

fn assemble(mut bench: Bench, project: &Project, program: &[u16]) -> Result<Built, Problem> {
    project.check().map_err(Problem::Unsound)?;
    let mut joined = Joined::default();
    let board = project.board;
    for terminal in [Terminal::Ground, Terminal::Five, board.light()] {
        joined.of(terminal);
    }
    // What the light is between: the pin, and the ground or what feeds the chip.
    let from = board.lights_low().then(|| board.feeds_chip());
    if let Some(from) = from {
        joined.of(from);
    }
    for wire in &project.wires {
        joined.join(wire.from, wire.to);
    }
    for leg in project.parts.iter().flat_map(|p| p.legs.iter().copied()) {
        joined.of(leg);
    }
    for (one, other) in project.joints() {
        joined.join(one, other);
    }
    let ends = project.generators.iter().map(|one| one.ends(project));
    let ends: Vec<Vec<(u16, Terminal)>> = ends.collect();
    for (_, to) in ends.iter().flatten() {
        joined.of(*to);
    }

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

    let (volts, ohms) = board.supply();
    let air = project.wireless().map(|network| network.air());
    let air = air.transpose().map_err(Problem::Unsound)?;
    let (chip, serial) = Chip::put(&mut bench, board, program, air)?;
    let mut rail = |terminal: Terminal, volts| {
        let rail = bench.add(Load::new(volts, ohms));
        bench.connect(on(terminal), rail, Load::PIN).map(|()| rail)
    };
    rail(Terminal::Ground, Volt(0.0))?;
    let supply = rail(Terminal::Five, volts)?;
    for (at, volts) in board.others() {
        if nets.contains_key(at) {
            rail(*at, *volts)?;
        }
    }
    let mut pins = Vec::new();
    for &terminal in &terminals {
        if let Some(pin) = board.chip_pin(terminal) {
            bench.connect(nets[&terminal], chip, pin)?;
            pins.push((terminal, pin));
        }
    }

    if !board.is_usb_inside() {
        // The chip of the USB cable is on two pins of the board, whatever else
        // is.
        let usb = bench.add(UsbSerial::new(serial.clone(), board.logic()));
        for (terminal, pin) in [
            (board.prints(), UsbSerial::RX),
            (board.listens(), UsbSerial::TX),
        ] {
            let net = if let Some(net) = nets.get(&terminal) {
                *net
            } else {
                let net = bench.net(terminal.to_string());
                let of_chip = board.chip_pin(terminal).ok_or(BenchError::UnknownPin)?;
                bench.connect(net, chip, of_chip)?;
                net
            };
            bench.connect(net, usb, pin)?;
        }
    }

    let between = bench.net("board LED");
    let (color, before) = board.lit();
    let (high, low) = match from {
        Some(from) => (on(from), on(board.light())),
        None => (on(board.light()), on(Terminal::Ground)),
    };
    bench.part(resistor(before), high, between)?;
    let model = soldered(color).ok_or_else(|| Problem::Unsound("the board has no LED".into()))?;
    let board_led = bench.part(diode(model), between, low)?;

    let mut heeds = Heeds::of_chip(&mut bench, chip, &pins, &nets, board_led);
    let mut parts = Vec::new();
    for (part, gives) in project.parts.iter().zip(given(project)) {
        let legs: Vec<NetId> = part.legs.iter().map(|leg| on(*leg)).collect();
        let made = make(&mut bench, part, &legs)?;
        heeds.part(&mut bench, part.kind, &made.branches, made.engine, gives);
        parts.push(made);
    }
    // After all else, so that a bench with none is the one it always was.
    let mut generators = Vec::new();
    for (generator, ends) in project.generators.iter().zip(&ends) {
        let player = bench.add(generator.player());
        for (output, to) in ends {
            bench.connect(on(*to), player, PinId(*output))?;
        }
        generators.push(player);
    }
    let harms = Harms::new(project, pins.iter().map(|(terminal, _)| *terminal));
    Ok(Built {
        bench,
        board,
        chip,
        board_led,
        serial,
        parts,
        now: Vec::new(),
        nets,
        pins,
        heeds,
        harms,
        supply,
        tape: None,
        log: None,
        generators,
    })
}

fn resistor(resistance: Ohm) -> Element {
    Element::Resistor {
        a: NodeId(0),
        b: NodeId(0),
        resistance,
    }
}

fn diode(model: DiodeModel) -> Element {
    Element::Diode {
        anode: NodeId(0),
        cathode: NodeId(0),
        model,
    }
}

/// Puts what is between the legs of a part on the bench, and what is inside it
/// on `legs` past the last of its own, as its folder tells it: each by its
/// place there.
fn lay(bench: &mut Bench, kind: Kind, legs: &[NetId]) -> Result<Vec<Option<PartId>>, Problem> {
    let (package, settings) = (kind.package(), kind.settings());
    let chosen = |name: &str| kind.chosen(name);
    let moved = package.moved(&settings);
    let mut all: Vec<Option<PartId>> = Vec::new();
    let inside = &package.inside;
    let branches: Vec<_> = package.branches.iter().chain(&inside.branches).collect();
    let moves = |n: usize| package.is_moved(n);
    let ends: Vec<_> = package.ends.iter().chain(&inside.ends).copied().collect();
    for (n, (branch, &(from, to))) in branches.iter().zip(&ends).enumerate() {
        let element = match &branch.is {
            Is::Ohms(_) if moves(n) => {
                // Set to nonsense, there is nothing there.
                let Some((_, ohms)) = moved.iter().find(|(branch, _)| *branch == n) else {
                    all.push(None);
                    continue;
                };
                resistor(Ohm(*ohms))
            }
            Is::Ohms(_) if branch.how == How::Contact && !branch.closed.holds(&settings) => {
                resistor(Ohm(OPEN))
            }
            Is::Ohms(ohms) => resistor(Ohm(ohms.with(&settings))),
            Is::Farads(farads) => Element::Capacitor {
                a: NodeId(0),
                b: NodeId(0),
                capacitance: Farad(farads.with(&settings)),
            },
            Is::Winds(ohms, henries) => Element::Coil {
                a: NodeId(0),
                b: NodeId(0),
                inductance: Henry(henries.with(&settings)),
                series: Ohm(ohms.with(&settings)),
            },
            Is::Junction(junction) => {
                let Some(junction) = junction.of(chosen) else {
                    all.push(None);
                    continue;
                };
                diode(modelled(junction))
            }
            Is::Transistor(npn) => {
                let base = ends[n + 1].0;
                let model = TransistorModel {
                    saturation: Ampere(npn.saturation),
                    gain: npn.gain,
                    reverse_gain: npn.reverse_gain,
                };
                let transistor = bench.transistor(model, [legs[from], legs[base], legs[to]])?;
                all.push(Some(transistor));
                continue;
            }
            Is::Steered(steered, reach) => {
                let side = |leg: usize, reach: Reach| {
                    Ok::<_, BenchError>(Side {
                        node: bench.node(legs[leg])?,
                        drop: Volt(reach.drop),
                        most: Ampere(reach.amperes),
                    })
                };
                let own = side(if steered.leg == to { from } else { to }, *reach)?;
                let shares = branches.get(n + 1).map(|next| &next.is);
                let (high, low) = match shares {
                    Some(Is::Shares(reach)) => (Some(own), Some(side(ends[n + 1].1, *reach)?)),
                    _ if steered.leg == to => (Some(own), None),
                    _ => (None, Some(own)),
                };
                let of = match steered.of {
                    Some([plus, minus]) => {
                        Some([bench.node(legs[plus])?, bench.node(legs[minus])?])
                    }
                    None => None,
                };
                let volts = steered.volts.with(&settings);
                Element::Steered {
                    out: bench.node(legs[steered.leg])?,
                    high,
                    low,
                    steering: Steering {
                        from: bench.node(legs[steered.from])?,
                        of,
                        volts: Volt(if volts.is_finite() { volts } else { 0.0 }),
                        gain: steered.gain,
                        hertz: steered.hertz,
                        slew: steered.slew,
                        series: Ohm(steered.ohms),
                    },
                }
            }
            Is::Shares(_) => {
                let Some(Some(before)) = all.last() else {
                    return Err(Problem::Unsound(format!(
                        "{}: nothing steers a leg",
                        package.id
                    )));
                };
                Element::Sunk {
                    out: bench.node(legs[from])?,
                    low: bench.node(legs[to])?,
                    of: bench.element(*before),
                }
            }
            Is::Base | Is::Pushes => {
                all.push(None);
                continue;
            }
            Is::Field(field) => {
                let gate = ends[n + 1].0;
                let model = FieldModel {
                    threshold: Volt(field.threshold),
                    steepness: field.steepness(),
                };
                all.push(Some(
                    bench.field(model, [legs[from], legs[gate], legs[to]])?,
                ));
                continue;
            }
        };
        all.push(Some(bench.part(element, legs[from], legs[to])?));
    }
    Ok(all)
}

/// Puts a part on the bench, its legs on these nets.
fn make(bench: &mut Bench, part: &Part, legs: &[NetId]) -> Result<Made, Problem> {
    let kind = part.kind;
    let package = kind.package();
    // What is inside comes after the legs, and its code reaches it as it does
    // one of them.
    let mut all = legs.to_vec();
    for point in &package.inside.points {
        all.push(bench.net(format!("{} {point}", part.id)));
    }
    let ways = lay(bench, kind, &all)?;
    let branches = ways[..package.branches.len()]
        .iter()
        .flatten()
        .copied()
        .collect();
    let works = protobench_parts::works(kind.package(), &kind.for_code());
    let works =
        works.map_err(|wrong| Problem::Unsound(format!("{}: {wrong}", kind.package().id)))?;
    let engine = works.as_ref().and_then(|works| works.engine());
    let engine = engine.map(|engine| bench.add_boxed(engine));
    if let Some(engine) = engine {
        for (leg, net) in all.iter().enumerate() {
            bench.connect(*net, engine, pin_of(leg))?;
        }
        let code = kind.package().code.as_ref();
        for branch in code.map_or(&[][..], |code| &code.at_once) {
            // Some of those before it are nothing on the bench.
            let before = kind.package().branches.iter().take(*branch);
            let laid = before.filter(|branch| !matches!(branch.is, Is::Base | Is::Pushes));
            let part = branches.get(laid.count());
            if let (Some(part), Ok(number)) = (part, u16::try_from(*branch)) {
                bench.lend(engine, number, *part)?;
            }
        }
    }
    Ok(Made {
        kind,
        branches,
        ways,
        works,
        engine,
        keys: (!kind.package().keys.is_empty()).then(Keys::default),
        is_held: false,
        is_burnt: false,
        legs: legs.to_vec(),
    })
}
