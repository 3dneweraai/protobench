//! The solver the bench uses unless told otherwise: resistors, contacts and
//! diodes, with no memory. It solves by nodal analysis, one connected piece of
//! the circuit at a time, and only the pieces that changed.

use protobench_contracts::{
    Ampere, Change, Circuit, DiodeModel, Drive, Element, ElementId, EngineError, Netlist, NodeId,
    PortId, Stop, Time, Volt,
};

/// kT/q at 27 °C.
const THERMAL: f64 = 0.025_852;
/// A leak across every diode, so a node behind a blocked one is still solved.
const LEAK: f64 = 1e-12;
/// Newton stops when no voltage moves more than this.
const TOLERANCE: f64 = 1e-9;
const MAX_ITERATIONS: usize = 200;

/// Solves circuits of resistors, contacts and diodes. A capacitor is refused.
#[derive(Debug, Default)]
pub struct Resistive {
    now: Time,
    netlist: Netlist,
    drives: Vec<Drive>,
    /// The piece each node is in.
    piece_of: Vec<usize>,
    pieces: Vec<Piece>,
    voltages: Vec<Option<Volt>>,
    /// The voltage across each element's junction, where Newton starts next.
    junctions: Vec<f64>,
    currents: Vec<Ampere>,
}

#[derive(Debug, Default)]
struct Piece {
    nodes: Vec<usize>,
    elements: Vec<usize>,
    ports: Vec<usize>,
    dirty: bool,
}

impl Resistive {
    /// An empty circuit.
    pub fn new() -> Self {
        Self::default()
    }

    fn solve(&mut self, index: usize) -> Result<(), EngineError> {
        let piece = &self.pieces[index];
        let sources = piece.ports.iter().filter_map(|&port| {
            let Drive::Source {
                voltage,
                resistance,
            } = self.drives[port]
            else {
                return None;
            };
            let node = self.netlist.ports[port].0 as usize;
            Some((node, voltage.0, 1.0 / resistance.0))
        });
        let sources: Vec<_> = sources.collect();
        if let [(node, voltage, _)] = sources[..]
            && piece.elements.is_empty()
        {
            // Exactly its own voltage: rounding would leave a current going
            // nowhere.
            self.voltages[node] = Some(Volt(voltage));
            return Ok(());
        }
        if sources.is_empty() {
            for &node in &piece.nodes {
                self.voltages[node] = None;
            }
            for &element in &piece.elements {
                self.currents[element] = Ampere(0.0);
            }
            return Ok(());
        }

        let size = piece.nodes.len();
        let row = |node: usize| piece.nodes.binary_search(&node).unwrap_or(0);
        let mut last = vec![f64::INFINITY; size];
        for _ in 0..MAX_ITERATIONS {
            // One row a node: conductances, then the current pushed in.
            let mut matrix = vec![vec![0.0; size + 1]; size];
            for &(node, voltage, conductance) in &sources {
                let at = row(node);
                matrix[at][at] += conductance;
                matrix[at][size] += conductance * voltage;
            }
            for &element in &piece.elements {
                let (a, b) = self.netlist.elements[element].nodes();
                let (a, b) = (row(a.0 as usize), row(b.0 as usize));
                let (conductance, offset) =
                    linear(&self.netlist.elements[element], self.junctions[element]);
                matrix[a][a] += conductance;
                matrix[b][b] += conductance;
                matrix[a][b] -= conductance;
                matrix[b][a] -= conductance;
                matrix[a][size] -= offset;
                matrix[b][size] += offset;
            }
            let Some(solution) = eliminate(matrix) else {
                return Err(EngineError::Failed("the circuit has no solution".into()));
            };

            let mut moved = false;
            for &element in &piece.elements {
                let Element::Diode { model, .. } = &self.netlist.elements[element] else {
                    continue;
                };
                let (a, b) = self.netlist.elements[element].nodes();
                let across = solution[row(a.0 as usize)] - solution[row(b.0 as usize)];
                let junction = self.junctions[element];
                let (conductance, offset) = linear(&self.netlist.elements[element], junction);
                let wanted = across - (conductance * across + offset) * model.series.0;
                let next = limit(model, junction, wanted);
                moved |= (next - junction).abs() > TOLERANCE;
                self.junctions[element] = next;
            }
            let still = solution
                .iter()
                .zip(&last)
                .all(|(new, old)| (new - old).abs() <= TOLERANCE);
            // With no diode, the first solution is the solution.
            let has_diode = piece
                .elements
                .iter()
                .any(|&e| matches!(self.netlist.elements[e], Element::Diode { .. }));
            if !has_diode || (still && !moved) {
                for (&node, &voltage) in piece.nodes.iter().zip(&solution) {
                    self.voltages[node] = Some(Volt(voltage));
                }
                for &element in &piece.elements {
                    let (a, b) = self.netlist.elements[element].nodes();
                    let across = solution[row(a.0 as usize)] - solution[row(b.0 as usize)];
                    let (conductance, offset) =
                        linear(&self.netlist.elements[element], self.junctions[element]);
                    self.currents[element] = Ampere(conductance * across + offset);
                }
                return Ok(());
            }
            last = solution;
        }
        Err(EngineError::Failed("the circuit did not converge".into()))
    }
}

