//! The solver the bench uses unless told otherwise: resistors, contacts,
//! diodes, transistors, capacitors and coils. It solves by nodal analysis, one
//! connected piece of the circuit at a time, and only the pieces that changed.
//!
//! A capacitor moves by the trapezoidal rule, in steps as long as it takes it to
//! go a fiftieth of its way: many right after a change, and none at rest. So
//! does the current of a coil. Where there is one, what it holds goes back and
//! forth to the capacitors, each passing by where it would rest with all speed:
//! there a step is a share of how long all that is held takes to go where it
//! rests, by its energy.
//!
//! A pin that goes up and down takes its piece back and forth between a few
//! states. Each is solved once and then known again, when all that the solution
//! came from is the same to the last bit: so is what comes out.
//!
//! A leg that an amplifier brings somewhere is solved with all the rest, and not
//! after it: how is in `steered`. It takes as long as the real one to get there,
//! in steps, when it has far to go; while it only follows what is slow, it is
//! where it aims.
//!
//! And it is on every system and in a browser: the exponential and the
//! logarithm are those of `libm`, and not of each system, whose last digits
//! are its own.

mod steered;

use protobench_contracts::{
    Ampere, Change, Circuit, Drive, Element, ElementId, EngineError, FieldModel, Netlist, NodeId,
    PortId, Span, State, Time, TransistorModel, Unfit, Volt, state,
};

use self::steered::{Aims, Law, Leg, On};
use crate::math::{exp, log};

/// kT/q at 27 °C.
const THERMAL: f64 = 0.025_852;
/// A leak across every junction, so a node behind a blocked one is still
/// solved.
const LEAK: f64 = 1e-10;
/// And from every node to 0 V where there are capacitors, which hold a voltage
/// between two nodes and none against 0 V: a gigaohm.
const AIR: f64 = 1e-9;
/// A capacitor at an instant is a source: this is how stiff, in siemens.
const STIFF: f64 = 1e4;
/// Newton stops when no voltage moves more than this, or none that moves takes
/// more current through anything than this: behind an open contact a voltage is
/// held by so little that rounding alone moves it, and with it all that is
/// joined to it, however well.
const TOLERANCE: f64 = 1e-7;
const TOLERANCE_AMPERES: f64 = 1e-12;
const MAX_ITERATIONS: usize = 200;
/// A capacitor this close to where it is going, in volts, is there.
const REST: f64 = 2e-3;
/// The least it moves in a step, in volts, and the share of its way. The pins
/// hear of it once a step: until then what they read is late by this share of
/// its time constant.
const STEP: f64 = 0.02;
const SHARE: f64 = 0.02;
/// The same share where there is a coil, by the energy of all: sixty steps or
/// so each time it goes around.
const TURN: f64 = 0.1;
/// The current of a coil is at rest when it is this close, by its share and in
/// amperes, and no more than `REST` is across it.
const NEARLY: f64 = 1e-3;
const LITTLE: f64 = 1e-6;
/// What a coil lets through beside what it holds, at an instant, in siemens:
/// when nothing else takes its current, it is seen in volts.
const LOOSE: f64 = 1e-9;
/// The least a step is, in seconds.
const SHORTEST: f64 = 1e-9;
/// One that moves slower than this, in volts a second, does not move.
const SLOW: f64 = 1e-3;
/// A steered leg this close to where it aims, in volts, is there.
const ARRIVED: f64 = 1e-3;
/// The share of its way that one moves in a step, and the least, in volts.
const STRIDE: f64 = 0.35;
const LEAST: f64 = 2e-3;
/// What has nowhere to rest moves by this much, in volts: a capacitor, and a
/// leg, which goes in a straight line.
const ASTRAY: f64 = 0.1;
const FAR: f64 = 0.5;
/// With less than this to go, in volts, it gets there in one step. And it only
/// follows what goes no farther in a step, nor faster than this share of what it
/// can.
const NEAR: f64 = 0.2;
const EASY: f64 = 0.1;
/// What goes away from where it could rest, in volts a second, does not rest.
const LEAVING: f64 = 1e-2;
/// Rounds to find where they would rest, which there may be none of.
const TRIES: usize = 60;
/// From this round on, every other one goes straight to what is wanted of it.
const OVER: usize = 20;
/// Solutions kept of each piece.
const KEPT: usize = 16;

/// Solves circuits of resistors, contacts, diodes, transistors, capacitors and
/// legs that are steered.
#[derive(Debug, Default)]
pub struct Resistive {
    now: Time,
    netlist: Netlist,
    drives: Vec<Drive>,
    /// The piece each node is in, and its row there.
    piece_of: Vec<usize>,
    row_of: Vec<usize>,
    pieces: Vec<Piece>,
    /// The pieces something changed in, and those with a capacitor.
    dirty: Vec<usize>,
    moving: Vec<usize>,
    voltages: Vec<Option<Volt>>,
    /// The voltage across each element's junctions, where Newton starts next.
    junctions: Vec<[f64; 2]>,
    currents: Vec<Ampere>,
    bases: Vec<Ampere>,
    /// The voltage each capacitor holds, or the current each coil does, and
    /// where it is going. Of a steered
    /// leg, how far above what it is told from it is brought.
    held: Vec<f64>,
    goals: Vec<f64>,
    /// How each steered leg goes.
    ways: Vec<Way>,
    /// Which elements let nothing through but a leak.
    open: Vec<bool>,
    work: Work,
}

/// Room to solve in, kept from one solution to the next.
#[derive(Debug, Default)]
struct Work {
    /// The row each source is in, its voltage and its conductance.
    sources: Vec<(usize, f64, f64)>,
    /// Row after row, each with its right side at the end.
    matrix: Vec<f64>,
    /// The rows each element joins, and the conductance between them.
    ties: Vec<(usize, usize, f64)>,
    /// The steered elements, and what the aim of each is by.
    laws: Vec<(usize, Leg, Law)>,
    /// The pieces they were on, round after round.
    seen: Vec<f64>,
    last: Vec<f64>,
    solution: Vec<f64>,
    /// How long the step being taken is.
    seconds: f64,
}

/// A solution of a piece, and all it came from but the resistances, which
/// forget it when they change.
#[derive(Debug)]
struct Known {
    drives: Vec<Drive>,
    from: Vec<[f64; 2]>,
    /// What it left: nothing where nothing holds the piece.
    voltages: Vec<Option<Volt>>,
    junctions: Vec<[f64; 2]>,
    currents: Vec<Ampere>,
    bases: Vec<Ampere>,
}

#[derive(Debug, Default)]
struct Piece {
    nodes: Vec<usize>,
    elements: Vec<usize>,
    ports: Vec<usize>,
    /// What holds something: coils too.
    capacitors: Vec<usize>,
    has_coil: bool,
    /// The steered legs in it, and those of them that take a while.
    steered: Vec<usize>,
    slow: Vec<usize>,
    /// Whether those are on their way somewhere, and do not only follow.
    is_going: bool,
    /// Whether the current of something in it is no straight line.
    bends: bool,
    dirty: bool,
    /// When a capacitor in it will have moved.
    next: Option<Time>,
    known: Vec<Known>,
    /// The one of those a new one takes the place of.
    oldest: usize,
}

/// How a steered leg goes, in volts and seconds.
#[derive(Debug, Clone, Copy, Default)]
struct Way {
    speed: f64,
    /// What share of its speed is added to it in a second: without end when it
    /// stood still until now, and that is not known.
    quickens: f64,
    /// How far what steers it is past what holds it at an end, and how fast
    /// that is closing.
    past: f64,
    closing: f64,
}

state!(value Way { speed, quickens, past, closing });

// What is known is only there to be fast, and nothing is dirty once settled.
state!(struct Piece { next } leaves {
    nodes, elements, ports, capacitors, has_coil, steered, slow, is_going, bends, dirty, known, oldest,
});

impl State for Resistive {
    fn save(&self, to: &mut Vec<u8>) {
        let Self {
            now,
            netlist,
            drives,
            piece_of: _,
            row_of: _,
            pieces,
            dirty: _,
            moving: _,
            voltages,
            junctions,
            currents,
            bases,
            held,
            goals,
            ways,
            open,
            work: _,
        } = self;
        now.save(to);
        for element in &netlist.elements {
            if let Element::Resistor { resistance, .. } = element {
                resistance.save(to);
            }
        }
        State::save(&drives[..], to);
        State::save(&pieces[..], to);
        State::save(&voltages[..], to);
        State::save(&junctions[..], to);
        State::save(&currents[..], to);
        State::save(&bases[..], to);
        State::save(&held[..], to);
        State::save(&goals[..], to);
        State::save(&open[..], to);
        // A circuit with none of these has the state it always had.
        for (piece, slow) in pieces
            .iter()
            .flat_map(|p| p.steered.iter().map(move |s| (p, s)))
        {
            if let Element::Steered { steering, .. } = &netlist.elements[*slow] {
                steering.volts.save(to);
            }
            piece.is_going.save(to);
            ways[*slow].save(to);
        }
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.now.restore(from)?;
        for element in &mut self.netlist.elements {
            if let Element::Resistor { resistance, .. } = element {
                resistance.restore(from)?;
            }
        }
        State::restore(&mut self.drives[..], from)?;
        State::restore(&mut self.pieces[..], from)?;
        State::restore(&mut self.voltages[..], from)?;
        State::restore(&mut self.junctions[..], from)?;
        State::restore(&mut self.currents[..], from)?;
        State::restore(&mut self.bases[..], from)?;
        State::restore(&mut self.held[..], from)?;
        State::restore(&mut self.goals[..], from)?;
        State::restore(&mut self.open[..], from)?;
        for piece in &mut self.pieces {
            for &slow in &piece.steered {
                if let Element::Steered { steering, .. } = &mut self.netlist.elements[slow] {
                    steering.volts.restore(from)?;
                }
                piece.is_going.restore(from)?;
                self.ways[slow].restore(from)?;
            }
        }
        self.dirty.clear();
        for piece in &mut self.pieces {
            piece.dirty = false;
            // The resistances may be others.
            (piece.known, piece.oldest) = (Vec::new(), 0);
        }
        Ok(())
    }
}

/// What capacitors, and coils, are while the rest is solved.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Capacitors {
    /// At rest nothing goes through them, and a coil is its wire.
    Open,
    /// At an instant they are what they hold.
    Held,
    /// So many seconds later they have moved with the rest.
    After(f64),
}

