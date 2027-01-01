use protobench_contracts::{Drive, PinUse, Reads, state};

use super::PULL;

/// What the program did with the pins since power came, a bit for each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Uses {
    outputs: u64,
    raised: u64,
    read: u64,
    /// Those that were read with others, and it may be one of them that the
    /// program looks at.
    looked: u64,
    /// Those a program set up: others listen too, from the start, and that
    /// says little.
    set_up: u64,
}

state!(value Uses { outputs, raised, read, looked, set_up });

impl Uses {
    /// Whether there is more to know of a pin once it drives so.
    pub(crate) fn is_new(&self, pin: usize, drive: Drive) -> bool {
        pushed(drive).is_some_and(|voltage| {
            let known = if voltage > 0.0 {
                self.outputs & self.raised
            } else {
                self.outputs
            };
            known >> pin & 1 == 0
        })
    }

    /// A pin drives so from now on.
    pub(crate) fn drives(&mut self, pin: usize, drive: Drive) {
        if let Some(voltage) = pushed(drive) {
            self.outputs |= 1 << pin;
            self.raised |= u64::from(voltage > 0.0) << pin;
        }
    }

    /// The program wrote how a pin is, and how it was. What a pin is while the
    /// chip sleeps is in the lowest bits, and the start of every program
    /// writes that of all of them: it says nothing of this one.
    pub(crate) const fn sets_up(&mut self, pin: usize, was: u32, is: u32) {
        /// The resistor to the supply, in both chips.
        const UP: u32 = 1 << 8;
        if (was ^ is) >> 7 != 0 {
            self.set_up |= 1 << pin;
        }
        if is & UP != 0 {
            self.raised |= 1 << pin;
        }
    }

    /// An interrupt waits for a pin.
    pub(crate) const fn waits_for(&mut self, pin: usize) {
        self.read |= 1 << pin;
    }

    /// The program read the levels of all the pins at once, of which these are
    /// set to listen and do nothing else. With one alone that it set up, it is
    /// that one.
    pub(crate) const fn reads(&mut self, listen: u64) {
        let set_up = listen & self.set_up;
        if set_up.is_power_of_two() {
            self.read |= set_up;
        }
        self.looked |= listen;
    }

    /// What is told of a pin, given how it drives now.
    pub(crate) fn of(
        &self,
        pin: usize,
        drive: Drive,
        is_measured: bool,
        is_on_bus: bool,
    ) -> PinUse {
        let has = |all: u64| all >> pin & 1 != 0;
        let is_output = pushed(drive).is_some() && !is_on_bus;
        PinUse {
            is_output,
            is_pulled_up: !is_on_bus
                && matches!(drive, Drive::Source { voltage, resistance }
                    if voltage.0 > 0.0 && resistance.0 >= PULL),
            was_output: has(self.outputs),
            was_raised: has(self.raised),
            reads: if has(self.read) {
                Reads::Yes
            } else if has(self.looked) {
                Reads::Perhaps
            } else {
                Reads::No
            },
            is_measured,
            is_on_bus,
        }
    }
}

/// The voltage a pin pushes, when it is an output: what is inside it as a
/// resistor only holds it.
fn pushed(drive: Drive) -> Option<f64> {
    match drive {
        Drive::Source {
            voltage,
            resistance,
        } if resistance.0 < PULL / 2.0 => Some(voltage.0),
        _ => None,
    }
}
