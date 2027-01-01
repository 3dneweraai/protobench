//! What may be done to which pin of a project, worked out from what it says is
//! wired.

use std::time::Duration;

use protobench_project::{Chip, Netlist, Project, Terminal};

use crate::{
    OURS,
    protocol::{PINS, Step, pin_of},
    ways::Ways,
};

/// Pins 2 to 13 and A0 to A5: 0 and 1 are the cable.
const ALL: u32 = 0xf_fffc;
/// For a distance sensor to be done with a pulse it was given.
const ECHO: Duration = Duration::from_millis(60);

/// Why a circuit is not tested.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Refusal {
    /// The project itself joins 5V to GND.
    Short,
    /// These parts are on pins 0 and 1, which carry the talk with the board.
    Cable(Vec<usize>),
    /// It could not be on a table: see [`Project::check`].
    Unsound(String),
    /// The program that feels the wires is not made for the chip of its board.
    Chip,
}

/// Why a pin is pulled up and not held low.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Left {
    /// There is a way from 5V to it with nothing that limits the current, or a
    /// button or a knob can make one.
    Five,
    /// A part pushes it, and would push against the pin.
    Pushed,
}

/// What is done to a board, and in which order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The pins that may be pulled up: that harms nothing, whatever is there.
    pub(crate) pull: u32,
    /// The pins that may be held low.
    pub(crate) low: u32,
    steps: Vec<Step>,
    left: Vec<(Terminal, Left)>,
    pub(crate) pause: Duration,
}

impl Plan {
    /// What to do to the pins of `project`, or why it is not tested.
    pub fn new(project: &Project) -> Result<Self, Refusal> {
        project.check().map_err(Refusal::Unsound)?;
        if project.board.chip() != Chip::Avr(OURS) {
            return Err(Refusal::Chip);
        }
        let ways = Ways::new(project);
        if ways.is_short() {
            return Err(Refusal::Short);
        }
        if ways.is_used(0) || ways.is_used(1) {
            return Err(Refusal::Cable(on_cable(project)));
        }
        let mut low = 0;
        let mut left = Vec::new();
        for n in (0..PINS).filter(|n| ALL >> n & 1 == 1) {
            if ways.may_be_five(n) {
                left.push((pin_of(n), Left::Five));
            } else if ways.is_pushed(n) {
                left.push((pin_of(n), Left::Pushed));
            } else {
                low |= 1 << n;
            }
        }
        let each = |set: u32| (0..PINS).filter(move |n| set >> n & 1 == 1);
        let mut steps = vec![Step::Rest];
        steps.extend(each(ALL).map(Step::Pull));
        steps.extend(each(low).map(Step::Hold));
        let mut parts = project.parts.iter();
        let pause = if parts.any(|part| part.kind.package().asked_by.is_some()) {
            ECHO
        } else {
            Duration::ZERO
        };
        Ok(Self {
            pull: ALL,
            low,
            steps,
            left,
            pause,
        })
    }

    /// The same plan with more time between two steps.
    pub(crate) fn later(&self, by: Duration) -> Self {
        Self {
            pause: self.pause + by,
            ..self.clone()
        }
    }

    /// The same plan for a board with its pins in other places.
    pub(crate) fn changed(&self, low: u32, steps: Vec<Step>) -> Self {
        Self {
            low,
            steps,
            left: Vec::new(),
            ..*self
        }
    }

    /// Each thing that is done, in order.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The pins that are not held low, and why.
    pub fn left(&self) -> &[(Terminal, Left)] {
        &self.left
    }
}

/// The parts with a leg on pins 0 or 1.
fn on_cable(project: &Project) -> Vec<usize> {
    let netlist = Netlist::new(project);
    let pins = [Terminal::Digital(0), Terminal::Digital(1)];
    let nets = pins.map(|pin| netlist.of_terminal(pin));
    let legs = nets.into_iter().flatten();
    let legs = legs.filter_map(|net| netlist.nets().get(net));
    let mut parts: Vec<usize> = legs.flat_map(|net| &net.legs).map(|leg| leg.0).collect();
    parts.sort_unstable();
    parts.dedup();
    parts
}