/// A piece of circuit around the voltages it was last seen at: how much current
/// leaves by each node for each volt on each other, and with none.
struct Rows<'a> {
    row_of: &'a [usize],
    matrix: &'a mut [f64],
    /// Cells in a row, the last of them its right side.
    width: usize,
}

impl Rows<'_> {
    /// `offset + slope * (plus - minus)` goes from `from` to `to`.
    fn current(&mut self, from: NodeId, to: NodeId, terms: &[(f64, NodeId, NodeId)], offset: f64) {
        for (node, sign) in [(from, 1.0), (to, -1.0)] {
            let start = self.row_of[node.0 as usize] * self.width;
            let row = &mut self.matrix[start..start + self.width];
            for &(slope, plus, minus) in terms {
                row[self.row_of[plus.0 as usize]] += sign * slope;
                row[self.row_of[minus.0 as usize]] -= sign * slope;
            }
            row[self.width - 1] -= sign * offset;
        }
    }
}

/// Whether two drives are the same to the last bit.
fn is_same(a: &Drive, b: &Drive) -> bool {
    match (a, b) {
        (Drive::HighZ, Drive::HighZ) => true,
        (
            Drive::Source {
                voltage: a,
                resistance: r,
            },
            Drive::Source {
                voltage: b,
                resistance: q,
            },
        ) => a.0.to_bits() == b.0.to_bits() && r.0.to_bits() == q.0.to_bits(),
        _ => false,
    }
}

impl Piece {
    /// Whether what it is at goes by what it was.
    fn has_memory(&self) -> bool {
        !(self.capacitors.is_empty() && self.slow.is_empty())
    }
}

impl Resistive {
    /// An empty circuit.
    pub fn new() -> Self {
        Self::default()
    }

    /// Solves a piece, into the room kept for it. `false` when nothing holds
    /// it.
    fn solve(
        &mut self,
        index: usize,
        capacitors: Capacitors,
        aims: Aims,
    ) -> Result<bool, EngineError> {
        let mut work = std::mem::take(&mut self.work);
        let solved = self.solve_in(&mut work, index, capacitors, aims);
        self.work = work;
        solved
    }

    fn solve_in(
        &mut self,
        work: &mut Work,
        index: usize,
        capacitors: Capacitors,
        aims: Aims,
    ) -> Result<bool, EngineError> {
        let piece = &self.pieces[index];
        work.sources.clear();
        for &port in &piece.ports {
            if let Drive::Source {
                voltage,
                resistance,
            } = self.drives[port]
            {
                let row = self.row_of[self.netlist.ports[port].0 as usize];
                work.sources.push((row, voltage.0, 1.0 / resistance.0));
            }
        }
        if let [(_, voltage, _)] = work.sources[..]
            && piece.elements.is_empty()
        {
            // Exactly its own voltage: rounding would leave a current going
            // nowhere.
            work.solution.clear();
            work.solution.push(voltage);
            return Ok(true);
        }
        let has_memory = piece.has_memory();
        if work.sources.is_empty() && !has_memory {
            return Ok(false);
        }
        work.laws.clear();
        for &element in piece.steered.iter().filter(|e| !self.open[**e]) {
            if let Some(leg) = self.leg(element) {
                let (aim, speed) = (self.held[element], self.ways[element].speed);
                let law = leg.law(aims, aim, speed, self.goals[element] - aim);
                work.laws.push((element, leg, law));
            }
        }
        // What only listens holds no node either.
        let has_air = has_memory || !piece.steered.is_empty();
        // Where there may be no rest at all, it is not looked for for long.
        let is_sought = aims == Aims::There && !piece.slow.is_empty();
        let rounds = if is_sought { TRIES } else { MAX_ITERATIONS };
        // With nothing else that bends, a round goes by the pieces they are on
        // and by nothing more: to be again where it was is to go around.
        let is_straight = !work.laws.is_empty() && {
            let mut all = piece.elements.iter().map(|e| &self.netlist.elements[*e]);
            all.all(|e| !e.bends() || matches!(e, Element::Steered { .. }))
        };
        // Then they go over what is between where they are and where they want
        // to be, once.
        let mut is_over = false;
        work.seen.clear();
        for (element, ..) in &work.laws {
            work.seen.push(self.junctions[*element][0]);
        }

        let size = piece.nodes.len();
        let width = size + 1;
        work.last.clear();
        work.last.resize(size, f64::INFINITY);
        for round in 0..rounds {
            #[cfg(test)]
            crate::math::ROUNDS.set(crate::math::ROUNDS.get() + 1);
            work.matrix.clear();
            work.matrix.resize(size * width, 0.0);
            let mut rows = Rows {
                row_of: &self.row_of,
                matrix: &mut work.matrix,
                width,
            };
            for &(at, voltage, conductance) in &work.sources {
                rows.matrix[at * width + at] += conductance;
                rows.matrix[at * width + size] += conductance * voltage;
            }
            if has_air {
                for at in 0..size {
                    rows.matrix[at * width + at] += AIR;
                }
            }
            work.ties.clear();
            let row = |node: NodeId| self.row_of[node.0 as usize];
            for (element, leg, law) in &work.laws {
                leg.add(&mut rows, On::of(self.junctions[*element][0]), law);
            }
            for &element in &piece.elements {
                let what = &self.netlist.elements[element];
                if !self.open[element] && matches!(what, Element::Steered { .. })
                    || matches!(what, Element::Sunk { .. })
                {
                    continue;
                }
                let (a, b) = what.nodes();
                if let Some((near, [c, b, e])) = self.bent(element) {
                    rows.current(c, e, &[(near.c[0], b, e), (near.c[1], b, c)], near.c[2]);
                    rows.current(b, e, &[(near.b[0], b, e), (near.b[1], b, c)], near.b[2]);
                    let forward = near.c[0] + near.b[0];
                    let backward = near.c[1].abs() + near.b[1];
                    work.ties.push((row(b), row(e), forward));
                    work.ties.push((row(b), row(c), backward));
                } else {
                    let (slope, offset) = self.line(element, capacitors);
                    rows.current(a, b, &[(slope, a, b)], offset);
                    work.ties.push((row(a), row(b), slope));
                    // The third leg of an open transistor is not left alone.
                    if let Some(base) = self.netlist.elements[element].base() {
                        rows.current(base, b, &[(slope, base, b)], offset);
                        work.ties.push((row(base), row(b), slope));
                    }
                }
            }
            if !eliminate(&mut work.matrix, size, &mut work.solution) {
                return Err(EngineError::Failed("the circuit has no solution".into()));
            }
            if !piece.bends {
                return Ok(true);
            }

            let solution = &work.solution;
            let volts = |node: NodeId| solution[self.row_of[node.0 as usize]];
            let mut moved = false;
            for &element in &piece.elements {
                if self.open[element] {
                    continue;
                }
                let old = self.junctions[element];
                let is_far = |new: f64, old: f64, slope: f64| {
                    let step = (new - old).abs();
                    step > TOLERANCE && step * slope > TOLERANCE_AMPERES
                };
                let (width, saturation, wanted) = match &self.netlist.elements[element] {
                    Element::Diode {
                        anode,
                        cathode,
                        model,
                    } => {
                        let across = volts(*anode) - volts(*cathode);
                        let (slope, offset) = self.line(element, capacitors);
                        let inside = across - (slope * across + offset) * model.series.0;
                        (model.emission * THERMAL, model.saturation, [inside, 0.0])
                    }
                    Element::Transistor {
                        collector,
                        base,
                        emitter,
                        model,
                    } => {
                        let base = volts(*base);
                        let wanted = [base - volts(*emitter), base - volts(*collector)];
                        (THERMAL, model.saturation, wanted)
                    }
                    Element::Field {
                        drain,
                        gate,
                        source,
                        model,
                    } => {
                        let gate = volts(*gate);
                        let wanted = [gate - volts(*source), gate - volts(*drain)];
                        moved |= wanted.iter().zip(old).any(|(new, old)| {
                            is_far(*new, old, field(model, new.max(old)).0 + LEAK)
                        });
                        self.junctions[element] =
                            [0, 1].map(|n| climb(model.threshold.0, old[n], wanted[n]));
                        continue;
                    }
                    _ => continue,
                };
                let next = [0, 1].map(|n| limit(width, saturation, old[n], wanted[n]));
                // By where it wants to be: a step cut short is no rest.
                moved |= wanted.iter().zip(old).any(|(new, old)| {
                    let highest = (new.max(old) / width).min(100.0);
                    is_far(*new, old, saturation.0 / width * exp(highest) + LEAK)
                });
                self.junctions[element] = next;
            }
            for (element, leg, law) in &work.laws {
                let found = leg.find(volts, law);
                let [kept, last] = self.junctions[*element];
                let on = On::of(kept);
                if round + 5 > rounds {
                    println!("DBG {round}/{rounds} {capacitors:?} now {:?} on {on:?} found {:?} aim {} last {last} out {} gives {} {}", self.now, found.on, found.aim, volts(leg.out), found.gives, found.takes);
                }
                moved |= found.on != on || (found.aim - last).abs() > TOLERANCE;
                let next = if is_over || round >= OVER && round % 2 == 1 {
                    found.on
                } else {
                    leg.toward(on, found.on)
                };
                self.junctions[*element] = [next.kept(), found.aim];
            }
            // What moves as one takes nothing through what joins it.
            let is_little = |step: f64, conductance: f64| {
                step.abs() <= TOLERANCE || step.abs() * conductance <= TOLERANCE_AMPERES
            };
            let step = |at: usize| solution[at] - work.last[at];
            let mut ties = work.ties.iter();
            let mut sources = work.sources.iter();
            let is_still = ties.all(|&(a, b, slope)| is_little(step(a) - step(b), slope))
                && sources.all(|&(at, _, conductance)| is_little(step(at), conductance))
                && (!has_air || (0..size).all(|at| is_little(step(at), AIR)));
            if is_still && !moved {
                return Ok(true);
            }
            std::mem::swap(&mut work.last, &mut work.solution);
            if is_straight {
                let now = work.laws.iter().map(|(e, ..)| self.junctions[*e][0]);
                let many = work.laws.len();
                let mut before = work.seen.chunks_exact(many).rev();
                let is_same = |was: &[f64]| now.clone().eq(was.iter().copied());
                if before.next().is_some_and(is_same) {
                    continue;
                }
                if before.any(is_same) {
                    if is_over {
                        break;
                    }
                    is_over = true;
                    work.seen.clear();
                }
                work.seen.extend(now);
            }
        }
        Err(EngineError::Failed("the circuit did not converge".into()))
    }

