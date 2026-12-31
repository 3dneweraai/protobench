//! A few things to try a program on an `ATmega2560` with: the chip, alone,
//! and what it does to its pins, read from what it tells.

use protobench_conformance::{Scenario, Trace, trace};
use protobench_contracts::{Hertz, Input, PinId, Span, Time, Volt};
use protobench_engine_avr::Atmega2560;

use super::serial::line;
use super::{ldi, sts};

/// How many vectors it has, of two words each.
pub(crate) const VECTORS: usize = 57;

pub(crate) fn pin(port: char, bit: u16) -> PinId {
    Atmega2560::pin(port, bit).unwrap()
}

/// The light of the board, on which these programs show what they do.
pub(crate) fn light() -> PinId {
    pin('B', 7)
}

pub(crate) fn cycle(n: u64) -> Time {
    Time::from_ps(n * 62_500)
}

pub(crate) fn volts(at: u64, pin: PinId, volts: f64) -> (Time, Input) {
    let voltage = Some(Volt(volts));
    (cycle(at), Input::Pin { pin, voltage })
}

pub(crate) fn mega(program: &[u16]) -> Atmega2560 {
    Atmega2560::new(program, Hertz::new(16_000_000).unwrap(), Volt(5.0)).unwrap()
}

/// What a chip does to its pins in `cycles`, with `inputs` on the way.
pub(crate) fn follow(chip: &mut Atmega2560, inputs: Vec<(Time, Input)>, cycles: u64) -> Trace {
    let scenario = Scenario {
        length: Span::from_ps(cycles * 62_500),
        inputs,
    };
    trace(chip, &scenario, scenario.length).unwrap()
}

pub(crate) fn run(program: &[u16], inputs: Vec<(Time, Input)>, cycles: u64) -> Trace {
    follow(&mut mega(program), inputs, cycles)
}

/// The cycles at which the chip moves `pin`, as an output, to another level.
pub(crate) fn flips(trace: &Trace, pin: PinId) -> Vec<u64> {
    let mut last = None;
    let mut flips = Vec::new();
    for (at, level) in line(trace, pin) {
        if level.is_some() && last.is_some() && level != last {
            flips.push(at);
        }
        last = level.or(last);
    }
    flips
}

/// `main` from cycle 3, and a handler at some of the vectors. Any other
/// interrupt stops the run at an instruction that does not exist.
pub(crate) fn image(main: &[u16], handlers: &[(usize, &[u16])]) -> Vec<u16> {
    let mut words = vec![0xffff; 2 * VECTORS];
    let jump = |to: usize| [0x940c, u16::try_from(to).unwrap()];
    words[..2].copy_from_slice(&jump(2 * VECTORS));
    words.extend(main);
    for (vector, handler) in handlers {
        let at = words.len();
        words[2 * vector..2 * vector + 2].copy_from_slice(&jump(at));
        words.extend(*handler);
    }
    words
}

/// Writes a register, through r16.
pub(crate) fn set(at: u16, value: u16) -> Vec<u16> {
    words![ldi(16, value), sts(at, 16)]
}

/// Writes one of two bytes, the high one first.
pub(crate) fn wide(at: u16, value: u16) -> Vec<u16> {
    words![set(at + 1, value >> 8), set(at, value & 0xff)]
}
