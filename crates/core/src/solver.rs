//! The solver the bench uses unless told otherwise: resistors, contacts,
//! diodes, transistors and capacitors. It solves by nodal analysis, one
//! connected piece of the circuit at a time, and only the pieces that changed.
//!
//! A capacitor moves by the trapezoidal rule, in steps as long as it takes it to
//! go a fiftieth of its way: many right after a change, and none at rest.

use protobench_contracts::{
    Ampere, Change, Circuit, Drive, Element, ElementId, EngineError, Netlist, NodeId, PortId, Span,
    Time, TransistorModel, Volt,
};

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
/// more current with it than this: behind an open contact a voltage is held by
/// so little that rounding alone moves it.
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
/// One that moves slower than this, in volts a second, does not move.
const SLOW: f64 = 1e-3;

/// Solves circuits of resistors, contacts, diodes, transistors and capacitors.
#[derive(Debug, Default)]
pub struct Resistive {
    now: Time,
    netlist: Netlist,
    drives: Vec<Drive>,
    /// The piece each node is in.
    piece_of: Vec<usize>,
    pieces: Vec<Piece>,
    voltages: Vec<Option<Volt>>,
    /// The voltage across each element's junctions, where Newton starts next.
    junctions: Vec<[f64; 2]>,
    currents: Vec<Ampere>,
    bases: Vec<Ampere>,
    /// The voltage each capacitor holds, and where it is going.
    held: Vec<f64>,
    goals: Vec<f64>,
}

#[derive(Debug, Default)]
struct Piece {
    nodes: Vec<usize>,
    elements: Vec<usize>,
    ports: Vec<usize>,
    capacitors: Vec<usize>,
    dirty: bool,
    /// When a capacitor in it will have moved.
    next: Option<Time>,
}

/// What capacitors are while the rest is solved.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Capacitors {
    /// At rest nothing goes through them.
    Open,
    /// At an instant they are what they hold.
    Held,
    /// So many seconds later they have moved with the rest.
    After(f64),
}

/// A piece of circuit around the voltages it was last seen at: how much current
/// leaves by each node for each volt on each other, and with none.
struct Rows<'a> {
    nodes: &'a [usize],
    matrix: Vec<Vec<f64>>,
}

impl Rows<'_> {
    fn row(&self, node: NodeId) -> usize {
        self.nodes.binary_search(&(node.0 as usize)).unwrap_or(0)
    }

    /// `offset + slope * (plus - minus)` goes from `from` to `to`.
    fn current(&mut self, from: NodeId, to: NodeId, terms: &[(f64, NodeId, NodeId)], offset: f64) {
        let last = self.nodes.len();
        for (node, sign) in [(from, 1.0), (to, -1.0)] {
            let row = self.row(node);
            for &(slope, plus, minus) in terms {
                let (plus, minus) = (self.row(plus), self.row(minus));
                self.matrix[row][plus] += sign * slope;
                self.matrix[row][minus] -= sign * slope;
            }
            self.matrix[row][last] -= sign * offset;
        }
    }
}

impl Resistive {
    /// An empty circuit.
    pub fn new() -> Self {
        Self::default()
    }