    /// A transistor around what it was last seen at, and the nodes of its
    /// collector, its base and its emitter, or what goes by other names in one
    /// of a field effect. `None` for what has two nodes, and for an open one.
    fn bent(&self, element: usize) -> Option<(Bent, [NodeId; 3])> {
        let junctions = self.junctions[element];
        match &self.netlist.elements[element] {
            _ if self.open[element] => None,
            Element::Transistor {
                collector,
                base,
                emitter,
                model,
            } => Some((Bent::new(model, junctions), [*collector, *base, *emitter])),
            Element::Field {
                drain,
                gate,
                source,
                model,
            } => Some((Bent::by_field(model, junctions), [*drain, *gate, *source])),
            _ => None,
        }
    }

    /// What is steered by an element, where that is what it is.
    fn leg(&self, element: usize) -> Option<Leg> {
        let Element::Steered {
            out,
            high,
            low,
            steering,
        } = self.netlist.elements[element]
        else {
            return None;
        };
        Some(Leg {
            out,
            high,
            low,
            steering,
        })
    }

    /// An element of two nodes as a conductance and a current beside it, around
    /// what it was last seen at.
    fn line(&self, element: usize, capacitors: Capacitors) -> (f64, f64) {
        if self.open[element] {
            return (LEAK, 0.0);
        }
        match &self.netlist.elements[element] {
            Element::Resistor { resistance, .. } => (1.0 / resistance.0, 0.0),
            Element::Capacitor { capacitance, .. } => match capacitors {
                Capacitors::Open => (0.0, 0.0),
                Capacitors::Held => (STIFF, -STIFF * self.held[element]),
                Capacitors::After(seconds) => {
                    let slope = 2.0 * capacitance.0 / seconds;
                    (
                        slope,
                        -slope * self.held[element] - self.currents[element].0,
                    )
                }
            },
            Element::Coil {
                inductance, series, ..
            } => match capacitors {
                Capacitors::Open => (1.0 / series.0, 0.0),
                Capacitors::Held => (LOOSE, self.held[element]),
                Capacitors::After(seconds) => {
                    let (held, before) = (self.held[element], self.junctions[element][0]);
                    let push = before - series.0 * held;
                    // What ends within the shortest step would go around what
                    // it ends at, from one side to the other: it is taken there.
                    let goes = (push / inductance.0 * seconds).abs();
                    let is_sudden =
                        seconds < 1.5 * SHORTEST && goes > (self.goals[element] - held).abs();
                    let (by, push) = if is_sudden {
                        (seconds / inductance.0, 0.0)
                    } else {
                        (seconds / inductance.0 / 2.0, push)
                    };
                    let scale = 1.0 / (1.0 + by * series.0);
                    (by * scale, (held + by * push) * scale)
                }
            },
            Element::Diode { model, .. } => {
                let junction = self.junctions[element][0];
                let width = model.emission * THERMAL;
                let grown = model.saturation.0 * exp(junction / width);
                let slope = grown / width + LEAK;
                let offset = grown - model.saturation.0 + LEAK * junction - slope * junction;
                // The series resistance folded in.
                let scale = 1.0 / (1.0 + slope * model.series.0);
                (slope * scale, offset * scale)
            }
            // It has three nodes; `load` refuses the rest.
            _ => (0.0, 0.0),
        }
    }

    /// Takes a solution as what the piece is at now.
    fn take(&mut self, index: usize, is_held: bool, capacitors: Capacitors, aims: Aims) {
        if !is_held {
            for &node in &self.pieces[index].nodes {
                self.voltages[node] = None;
            }
            for &element in &self.pieces[index].elements {
                self.currents[element] = Ampere(0.0);
                self.bases[element] = Ampere(0.0);
            }
            return;
        }
        for (&node, &voltage) in self.pieces[index].nodes.iter().zip(&self.work.solution) {
            self.voltages[node] = Some(Volt(voltage));
        }
        for place in 0..self.pieces[index].elements.len() {
            let element = self.pieces[index].elements[place];
            let volts = |node: NodeId| self.voltages[node.0 as usize].map_or(0.0, |v| v.0);
            let what = &self.netlist.elements[element];
            let (a, b) = what.nodes();
            if let Some((near, [collector, base, emitter])) = self.bent(element) {
                let forward = volts(base) - volts(emitter);
                let backward = volts(base) - volts(collector);
                let sum = |t: [f64; 3]| Ampere(t[0] * forward + t[1] * backward + t[2]);
                self.currents[element] = sum(near.c);
                self.bases[element] = sum(near.b);
            } else if let (Some(leg), false) = (self.leg(element), self.open[element]) {
                self.take_leg(element, &leg, aims);
            } else if let Element::Sunk { of, .. } = what {
                self.currents[element] = self.bases[of.0 as usize];
            } else {
                let across = volts(a) - volts(b);
                let (slope, offset) = self.line(element, capacitors);
                self.currents[element] = Ampere(slope * across + offset);
                self.bases[element] = Ampere(0.0);
                if matches!(what, Element::Capacitor { .. })
                    && capacitors != Capacitors::Held
                    && !self.open[element]
                {
                    self.held[element] = across;
                }
                if matches!(what, Element::Coil { .. }) && !self.open[element] {
                    if capacitors != Capacitors::Held {
                        self.held[element] = self.currents[element].0;
                    }
                    self.junctions[element][0] = across;
                }
            }
        }
    }

    /// The same for a steered leg, whose voltages are already those of now.
    fn take_leg(&mut self, element: usize, leg: &Leg, aims: Aims) {
        let volts = |node: NodeId| self.voltages[node.0 as usize].map_or(0.0, |v| v.0);
        let law = match aims {
            // Where it is by now was found with the rest.
            Aims::After(_) if leg.is_slow() => {
                leg.law(Aims::Held, self.junctions[element][1], 0.0, 0.0)
            }
            _ => leg.law(aims, self.held[element], 0.0, 0.0),
        };
        let found = leg.find(volts, &law);
        let end = found.on.end;
        let past = match end {
            0 => 0.0,
            _ => (found.wants - found.aim) * f64::from(end.signum()) / leg.steering.gain,
        };
        let speed = if leg.is_slow() {
            leg.speed(found.aim, found.wants, end)
        } else {
            0.0
        };
        // How fast these change is known from one step to the next.
        let (was, seconds) = (self.ways[element], self.work.seconds);
        let each = |more: f64, is: bool| {
            if seconds > 0.0 && is {
                more / seconds
            } else {
                0.0
            }
        };
        self.ways[element] = Way {
            speed,
            quickens: if was.speed.abs() < LEAVING && speed.abs() > LEAVING {
                f64::INFINITY
            } else {
                each(speed / was.speed - 1.0, speed * was.speed > 0.0)
            },
            past,
            closing: each(was.past - past, was.past > 0.0 && past > 0.0),
        };
        self.held[element] = found.aim;
        self.bases[element] = Ampere(found.takes);
        let is_higher = leg.high.is_some();
        self.currents[element] = Ampere(if is_higher { found.gives } else { found.takes });
    }

    /// Puts a piece as a solution left it, if one is known that came from
    /// exactly what there is now.
    fn recall(&mut self, index: usize) -> bool {
        let piece = &self.pieces[index];
        let found = piece.known.iter().find(|known| {
            let mut drives = piece.ports.iter().zip(&known.drives);
            let mut from = piece.elements.iter().zip(&known.from);
            drives.all(|(port, drive)| is_same(&self.drives[*port], drive))
                && (!piece.bends
                    || from.all(|(element, from)| {
                        self.junctions[*element].map(f64::to_bits) == from.map(f64::to_bits)
                    }))
        });
        let Some(known) = found else {
            return false;
        };
        for (node, voltage) in piece.nodes.iter().zip(&known.voltages) {
            self.voltages[*node] = *voltage;
        }
        for (at, element) in piece.elements.iter().enumerate() {
            self.junctions[*element] = known.junctions[at];
            self.currents[*element] = known.currents[at];
            self.bases[*element] = known.bases[at];
        }
        true
    }

    /// Keeps the solution a piece is at, which came `from` these junctions.
    fn keep(&mut self, index: usize, from: Vec<[f64; 2]>) {
        let piece = &mut self.pieces[index];
        let of = |all: &[Ampere]| piece.elements.iter().map(|e| all[*e]).collect();
        let known = Known {
            drives: piece.ports.iter().map(|p| self.drives[*p]).collect(),
            from,
            voltages: piece.nodes.iter().map(|n| self.voltages[*n]).collect(),
            junctions: piece.elements.iter().map(|e| self.junctions[*e]).collect(),
            currents: of(&self.currents),
            bases: of(&self.bases),
        };
        if piece.known.len() < KEPT {
            piece.known.push(known);
        } else {
            piece.known[piece.oldest] = known;
            piece.oldest = (piece.oldest + 1) % KEPT;
        }
    }

    fn settle_piece(&mut self, index: usize) -> Result<(), EngineError> {
        self.work.seconds = 0.0;
        let piece = &mut self.pieces[index];
        piece.next = None;
        if !piece.has_memory() {
            if self.recall(index) {
                return Ok(());
            }
            let elements = self.pieces[index].elements.iter();
            let from = elements.map(|e| self.junctions[*e]).collect();
            let rest = self.solve(index, Capacitors::Open, Aims::There)?;
            self.take(index, rest, Capacitors::Open, Aims::There);
            self.keep(index, from);
            return Ok(());
        }
        let is_slow = !piece.slow.is_empty();
        let before = is_slow.then(|| self.kept_junctions(index));
        if self.pieces[index].capacitors.is_empty() {
            return self.steer(index, Capacitors::Open);
        }
        let rest = match self.solve(index, Capacitors::Open, Aims::There) {
            // It has nowhere to rest: an oscillator.
            Err(_) if is_slow => None,
            rest => Some(rest?),
        };
        // Where everything would end up says how far each has to go.
        let solution = &self.work.solution;
        let volts = |node: NodeId| {
            if rest == Some(true) {
                solution[self.row_of[node.0 as usize]]
            } else {
                0.0
            }
        };
        for &capacitor in &self.pieces[index].capacitors {
            let (a, b) = self.netlist.elements[capacitor].nodes();
            let series = match &self.netlist.elements[capacitor] {
                Element::Coil { series, .. } => series.0,
                _ => 1.0,
            };
            self.goals[capacitor] = match rest {
                Some(_) => (volts(a) - volts(b)) / series,
                None => f64::INFINITY,
            };
        }
        // All of it has to be there: a capacitor may only be passing by.
        let is_there = |e: &usize| (self.junctions[*e][1] - self.held[*e]).abs() < ARRIVED;
        let is_there = self.pieces[index].slow.iter().all(is_there);
        if let Some(rest) = rest
            && self.is_at_rest(index)
            && is_there
        {
            self.take(index, rest, Capacitors::Open, Aims::There);
            return Ok(());
        }
        if let Some(before) = before {
            self.put_junctions(index, &before);
            return self.steer(index, Capacitors::Held);
        }
        let now = self.solve(index, Capacitors::Held, Aims::There)?;
        self.take(index, now, Capacitors::Held, Aims::There);
        self.plan(index);
        Ok(())
    }

