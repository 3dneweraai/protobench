use protobench_contracts::{
    Capability, Descriptor, Drive, Fidelity, Level, Ohm, Output, PinId, PinInfo, Thresholds, Volt,
};

/// Pins of port B: `PinId(n)` is `PBn`.
pub const PORT_B_PINS: u16 = 8;

/// Typical resistance of an output, from the datasheet's drive curves at 5 V.
const OUTPUT: Ohm = Ohm(25.0);
/// The pull-up, 20 to 50 kΩ on the datasheet.
const PULL_UP: Ohm = Ohm(35_000.0);

/// The registers that decide what port B does to its pins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Port {
    /// `DDRB`: ones are outputs.
    pub ddr: u8,
    /// `PORTB`: the level of an output, the pull-up of an input.
    pub port: u8,
}

/// The electrical side of port B, the same whichever engine runs the program.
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
        Descriptor {
            name: name.into(),
            fidelity: Fidelity::Cycle,
            capabilities: vec![Capability::Gpio],
            pins: (0..PORT_B_PINS)
                .map(|n| PinInfo {
                    name: format!("PB{n}"),
                })
                .collect(),
        }
    }

    fn drive(self, port: Port, pin: u16) -> Drive {
        let (output, high) = (port.ddr >> pin & 1 == 1, port.port >> pin & 1 == 1);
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
    pub fn changes(self, before: Port, after: Port, out: &mut Vec<Output>) {
        for pin in 0..PORT_B_PINS {
            let drive = self.drive(after, pin);
            if drive != self.drive(before, pin) {
                out.push(Output::Drive {
                    pin: PinId(pin),
                    drive,
                });
            }
        }
    }

    /// The levels on the port once `pin` is at `voltage`. Between the
    /// thresholds it keeps the last one, as the input's hysteresis does.
    pub fn read(self, levels: u8, pin: PinId, voltage: Option<Volt>) -> u8 {
        let mask = 1 << pin.0;
        match self.thresholds.read(voltage) {
            Level::High => levels | mask,
            Level::Low => levels & !mask,
            Level::Undefined => levels,
        }
    }
}
