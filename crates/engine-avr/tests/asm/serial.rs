//! The serial port's registers and vectors, a few more instructions, and
//! frames as they look on a wire.

use protobench_conformance::Trace;
use protobench_contracts::{Drive, Input, Output, PinId, Time, Volt};

pub(crate) use super::sbrs;
use super::{ldi, lds, rjmp, sts};

pub(crate) const UCSR0A: u16 = 0xc0;
pub(crate) const UCSR0B: u16 = 0xc1;
pub(crate) const UCSR0C: u16 = 0xc2;
pub(crate) const UBRR0L: u16 = 0xc4;
pub(crate) const UBRR0H: u16 = 0xc5;
pub(crate) const UDR0: u16 = 0xc6;

// Flags of UCSR0A. The first three are also what lets each interrupt, in
// UCSR0B.
pub(crate) const RXC: u16 = 1 << 7;
pub(crate) const TXC: u16 = 1 << 6;
pub(crate) const UDRE: u16 = 1 << 5;
pub(crate) const FE: u16 = 1 << 4;
pub(crate) const DOR: u16 = 1 << 3;
pub(crate) const UPE: u16 = 1 << 2;
pub(crate) const U2X: u16 = 1 << 1;
// And the rest of UCSR0B.
pub(crate) const RXEN: u16 = 1 << 4;
pub(crate) const TXEN: u16 = 1 << 3;
pub(crate) const UCSZ02: u16 = 1 << 2;
pub(crate) const TXB8: u16 = 1 << 0;

pub(crate) const USART_RX: usize = 18;
pub(crate) const USART_UDRE: usize = 19;
pub(crate) const USART_TX: usize = 20;

/// The pins the port listens and talks on: PD0 and PD1.
pub(crate) const RXD: PinId = PinId(15);
pub(crate) const TXD: PinId = PinId(16);

pub(crate) fn andi(d: u16, k: u16) -> u16 {
    0x7000 | (k >> 4) << 8 | (d - 16) << 4 | k & 0x0f
}

pub(crate) fn mov(d: u16, r: u16) -> u16 {
    0x2c00 | (r & 0x10) << 5 | d << 4 | r & 0x0f
}

pub(crate) fn add(d: u16, r: u16) -> u16 {
    0x0c00 | (r & 0x10) << 5 | d << 4 | r & 0x0f
}

/// Sets the port up, from cycle 3 to 18: twice the rate or not, the frames,
/// the divisor, whose low byte is written at 15, and what is turned on.
pub(crate) fn open(divisor: u16, double: bool, format: Format, control: u16) -> Vec<u16> {
    open_at(UCSR0A, divisor, double, format, control)
}

/// The same with the port whose registers begin at `at`.
pub(crate) fn open_at(
    at: u16,
    divisor: u16,
    double: bool,
    format: Format,
    control: u16,
) -> Vec<u16> {
    words![
        ldi(16, if double { U2X } else { 0 }),
        sts(at, 16),
        ldi(16, format.ucsr0c()),
        sts(at + (UCSR0C - UCSR0A), 16),
        ldi(16, divisor >> 8),
        sts(at + (UBRR0H - UCSR0A), 16),
        ldi(16, divisor & 0xff),
        sts(at + (UBRR0L - UCSR0A), 16),
        ldi(16, control | format.ucsr0b()),
        sts(at + (UCSR0B - UCSR0A), 16),
    ]
}

/// Sends what is in r17 once UDR0 has room: 2 cycles when it has, and 5 for
/// each look before that.
pub(crate) fn send() -> Vec<u16> {
    words![lds(18, UCSR0A), sbrs(18, 5), rjmp(-4), sts(UDR0, 17)]
}

/// A cycle of a chip at 16 MHz.
pub(crate) fn cycle(n: u64) -> Time {
    Time::from_ps(n * 62_500)
}

/// How frames are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Format {
    /// Data bits, 5 to 9.
    pub(crate) bits: u16,
    /// Whether the parity is odd, when there is a parity bit.
    pub(crate) parity: Option<bool>,
    pub(crate) stops: u16,
}

impl Format {
    /// What everyone uses: 8N1.
    pub(crate) const PLAIN: Self = Self {
        bits: 8,
        parity: None,
        stops: 1,
    };