    fn kept_junctions(&self, index: usize) -> Vec<[f64; 2]> {
        let elements = self.pieces[index].elements.iter();
        elements.map(|e| self.junctions[*e]).collect()
    }

    fn put_junctions(&mut self, index: usize, all: &[[f64; 2]]) {
        for (element, was) in self.pieces[index].elements.iter().zip(all) {
            self.junctions[*element] = *was;
        }
    }

    /// Sees what the steered legs of a piece do from now on, where they are now
    /// and the capacitors with them.
    fn steer(&mut self, index: usize, capacitors: Capacitors) -> Result<(), EngineError> {
        let now = self.solve(index, capacitors, Aims::Held)?;
        self.take(index, now, capacitors, Aims::Held);
        self.seek(index, capacitors);
        Ok(())
    }

    /// Finds where the steered legs of a piece are going, puts them there if
    /// they are as good as there, and plans the next step.
    fn seek(&mut self, index: usize, capacitors: Capacitors) {
        let before = self.kept_junctions(index);
        let found = self.solve(index, capacitors, Aims::There);
        let is_found = found.is_ok();
        let (mut furthest, mut is_toward) = (0.0_f64, true);
        for &slow in &self.pieces[index].slow {
            let left = self.junctions[slow][1] - self.held[slow];
            let speed = self.ways[slow].speed;
            self.goals[slow] = if is_found {
                self.junctions[slow][1]
            } else {
                self.held[slow]
            };
            furthest = furthest.max(left.abs());
            is_toward &= speed * left >= 0.0 || speed.abs() < LEAVING;
        }
        let is_still = self.pieces[index]
            .slow
            .iter()
            .all(|e| self.ways[*e].speed.abs() < LEAVING);
        let arrives = is_toward && (furthest < ARRIVED || is_still);
        if let (Ok(held), true) = (found, arrives) {
            self.take(index, held, capacitors, Aims::There);
            self.pieces[index].is_going = false;
        } else {
            self.put_junctions(index, &before);
            self.pieces[index].is_going = true;
        }
        self.plan(index);
    }

    /// Whether the steered legs of a piece are not where they aim yet.
    fn is_on_its_way(&self, index: usize) -> bool {
        self.pieces[index].is_going
    }

    fn is_at_rest(&self, index: usize) -> bool {
        let mut capacitors = self.pieces[index].capacitors.iter();
        capacitors.all(|&c| {
            let left = (self.goals[c] - self.held[c]).abs();
            let Element::Coil { series, .. } = &self.netlist.elements[c] else {
                return self.open[c] || left < REST;
            };
            let across = self.junctions[c][0] - series.0 * self.held[c];
            let near = (NEARLY * self.goals[c].abs()).max(LITTLE);
            self.open[c] || across.abs() < REST && left < near
        })
    }

    /// How long a step of a piece with a coil is: what all it holds is away
    /// from where it rests, by how fast it all goes, both by the energy in it.
    fn turn(&self, index: usize) -> Option<f64> {
        let (mut away, mut speed) = (0.0, 0.0);
        for &c in &self.pieces[index].capacitors {
            let (each, moves) = match &self.netlist.elements[c] {
                _ if self.open[c] => continue,
                Element::Capacitor { capacitance, .. } => {
                    (capacitance.0, self.currents[c].0 / capacitance.0)
                }
                Element::Coil {
                    inductance, series, ..
                } => {
                    let across = self.junctions[c][0] - series.0 * self.held[c];
                    (inductance.0, across / inductance.0)
                }
                _ => continue,
            };
            // With nowhere to rest, it is counted from nothing.
            let goal = self.goals[c];
            let left = if goal.is_finite() { goal } else { 0.0 } - self.held[c];
            away += each * left * left;
            speed += each * moves * moves;
        }
        (speed > 0.0).then(|| TURN * (away / speed).sqrt())
    }

    /// Finds when the first capacitor will have moved a step, or the first leg
    /// that is on its way.
    fn plan(&mut self, index: usize) {
        let whole = self.pieces[index].capacitors.iter();
        let whole = whole.filter(|capacitor| !self.open[**capacitor]);
        let steps = whole.filter_map(|&c| {
            let Element::Capacitor { capacitance, .. } = &self.netlist.elements[c] else {
                return None;
            };
            let speed = self.currents[c].0.abs() / capacitance.0;
            let way = (self.goals[c] - self.held[c]).abs();
            let step = if way.is_finite() {
                (SHARE * way).max(STEP)
            } else {
                ASTRAY
            };
            (speed > SLOW).then_some(step / speed)
        });
        let legs = self.pieces[index].slow.iter();
        let legs = legs.filter(|leg| self.is_on_its_way(index) && !self.open[**leg]);
        let strides = legs.filter_map(|&leg| {
            let (left, way) = (self.goals[leg] - self.held[leg], self.ways[leg]);
            let speed = way.speed.abs();
            if speed <= LEAVING {
                return None;
            }
            let is_new = way.quickens.is_infinite();
            let near =
                left * way.speed > 0.0 && left.abs() < NEAR && (is_new || way.quickens <= 0.0);
            let seconds = match left * way.speed {
                // It comes to rest, and all of that is one step.
                _ if near => log(2.0 * (left.abs() / ARRIVED).max(1.0)) * left.abs(),
                on if on > 0.0 => (STRIDE * left.abs()).max(LEAST),
                // Away from where it could rest, ever faster.
                _ if left.abs() > ARRIVED / 1e3 => STRIDE * left.abs(),
                _ => FAR,
            } / speed;
            // What feeds itself is soon much faster, and at most this much.
            Some(match &self.netlist.elements[leg] {
                _ if near => seconds,
                Element::Steered { steering, .. } if is_new => {
                    seconds.min(STRIDE / (std::f64::consts::TAU * steering.hertz))
                }
                _ if way.quickens > 0.0 => seconds.min(STRIDE / way.quickens),
                _ => seconds,
            })
        });
        // What is about to leave an end is looked at as it does.
        let steered = self.pieces[index].steered.iter();
        let meets = steered.filter_map(|&leg| {
            let Way { past, closing, .. } = self.ways[leg];
            (past > 0.0 && closing > 0.0).then_some(past / closing)
        });
        let first = if self.pieces[index].has_coil {
            self.turn(index)
        } else {
            steps.min_by(f64::total_cmp)
        };
        let first = strides.chain(first).min_by(f64::total_cmp);
        let first = first.map(|first| meets.fold(first, f64::min));
        // A nanosecond at least, and an hour at most.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let span = |seconds: f64| Span::from_ps((seconds.clamp(SHORTEST, 3_600.0) * 1e12) as u64);
        self.pieces[index].next = first.map(|seconds| self.now + span(seconds));
    }
}

impl Resistive {
    /// Moves a piece by so many seconds, to now.
    fn step(&mut self, index: usize, seconds: f64) -> Result<(), EngineError> {
        self.work.seconds = seconds;
        let step = Capacitors::After(seconds);
        if self.pieces[index].slow.is_empty() {
            let after = self.solve(index, step, Aims::There)?;
            self.take(index, after, step, Aims::There);
            return self.go_on(index);
        }
        let before = self.kept_junctions(index);
        let was_on_its_way = self.is_on_its_way(index);
        let aims = if was_on_its_way {
            Aims::After(seconds)
        } else {
            Aims::There
        };
        let after = self.solve(index, step, aims);
        let follows = was_on_its_way || self.only_follows(index, &before);
        if let (Ok(after), true) = (after, follows) {
            self.take(index, after, step, aims);
        } else {
            // They go somewhere else from here: they stood still until now.
            self.put_junctions(index, &before);
            let after = self.solve(index, step, Aims::Held)?;
            self.take(index, after, step, Aims::Held);
            self.pieces[index].is_going = true;
        }
        if self.is_on_its_way(index) {
            self.work.seconds = 0.0;
            self.seek(index, Capacitors::Held);
            return Ok(());
        }
        self.go_on(index)
    }

    /// Whether the legs of a piece went on from where they were, and did not
    /// leave an end or go far.
    fn only_follows(&self, index: usize, before: &[[f64; 2]]) -> bool {
        let piece = &self.pieces[index];
        let mut all = piece.elements.iter().zip(before);
        all.all(|(element, was)| {
            let is_slow = piece.slow.contains(element);
            let (end, now) = (On::of(was[0]).end, On::of(self.junctions[*element][0]).end);
            let moved = self.junctions[*element][1] - self.held[*element];
            let Element::Steered { steering, .. } = &self.netlist.elements[*element] else {
                return true;
            };
            let most = NEAR.min(EASY * steering.slew * self.work.seconds);
            !is_slow || ((end == 0 || end == now) && moved.abs() < most)
        })
    }

    fn go_on(&mut self, index: usize) -> Result<(), EngineError> {
        if self.is_at_rest(index) {
            self.settle_piece(index)
        } else {
            self.plan(index);
            Ok(())
        }
    }
}

/// A transistor around the junction voltages it was last seen at: the current
/// into its collector and into its base, for each volt from base to emitter, for
/// each from base to collector, and with none.
struct Bent {
    c: [f64; 3],
    b: [f64; 3],
}

