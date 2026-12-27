use std::fmt;

use protobench_contracts::{
    Capability, Clock, Descriptor, Engine, EngineError, Hertz, Input, Output, Stop, Time, Volt,
};

use crate::{
    PINS, Pads,
    cpu::{Cpu, FLASH_WORDS},
    pc,
};

/// Reads a program in Intel HEX, what avr-gcc and the Arduino IDE write, into
/// 16-bit words from address 0.
pub fn parse_hex(text: &str) -> Result<Vec<u16>, HexError> {
    let mut bytes: Vec<u8> = Vec::new();
    for (index, line) in text.lines().map(str::trim).enumerate() {
        let error = HexError { line: index + 1 };
        if line.is_empty() {
            continue;
        }
        let digits = line.strip_prefix(':').ok_or(error)?;
        let record: Option<Vec<u8>> = digits
            .as_bytes()
            .chunks(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
            .collect();
        let record = record.ok_or(error)?;
        let sum = record
            .iter()
            .fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
        let [count, high, low, kind, data @ .., _] = &record[..] else {
            return Err(error);
        };
        if sum != 0 || data.len() != usize::from(*count) {
            return Err(error);
        }
        match kind {
            0 => {
                let at = usize::from(u16::from_be_bytes([*high, *low]));
                if bytes.len() < at + data.len() {
                    bytes.resize(at + data.len(), 0xff);
                }
                bytes[at..at + data.len()].copy_from_slice(data);
            }
            1 => break,
            // Where to start, which is always the reset vector here, and a
            // base address, which 32 KB of flash never needs unless it is 0.
            2 | 4 if data.iter().any(|byte| *byte != 0) => return Err(error),
            2..=5 => {}
            _ => return Err(error),
        }
    }
    if bytes.len() % 2 == 1 {
        bytes.push(0xff);
    }
    Ok(bytes
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect())
}

/// A program in Intel HEX that could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HexError {
    /// The line, from 1.
    pub line: usize,
}

impl fmt::Display for HexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {} of the HEX file cannot be read", self.line)
    }
}

impl std::error::Error for HexError {}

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
    levels: [u8; 3],
    /// The voltages on port C, the same.
    volts: [f64; 8],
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
        let mut cpu = Cpu::new(program);
        cpu.supply = supply.0;
        let mut descriptor = Pads::descriptor("atmega328p");
        descriptor.capabilities.push(Capability::Adc);
        Ok(Self {
            descriptor,
            clock: Clock::new(clock),
            pads: Pads::new(supply),
            cpu,
            levels: [0; 3],
            volts: [0.0; 8],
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
            let before = self.cpu.ports;
            self.cpu.step(cost).map_err(EngineError::Unsupported)?;
            self.cpu.pins = self.levels;
            self.cpu.volts = self.volts;
            if before == self.cpu.ports {
                continue;
            }
            self.pads.changes(before, self.cpu.ports, out);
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
            Input::Pin { pin, voltage } if pin.0 < PINS => {
                self.pads.read(&mut self.levels, pin, voltage);
                if let (Some(n @ 0..8), Some(volts)) = (pin.0.checked_sub(pc(0).0), voltage) {
                    // A pin nothing holds keeps what was on it.
                    self.volts[usize::from(n)] = volts.0;
                }
                // Otherwise the instruction has begun, and the next one sees it.
                if self.clock.cycles_at(at) <= self.cpu.cycles {
                    self.cpu.pins = self.levels;
                    self.cpu.volts = self.volts;
                }
                Ok(())
            }
            other => Err(EngineError::Unsupported(format!("{other:?}"))),
        }
    }

    fn reset(&mut self) {
        self.cpu.reset();
        self.levels = [0; 3];
        self.volts = [0.0; 8];
        self.now = Time::ZERO;
    }
}
