//! The board that is not there: the same test program, in the simulated chip,
//! wired as a project says.

use std::{collections::VecDeque, time::Duration};

use protobench_contracts::{Span, Time};
use protobench_engine_avr::parse_hex;
use protobench_flash::{Lost, Transport};
use protobench_project::{Built, Project, build};

use crate::{
    FIRMWARE,
    protocol::{PINS, pin_of},
};

/// How often what the board said is looked for.
const LOOK: Span = Span::from_us(250);

/// The voltage on each pin. `None` where nothing is plugged in, and where
/// nothing holds it.
pub(crate) type Volts = [Option<f64>; PINS as usize];

/// A simulated board with the test program on it, as a port.
#[derive(Debug)]
pub struct Simulated {
    built: Built,
    come: VecDeque<u8>,
    /// The voltages as each line was over.
    then: Vec<Volts>,
}

impl Simulated {
    /// The board of a project. `None` when it makes no circuit.
    pub fn new(project: &Project) -> Option<Self> {
        Self::with(project, &parse_hex(FIRMWARE).ok()?)
    }

    /// The same with some other program on it.
    pub(crate) fn with(project: &Project, program: &[u16]) -> Option<Self> {
        let mut board = Self {
            built: build(project, program).ok()?,
            come: VecDeque::new(),
            then: Vec::new(),
        };
        // Until it listens.
        board.go(Time::ZERO + LOOK).ok()?;
        Some(board)
    }

    /// The bench it is on, for a hand to do something there meanwhile.
    pub fn built(&mut self) -> &mut Built {
        &mut self.built
    }

    /// The voltages as each line it said was over, in order.
    pub(crate) fn then(&self) -> &[Volts] {
        &self.then
    }

    fn volts(&self) -> Volts {
        let mut all = [None; PINS as usize];
        for (n, volts) in (0..PINS).zip(&mut all) {
            let net = self.built.net(pin_of(n));
            let held = net.and_then(|net| self.built.bench.voltage(net));
            *volts = held.map(|held| held.0);
        }
        all
    }

    fn go(&mut self, until: Time) -> Result<(), Lost> {
        self.built.run_until(until).map_err(|_| Lost)?;
        self.come.extend(self.built.serial.take());
        Ok(())
    }
}

fn span(time: Duration) -> Span {
    Span::from_us(u64::try_from(time.as_micros()).unwrap_or(u64::MAX / 1_000_000))
}

// Its time is counted, and not waited for: nothing here is ever pending.
#[allow(clippy::unused_async_trait_impl)]
impl Transport for Simulated {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Lost> {
        self.built.serial.send(self.built.bench.now(), bytes);
        Ok(())
    }

    async fn read(&mut self, into: &mut [u8], wait: Duration) -> Result<usize, Lost> {
        let until = self.built.bench.now() + span(wait);
        while self.come.is_empty() && self.built.bench.now() < until {
            self.go((self.built.bench.now() + LOOK).min(until))?;
        }
        let count = into.len().min(self.come.len());
        for (place, byte) in into.iter_mut().zip(self.come.drain(..count)) {
            *place = byte;
        }
        if into[..count].contains(&b'\n') {
            // The pins stay as they are for a while after it.
            self.then.push(self.volts());
        }
        Ok(count)
    }

    async fn lines(&mut self, _on: bool) -> Result<(), Lost> {
        Ok(())
    }

    async fn rate(&mut self, _baud: u32) -> Result<(), Lost> {
        Ok(())
    }

    fn clock(&self) -> Duration {
        Duration::from_micros(self.built.bench.now().as_ps() / 1_000_000)
    }

    async fn pause(&mut self, time: Duration) {
        // A bench that stops is told of by what is asked next.
        let _ = self.go(self.built.bench.now() + span(time));
    }
}