impl Bent {
    fn new(model: &TransistorModel, [to_emitter, to_collector]: [f64; 2]) -> Self {
        let junction = |volts: f64| {
            let grown = model.saturation.0 * exp(volts / THERMAL);
            let slope = grown / THERMAL + LEAK;
            (
                slope,
                grown - model.saturation.0 + LEAK * volts - slope * volts,
            )
        };
        let (forward, forward_none) = junction(to_emitter);
        let (backward, backward_none) = junction(to_collector);
        let (gain, reverse) = (1.0 / model.gain, 1.0 / model.reverse_gain);
        Self {
            c: [
                forward,
                -backward * (1.0 + reverse),
                forward_none - backward_none * (1.0 + reverse),
            ],
            b: [
                // It leaks as any other node does, not the gain less.
                forward * gain + LEAK,
                backward * reverse + LEAK,
                forward_none * gain + backward_none * reverse,
            ],
        }
    }
}

impl Bent {
    /// One of a field effect: its channel is the same from both ends, so what
    /// it lets through is what its source sees of the gate less what its drain
    /// does. Its gate only leaks.
    fn by_field(model: &FieldModel, [to_source, to_drain]: [f64; 2]) -> Self {
        let end = |volts: f64| {
            let (slope, amperes) = field(model, volts);
            (slope + LEAK, amperes - slope * volts)
        };
        let (forward, forward_none) = end(to_source);
        let (backward, backward_none) = end(to_drain);
        Self {
            c: [forward, -backward, forward_none - backward_none],
            b: [LEAK, 0.0, 0.0],
        }
    }
}

/// What one end of a channel gives with the gate so many volts over it, and how
/// steeply. Well over the threshold it is half the steepness by the square of
/// what is over, as in textbooks; well under, it falls tenfold each 60 mV; and
/// it is one curve, with no corner for Newton to go around.
fn field(model: &FieldModel, volts: f64) -> (f64, f64) {
    let over = (volts - model.threshold.0) / (2.0 * THERMAL);
    let small = exp(-over.abs());
    let grown = over.max(0.0) + log(1.0 + small);
    let share = if over > 0.0 { 1.0 } else { small } / (1.0 + small);
    let whole = 2.0 * model.steepness * THERMAL;
    (whole * grown * share, whole * THERMAL * grown * grown)
}

/// Keeps Newton from overshooting up the square: from a closed channel the line
/// says nothing of how steep it is further on.
fn climb(threshold: f64, old: f64, new: f64) -> f64 {
    new.min(threshold + 2.0 + 2.0 * (old - threshold).max(0.0))
}

/// Keeps Newton from overshooting up the exponential, as SPICE does.
fn limit(slope: f64, saturation: Ampere, old: f64, new: f64) -> f64 {
    let critical = slope * log(slope / (std::f64::consts::SQRT_2 * saturation.0));
    if new <= critical || (new - old).abs() <= 2.0 * slope {
        return new;
    }
    if old <= 0.0 {
        return slope * log((new / slope).max(1.0));
    }
    let step = 1.0 + (new - old) / slope;
    if step > 0.0 {
        old + slope * log(step)
    } else {
        critical
    }
}

/// Gaussian elimination with partial pivoting, on rows of `size` cells and the
/// right side. `false` when there is no single solution.
fn eliminate(matrix: &mut [f64], size: usize, solution: &mut Vec<f64>) -> bool {
    let width = size + 1;
    for column in 0..size {
        let pivot = (column..size).max_by(|&a, &b| {
            let (a, b) = (a * width + column, b * width + column);
            matrix[a].abs().total_cmp(&matrix[b].abs())
        });
        let Some(pivot) = pivot.filter(|at| matrix[at * width + column].abs() >= 1e-18) else {
            return false;
        };
        let (above, below) = matrix.split_at_mut((column + 1) * width);
        if pivot > column {
            let from = (pivot - column - 1) * width;
            above[column * width..].swap_with_slice(&mut below[from..from + width]);
        }
        let top = &above[column * width + column..];
        for row in below.chunks_exact_mut(width) {
            let row = &mut row[column..];
            let factor = row[0] / top[0];
            if factor != 0.0 {
                for (cell, over) in row.iter_mut().zip(top) {
                    *cell -= factor * over;
                }
            }
        }
    }
    solution.clear();
    solution.resize(size, 0.0);
    for at in (0..size).rev() {
        let row = &matrix[at * width..(at + 1) * width];
        let known: f64 = (at + 1..size).map(|c| row[c] * solution[c]).sum();
        solution[at] = (row[size] - known) / row[at];
    }
    solution.iter().all(|v| v.is_finite())
}

/// The lowest node of the piece `node` is in.
fn find(root: &mut [usize], mut node: usize) -> usize {
    while root[node] != node {
        root[node] = root[root[node]];
        node = root[node];
    }
    node
}

impl Circuit for Resistive {
    fn load(&mut self, at: Time, netlist: &Netlist) -> Result<(), EngineError> {
        for element in &netlist.elements {
            match element {
                Element::Resistor { .. }
                | Element::Diode { .. }
                | Element::Transistor { .. }
                | Element::Field { .. }
                | Element::Capacitor { .. }
                | Element::Coil { .. }
                | Element::Steered { .. }
                | Element::Sunk { .. } => {}
                other => return Err(EngineError::Unsupported(format!("{other:?}"))),
            }
        }
        let nodes = netlist.nodes as usize;
        // Nodes joined by an element are in one piece: the lowest index names it.
        let mut root: Vec<usize> = (0..nodes).collect();
        for element in &netlist.elements {
            let (a, b) = element.nodes();
            for other in element.others().chain([b]) {
                let a = find(&mut root, a.0 as usize);
                let b = find(&mut root, other.0 as usize);
                root[a.max(b)] = a.min(b);
            }
        }
        self.pieces.clear();
        self.piece_of = vec![0; nodes];
        self.row_of = vec![0; nodes];
        for node in 0..nodes {
            let top = find(&mut root, node);
            if top == node {
                self.piece_of[node] = self.pieces.len();
                self.pieces.push(Piece {
                    dirty: true,
                    ..Piece::default()
                });
            } else {
                self.piece_of[node] = self.piece_of[top];
            }
            let piece = &mut self.pieces[self.piece_of[node]];
            self.row_of[node] = piece.nodes.len();
            piece.nodes.push(node);
        }
        for (index, element) in netlist.elements.iter().enumerate() {
            let piece = self.piece_of[element.nodes().0.0 as usize];
            self.pieces[piece].elements.push(index);
            self.pieces[piece].bends |= element.bends();
            if matches!(element, Element::Capacitor { .. } | Element::Coil { .. }) {
                self.pieces[piece].capacitors.push(index);
            }
            self.pieces[piece].has_coil |= matches!(element, Element::Coil { .. });
            if let Element::Steered { steering, .. } = element {
                self.pieces[piece].steered.push(index);
                if steering.hertz.is_finite() {
                    self.pieces[piece].slow.push(index);
                }
            }
        }
        for (index, node) in netlist.ports.iter().enumerate() {
            self.pieces[self.piece_of[node.0 as usize]]
                .ports
                .push(index);
        }
        let pieces = 0..self.pieces.len();
        self.dirty = pieces.clone().collect();
        let has_memory = |piece: &usize| self.pieces[*piece].has_memory();
        self.moving = pieces.filter(has_memory).collect();
        self.now = at;
        self.drives = vec![Drive::HighZ; netlist.ports.len()];
        self.voltages = vec![None; nodes];
        self.junctions = vec![[0.0; 2]; netlist.elements.len()];
        self.bases = vec![Ampere(0.0); netlist.elements.len()];
        self.held = vec![0.0; netlist.elements.len()];
        self.goals = vec![0.0; netlist.elements.len()];
        self.ways = vec![Way::default(); netlist.elements.len()];
        self.open = vec![false; netlist.elements.len()];
        self.currents = vec![Ampere(0.0); netlist.elements.len()];
        self.netlist = netlist.clone();
        Ok(())
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        let moving = self.moving.iter();
        moving.filter_map(|piece| self.pieces[*piece].next).min()
    }

    fn advance(&mut self, to: Time) -> Result<(), EngineError> {
        let seconds = (to - self.now).as_secs_f64();
        self.now = to;
        if seconds <= 0.0 {
            return Ok(());
        }
        for at in 0..self.moving.len() {
            let index = self.moving[at];
            if self.pieces[index].next.is_none() {
                continue;
            }
            self.step(index, seconds)?;
        }
        Ok(())
    }

    fn change(&mut self, change: Change) -> Result<(), EngineError> {
        let node = match change {
            Change::Drive { port, drive } => {
                self.drives[port.0 as usize] = drive;
                self.netlist.ports[port.0 as usize]
            }
            Change::Resistance {
                element,
                resistance: new,
            } => {
                let element = &mut self.netlist.elements[element.0 as usize];
                let Element::Resistor { resistance, a, .. } = element else {
                    return Err(EngineError::Unsupported("only a resistor changes".into()));
                };
                let is_other = resistance.0.to_bits() != new.0.to_bits();
                *resistance = new;
                let node = *a;
                if is_other {
                    let piece = &mut self.pieces[self.piece_of[node.0 as usize]];
                    (piece.known, piece.oldest) = (Vec::new(), 0);
                }
                node
            }
            Change::Aim { element, volts } => {
                let at = element.0 as usize;
                let Element::Steered { out, steering, .. } = &mut self.netlist.elements[at] else {
                    return Err(EngineError::Unsupported("only a steered leg aims".into()));
                };
                let is_other = steering.volts.0.to_bits() != volts.0.to_bits();
                steering.volts = volts;
                let node = *out;
                if is_other {
                    let piece = &mut self.pieces[self.piece_of[node.0 as usize]];
                    (piece.known, piece.oldest) = (Vec::new(), 0);
                }
                node
            }
            Change::Open { element, is_open } => {
                let at = element.0 as usize;
                let node = self.netlist.elements[at].nodes().0;
                if std::mem::replace(&mut self.open[at], is_open) != is_open {
                    // It starts again from nothing, and what was known is of
                    // another circuit.
                    self.junctions[at] = [0.0; 2];
                    let piece = &mut self.pieces[self.piece_of[node.0 as usize]];
                    (piece.known, piece.oldest) = (Vec::new(), 0);
                }
                node
            }
            other => return Err(EngineError::Unsupported(format!("{other:?}"))),
        };
        let index = self.piece_of[node.0 as usize];
        if !std::mem::replace(&mut self.pieces[index].dirty, true) {
            self.dirty.push(index);
        }
        Ok(())
    }

    fn settle(&mut self) -> Result<(), EngineError> {
        while let Some(index) = self.dirty.pop() {
            self.pieces[index].dirty = false;
            self.settle_piece(index)?;
        }
        Ok(())
    }

