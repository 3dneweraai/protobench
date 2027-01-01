//! `ATmega328P` and `ATmega2560` engine backed by simavr.
//!
//! simavr is under the GPL, so it runs in a process of its own
//! (`tools/simavr-bridge`), which this crate starts and exchanges numbers with.
//! It costs a round trip per deadline and per change on a pin, which makes it
//! the engine to check the Rust one against, not the one to work with.

mod process;

use std::{collections::VecDeque, io, path::PathBuf};

use process::{Bridge, PORTS, State};
use protobench_contracts::{
    Clock, Descriptor, Engine, EngineError, Hertz, Input, Output, PinId, Stop, Time, Volt,
};
use protobench_engine_avr::{ADC6, ADC7, Atmega328p, Atmega2560, Pads, Port};

/// A voltage as the bridge takes it: whole millivolts, as many as fit.
fn millivolts(volts: Volt) -> u16 {
    let most = f64::from(u16::MAX);
    // Rounded and inside what a `u16` holds, so the cast loses nothing.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = (volts.0 * 1_000.0).round().clamp(0.0, most) as u16;
    whole
}

/// The chip simavr runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    /// That of an Arduino Uno.
    Atmega328p,
    /// That of an Arduino Mega 2560.
    Atmega2560,
}

impl Model {
    /// As simavr calls it.
    fn name(self) -> &'static str {
        match self {
            Self::Atmega328p => "atmega328p",
            Self::Atmega2560 => "atmega2560",
        }
    }

    fn descriptor(self) -> Descriptor {
        match self {
            Self::Atmega328p => Atmega328p::describe("atmega328p (simavr)"),
            Self::Atmega2560 => Atmega2560::describe("atmega2560 (simavr)"),
        }
    }

    fn pins(self) -> u16 {
        match self {
            Self::Atmega328p => Atmega328p::PINS,
            Self::Atmega2560 => Atmega2560::PINS,
        }
    }

    /// Appends what changes on the pins when the ports go from `before` to
    /// `after`.
    fn moves(self, pads: Pads, before: [Port; PORTS], after: [Port; PORTS], out: &mut Vec<Output>) {
        match self {
            // It has B, C and D.
            Self::Atmega328p => {
                let its = |all: [Port; PORTS]| [all[1], all[2], all[3]];
                Atmega328p::moves(pads, its(before), its(after), out);
            }
            Self::Atmega2560 => Atmega2560::moves(pads, before, after, out),
        }
    }

    fn hears(self, pads: Pads, levels: &mut [u8; PORTS], pin: PinId, voltage: Option<Volt>) {
        match self {
            Self::Atmega328p => {
                let mut its = [levels[1], levels[2], levels[3]];
                Atmega328p::hears(pads, &mut its, pin, voltage);
                levels[1..4].copy_from_slice(&its);
            }
            Self::Atmega2560 => Atmega2560::hears(pads, levels, pin, voltage),
        }
    }

    /// The number the bridge knows an analog input by: from 1 for those of
    /// the converter, 17 and 18 for the `AIN0` and `AIN1` of the comparator.
    fn analog(self, pin: PinId) -> Option<u8> {
        let on = |letter: char, count: u16, first: u8| {
            let mut bits = (0..count).zip(first..);
            bits.find(|(bit, _)| self.pin(letter, *bit) == Some(pin))
                .map(|(_, input)| input)
        };
        let two = |first, second| {
            let which = [first, second].iter().position(|one| *one == Some(pin));
            which.map(|n| if n == 0 { 17 } else { 18 })
        };
        match self {
            Self::Atmega328p if pin == ADC6 => Some(7),
            Self::Atmega328p if pin == ADC7 => Some(8),
            Self::Atmega328p => on('C', 6, 1).or_else(|| two(self.pin('D', 6), self.pin('D', 7))),
            Self::Atmega2560 => on('F', 8, 1)
                .or_else(|| on('K', 8, 9))
                .or_else(|| two(self.pin('E', 2), self.pin('E', 3))),
        }
    }

    fn pin(self, letter: char, bit: u16) -> Option<PinId> {
        match self {
            Self::Atmega328p => Atmega328p::pin(letter, bit),
            Self::Atmega2560 => Atmega2560::pin(letter, bit),
        }
    }
}

/// A chip run by simavr.
#[derive(Debug)]
pub struct Simavr {
    model: Model,
    descriptor: Descriptor,
    clock: Clock,
    pads: Pads,
    program: Vec<u8>,
    path: PathBuf,
    supply: u16,
    bridge: io::Result<Bridge>,
    /// Where simavr is: often past `now`, inside an instruction.
    state: State,
    /// The ports as the pins outside have seen it.
    shown: [Port; PORTS],
    levels: [u8; PORTS],
    now: Time,
    /// Bytes for the serial ports, each with its port, not yet given to
    /// simavr.
    coming: VecDeque<(u8, u8)>,
    /// What each serial port was given to send, and the cycle each
    /// instruction that did it ended at.
    sent: [Vec<(u64, u8)>; 4],
}

impl Simavr {
    /// Starts the bridge at `path` with `program`, in 16-bit words from
    /// address 0, on an `ATmega328P`.
    pub fn new(
        path: impl Into<PathBuf>,
        program: &[u16],
        clock: Hertz,
        supply: Volt,
    ) -> io::Result<Self> {
        Self::of(Model::Atmega328p, path, program, clock, supply)
    }

