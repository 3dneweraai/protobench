use std::fmt;

use protobench_contracts::{
    Clock, Descriptor, Engine, EngineError, Hertz, Input, Output, Stop, Time, Volt,
};

use crate::{
    PORT_B_PINS, Pads,
    cpu::{Cpu, FLASH_WORDS},
};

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
    pads: Pads,
    cpu: Cpu,
    /// Levels on the pins. An instruction sees them as they were when it began.
    levels: u8,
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
            descriptor: Pads::descriptor("atmega328p"),
            clock: Clock::new(clock),
            pads: Pads::new(supply),
            cpu: Cpu::new(program),
            levels: 0,
            now: Time::ZERO,
        })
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
            self.cpu.pin_b = self.levels;
            if before == self.cpu.port_b {
                continue;
            }
            self.pads.changes(before, self.cpu.port_b, out);
            if out.is_empty() {
                continue;
            }
            self.now = self.clock.time_of(self.cpu.cycles);
            return Ok(Stop::Output);
        }
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        match input {
            Input::Pin { pin, voltage } if pin.0 < PORT_B_PINS => {
                self.levels = self.pads.read(self.levels, pin, voltage);
                // Otherwise the instruction has begun, and the next one sees it.
                if self.clock.cycles_at(at) <= self.cpu.cycles {
                    self.cpu.pin_b = self.levels;
                }
                Ok(())
            }
            other => Err(EngineError::Unsupported(format!("{other:?}"))),
        }
    }

    fn reset(&mut self) {
        self.cpu.reset();
        self.levels = 0;
        self.now = Time::ZERO;
    }
}