    fn piece(&self, node: NodeId) -> u32 {
        let piece = self.piece_of.get(node.0 as usize);
        piece.map_or(0, |piece| u32::try_from(*piece).unwrap_or(0))
    }

    fn voltage(&self, node: NodeId) -> Option<Volt> {
        self.voltages.get(node.0 as usize).copied().flatten()
    }

    fn current(&self, element: ElementId) -> Ampere {
        self.currents[element.0 as usize]
    }

    fn base_current(&self, element: ElementId) -> Ampere {
        self.bases[element.0 as usize]
    }

    fn port_current(&self, port: PortId) -> Ampere {
        let node = self.netlist.ports[port.0 as usize];
        match (self.drives[port.0 as usize], self.voltage(node)) {
            (
                Drive::Source {
                    voltage,
                    resistance,
                },
                Some(node),
            ) => (voltage - node) / resistance,
            _ => Ampere(0.0),
        }
    }

    fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), EngineError> {
        if !self.dirty.is_empty() {
            return Err(EngineError::Failed("the circuit is not settled".into()));
        }
        self.save(to);
        Ok(())
    }

    fn rewind(&mut self, from: &mut &[u8]) -> Result<(), EngineError> {
        Ok(self.restore(from)?)
    }
}

#[cfg(test)]
mod tests {
    use protobench_contracts::{DiodeModel, Farad, Henry, Ohm};

    use super::*;

    fn source(volts: f64, ohms: f64) -> Drive {
        Drive::Source {
            voltage: Volt(volts),
            resistance: Ohm(ohms),
        }
    }

    fn solved(nodes: u32, elements: Vec<Element>, drives: &[(u32, Drive)]) -> Resistive {
        let mut circuit = Resistive::new();
        let ports = drives.iter().map(|&(node, _)| NodeId(node)).collect();
        let netlist = Netlist {
            nodes,
            elements,
            ports,
        };
        circuit.load(Time::ZERO, &netlist).unwrap();
        for (port, &(_, drive)) in (0..).zip(drives) {
            let port = PortId(port);
            circuit.change(Change::Drive { port, drive }).unwrap();
        }
        circuit.settle().unwrap();
        circuit
    }

    fn resistor(a: u32, b: u32, ohms: f64) -> Element {
        Element::Resistor {
            a: NodeId(a),
            b: NodeId(b),
            resistance: Ohm(ohms),
        }
    }

    const RED: DiodeModel = DiodeModel {
        saturation: Ampere(1.5e-17),
        emission: 2.0,
        series: Ohm(5.0),
    };

    fn led(anode: u32, cathode: u32) -> Element {
        Element::Diode {
            anode: NodeId(anode),
            cathode: NodeId(cathode),
            model: RED,
        }
    }

    #[test]
    fn a_divider_on_one_node() {
        let drives = [
            (0, source(5.0, 1e3)),
            (0, source(0.0, 1e3)),
            (0, Drive::HighZ),
        ];
        let circuit = solved(1, vec![], &drives);
        assert_eq!(circuit.voltage(NodeId(0)), Some(Volt(2.5)));
        assert!((circuit.port_current(PortId(0)).0 - 0.0025).abs() < 1e-12);
        assert_eq!(circuit.port_current(PortId(2)), Ampere(0.0));
    }

    #[test]
    fn alone_it_sees_its_own_voltage_and_no_current() {
        let circuit = solved(1, vec![], &[(0, source(5.0, 35_000.0))]);
        assert_eq!(circuit.voltage(NodeId(0)), Some(Volt(5.0)));
        assert_eq!(circuit.port_current(PortId(0)), Ampere(0.0));
    }

    #[test]
    fn a_net_nobody_drives_floats_even_behind_a_resistor() {
        let circuit = solved(2, vec![resistor(0, 1, 220.0)], &[(0, Drive::HighZ)]);
        assert_eq!(circuit.voltage(NodeId(1)), None);
    }

    #[test]
    fn an_led_obeys_shockley_and_kirchhoff() {
        // 5 V through 25 Ω, 220 Ω and the LED to ground.
        let elements = vec![resistor(0, 1, 220.0), led(1, 2)];
        let circuit = solved(
            3,
            elements,
            &[(0, source(5.0, 25.0)), (2, source(0.0, 0.01))],
        );
        let current = circuit.current(ElementId(1)).0;
        assert!((0.012..0.014).contains(&current), "{current} A");
        for other in [
            circuit.current(ElementId(0)),
            circuit.port_current(PortId(0)),
            -circuit.port_current(PortId(1)),
        ] {
            assert!((other.0 - current).abs() < 1e-9);
        }
        let across = circuit.voltage(NodeId(1)).unwrap() - circuit.voltage(NodeId(2)).unwrap();
        let junction = across.0 - current * RED.series.0;
        let shockley = RED.saturation.0 * (exp(junction / (RED.emission * THERMAL)) - 1.0);
        assert!((shockley / current - 1.0).abs() < 1e-6);
    }

    #[test]
    fn what_is_held_by_a_leak_alone_is_still_when_only_rounding_moves_it() {
        // A digit with no ground, some of its segments pulled up: nothing goes
        // through the joint of its two middle legs, and it moves with them.
        let mut most = 0;
        for volts in [3.3, 4.5, 5.0] {
            for (up, floating) in (1..5).flat_map(|up| (0..5).map(move |more| (up, more))) {
                let (middle, other) = (up + floating, up + floating + 1);
                let mut elements: Vec<_> = (0..middle).map(|leg| led(leg, middle)).collect();
                elements.push(resistor(middle, other, 0.01));
                elements.push(led(other + 1, other));
                let mut drives: Vec<_> = (0..up).map(|leg| (leg, source(volts, 35e3))).collect();
                drives.push((other + 1, source(0.0, 25.0)));
                let before = crate::math::ROUNDS.get();
                let circuit = solved(other + 2, elements, &drives);
                most = most.max(crate::math::ROUNDS.get() - before);
                let at = |node| circuit.voltage(NodeId(node)).unwrap().0;
                // It takes a leak to hold it: far less than lights a segment.
                assert!((volts - 1.5..volts - 0.2).contains(&at(middle)));
                assert!((at(middle) - at(other)).abs() < 1e-9);
            }
        }
        // Rounding alone would go on for all of the 200 there may be.
        assert!(most < 40, "{most}");
    }

    #[test]
    fn an_led_blocks_backwards() {
        let elements = vec![resistor(0, 1, 220.0), led(2, 1)];
        let circuit = solved(
            3,
            elements,
            &[(0, source(5.0, 25.0)), (2, source(0.0, 0.01))],
        );
        assert!(circuit.current(ElementId(1)).0.abs() < 1e-9);
    }

    fn capacitor(a: u32, b: u32, farads: f64) -> Element {
        Element::Capacitor {
            a: NodeId(a),
            b: NodeId(b),
            capacitance: Farad(farads),
        }
    }

    #[test]
    fn a_capacitor_charges_as_on_paper_and_rests() {
        // 1 kΩ in all and 1 µF: a millisecond.
        let elements = vec![resistor(0, 1, 975.0), capacitor(1, 2, 1e-6)];
        let drives = [(0, source(5.0, 25.0)), (2, source(0.0, 1e-3))];
        let mut circuit = solved(3, elements, &drives);
        assert!((circuit.current(ElementId(1)).0 - 0.005).abs() < 1e-5);
        let mut events = 0;
        while let Some(at) = circuit.next_event() {
            circuit.advance(at).unwrap();
            events += 1;
            let paper = 5.0 * (1.0 - exp(-(at - Time::ZERO).as_secs_f64() / 1e-3));
            let volts = circuit.voltage(NodeId(1)).unwrap().0;
            assert!((volts - paper).abs() < 0.01, "{volts} V, not {paper} V");
        }
        assert!((20..200).contains(&events), "{events} events");
        assert!((circuit.voltage(NodeId(1)).unwrap().0 - 5.0).abs() < 1e-3);
        assert!(circuit.current(ElementId(1)).0.abs() < 1e-9);

        // Let go, it keeps its charge, with nothing to take it.
        let let_go = Change::Drive {
            port: PortId(0),
            drive: Drive::HighZ,
        };
        circuit.change(let_go).unwrap();
        circuit.settle().unwrap();
        let later = circuit.now() + Span::from_ms(100);
        circuit.advance(later).unwrap();
        assert!((circuit.voltage(NodeId(1)).unwrap().0 - 5.0).abs() < 0.01);
    }

    fn coil(a: u32, b: u32, henries: f64, ohms: f64) -> Element {
        Element::Coil {
            a: NodeId(a),
            b: NodeId(b),
            inductance: Henry(henries),
            series: Ohm(ohms),
        }
    }