    /// What to write to UCSR0C for it.
    pub(crate) fn ucsr0c(self) -> u16 {
        let size = if self.bits == 9 { 3 } else { self.bits - 5 };
        let parity = self.parity.map_or(0, |odd| 2 | u16::from(odd));
        parity << 4 | (self.stops - 1) << 3 | size << 1
    }

    /// And the bit of UCSR0B that goes with it.
    pub(crate) fn ucsr0b(self) -> u16 {
        if self.bits == 9 { UCSZ02 } else { 0 }
    }

    pub(crate) fn mask(self) -> u16 {
        (1 << self.bits) - 1
    }

    /// Bits in a frame, with the start bit.
    pub(crate) fn length(self) -> u64 {
        u64::from(1 + self.bits + u16::from(self.parity.is_some()) + self.stops)
    }

    /// The parity bit that goes with `data`.
    fn parity_of(self, data: u16) -> Option<bool> {
        let ones = (data & self.mask()).count_ones() % 2 == 1;
        self.parity.map(|odd| ones != odd)
    }

    /// A frame as the datasheet draws it, level by level.
    pub(crate) fn levels(self, data: u16) -> Vec<bool> {
        let mut levels = vec![false];
        levels.extend((0..self.bits).map(|n| data >> n & 1 == 1));
        levels.extend(self.parity_of(data));
        levels.extend((0..self.stops).map(|_| true));
        levels
    }
}

/// Levels on a pin, one after the other from the cycle `from`, each for
/// `bit` cycles, as changes of its voltage. The line is taken to be high
/// before them.
pub(crate) fn wave(pin: PinId, from: u64, bit: u64, levels: &[bool]) -> Vec<(Time, Input)> {
    let mut last = true;
    let mut inputs = Vec::new();
    for (n, &level) in (0..).zip(levels) {
        if level != last {
            let voltage = Some(Volt(if level { 5.0 } else { 0.0 }));
            inputs.push((cycle(from + n * bit), Input::Pin { pin, voltage }));
            last = level;
        }
    }
    inputs
}

/// What a chip did to one of its pins, change by change: the cycle, and the
/// level it holds the pin at, or `None` when it does not hold it.
pub(crate) fn line(trace: &Trace, pin: PinId) -> Vec<(u64, Option<bool>)> {
    let mut changes = Vec::new();
    for (at, outputs) in trace {
        for output in outputs {
            let Output::Drive { pin: moved, drive } = output else {
                continue;
            };
            if *moved != pin {
                continue;
            }
            let level = match drive {
                // An output, not a pull-up.
                Drive::Source {
                    voltage,
                    resistance,
                } if resistance.0 < 1_000.0 => Some(voltage.0 > 2.5),
                _ => None,
            };
            changes.push((at.as_ps() / 62_500, level));
        }
    }
    changes
}

/// The frames on a line that rests high: the cycle each start bit begins at,
/// and the data. `edges` are the cycles the line changes level at, and what
/// to. A frame that is not over by the cycle `end` is left out.
///
/// Panics at a frame that is not as `format` says: an edge that is not
/// between two bits, a wrong parity bit, a stop bit that is low.
pub(crate) fn frames(edges: &[(u64, bool)], bit: u64, format: Format, end: u64) -> Vec<(u64, u16)> {
    let level_at = |cycle: u64| {
        let before = edges.iter().take_while(|(at, _)| *at <= cycle);
        before.last().is_none_or(|(_, level)| *level)
    };
    let mut found = Vec::new();
    let mut free = 0;
    for &(start, level) in edges {
        if level || start < free {
            continue;
        }
        let over = start + format.length() * bit;
        if over > end {
            break;
        }
        for (at, _) in edges.iter().filter(|(at, _)| (start..over).contains(at)) {
            assert_eq!(
                (at - start) % bit,
                0,
                "an edge at {at}, in the frame from {start}"
            );
        }
        let levels: Vec<bool> = (0..format.length())
            .map(|n| level_at(start + n * bit + bit / 2))
            .collect();
        let bits = levels.iter().skip(1).zip(0..format.bits);
        let data = bits.fold(0, |data, (level, n)| data | u16::from(*level) << n);
        assert_eq!(levels, format.levels(data), "the frame from {start}");
        found.push((start, data));
        free = over;
    }
    found
}