    /// The same, on the chip that `model` says.
    pub fn of(
        model: Model,
        path: impl Into<PathBuf>,
        program: &[u16],
        clock: Hertz,
        supply: Volt,
    ) -> io::Result<Self> {
        let path = path.into();
        let program: Vec<u8> = program.iter().flat_map(|w| w.to_le_bytes()).collect();
        Ok(Self {
            model,
            descriptor: model.descriptor(),
            clock: Clock::new(clock),
            pads: Pads::new(supply),
            bridge: Ok(Bridge::start(
                &path,
                model,
                &program,
                clock,
                millivolts(supply),
            )?),
            program,
            path,
            supply: millivolts(supply),
            state: State::default(),
            shown: [Port::default(); PORTS],
            levels: [0; PORTS],
            now: Time::ZERO,
            coming: VecDeque::new(),
            sent: Default::default(),
        })
    }

    /// Gives the serial port a byte, as if its frame had just begun on RXD.
    ///
    /// simavr reads no wave: it takes the byte whole, and says it is there
    /// the time of a frame later.
    pub fn receive(&mut self, byte: u8) {
        self.receive_on(0, byte);
    }

    /// The same, on the serial port of this number.
    pub fn receive_on(&mut self, port: u8, byte: u8) {
        self.coming.push_back((port, byte));
    }

    /// The bytes written to UDR0 so far, each with the cycle the instruction
    /// that wrote it ended at.
    ///
    /// simavr puts no wave on TXD: this is all it tells of what it sends.
    #[must_use]
    pub fn sent(&self) -> &[(u64, u8)] {
        self.sent_on(0)
    }

    /// The same, of the serial port of this number: none when the chip has
    /// not that many.
    #[must_use]
    pub fn sent_on(&self, port: usize) -> &[(u64, u8)] {
        self.sent.get(port).map_or(&[], Vec::as_slice)
    }

    /// Lets simavr run until it reaches `cycle` or changes the port.
    fn run_to(&mut self, cycle: u64) -> Result<(), EngineError> {
        let failed = |e: &io::Error| EngineError::Failed(format!("simavr: {e}"));
        loop {
            let bridge = self.bridge.as_mut().map_err(|e| failed(e))?;
            let comes = self.coming.pop_front();
            self.state = bridge
                .run(cycle, self.levels, comes, None)
                .map_err(|e| failed(&e))?;
            if self.state.stopped {
                let what = format!("simavr gave up at cycle {}", self.state.cycle);
                return Err(EngineError::Unsupported(what));
            }
            // It stops to tell of a byte, and has to be sent on its way.
            let Some((port, byte)) = self.state.sent else {
                return Ok(());
            };
            if let Some(sent) = self.sent.get_mut(port) {
                sent.push((self.state.cycle, byte));
            }
            if self.state.cycle >= cycle {
                return Ok(());
            }
        }
    }
}

impl Engine for Simavr {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        // simavr only knows how long an instruction takes after running it.
        let changed = self.state.ports != self.shown;
        Some(self.clock.time_of(self.state.cycle + u64::from(!changed)))
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        let last = self.clock.cycles_at(deadline);
        loop {
            if self.state.ports != self.shown {
                if self.state.cycle > last {
                    break;
                }
                self.model
                    .moves(self.pads, self.shown, self.state.ports, out);
                self.shown = self.state.ports;
                if !out.is_empty() {
                    self.now = self.clock.time_of(self.state.cycle);
                    return Ok(Stop::Output);
                }
            }
            if self.state.cycle >= last {
                break;
            }
            self.run_to(last)?;
        }
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        // The instruction under way has to begin before the levels change: it
        // sees them as they were.
        let cycle = self.clock.cycles_at(at);
        if cycle > self.state.cycle {
            self.run_to(cycle)?;
        }
        self.now = at;
        match input {
            Input::Pin { pin, voltage } if usize::from(pin.0) < self.descriptor.pins.len() => {
                // One with no port has no level.
                if pin.0 < self.model.pins() {
                    self.model.hears(self.pads, &mut self.levels, pin, voltage);
                }
                // A pin nothing holds keeps what was on it.
                if let (Some(input), Some(volts)) = (self.model.analog(pin), voltage) {
                    let failed = |e: &io::Error| EngineError::Failed(format!("simavr: {e}"));
                    let bridge = self.bridge.as_mut().map_err(|e| failed(e))?;
                    // It runs nowhere: simavr is at this cycle, or past it.
                    let volts = Some((input, millivolts(volts)));
                    self.state = bridge
                        .run(self.state.cycle, self.levels, None, volts)
                        .map_err(|e| failed(&e))?;
                }
                Ok(())
            }
            other => Err(EngineError::Unsupported(format!("{other:?}"))),
        }
    }

    fn reset(&mut self) {
        let clock = self.clock.frequency();
        self.bridge = Bridge::start(&self.path, self.model, &self.program, clock, self.supply);
        self.state = State::default();
        self.shown = [Port::default(); PORTS];
        self.levels = [0; PORTS];
        self.now = Time::ZERO;
        self.coming.clear();
        self.sent = Default::default();
    }
}
