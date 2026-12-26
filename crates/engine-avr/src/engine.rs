use std::fmt;

use protobench_contracts::{
    Capability, Clock, Descriptor, Drive, Engine, EngineError, Fidelity, Hertz, Input, Level, Ohm,
    Output, PinId, PinInfo, Stop, Thresholds, Time, Volt,
};

use crate::cpu::{Cpu, FLASH_WORDS, Port};

/// Pins of port B: `PinId(n)` is `PBn`.
pub const PORT_B_PINS: u16 = 8;

/// Typical resistance of an output, from the datasheet's drive curves at 5 V.
const OUTPUT: Ohm = Ohm(25.0);
/// The pull-up, 20 to 50 kΩ on the datasheet.
const PULL_UP: Ohm = Ohm(35_000.0);

/// The program does not fit in the flash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashError {
    /// Its size, in 16-bit words.
    pub words: usize,
}

impl fmt::Display for FlashError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} words do not fit in {FLASH_WORDS}", self.words)
    }
}

impl std::error::Error for FlashError {}

/// The `ATmega328P` of an Arduino Uno.
#[derive(Debug)]
pub struct Atmega328p {
    descriptor: Descriptor,
    clock: Clock,
    supply: Volt,
    thresholds: Thresholds,
    cpu: Cpu,
    now: Time,
}

impl Atmega328p {
    /// A chip with `program` in its flash, in 16-bit words from address 0.
    pub fn new(program: &[u16], clock: Hertz, supply: Volt) -> Result<Self, FlashError> {
        if program.len() > FLASH_WORDS {
            return Err(FlashError {
                words: program.len(),
            });
        }
        Ok(Self {
            descriptor: Descriptor {
                name: "atmega328p".into(),
                fidelity: Fidelity::Cycle,
                capabilities: vec![Capability::Gpio],
                pins: (0..PORT_B_PINS)
                    .map(|n| PinInfo {
                        name: format!("PB{n}"),
                    })
                    .collect(),
            },
            clock: Clock::new(clock),
            supply,
            thresholds: Thresholds {
                low_max: supply * 0.3,
                high_min: supply * 0.6,
            },
            cpu: Cpu::new(program),
            now: Time::ZERO,
        })
    }

    fn drive(&self, port: Port, pin: u16) -> Drive {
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
}

impl Engine for Atmega328p {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        Some(self.clock.time_of(self.cpu.cycles + self.cpu.next_cost()))
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        // In cycles from here on: no time arithmetic inside the loop.
        let last = self.clock.cycles_at(deadline);
        loop {
            let cost = self.cpu.next_cost();
            if self.cpu.cycles + cost > last {
                self.now = deadline;
                return Ok(Stop::Deadline);
            }
            let before = self.cpu.port_b;
            self.cpu.step(cost).map_err(EngineError::Unsupported)?;
            let after = self.cpu.port_b;
            if before == after {
                continue;
            }
            for pin in 0..PORT_B_PINS {
                let drive = self.drive(after, pin);
                if drive != self.drive(before, pin) {
                    out.push(Output::Drive {
                        pin: PinId(pin),
                        drive,
                    });
                }
            }
            self.now = self.clock.time_of(self.cpu.cycles);
            return Ok(Stop::Output);
        }
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        match input {
            Input::Pin { pin, voltage } if pin.0 < PORT_B_PINS => {
                let mask = 1 << pin.0;
                match self.thresholds.read(voltage) {
                    Level::High => self.cpu.pin_b |= mask,
                    Level::Low => self.cpu.pin_b &= !mask,
                    // Keeps the last reading, as the input's hysteresis does.
                    Level::Undefined => {}
                }
                Ok(())
            }
            other => Err(EngineError::Unsupported(format!("{other:?}"))),
        }
    }

    fn reset(&mut self) {
        self.cpu.reset();
        self.now = Time::ZERO;
    }
}