    /// Goes on for so many seconds from where it is, and tells how many steps
    /// it took. `see` is told when each is, from then.
    fn goes(circuit: &mut Resistive, seconds: f64, mut see: impl FnMut(f64, &Resistive)) -> u32 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let span = Span::from_ps((seconds * 1e12).round() as u64);
        let (from, mut steps) = (circuit.now(), 0);
        while let Some(at) = circuit.next_event().filter(|at| *at < from + span) {
            circuit.advance(at).unwrap();
            steps += 1;
            see((at - from).as_secs_f64(), circuit);
        }
        circuit.advance(from + span).unwrap();
        see(seconds, circuit);
        steps
    }

    fn drives(circuit: &mut Resistive, port: u32, drive: Drive) {
        let port = PortId(port);
        circuit.change(Change::Drive { port, drive }).unwrap();
        circuit.settle().unwrap();
    }

    #[test]
    fn the_current_of_a_coil_grows_as_on_paper_and_rests() {
        // 10 mH and 100 Ω in all: a tenth of a millisecond, and 50 mA.
        let elements = vec![resistor(0, 1, 75.0), coil(1, 2, 1e-2, 20.0)];
        let ends = [(0, source(5.0, 4.99)), (2, source(0.0, 0.01))];
        let mut circuit = solved(3, elements, &ends);
        let amps = |c: &Resistive| c.current(ElementId(1)).0;
        assert!(amps(&circuit).abs() < 1e-5, "{}", amps(&circuit));
        // All the voltage is across it at first.
        assert!((circuit.voltage(NodeId(1)).unwrap().0 - 5.0).abs() < 1e-3);
        let steps = goes(&mut circuit, 2e-3, |at, c| {
            let paper = 0.05 * (1.0 - (-at / 1e-4).exp());
            assert!((amps(c) - paper).abs() < 5e-5, "{at} s: {}", amps(c));
        });
        assert!(steps < 120, "{steps} steps");
        assert!((amps(&circuit) - 0.05).abs() < 1e-7);
        assert_eq!(circuit.next_event(), None);
    }

    #[test]
    fn a_coil_and_a_capacitor_ring_at_their_hertz_and_die_out() {
        // 10 mH and 1 µF: 1.59 kHz, and half of it gone every 1.39 ms by 10 Ω.
        let (henries, farads, ohms) = (1e-2, 1e-6, 10.0);
        let elements = vec![coil(0, 1, henries, ohms - 0.02), capacitor(1, 2, farads)];
        let ends = [(0, source(5.0, 0.01)), (2, source(0.0, 0.01))];
        let mut circuit = solved(3, elements, &ends);
        let dies = ohms / (2.0 * henries);
        let turns = (1.0 / (henries * farads) - dies * dies).sqrt();
        let steps = goes(&mut circuit, 30e-3, |at, c| {
            let (sin, cos) = (turns * at).sin_cos();
            let paper = 5.0 * (1.0 - (-dies * at).exp() * (cos + dies / turns * sin));
            let is = c.voltage(NodeId(1)).unwrap().0;
            assert!((is - paper).abs() < 0.06, "{at} s: {is}, on paper {paper}");
        });
        assert_eq!(circuit.next_event(), None, "after {steps} steps");
        assert!(steps < 3_000, "{steps} steps");
    }

    #[test]
    fn a_coil_let_go_goes_on_through_its_diode_or_pushes_as_high_as_it_has_to() {
        for has_diode in [true, false] {
            // 50 mA out of a pin, that lets go; and 47 kΩ of its own beside it.
            let mut elements = vec![coil(0, 1, 1e-2, 75.0), resistor(0, 1, 47e3)];
            if has_diode {
                elements.push(led(1, 0));
            }
            let ends = [(0, source(5.0, 25.0)), (1, source(0.0, 0.01))];
            let mut circuit = solved(2, elements, &ends);
            goes(&mut circuit, 5e-3, |_, _| ());
            let amps = |c: &Resistive| c.current(ElementId(0)).0;
            let from = amps(&circuit);
            assert!((from - 0.05).abs() < 1e-3, "{from}");
            drives(&mut circuit, 0, Drive::HighZ);
            // What goes through it does not change at once.
            assert!((amps(&circuit) / from - 1.0).abs() < 1e-3);
            let under = -circuit.voltage(NodeId(0)).unwrap().0;
            if has_diode {
                assert!((1.0..3.0).contains(&under), "{under} V");
            } else {
                assert!((under / (from * 47e3) - 1.0).abs() < 0.01, "{under} V");
            }
            let mut last = from;
            let steps = goes(&mut circuit, 5e-3, |at, c| {
                assert!(
                    (-1e-6..=last + 1e-9).contains(&amps(c)),
                    "{at} s: {}",
                    amps(c)
                );
                last = amps(c);
            });
            assert!(last.abs() < 2e-6, "{last}");
            assert!(steps < 400, "{steps} steps");
        }
    }

    #[test]
    fn a_coil_cut_by_a_switch_ends_and_does_not_go_back_and_forth() {
        // It ends in 10 ps, which is no step: a contact that opens.
        let elements = vec![resistor(0, 1, 100.0), coil(1, 2, 1e-2, 20.0)];
        let ends = [(0, source(5.0, 0.01)), (2, source(0.0, 0.01))];
        let mut circuit = solved(3, elements, &ends);
        goes(&mut circuit, 5e-3, |_, _| ());
        let amps = |c: &Resistive| c.current(ElementId(1)).0;
        let element = ElementId(0);
        let resistance = Ohm(1e9);
        circuit
            .change(Change::Resistance {
                element,
                resistance,
            })
            .unwrap();
        circuit.settle().unwrap();
        let steps = goes(&mut circuit, 1e-3, |at, c| {
            assert!((-1e-6..0.05).contains(&amps(c)), "{at} s: {}", amps(c));
        });
        assert!(steps < 50, "{steps} steps");
        assert!(amps(&circuit).abs() < 1e-6);
    }

    #[test]
    fn a_coil_goes_back_in_time_to_the_last_bit() {
        let elements = vec![coil(0, 1, 1e-2, 10.0), capacitor(1, 2, 1e-6)];
        let ends = [(0, source(5.0, 0.01)), (2, source(0.0, 0.01))];
        let mut circuit = solved(3, elements, &ends);
        goes(&mut circuit, 1e-3, |_, _| ());
        let mut kept = Vec::new();
        circuit.snapshot(&mut kept).unwrap();
        let after = |c: &mut Resistive| {
            goes(c, 1e-3, |_, _| ());
            (c.current(ElementId(0)).0.to_bits(), c.next_event())
        };
        let first = after(&mut circuit);
        circuit.rewind(&mut &kept[..]).unwrap();
        assert_eq!(after(&mut circuit), first);
    }

    fn opened(circuit: &mut Resistive, element: u32, is_open: bool) {
        let element = ElementId(element);
        circuit.change(Change::Open { element, is_open }).unwrap();
        circuit.settle().unwrap();
    }

    #[test]
    fn what_is_open_lets_nothing_through_until_it_is_whole_again() {
        let elements = vec![resistor(0, 1, 220.0), led(1, 2)];
        let drives = [(0, source(5.0, 25.0)), (2, source(0.0, 0.01))];
        for burned in [0, 1] {
            let mut circuit = solved(3, elements.clone(), &drives);
            let before = circuit.current(ElementId(1)).0;
            assert!(before > 0.005);
            opened(&mut circuit, burned, true);
            assert!(circuit.current(ElementId(0)).0.abs() < 1e-8);
            assert!(circuit.current(ElementId(1)).0.abs() < 1e-8);
            // An LED that is open holds nothing back: all of it is across it.
            let volts = circuit.voltage(NodeId(1)).unwrap().0;
            assert!(burned == 0 || volts > 4.9, "{volts} V");
            opened(&mut circuit, burned, false);
            assert!((circuit.current(ElementId(1)).0 - before).abs() < 1e-6);
        }
    }

    #[test]
    fn an_open_transistor_takes_nothing_by_any_leg() {
        let model = TransistorModel {
            saturation: Ampere(1e-14),
            gain: 200.0,
            reverse_gain: 3.0,
        };
        let npn = Element::Transistor {
            collector: NodeId(1),
            base: NodeId(3),
            emitter: NodeId(2),
            model,
        };
        let elements = vec![resistor(0, 1, 220.0), npn, resistor(4, 3, 1_000.0)];
        let drives = [
            (0, source(5.0, 25.0)),
            (2, source(0.0, 0.01)),
            (4, source(5.0, 25.0)),
        ];
        let mut circuit = solved(5, elements, &drives);
        assert!(circuit.current(ElementId(1)).0 > 0.01);
        assert!(circuit.base_current(ElementId(1)).0 > 1e-3);
        opened(&mut circuit, 1, true);
        assert!(circuit.current(ElementId(1)).0.abs() < 1e-8);
        assert!(circuit.base_current(ElementId(1)).0.abs() < 1e-8);
        assert!(circuit.current(ElementId(2)).0.abs() < 1e-8);
        opened(&mut circuit, 1, false);
        assert!(circuit.current(ElementId(1)).0 > 0.01);
    }

    #[test]
    fn an_open_capacitor_no_longer_moves() {
        let elements = vec![resistor(0, 1, 975.0), capacitor(1, 2, 1e-6)];
        let drives = [(0, source(5.0, 25.0)), (2, source(0.0, 1e-3))];
        let mut circuit = solved(3, elements, &drives);
        assert!(circuit.next_event().is_some());
        opened(&mut circuit, 1, true);
        assert_eq!(circuit.next_event(), None);
        assert!((circuit.voltage(NodeId(1)).unwrap().0 - 5.0).abs() < 1e-3);
        // Whole, it goes on from the charge it had: none.
        opened(&mut circuit, 1, false);
        assert!(circuit.voltage(NodeId(1)).unwrap().0 < 0.1);
        assert!(circuit.next_event().is_some());
    }

    #[test]
    fn a_capacitor_with_a_loose_leg_stops_nothing() {
        let elements = vec![
            resistor(0, 1, 100.0),
            capacitor(1, 2, 1e-4),
            capacitor(3, 4, 1e-7),
        ];
        let circuit = solved(5, elements, &[(0, source(5.0, 25.0))]);
        assert_eq!(circuit.next_event(), None);
        assert!((circuit.voltage(NodeId(1)).unwrap().0 - 5.0).abs() < 1e-3);
    }

    #[test]
    fn what_is_known_is_what_would_be_solved_again_to_the_last_bit() {
        let model = TransistorModel {
            saturation: Ampere(1e-14),
            gain: 200.0,
            reverse_gain: 3.0,
        };
        let npn = Element::Transistor {
            collector: NodeId(3),
            base: NodeId(4),
            emitter: NodeId(5),
            model,
        };
        // Two lights and a transistor on one ground, a divider by itself.
        let elements = vec![
            resistor(0, 1, 220.0),
            led(1, 5),
            resistor(2, 3, 100.0),
            npn,
            resistor(6, 4, 1_000.0),
            resistor(7, 8, 470.0),
        ];
        let drives: Vec<_> = [0, 2, 5, 6, 7, 8].map(|n| (n, source(0.0, 25.0))).into();
        let mut knows = solved(9, elements.clone(), &drives);
        let mut solves = solved(9, elements, &drives);
        assert_ne!(knows.piece(NodeId(0)), knows.piece(NodeId(7)));
        assert_eq!(knows.piece(NodeId(0)), knows.piece(NodeId(6)));
        let bits = |circuit: &Resistive| {
            let volts = circuit.voltages.iter().map(|v| v.map(|v| v.0.to_bits()));
            let amperes = circuit.currents.iter().chain(&circuit.bases);
            let inside = circuit.junctions.as_flattened().iter();
            (
                volts.collect::<Vec<_>>(),
                amperes.map(|i| i.0.to_bits()).collect::<Vec<_>>(),
                inside.map(|v| v.to_bits()).collect::<Vec<_>>(),
            )
        };
        let mut random = 0x9e37_79b9_u32;
        for step in 0..5_000 {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            let port = PortId(random >> 8 & 7);
            let change = match (port.0, random >> 12 & 7) {
                // Now and then a knob turns, or is told to be where it is.
                (6.., n) => Change::Resistance {
                    element: ElementId(if n & 1 == 0 { 0 } else { 5 }),
                    resistance: Ohm(if step % 97 < 9 { 330.0 } else { 220.0 }),
                },
                (_, 0) => Change::Drive {
                    port,
                    drive: Drive::HighZ,
                },
                (_, n) => Change::Drive {
                    port,
                    drive: source(if n & 1 == 0 { 0.0 } else { 5.0 }, 25.0),
                },
            };
            for circuit in [&mut knows, &mut solves] {
                circuit.change(change).unwrap();
            }
            for piece in &mut solves.pieces {
                piece.known.clear();
            }
            knows.settle().unwrap();
            solves.settle().unwrap();
            assert_eq!(bits(&knows), bits(&solves), "step {step}: {change:?}");
        }
        assert!(knows.pieces.iter().all(|piece| piece.known.len() <= KEPT));
    }

    /// What a sweep of an LED and of a transistor comes to, and how often the
    /// solver went around for it.
    fn sweep() -> (Vec<f64>, u64) {
        let npn = || Element::Transistor {
            collector: NodeId(1),
            base: NodeId(2),
            emitter: NodeId(3),
            model: TransistorModel {
                saturation: Ampere(1e-14),
                gain: 200.0,
                reverse_gain: 3.0,
            },
        };
        let before = crate::math::ROUNDS.get();
        let mut found = Vec::new();
        for tenth in -50..=120 {
            let volts = f64::from(tenth) / 10.0;
            for ohms in [47.0, 220.0, 1_000.0, 10_000.0] {
                let ground = (3, source(0.0, 0.01));
                let lit = [(1, source(volts, 25.0)), ground];
                let lit = solved(4, vec![led(1, 2), resistor(2, 3, ohms)], &lit);
                let on = [(1, source(5.0, ohms)), (2, source(volts, 10_000.0)), ground];
                let on = solved(4, vec![npn()], &on);
                for at in [lit.voltage(NodeId(2)), on.voltage(NodeId(1))] {
                    found.push(at.unwrap().0);
                }
            }
        }
        (found, crate::math::ROUNDS.get() - before)
    }

    #[test]
    fn the_same_functions_everywhere_take_no_more_rounds_than_those_of_the_system() {
        let (volts, rounds) = sweep();
        let (of_the_system, theirs) = crate::math::of_the_system(sweep);
        let furthest = volts.iter().zip(&of_the_system);
        let furthest = furthest.fold(0.0, |most, (a, b)| f64::max(most, (a - b).abs()));
        // Straight to the log, where a test that passes shows nothing.
        let said = std::io::Write::write_fmt(
            &mut std::io::stderr(),
            format_args!(
                "{} circuits: {rounds} rounds, and {theirs} with the functions of this system; \
                 {furthest:e} V between them at most\n",
                volts.len(),
            ),
        );
        said.unwrap();
        assert!(furthest < TOLERANCE, "{furthest} V");
        assert!(rounds <= theirs + theirs / 100, "{rounds}, not {theirs}");
    }

    fn mosfet(drain: u32, gate: u32, source: u32, model: FieldModel) -> Element {
        Element::Field {
            drain: NodeId(drain),
            gate: NodeId(gate),
            source: NodeId(source),
            model,
        }
    }

    /// A small one, 2 V and a tenth of an ampere for each volt squared.
    const SMALL: FieldModel = FieldModel {
        threshold: Volt(2.0),
        steepness: 0.1,
    };

    /// A load from so many volts to the drain, and a pin at so many on the gate.
    fn switched(model: FieldModel, fed: f64, load: f64, gate: Drive) -> Resistive {
        let elements = vec![resistor(0, 1, load), mosfet(1, 2, 3, model)];
        let drives = [(0, source(fed, 0.05)), (2, gate), (3, source(0.0, 0.05))];
        solved(4, elements, &drives)
    }

    #[test]
    fn a_field_effect_transistor_lets_through_what_its_gate_says() {
        let amps = |c: &Resistive| c.current(ElementId(1)).0;
        let left = |c: &Resistive| {
            let at = |n| c.voltage(NodeId(n)).unwrap().0;
            at(1) - at(3)
        };
        for over in [0.5, 1.0, 2.0] {
            // With volts to spare it is half the steepness by the square, of
            // what its source, a little over the ground, leaves of them.
            let open = switched(SMALL, 12.0, 1.0, source(2.0 + over, 25.0));
            let over = over - amps(&open) * 0.05;
            let paper = SMALL.steepness / 2.0 * over * over;
            assert!((amps(&open) / paper - 1.0).abs() < 1e-3, "{over} V over");
        }
        // With a load that asks for little, a resistance: one over steepness by
        // what is over.
        let closed = switched(SMALL, 5.0, 10_000.0, source(5.0, 25.0));
        let ohms = left(&closed) / amps(&closed);
        assert!((ohms * SMALL.steepness * 3.0 - 1.0).abs() < 1e-3, "{ohms}");
        // Closed, nothing; and its gate takes nothing at any time.
        let off = switched(SMALL, 5.0, 100.0, source(0.0, 25.0));
        assert!(amps(&off).abs() < 1e-8);
        for one in [closed, off] {
            assert!(one.base_current(ElementId(1)).0.abs() < 1e-8);
        }
        // A gate that nobody holds is at its source.
        assert!(amps(&switched(SMALL, 5.0, 100.0, Drive::HighZ)).abs() < 1e-8);
    }

    #[test]
    fn a_gate_that_holds_a_charge_keeps_it_open_when_the_pin_lets_go() {
        // 220 Ω and 25 of the pin into 1 nF: 1.1 V, its threshold less a
        // little, take 61 ns.
        let model = FieldModel {
            threshold: Volt(1.1),
            steepness: 15.0,
        };
        let elements = vec![
            resistor(0, 1, 100.0),
            mosfet(1, 2, 3, model),
            capacitor(2, 3, 1e-9),
            resistor(4, 2, 220.0),
        ];
        let drives = [
            (0, source(5.0, 0.05)),
            (3, source(0.0, 0.05)),
            (4, source(0.0, 25.0)),
        ];
        let mut circuit = solved(5, elements, &drives);
        let amps = |c: &Resistive| c.current(ElementId(1)).0;
        let go = |circuit: &mut Resistive, drive, nanos: u64| {
            circuit
                .change(Change::Drive {
                    port: PortId(2),
                    drive,
                })
                .unwrap();
            circuit.settle().unwrap();
            let end = circuit.now() + Span::from_ns(nanos);
            while let Some(next) = circuit.next_event().filter(|next| *next < end) {
                circuit.advance(next).unwrap();
            }
            circuit.advance(end).unwrap();
        };
        go(&mut circuit, source(5.0, 25.0), 30);
        assert!(amps(&circuit) < 1e-6);
        go(&mut circuit, source(5.0, 25.0), 50);
        assert!(amps(&circuit) > 0.04, "{} A", amps(&circuit));
        go(&mut circuit, source(5.0, 25.0), 5_000);
        go(&mut circuit, Drive::HighZ, 10_000_000);
        assert!(amps(&circuit) > 0.049);
        go(&mut circuit, source(0.0, 25.0), 5_000);
        assert!(amps(&circuit) < 1e-6);
    }

    #[test]
    fn a_field_effect_transistor_has_an_answer_wherever_it_is_put() {
        let strong = FieldModel {
            threshold: Volt(1.5),
            steepness: 15.0,
        };
        let before = crate::math::ROUNDS.get();
        let mut count = 0;
        for model in [SMALL, strong] {
            for gate in [-12.0, 0.0, 1.4, 1.6, 2.0, 2.2, 3.3, 5.0, 12.0] {
                for load in [0.5, 10.0, 220.0, 1e4, 1e6] {
                    // The other way around too, and following its gate.
                    for fed in [-12.0, 0.0, 5.0, 24.0] {
                        let on = switched(model, fed, load, source(gate, 25.0));
                        let through = on.current(ElementId(0)).0 - on.current(ElementId(1)).0;
                        assert!(
                            through.abs() < 1e-7,
                            "{gate} V, {load} Ω, {fed} V: {through}"
                        );
                        let elements = vec![mosfet(0, 2, 1, model), resistor(1, 3, load)];
                        let drives = [
                            (0, source(fed, 0.05)),
                            (2, source(gate, 25.0)),
                            (3, source(0.0, 0.05)),
                        ];
                        let follows = solved(4, elements, &drives);
                        let volts = follows.voltage(NodeId(1)).unwrap().0;
                        let most = (gate - model.threshold.0).max(0.0) + 0.3;
                        assert!(volts <= most, "{gate} V, {load} Ω, {fed} V: {volts}");
                        count += 2;
                    }
                }
            }
        }
        let rounds = crate::math::ROUNDS.get() - before;
        assert!(rounds < 20 * count, "{rounds} for {count}");
    }

    #[test]
    fn a_transistor_lets_through_what_its_base_asks() {
        let model = TransistorModel {
            saturation: Ampere(1e-14),
            gain: 200.0,
            reverse_gain: 3.0,
        };
        let npn = Element::Transistor {
            collector: NodeId(1),
            base: NodeId(2),
            emitter: NodeId(3),
            model,
        };
        let with = |load: f64, base: f64, volts: f64| {
            let elements = vec![resistor(0, 1, load), npn, resistor(4, 2, base)];
            let drives = [
                (0, source(5.0, 0.05)),
                (3, source(0.0, 0.05)),
                (4, source(volts, 25.0)),
            ];
            solved(5, elements, &drives)
        };
        let amps = |c: &Resistive| c.current(ElementId(1)).0;
        let base = |c: &Resistive| c.base_current(ElementId(1)).0;
        // With room to spare, the gain says it all.
        let open = with(10.0, 100e3, 5.0);
        assert!((amps(&open) / base(&open) - 200.0).abs() < 1.0);
        // With a heavier load it goes as low as it can: a closed switch.
        let closed = with(100.0, 1_000.0, 5.0);
        let left = closed.voltage(NodeId(1)).unwrap().0;
        assert!((0.0..0.25).contains(&left), "{left} V");
        assert!((amps(&closed) - 0.048).abs() < 0.002);
        // And with nothing on the base, nothing.
        let off = with(100.0, 1_000.0, 0.0);
        assert!(amps(&off).abs() < 1e-9);
    }
}