    /// Solves a piece. `None` when nothing holds it.
    fn solve(
        &mut self,
        index: usize,
        capacitors: Capacitors,
    ) -> Result<Option<Vec<f64>>, EngineError> {
        let piece = &self.pieces[index];
        let sources: Vec<_> = piece
            .ports
            .iter()
            .filter_map(|&port| match self.drives[port] {
                Drive::Source {
                    voltage,
                    resistance,
                } => Some((self.netlist.ports[port], voltage.0, 1.0 / resistance.0)),
                Drive::HighZ => None,
            })
            .collect();
        if let [(_, voltage, _)] = sources[..]
            && piece.elements.is_empty()
        {
            // Exactly its own voltage: rounding would leave a current going
            // nowhere.
            return Ok(Some(vec![voltage]));
        }
        let has_memory = !piece.capacitors.is_empty();
        if sources.is_empty() && !has_memory {
            return Ok(None);
        }

        let size = piece.nodes.len();
        let bends = |e: &usize| self.netlist.elements[*e].bends();
        let is_straight = !piece.elements.iter().any(bends);
        let mut last = vec![f64::INFINITY; size];
        for _ in 0..MAX_ITERATIONS {
            let mut rows = Rows {
                nodes: &piece.nodes,
                matrix: vec![vec![0.0; size + 1]; size],
            };
            for &(node, voltage, conductance) in &sources {
                let at = rows.row(node);
                rows.matrix[at][at] += conductance;
                rows.matrix[at][size] += conductance * voltage;
            }
            if has_memory {
                for (at, row) in rows.matrix.iter_mut().enumerate() {
                    row[at] += AIR;
                }
            }
            for &element in &piece.elements {
                let (a, b) = self.netlist.elements[element].nodes();
                if let Element::Transistor {
                    collector,
                    base,
                    emitter,
                    model,
                } = &self.netlist.elements[element]
                {
                    let (c, b, e) = (*collector, *base, *emitter);
                    let near = Bent::new(model, self.junctions[element]);
                    rows.current(c, e, &[(near.c[0], b, e), (near.c[1], b, c)], near.c[2]);
                    rows.current(b, e, &[(near.b[0], b, e), (near.b[1], b, c)], near.b[2]);
                } else {
                    let (slope, offset) = self.line(element, capacitors);
                    rows.current(a, b, &[(slope, a, b)], offset);
                }
            }
            let holds: Vec<f64> = (0..size).map(|at| rows.matrix[at][at]).collect();
            let Some(solution) = eliminate(rows.matrix) else {
                return Err(EngineError::Failed("the circuit has no solution".into()));
            };
            if is_straight {
                return Ok(Some(solution));
            }

            let volts = |node: NodeId| {
                let row = piece.nodes.binary_search(&(node.0 as usize));
                solution[row.unwrap_or(0)]
            };
            let mut moved = false;
            for &element in &piece.elements {
                let old = self.junctions[element];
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
                    _ => continue,
                };
                let next = [0, 1].map(|n| limit(width, saturation, old[n], wanted[n]));
                // By where it wants to be: a step cut short is no rest.
                moved |= wanted.iter().zip(old).any(|(new, old)| {
                    let highest = (new.max(old) / width).min(100.0);
                    let slope = saturation.0 / width * highest.exp() + LEAK;
                    let step = (new - old).abs();
                    step > TOLERANCE && step * slope > TOLERANCE_AMPERES
                });
                self.junctions[element] = next;
            }
            let is_still = (0..size).all(|at| {
                let step = (solution[at] - last[at]).abs();
                step <= TOLERANCE || step * holds[at] <= TOLERANCE_AMPERES
            });
            if is_still && !moved {
                return Ok(Some(solution));
            }
            last = solution;
        }
        Err(EngineError::Failed("the circuit did not converge".into()))
    }

    /// An element of two nodes as a conductance and a current beside it, around
    /// what it was last seen at.
    fn line(&self, element: usize, capacitors: Capacitors) -> (f64, f64) {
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
            Element::Diode { model, .. } => {
                let junction = self.junctions[element][0];
                let width = model.emission * THERMAL;
                let grown = model.saturation.0 * (junction / width).exp();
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
    fn take(&mut self, index: usize, solution: Option<Vec<f64>>, capacitors: Capacitors) {
        let Some(solution) = solution else {
            for &node in &self.pieces[index].nodes {
                self.voltages[node] = None;
            }
            for &element in &self.pieces[index].elements {
                self.currents[element] = Ampere(0.0);
                self.bases[element] = Ampere(0.0);
            }
            return;
        };
        for (&node, &voltage) in self.pieces[index].nodes.iter().zip(&solution) {
            self.voltages[node] = Some(Volt(voltage));
        }
        for place in 0..self.pieces[index].elements.len() {
            let element = self.pieces[index].elements[place];
            let volts = |node: NodeId| self.voltages[node.0 as usize].map_or(0.0, |v| v.0);
            let what = &self.netlist.elements[element];
            let (a, b) = what.nodes();
            if let Element::Transistor {
                collector,
                base,
                emitter,
                model,
            } = what
            {
                let near = Bent::new(model, self.junctions[element]);
                let forward = volts(*base) - volts(*emitter);
                let backward = volts(*base) - volts(*collector);
                let sum = |t: [f64; 3]| Ampere(t[0] * forward + t[1] * backward + t[2]);
                self.currents[element] = sum(near.c);
                self.bases[element] = sum(near.b);
            } else {
                let across = volts(a) - volts(b);
                let (slope, offset) = self.line(element, capacitors);
                self.currents[element] = Ampere(slope * across + offset);
                if matches!(what, Element::Capacitor { .. }) && capacitors != Capacitors::Held {
                    self.held[element] = across;
                }
            }
        }
    }

    fn settle_piece(&mut self, index: usize) -> Result<(), EngineError> {
        self.pieces[index].next = None;
        let rest = self.solve(index, Capacitors::Open)?;
        if self.pieces[index].capacitors.is_empty() {
            self.take(index, rest, Capacitors::Open);
            return Ok(());
        }
        // Where everything would end up says how far each has to go.
        let nodes = &self.pieces[index].nodes;
        let volts = |node: NodeId| {
            let row = nodes.binary_search(&(node.0 as usize)).unwrap_or(0);
            rest.as_ref().map_or(0.0, |rest| rest[row])
        };
        for &capacitor in &self.pieces[index].capacitors {
            let (a, b) = self.netlist.elements[capacitor].nodes();
            self.goals[capacitor] = volts(a) - volts(b);
        }
        if self.is_at_rest(index) {
            self.take(index, rest, Capacitors::Open);
            return Ok(());
        }
        let now = self.solve(index, Capacitors::Held)?;
        self.take(index, now, Capacitors::Held);
        self.plan(index);
        Ok(())
    }

    fn is_at_rest(&self, index: usize) -> bool {
        let mut capacitors = self.pieces[index].capacitors.iter();
        capacitors.all(|&c| (self.goals[c] - self.held[c]).abs() < REST)
    }

    /// Finds when the first capacitor will have moved a step.
    fn plan(&mut self, index: usize) {
        let steps = self.pieces[index].capacitors.iter().filter_map(|&c| {
            let Element::Capacitor { capacitance, .. } = &self.netlist.elements[c] else {
                return None;
            };
            let speed = self.currents[c].0.abs() / capacitance.0;
            let step = (SHARE * (self.goals[c] - self.held[c]).abs()).max(STEP);
            (speed > SLOW).then_some(step / speed)
        });
        let first = steps.min_by(f64::total_cmp);
        // A nanosecond at least, and an hour at most.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let span = |seconds: f64| Span::from_ps((seconds.clamp(1e-9, 3_600.0) * 1e12) as u64);
        self.pieces[index].next = first.map(|seconds| self.now + span(seconds));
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
            let grown = model.saturation.0 * (volts / THERMAL).exp();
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

/// Keeps Newton from overshooting up the exponential, as SPICE does.
fn limit(slope: f64, saturation: Ampere, old: f64, new: f64) -> f64 {
    let critical = slope * (slope / (std::f64::consts::SQRT_2 * saturation.0)).ln();
    if new <= critical || (new - old).abs() <= 2.0 * slope {
        return new;
    }
    if old <= 0.0 {
        return slope * (new / slope).max(1.0).ln();
    }
    let step = 1.0 + (new - old) / slope;
    if step > 0.0 {
        old + slope * step.ln()
    } else {
        critical
    }
}

/// Gaussian elimination with partial pivoting; the last column is the right
/// side. `None` when there is no single solution.
fn eliminate(mut matrix: Vec<Vec<f64>>) -> Option<Vec<f64>> {
    let size = matrix.len();
    for column in 0..size {
        let pivot = (column..size).max_by(|&a, &b| {
            let (a, b) = (matrix[a][column].abs(), matrix[b][column].abs());
            a.total_cmp(&b)
        })?;
        if matrix[pivot][column].abs() < 1e-18 {
            return None;
        }
        matrix.swap(column, pivot);
        let (above, below) = matrix.split_at_mut(column + 1);
        let top = &above[column];
        for row in below {
            let factor = row[column] / top[column];
            if factor != 0.0 {
                for (cell, over) in row[column..].iter_mut().zip(&top[column..]) {
                    *cell -= factor * over;
                }
            }
        }
    }
    let mut solution = vec![0.0; size];
    for row in (0..size).rev() {
        let known: f64 = (row + 1..size).map(|c| matrix[row][c] * solution[c]).sum();
        solution[row] = (matrix[row][size] - known) / matrix[row][row];
    }
    solution
        .iter()
        .all(|v: &f64| v.is_finite())
        .then_some(solution)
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
                | Element::Capacitor { .. } => {}
                other => return Err(EngineError::Unsupported(format!("{other:?}"))),
            }
        }
        let nodes = netlist.nodes as usize;
        // Nodes joined by an element are in one piece: the lowest index names it.
        let mut root: Vec<usize> = (0..nodes).collect();
        for element in &netlist.elements {
            let (a, b) = element.nodes();
            for other in [Some(b), element.base()].into_iter().flatten() {
                let a = find(&mut root, a.0 as usize);
                let b = find(&mut root, other.0 as usize);
                root[a.max(b)] = a.min(b);
            }
        }
        self.pieces.clear();
        self.piece_of = vec![0; nodes];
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
            self.pieces[self.piece_of[node]].nodes.push(node);
        }
        for (index, element) in netlist.elements.iter().enumerate() {
            let piece = self.piece_of[element.nodes().0.0 as usize];
            self.pieces[piece].elements.push(index);
            if matches!(element, Element::Capacitor { .. }) {
                self.pieces[piece].capacitors.push(index);
            }
        }
        for (index, node) in netlist.ports.iter().enumerate() {
            self.pieces[self.piece_of[node.0 as usize]]
                .ports
                .push(index);
        }
        self.now = at;
        self.drives = vec![Drive::HighZ; netlist.ports.len()];
        self.voltages = vec![None; nodes];
        self.junctions = vec![[0.0; 2]; netlist.elements.len()];
        self.bases = vec![Ampere(0.0); netlist.elements.len()];
        self.held = vec![0.0; netlist.elements.len()];
        self.goals = vec![0.0; netlist.elements.len()];
        self.currents = vec![Ampere(0.0); netlist.elements.len()];
        self.netlist = netlist.clone();
        Ok(())
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        self.pieces.iter().filter_map(|piece| piece.next).min()
    }

    fn advance(&mut self, to: Time) -> Result<(), EngineError> {
        let seconds = (to - self.now).as_secs_f64();
        self.now = to;
        if seconds <= 0.0 {
            return Ok(());
        }
        for index in 0..self.pieces.len() {
            if self.pieces[index].next.is_none() {
                continue;
            }
            let step = Capacitors::After(seconds);
            let after = self.solve(index, step)?;
            self.take(index, after, step);
            if self.is_at_rest(index) {
                self.settle_piece(index)?;
            } else {
                self.plan(index);
            }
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
                *resistance = new;
                *a
            }
            other => return Err(EngineError::Unsupported(format!("{other:?}"))),
        };
        self.pieces[self.piece_of[node.0 as usize]].dirty = true;
        Ok(())
    }

    fn settle(&mut self) -> Result<(), EngineError> {
        for index in 0..self.pieces.len() {
            if std::mem::take(&mut self.pieces[index].dirty) {
                self.settle_piece(index)?;
            }
        }
        Ok(())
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
}

#[cfg(test)]
mod tests {
    use protobench_contracts::{DiodeModel, Farad, Ohm};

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
        let shockley = RED.saturation.0 * ((junction / (RED.emission * THERMAL)).exp() - 1.0);
        assert!((shockley / current - 1.0).abs() < 1e-6);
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
            let paper = 5.0 * (1.0 - (-(at - Time::ZERO).as_secs_f64() / 1e-3).exp());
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
