use alloc::vec::Vec;

use crate::{Ampere, Drive, EngineError, Farad, Henry, Ohm, Time, Volt};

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

/// An NPN transistor by the equations of Ebers and Moll.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransistorModel {
    /// Saturation current.
    pub saturation: Ampere,
    /// How many times the base's current the collector lets through.
    pub gain: f64,
    /// The same with collector and emitter swapped.
    pub reverse_gain: f64,
}

/// A field-effect transistor of the N kind by the square law, which below its
/// threshold goes on little by little, as a real one does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldModel {
    /// The voltage from its source to its gate at which it begins to let
    /// through.
    pub threshold: Volt,
    /// How steep it is from there on, in amperes for each volt squared.
    pub steepness: f64,
}

/// Where a leg is brought by what is around it, as the output of an amplifier
/// or of a regulator is: so many volts above a node, and so many times what is
/// between two others.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Steering {
    /// What its aim is told from.
    pub from: NodeId,
    /// The two nodes whose difference steers it, if any does. Nothing goes into
    /// them.
    pub of: Option<[NodeId; 2]>,
    /// What is added to that difference.
    pub volts: Volt,
    /// How many times all of that it aims at.
    pub gain: f64,
    /// How fast it is: at so many hertz it no longer makes anything larger.
    /// Without end, it is where it aims at once.
    pub hertz: f64,
    /// The fastest it goes, in volts a second.
    pub slew: f64,
    /// What is between its aim and the leg.
    pub series: Ohm,
}

/// Where what a steered leg gives comes from, or where what it takes goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Side {
    /// The node.
    pub node: NodeId,
    /// How near to it the leg is brought at most.
    pub drop: Volt,
    /// The most that goes that way.
    pub most: Ampere,
}

/// Something between two nodes, or three.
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
    /// A wire that is wound: what goes through it does not change at once.
    Coil {
        /// One terminal. Current is positive from here to `b`.
        a: NodeId,
        /// The other.
        b: NodeId,
        /// Its inductance.
        inductance: Henry,
        /// The resistance of its wire, which is all it is at rest.
        series: Ohm,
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
    /// An NPN transistor.
    Transistor {
        /// Current is positive from here to the emitter.
        collector: NodeId,
        /// What a little current into lets the collector through.
        base: NodeId,
        /// Where both currents leave.
        emitter: NodeId,
        /// How it conducts.
        model: TransistorModel,
    },
    /// A field-effect transistor of the N kind. The diode there is inside a
    /// real one, from its source to its drain, is an element of its own.
    Field {
        /// Current is positive from here to the source.
        drain: NodeId,
        /// What a voltage on lets the drain through. It takes none itself.
        gate: NodeId,
        /// Where the current leaves, and what the gate is told from.
        source: NodeId,
        /// How it conducts.
        model: FieldModel,
    },
    /// A leg that is brought somewhere by what it takes from a supply, by what
    /// it lets into another, or by both. It has one side at least.
    Steered {
        /// The leg.
        out: NodeId,
        /// Where what it gives comes from. Its current is positive from here
        /// to the leg, and is that of the element.
        high: Option<Side>,
        /// Where what it takes goes. With no `high`, its current is that of the
        /// element, positive from the leg to here.
        low: Option<Side>,
        /// Where it is brought.
        steering: Steering,
    },
    /// What the one before it, which is steered and has two sides, lets into the
    /// lower. It is there to be measured, and is nothing of its own.
    Sunk {
        /// The leg. Current is positive from here to the other.
        out: NodeId,
        /// Where it goes.
        low: NodeId,
        /// The steered one.
        of: ElementId,
    },
}

