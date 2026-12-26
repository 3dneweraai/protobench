use alloc::vec::Vec;

use crate::{Ampere, Drive, EngineError, Farad, Ohm, Stop, Time, Volt};

/// A node of a circuit, by index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub u32);

/// An element of a circuit: its index in [`Netlist::elements`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ElementId(pub u32);

/// Where something outside drives a node: its index in [`Netlist::ports`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PortId(pub u32);

/// A diode by the Shockley equation, with a series resistance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiodeModel {
    /// Saturation current.
    pub saturation: Ampere,
    /// Emission coefficient.
    pub emission: f64,
    /// Series resistance.
    pub series: Ohm,
}

/// Something with two terminals between two nodes.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Element {
    /// A resistor, or a contact: a button is a resistance that changes.
    Resistor {
        /// One terminal. Current is positive from here to `b`.
        a: NodeId,
        /// The other.
        b: NodeId,
        /// Its resistance.
        resistance: Ohm,
    },
    /// A capacitor.
    Capacitor {
        /// One terminal. Current is positive from here to `b`.
        a: NodeId,
        /// The other.
        b: NodeId,
        /// Its capacitance.
        capacitance: Farad,
    },
    /// A diode or an LED.
    Diode {
        /// Current is positive from here to the cathode.
        anode: NodeId,
        /// The other terminal.
        cathode: NodeId,
        /// How it conducts.
        model: DiodeModel,
    },
}

impl Element {
    /// Its two terminals; positive current goes from the first to the second.
    pub fn nodes(&self) -> (NodeId, NodeId) {
        match *self {
            Self::Resistor { a, b, .. } | Self::Capacitor { a, b, .. } => (a, b),
            Self::Diode { anode, cathode, .. } => (anode, cathode),
        }
    }
}

/// A circuit to solve. Voltages are measured from 0 V, which is no node: ground
/// is whatever a port drives to 0 V.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Netlist {
    /// How many nodes there are.
    pub nodes: u32,
    /// What is between them.
    pub elements: Vec<Element>,
    /// The node each port drives.
    pub ports: Vec<NodeId>,
}

/// A change from outside, at the circuit's current instant.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Change {
    /// A port drives its node in a new way. All start as [`Drive::HighZ`].
    Drive {
        /// The port.
        port: PortId,
        /// How it drives from now on.
        drive: Drive,
    },
    /// A resistor has a new resistance: a button, a potentiometer.
    Resistance {
        /// The resistor.
        element: ElementId,
        /// Its resistance from now on.
        resistance: Ohm,
    },
}

/// Something that solves circuits.
///
/// Not an [`Engine`](crate::Engine): an engine is told the voltage of a net
/// that is already solved, and this is what solves it. The core hands it what
/// every pin does and gets every voltage and current back.
///
/// Unlike engines, two solvers may differ within a tolerance: they are
/// numerical.
pub trait Circuit: Send {
    /// Takes a circuit, at `at`, with every port let go. A solver that lacks an
    /// element says so here.
    fn load(&mut self, at: Time, netlist: &Netlist) -> Result<(), EngineError>;

    /// The instant of the solution.
    fn now(&self) -> Time;

    /// Takes a change, without solving yet: several may come together.
    fn change(&mut self, change: Change) -> Result<(), EngineError>;

    /// Solves the circuit at the current instant, after its changes.
    fn settle(&mut self) -> Result<(), EngineError>;

    /// Whether voltages move by themselves between changes. The core never
    /// calls [`Circuit::advance`] on one at rest, only [`Circuit::skip`].
    fn is_moving(&self) -> bool;

    /// Moves a circuit at rest to `at`.
    fn skip(&mut self, at: Time);

    /// Runs a moving circuit until `deadline`, or returns [`Stop::Output`]
    /// earlier, once some voltage moved enough to be worth telling.
    fn advance(&mut self, deadline: Time) -> Result<Stop, EngineError>;

    /// The voltage of a node; `None` when nothing holds it.
    fn voltage(&self, node: NodeId) -> Option<Volt>;

    /// The current through an element, positive as [`Element::nodes`] says.
    fn current(&self, element: ElementId) -> Ampere;

    /// The current a port pushes into its node.
    fn port_current(&self, port: PortId) -> Ampere;
}
