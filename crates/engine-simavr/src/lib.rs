//! `ATmega328P` engine backed by simavr.
//!
//! simavr is under the GPL, so it runs in a process of its own
//! (`tools/simavr-bridge`), which this crate starts and exchanges numbers with.
//! It costs a round trip per deadline and per change on a pin, which makes it
//! the engine to check the Rust one against, not the one to work with.

mod process;

use std::{collections::VecDeque, io, path::PathBuf};

use process::{Bridge, State};
use protobench_contracts::{
    Clock, Descriptor, Engine, EngineError, Hertz, Input, Output, Stop, Time, Volt,
};
use protobench_engine_avr::{PINS, Pads, Port, pc, pd};

/// A voltage as the bridge takes it: whole millivolts, as many as fit.
fn millivolts(volts: Volt) -> u16 {
    let most = f64::from(u16::MAX);
    // Rounded and inside what a `u16` holds, so the cast loses nothing.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = (volts.0 * 1_000.0).round().clamp(0.0, most) as u16;
    whole
}

/// The number the bridge knows an analog input by: 1 to 6 for PC0 to PC5,
/// where the converter measures, 9 and 10 for the `AIN0` and `AIN1` of the
/// comparator, which are PD6 and PD7.
fn analog(pin: u16) -> Option<u8> {
    let first = pc(0).0;
    let input = match pin {
        _ if (first..first + 6).contains(&pin) => 1 + pin - first,
        _ if pin == pd(6).0 => 9,
        _ if pin == pd(7).0 => 10,
        _ => return None,
    };
    u8::try_from(input).ok()
}

/// The `ATmega328P` of an Arduino Uno, run by simavr.
#[derive(Debug)]
pub struct Simavr {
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
    shown: [Port; 3],
    levels: [u8; 3],
    now: Time,
    /// Bytes for the serial port, not yet given to simavr.
    coming: VecDeque<u8>,
    /// What the serial port was given to send, and the cycle each
    /// instruction that did it ended at.
    sent: Vec<(u64, u8)>,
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
            bridge: Ok(Bridge::start(&path, &program, clock, millivolts(supply))?),
            program,
            path,
            supply: millivolts(supply),
            state: State::default(),
            shown: [Port::default(); 3],
            levels: [0; 3],
            now: Time::ZERO,
            coming: VecDeque::new(),
            sent: Vec::new(),
        })
    }

    /// Gives the serial port a byte, as if its frame had just begun on RXD.
    ///
    /// simavr reads no wave: it takes the byte whole, and says it is there
    /// the time of a frame later.
    pub fn receive(&mut self, byte: u8) {
        self.coming.push_back(byte);
    }

    /// The bytes written to UDR0 so far, each with the cycle the instruction
    /// that wrote it ended at.
    ///
    /// simavr puts no wave on TXD: this is all it tells of what it sends.
    #[must_use]
    pub fn sent(&self) -> &[(u64, u8)] {
        &self.sent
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
            let Some(byte) = self.state.sent else {
                return Ok(());
            };
            self.sent.push((self.state.cycle, byte));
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
                // A pin nothing holds keeps what was on it.
                if let (Some(input), Some(volts)) = (analog(pin.0), voltage) {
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
        self.bridge = Bridge::start(&self.path, &self.program, clock, self.supply);
        self.state = State::default();
        self.shown = [Port::default(); 3];
        self.levels = [0; 3];
        self.now = Time::ZERO;
        self.coming.clear();
        self.sent.clear();
    }
}
