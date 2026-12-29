//! How the serial port is set up, where it can be seen from outside the
//! bench.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use protobench_contracts::{Clock, Span, Time};

/// How the chip's serial port is set up at some moment: what the other end
/// of the wire has to know to talk with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SerialSetup {
    /// How long a bit lasts.
    pub bit: Span,
    /// Data bits in a frame, 5 to 9.
    pub bits: u8,
    /// Whether the parity bit makes the ones of a frame odd; `None` with no
    /// parity bit.
    pub odd: Option<bool>,
    /// Stop bits, 1 or 2.
    pub stops: u8,
    /// Whether the transmitter is on.
    pub sends: bool,
    /// Whether the receiver is on.
    pub listens: bool,
}

/// The serial port of a chip, to look at while the chip runs on a bench:
/// the chip keeps it up to date as its program sets the port up.
///
/// Cloned, it looks at the same chip.
#[derive(Debug, Clone)]
pub struct Serial {
    /// As `Uart::setup` packs it.
    setup: Arc<AtomicU64>,
    clock: Clock,
}

impl Serial {
    pub(crate) fn new(clock: Clock, setup: u64) -> Self {
        Self {
            setup: Arc::new(AtomicU64::new(setup)),
            clock,
        }
    }

    pub(crate) fn keep(&self, setup: u64) {
        self.setup.store(setup, Ordering::Relaxed);
    }

    /// How the port is set up now.
    pub fn setup(&self) -> SerialSetup {
        let setup = self.setup.load(Ordering::Relaxed);
        let field = |from: u32, bits: u32| setup >> from & ((1 << bits) - 1);
        let small = |from: u32, bits: u32| u8::try_from(field(from, bits)).unwrap_or(u8::MAX);
        SerialSetup {
            bit: self.clock.time_of(field(0, 32)) - Time::ZERO,
            bits: small(32, 4),
            odd: (field(37, 1) == 1).then_some(field(36, 1) == 1),
            stops: 1 + small(38, 1),
            sends: field(39, 1) == 1,
            listens: field(40, 1) == 1,
        }
    }
}