/// An element as a conductance and a current beside it, around the junction
/// voltage it was last seen at.
fn linear(element: &Element, junction: f64) -> (f64, f64) {
    match element {
        Element::Resistor { resistance, .. } => (1.0 / resistance.0, 0.0),
        Element::Diode { model, .. } => {
            let slope = model.emission * THERMAL;
            let grown = model.saturation.0 * (junction / slope).exp();
            let conductance = grown / slope + LEAK;
            let offset = grown - model.saturation.0 + LEAK * junction - conductance * junction;
            // The series resistance folded in.
            let scale = 1.0 / (1.0 + conductance * model.series.0);
            (conductance * scale, offset * scale)
        }
        // `load` refuses the rest.
        _ => (0.0, 0.0),
    }
}

/// Keeps Newton from overshooting up the exponential, as SPICE does.
fn limit(model: &DiodeModel, old: f64, new: f64) -> f64 {
    let slope = model.emission * THERMAL;
    let critical = slope * (slope / (std::f64::consts::SQRT_2 * model.saturation.0)).ln();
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
            if !matches!(element, Element::Resistor { .. } | Element::Diode { .. }) {
                let what = format!("{element:?} needs a solver with time, such as ngspice");
                return Err(EngineError::Unsupported(what));
            }
        }
        let nodes = netlist.nodes as usize;
        // Nodes joined by an element are in one piece: the lowest index names it.
        let mut root: Vec<usize> = (0..nodes).collect();
        for element in &netlist.elements {
            let (a, b) = element.nodes();
            let a = find(&mut root, a.0 as usize);
            let b = find(&mut root, b.0 as usize);
            root[a.max(b)] = a.min(b);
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
        }
        for (index, node) in netlist.ports.iter().enumerate() {
            self.pieces[self.piece_of[node.0 as usize]]
                .ports
                .push(index);
        }
        self.now = at;
        self.drives = vec![Drive::HighZ; netlist.ports.len()];
        self.voltages = vec![None; nodes];
        self.junctions = vec![0.0; netlist.elements.len()];
        self.currents = vec![Ampere(0.0); netlist.elements.len()];
        self.netlist = netlist.clone();
        Ok(())
    }

    fn now(&self) -> Time {
        self.now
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
                self.solve(index)?;
            }
        }
        Ok(())
    }

    fn is_moving(&self) -> bool {
        false
    }

    fn skip(&mut self, at: Time) {
        self.now = at;
    }

    fn advance(&mut self, deadline: Time) -> Result<Stop, EngineError> {
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn voltage(&self, node: NodeId) -> Option<Volt> {
        self.voltages.get(node.0 as usize).copied().flatten()
    }

    fn current(&self, element: ElementId) -> Ampere {
        self.currents[element.0 as usize]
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
    use protobench_contracts::{Farad, Ohm};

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
        assert!(circuit.current(ElementId(1)).0.abs() < 1e-10);
    }

    #[test]
    fn a_capacitor_is_refused() {
        let netlist = Netlist {
            nodes: 2,
            elements: vec![Element::Capacitor {
                a: NodeId(0),
                b: NodeId(1),
                capacitance: Farad(1e-7),
            }],
            ports: vec![],
        };
        let refused = Resistive::new().load(Time::ZERO, &netlist);
        assert!(matches!(refused, Err(EngineError::Unsupported(_))));
    }
}
