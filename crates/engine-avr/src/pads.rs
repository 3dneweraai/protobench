use protobench_contracts::{
    Capability, Descriptor, Drive, Fidelity, Level, Ohm, Output, PinId, PinInfo, Thresholds, Volt,
    state,
};

use crate::chip::{Chip, M328p, Many};

/// The pins of the chip's three ports: `PB0` to `PB7`, `PC0` to `PC6`, then
/// `PD0` to `PD7`.
pub const PINS: u16 = 23;

/// The input 6 of the converter, with a pin of its own and no port, on the
/// chip of 32 pins of an Arduino Nano: its A6. An Uno has it nowhere.
pub const ADC6: PinId = PinId(PINS);
/// The input 7, the A7 of a Nano, as [`ADC6`].
pub const ADC7: PinId = PinId(PINS + 1);

/// Typical resistance of an output, from the datasheet's drive curves at 5 V.
const OUTPUT: Ohm = Ohm(25.0);
/// The pull-up, 20 to 50 kΩ on the datasheet.
const PULL_UP: Ohm = Ohm(35_000.0);

/// Port B pin `n`. Pins 8 to 13 of an Arduino Uno are `pb(0)` to `pb(5)`.
pub const fn pb(n: u16) -> PinId {
    PinId(n)
}

/// Port C pin `n`. A0 to A5 of an Arduino Uno are `pc(0)` to `pc(5)`.
pub const fn pc(n: u16) -> PinId {
    PinId(8 + n)
}

/// Port D pin `n`. Pins 0 to 7 of an Arduino Uno are `pd(0)` to `pd(7)`.
pub const fn pd(n: u16) -> PinId {
    PinId(15 + n)
}

/// The registers that decide what a port does to its pins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Port {
    /// `DDRx`: ones are outputs.
    pub ddr: u8,
    /// `PORTx`: the level of an output, the pull-up of an input.
    pub port: u8,
}
state!(value Port { ddr, port });

/// The electrical side of the ports, the same whichever engine runs the
/// program.
#[derive(Debug, Clone, Copy)]
pub struct Pads {
    supply: Volt,
    thresholds: Thresholds,
}

impl Pads {
    /// Pads of a chip powered at `supply`.
    pub fn new(supply: Volt) -> Self {
        Self {
            supply,
            thresholds: Thresholds {
                low_max: supply * 0.3,
                high_min: supply * 0.6,
            },
        }
    }

    /// Describes an `ATmega328P` engine with these pads.
    pub fn descriptor(name: &str) -> Descriptor {
        Self::described::<M328p>(name)
    }

    /// The same, of any chip.
    pub(crate) fn described<C: Chip>(name: &str) -> Descriptor {
        let pin = |n| {
            let (port, bit) = C::place(n);
            PinInfo {
                name: format!("P{}{bit}", C::PORTS[port].letter),
            }
        };
        let alone = C::ALONE.iter().map(|input| PinInfo {
            name: format!("ADC{input}"),
        });
        Descriptor {
            name: name.into(),
            fidelity: Fidelity::Cycle,
            capabilities: vec![Capability::Gpio],
            pins: (0..C::pins()).map(pin).chain(alone).collect(),
        }
    }

    fn drive(self, port: Port, bit: u16) -> Drive {
        let (output, high) = (port.ddr >> bit & 1 == 1, port.port >> bit & 1 == 1);
        let (voltage, resistance) = match (output, high) {
            (true, true) => (self.supply, OUTPUT),
            (true, false) => (Volt(0.0), OUTPUT),
            (false, true) => (self.supply, PULL_UP),
            (false, false) => return Drive::HighZ,
        };
        Drive::Source {
            voltage,
            resistance,
        }
    }

    /// Appends what changes on the pins when the registers go from `before` to
    /// `after`.
    pub fn changes(self, before: [Port; 3], after: [Port; 3], out: &mut Vec<Output>) {
        self.changed::<M328p>(before, after, out);
    }

    /// The same, of any chip.
    #[inline]
    pub(crate) fn changed<C: Chip>(
        self,
        before: C::Ports<Port>,
        after: C::Ports<Port>,
        out: &mut Vec<Output>,
    ) {
        for (port, side) in C::PORTS.all().iter().enumerate() {
            let (first, before, after) = (C::first(port), before[port], after[port]);
            let mut moved = (before.ddr ^ after.ddr) | (before.port ^ after.port);
            moved &= side.pins;
            while moved != 0 {
                // A bit of a byte: below 8.
                let bit = u16::try_from(moved.trailing_zeros()).unwrap_or(0);
                moved &= moved - 1;
                let drive = self.drive(after, bit);
                if drive != self.drive(before, bit) {
                    out.push(Output::Drive {
                        pin: PinId(first + bit),
                        drive,
                    });
                }
            }
        }
    }

    /// Updates the levels on the ports once `pin` is at `voltage`. Between the
    /// thresholds it keeps the last one, as the input's hysteresis does.
    pub fn read(self, levels: &mut [u8; 3], pin: PinId, voltage: Option<Volt>) {
        self.heard::<M328p>(levels, pin, voltage);
    }

    /// The same, of any chip.
    #[inline]
    pub(crate) fn heard<C: Chip>(
        self,
        levels: &mut C::Ports<u8>,
        pin: PinId,
        voltage: Option<Volt>,
    ) {
        let (port, bit) = C::place(pin.0);
        match self.thresholds.read(voltage) {
            Level::High => levels[port] |= 1 << bit,
            Level::Low => levels[port] &= !(1 << bit),
            Level::Undefined => {}
        }
    }
}