impl Element {
    /// Its two main terminals; positive current goes from the first to the second.
    pub fn nodes(&self) -> (NodeId, NodeId) {
        match *self {
            Self::Resistor { a, b, .. }
            | Self::Capacitor { a, b, .. }
            | Self::Coil { a, b, .. } => (a, b),
            Self::Diode { anode, cathode, .. } => (anode, cathode),
            Self::Transistor {
                collector, emitter, ..
            } => (collector, emitter),
            Self::Field { drain, source, .. } => (drain, source),
            Self::Steered { out, high, low, .. } => match (high, low) {
                (Some(high), _) => (high.node, out),
                (None, low) => (out, low.map_or(out, |low| low.node)),
            },
            Self::Sunk { out, low, .. } => (out, low),
        }
    }

    /// The others of one that has more than two, which no current it takes has
    /// to go by.
    pub fn others(&self) -> impl Iterator<Item = NodeId> + use<> {
        let all = match *self {
            Self::Transistor { base: third, .. } | Self::Field { gate: third, .. } => {
                [Some(third), None, None, None]
            }
            Self::Steered { low, steering, .. } => {
                let [plus, minus] = steering.of.map_or([None; 2], |of| of.map(Some));
                [low.map(|low| low.node), Some(steering.from), plus, minus]
            }
            _ => [None; 4],
        };
        all.into_iter().flatten()
    }

    /// Whether its current is no straight line of the voltage across it.
    pub fn bends(&self) -> bool {
        matches!(
            self,
            Self::Diode { .. }
                | Self::Transistor { .. }
                | Self::Field { .. }
                | Self::Steered { .. }
        )
    }

    /// The third node of one that has it: a base, or a gate.
    pub fn base(&self) -> Option<NodeId> {
        match *self {
            Self::Transistor { base, .. } => Some(base),
            Self::Field { gate, .. } => Some(gate),
            _ => None,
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
    /// What is added to what steers a leg is another: a sensor that got warmer.
    Aim {
        /// The steered element.
        element: ElementId,
        /// Its volts from now on.
        volts: Volt,
    },
    /// An element lets nothing through, as one that burned, or is whole again.
    /// What it was is not forgotten: a capacitor comes back with its charge.
    Open {
        /// The element.
        element: ElementId,
        /// Whether it is open from now on.
        is_open: bool,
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

    /// The next instant at which some voltage will have moved enough to be worth
    /// telling, if nothing changes from outside. `None` when all is at rest.
    fn next_event(&self) -> Option<Time>;

    /// Moves to `to`, neither before [`Circuit::now`] nor after
    /// [`Circuit::next_event`].
    fn advance(&mut self, to: Time) -> Result<(), EngineError>;

    /// Takes a change at the current instant, without solving yet: several may
    /// come together.
    fn change(&mut self, change: Change) -> Result<(), EngineError>;

    /// Solves the circuit at the current instant, after its changes.
    fn settle(&mut self) -> Result<(), EngineError>;

    /// Which piece of the circuit a node is in: a change in one piece is not
    /// felt in another, so whoever makes it looks again only at that one. It
    /// is as [`Circuit::load`] left it. A solver that cannot tell says that
    /// all is one piece.
    fn piece(&self, _node: NodeId) -> u32 {
        0
    }

    /// The voltage of a node; `None` when nothing holds it.
    fn voltage(&self, node: NodeId) -> Option<Volt>;

    /// The current through an element, positive as [`Element::nodes`] says.
    fn current(&self, element: ElementId) -> Ampere;

    /// The current into the base of an element that has one.
    fn base_current(&self, _element: ElementId) -> Ampere {
        Ampere(0.0)
    }

    /// The current a port pushes into its node.
    fn port_current(&self, port: PortId) -> Ampere;

    /// Appends the state of the circuit it was given, once settled: all that
    /// decides the solutions that come. What the circuit is made of is not in
    /// it, but for the resistances that changed.
    fn snapshot(&self, _to: &mut Vec<u8>) -> Result<(), EngineError> {
        Err(EngineError::Unsupported("keeping its state".into()))
    }

    /// Goes to a state [`Circuit::snapshot`] gave of the same circuit, and
    /// takes it off the front of `from`.
    fn rewind(&mut self, _from: &mut &[u8]) -> Result<(), EngineError> {
        Err(EngineError::Unsupported("going back to a state".into()))
    }
}
