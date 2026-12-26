//! `ATmega328P` engine backed by simavr.
//!
//! simavr is under the GPL, so it runs in a process of its own
//! (`tools/simavr-bridge`), which this crate starts and exchanges numbers with.
//! It costs a round trip per deadline and per change on a pin, which makes it
//! the engine to check the Rust one against, not the one to work with.

mod process;

use std::{io, path::PathBuf};

use process::{Bridge, State};
use protobench_contracts::{
    Clock, Descriptor, Engine, EngineError, Hertz, Input, Output, Stop, Time, Volt,
};
use protobench_engine_avr::{PINS, Pads, Port};

/// The `ATmega328P` of an Arduino Uno, run by simavr.
#[derive(Debug)]
pub struct Simavr {
    descriptor: Descriptor,
    clock: Clock,
    pads: Pads,
    program: Vec<u8>,
    path: PathBuf,
    bridge: io::Result<Bridge>,
    /// Where simavr is: often past `now`, inside an instruction.
    state: State,
    /// The ports as the pins outside have seen it.
    shown: [Port; 3],
    levels: [u8; 3],
    now: Time,
}

impl Simavr {
    /// Starts the bridge at `path` with `program`, in 16-bit words from
    /// address 0.
    pub fn new(
        path: impl Into<PathBuf>,
        program: &[u16],
        clock: Hertz,
        supply: Volt,
    ) -> io::Result<Self> {
        let path = path.into();
        let program: Vec<u8> = program.iter().flat_map(|w| w.to_le_bytes()).collect();
        Ok(Self {
            descriptor: Pads::descriptor("atmega328p (simavr)"),
            clock: Clock::new(clock),
            pads: Pads::new(supply),
            bridge: Ok(Bridge::start(&path, &program, clock)?),
            program,
            path,
            state: State::default(),
            shown: [Port::default(); 3],
            levels: [0; 3],
            now: Time::ZERO,
        })
    }

    /// Lets simavr run until it reaches `cycle` or changes the port.
    fn run_to(&mut self, cycle: u64) -> Result<(), EngineError> {
        let failed = |e: &io::Error| EngineError::Failed(format!("simavr: {e}"));
        let bridge = self.bridge.as_mut().map_err(|e| failed(e))?;
        self.state = bridge.run(cycle, self.levels).map_err(|e| failed(&e))?;
        if self.state.stopped {
            let what = format!("simavr gave up at cycle {}", self.state.cycle);
            return Err(EngineError::Unsupported(what));
        }
        Ok(())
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
                self.pads.changes(self.shown, self.state.ports, out);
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
            Input::Pin { pin, voltage } if pin.0 < PINS => {
                self.pads.read(&mut self.levels, pin, voltage);
                Ok(())
            }
            other => Err(EngineError::Unsupported(format!("{other:?}"))),
        }
    }

    fn reset(&mut self) {
        self.bridge = Bridge::start(&self.path, &self.program, self.clock.frequency());
        self.state = State::default();
        self.shown = [Port::default(); 3];
        self.levels = [0; 3];
        self.now = Time::ZERO;
    }
}
