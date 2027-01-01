use alloc::{string::String, vec::Vec};
use core::{any::Any, fmt};

use crate::{Drive, Ohm, Time, Volt};

/// A pin of one engine: its index in [`Descriptor::pins`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PinId(pub u16);

/// A pin an engine exposes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinInfo {
    /// The name on the datasheet, such as `PB5`.
    pub name: String,
}

/// How close to the real thing an engine is. Ordered: later is closer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Fidelity {
    /// Only what can be seen from outside.
    Behaviour,
    /// The right instructions, with approximate timing.
    Instruction,
    /// Every instruction takes as long as on the chip.
    Cycle,
}

/// Something an engine can simulate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Capability {
    /// Digital input and output.
    Gpio,
    /// Hardware timers.
    Timers,
    /// Pulse-width modulation.
    Pwm,
    /// Analog input.
    Adc,
    /// Serial port.
    Uart,
    /// I²C bus.
    I2c,
    /// SPI bus.
    Spi,
    /// Interrupts.
    Interrupts,
    /// Wi-Fi, by packet; the radio wave is never simulated.
    Wifi,
    /// Bluetooth, by packet; the radio wave is never simulated.
    Bluetooth,
}

/// What an engine says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Descriptor {
    /// A short name, such as `atmega328p`.
    pub name: String,
    /// How close to the real thing it is.
    pub fidelity: Fidelity,
    /// What it can simulate. Anything missing here is not simulated.
    pub capabilities: Vec<Capability>,
    /// Its pins, indexed by [`PinId`].
    pub pins: Vec<PinInfo>,
}

/// What a test needs from an engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    /// The least fidelity accepted.
    pub fidelity: Fidelity,
    /// Everything it has to simulate.
    pub capabilities: Vec<Capability>,
}

/// Why an engine cannot run a test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmet {
    /// The engine's fidelity, when it is too low.
    pub fidelity: Option<Fidelity>,
    /// What it does not simulate.
    pub missing: Vec<Capability>,
}

impl Descriptor {
    /// Checks a requirement before the run, so a test never passes on an engine
    /// that cannot tell.
    pub fn satisfies(&self, needs: &Requirement) -> Result<(), Unmet> {
        let missing: Vec<_> = needs
            .capabilities
            .iter()
            .copied()
            .filter(|c| !self.capabilities.contains(c))
            .collect();
        let fidelity = (self.fidelity < needs.fidelity).then_some(self.fidelity);
        if missing.is_empty() && fidelity.is_none() {
            Ok(())
        } else {
            Err(Unmet { fidelity, missing })
        }
    }
}

/// Something that reaches an engine from outside.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Input {
    /// The net on this pin changed voltage; `None` when nothing drives it.
    Pin {
        /// The engine's pin.
        pin: PinId,
        /// The new voltage.
        voltage: Option<Volt>,
    },
}

/// Something an engine does that others can see.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Output {
    /// The pin drives its net in a new way.
    Drive {
        /// The engine's pin.
        pin: PinId,
        /// How it drives from now on.
        drive: Drive,
    },
    /// A part that it opens and closes by itself, and that no pin is, resists
    /// something else from now on.
    Resists {
        /// Which, by the number it was lent with.
        branch: u16,
        /// How much.
        resistance: Ohm,
    },
}

/// Why [`Engine::advance`] returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// It got to the deadline with nothing to say.
    Deadline,
    /// It produced output, at [`Engine::now`].
    Output,
}

/// An engine that cannot go on.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum EngineError {
    /// It ran into something it does not simulate. Stopping is the rule:
    /// guessing would let a wrong result look right.
    Unsupported(String),
    /// It broke: a process that died, a library that returned an error.
    Failed(String),
    /// It got to where a debugger asked it to stop, at [`Engine::now`].
    /// Nothing is wrong, and it goes on from there when it is advanced again.
    Paused,
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "not simulated: {what}"),
            Self::Failed(why) => write!(f, "engine failed: {why}"),
            Self::Paused => f.write_str("stopped where it was asked to"),
        }
    }
}

impl core::error::Error for EngineError {}

/// Anything that evolves in simulated time: a processor, a part, an analog
/// solver.
///
/// The core never calls an engine per cycle. It asks it to run to a deadline,
/// and the engine comes back early only if it did something others can see.
///
/// Rules, checked by `protobench-conformance`:
///
/// - Time starts at zero and never goes back, except on [`Engine::reset`] and
///   [`Engine::rewind`].
/// - [`Engine::advance`] never passes the deadline, and never passes the first
///   instant with output. All output of that instant comes together.
/// - How a run is cut into deadlines does not change what happens in it.
/// - The same inputs at the same instants give the same outputs.
/// - One that gives its state goes back to it exactly.
///
/// It is [`Any`] so that who put an engine on a bench can look inside it
/// there, as a debugger does.
pub trait Engine: Any + Send {
    /// What this engine is. Does not change during a run.
    fn descriptor(&self) -> &Descriptor;

    /// The engine's current instant.
    fn now(&self) -> Time;

    /// The earliest instant at which it may do something by itself; `None` when
    /// it is only waiting for input. Never before [`Engine::now`].
    ///
    /// A lower bound is enough: an engine that cannot tell how long its next
    /// step takes answers the shortest it could be.
    fn next_event(&self) -> Option<Time>;

    /// Runs until `deadline`, inclusive, or until the first output, whichever
    /// comes first. Appends to `out`, which the caller empties.
    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError>;

    /// Moves to `at` and takes an input there. The caller guarantees that `at`
    /// is neither before [`Engine::now`] nor after [`Engine::next_event`].
    ///
    /// A reaction with no delay is not returned here: it becomes a
    /// [`Engine::next_event`] at `at`.
    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError>;

    /// Back to power-on, at [`Time::ZERO`].
    fn reset(&mut self);

    /// Appends its state now: all that decides what it does from here on, and
    /// nothing else, so that two engines in the same state give the same
    /// bytes. Taken between two calls, never in the middle of an instant with
    /// more output to come.
    fn snapshot(&self, _to: &mut Vec<u8>) -> Result<(), EngineError> {
        Err(EngineError::Unsupported("keeping its state".into()))
    }

    /// Goes to a state [`Engine::snapshot`] gave, of this engine or of one
    /// built the same way, and takes it off the front of `from`. What it does
    /// from there, with the same inputs, is what it did from there. Its time
    /// is that of the snapshot, before or after now.
    fn rewind(&mut self, _from: &mut &[u8]) -> Result<(), EngineError> {
        Err(EngineError::Unsupported("going back to a state".into()))
    }
}

#[cfg(test)]
mod tests {
    use alloc::{string::ToString, vec};

    use super::*;

    #[test]
    fn a_requirement_names_everything_that_is_missing() {
        let engine = Descriptor {
            name: "x".to_string(),
            fidelity: Fidelity::Instruction,
            capabilities: vec![Capability::Gpio],
            pins: vec![],
        };
        let mut needs = Requirement {
            fidelity: Fidelity::Behaviour,
            capabilities: vec![Capability::Gpio],
        };
        assert_eq!(engine.satisfies(&needs), Ok(()));
        needs.fidelity = Fidelity::Cycle;
        needs.capabilities.push(Capability::Adc);
        assert_eq!(
            engine.satisfies(&needs),
            Err(Unmet {
                fidelity: Some(Fidelity::Instruction),
                missing: vec![Capability::Adc]
            })
        );
    }
}
