//! What the program does with each pin, for who looks from outside to say what
//! is wired where the program does not expect it.
//!
//! A port is read whole, all eight pins at once, and the program then looks at
//! one bit of it. Which one is found in the instructions that follow the read:
//! the compiler puts the mask right after it.

use protobench_contracts::PinId;

use crate::{
    Port,
    chip::{Chip, Many, kept},
    cpu::{Cpu, measured},
    engine::Avr,
    op::{Imm, One, Op, Two},
};

/// How far after a read what is done with it is looked for, in instructions.
const FOLLOWED: usize = 6;

/// Whether the program looks at the level of a pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Reads {
    /// It never did.
    #[default]
    No,
    /// It read the whole port, and what it looks at in it is not known.
    Perhaps,
    /// It did, or an interrupt waits for it.
    Yes,
}

/// What the program does with a pin, since power came on.
// Each is so or not, and none says anything of another.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PinUse {
    /// Whether it is an output now.
    pub is_output: bool,
    /// Whether it is an input held high by the pull-up of the chip now.
    pub is_pulled_up: bool,
    /// Whether it ever was an output.
    pub was_output: bool,
    /// Whether the program ever set it high, or had it pulled up.
    pub was_raised: bool,
    /// Whether the program looks at its level.
    pub reads: Reads,
    /// Whether the converter measured its voltage.
    pub is_measured: bool,
    /// Whether the serial port, the SPI or the two-wire interface has it.
    /// What it is then, an output or not, is not told: it changes with every
    /// bit.
    pub is_on_bus: bool,
}

impl PinUse {
    /// Whether the program did anything with it, as far as is known.
    pub fn is_used(self) -> bool {
        self.was_output
            || self.was_raised
            || self.reads != Reads::No
            || self.is_measured
            || self.is_on_bus
    }
}

/// What is kept of it as the program runs, a byte for each port.
#[derive(Debug)]
pub(crate) struct Uses<C: Chip> {
    /// Pins that were outputs, and pins that were set high or pulled up.
    outputs: C::Ports<u8>,
    raised: C::Ports<u8>,
    /// Pins it looked at.
    read: C::Ports<u8>,
    /// Ports it read without it being known what it looks at.
    whole: C::Ports<bool>,
    /// Inputs of the converter.
    pub(crate) measured: u16,
    /// Whether it asked the comparator, which has two pins.
    pub(crate) compared: bool,
}
kept!(struct Uses { measured, compared } many { outputs, raised, read, whole } leaves {});

impl<C: Chip> Uses<C> {
    pub(crate) fn new() -> Self {
        let none = C::Ports::each(|_| 0);
        Self {
            outputs: none,
            raised: none,
            read: none,
            whole: C::Ports::each(|_| false),
            measured: 0,
            compared: false,
        }
    }

    /// A port was written, and is so now.
    #[inline]
    pub(crate) fn set(&mut self, n: usize, port: Port) {
        self.outputs[n] |= port.ddr;
        self.raised[n] |= port.port;
    }

    /// The program looks at one pin.
    pub(crate) fn look(&mut self, port: usize, bit: u8) {
        self.read[port] |= 1 << bit;
    }
}

impl<C: Chip> Cpu<C> {
    /// Takes note of the pins the program looks at with the instruction it is
    /// at, which reads a whole port.
    #[inline(never)]
    pub(crate) fn look_at(&mut self, port: usize) {
        let (into, next) = match self.op_at(self.program_counter()) {
            Some(Op::In { d, .. } | Op::Load { d, .. }) => (d, self.program_counter() + 1),
            Some(Op::Lds { d, .. }) => (d, self.program_counter() + 2),
            _ => {
                self.uses.whole[port] = true;
                return;
            }
        };
        match self.asked_of(into, next) {
            Some((mask, is_all)) => {
                self.uses.read[port] |= mask;
                self.uses.whole[port] |= !is_all;
            }
            None => self.uses.whole[port] = true,
        }
    }

    /// Which bits of what was just read into the register `d` the
    /// instructions from `at` on look at, and whether those are all. `None`
    /// when they do something else with it.
    fn asked_of(&self, d: u8, at: usize) -> Option<(u8, bool)> {
        let mut shifted = 0;
        // A number put in another register on the way there.
        let mut loaded: Option<(u8, u8)> = None;
        for at in at..at + FOLLOWED {
            let mask = match self.op_at(at)? {
                Op::Imm {
                    op: Imm::Ldi,
                    d: other,
                    k,
                } if other != d && loaded.is_none() => {
                    loaded = Some((other, k));
                    continue;
                }
                Op::One {
                    op: One::Lsr,
                    d: same,
                } if same == d => {
                    shifted += 1;
                    continue;
                }
                Op::Imm {
                    op: Imm::Andi,
                    d: same,
                    k,
                } if same == d => k,
                Op::Two {
                    op: Two::And,
                    d: a,
                    r: b,
                } if a != b && (a == d || b == d) => {
                    let other = if a == d { b } else { a };
                    match loaded {
                        Some((known, k)) if known == other => k,
                        _ => self.reg(other),
                    }
                }
                // The rest of it is still there, and may be looked at later.
                Op::SkipReg { r, bit, .. } if r == d => {
                    return Some(((1_u8 << bit) << shifted, false));
                }
                Op::Bst { d: same, bit } if same == d => {
                    return Some(((1_u8 << bit) << shifted, false));
                }
                _ => return None,
            };
            return Some((mask << shifted, true));
        }
        None
    }
}

impl<C: Chip> Avr<C> {
    /// What the program does with a pin, since power came on.
    pub(crate) fn pin_use(&self, pin: PinId) -> PinUse {
        if let Some(input) = C::alone(pin.0) {
            return PinUse {
                is_measured: self.cpu.uses.measured >> input & 1 == 1,
                ..PinUse::default()
            };
        }
        let spot @ (port, bit) = C::place(pin.0);
        let has = |mask: u8| mask >> bit & 1 == 1;
        let uses = &self.cpu.uses;
        let is_on_bus = has(self.cpu.on_bus()[port]);
        let now = self.shown_port(port);
        let compared = uses.compared && C::COMPARED.contains(&spot);
        let reads = if has(uses.read[port]) || has(self.cpu.awaited()[port]) {
            Reads::Yes
        } else if uses.whole[port] || compared {
            Reads::Perhaps
        } else {
            Reads::No
        };
        PinUse {
            is_output: !is_on_bus && has(now.ddr),
            is_pulled_up: !is_on_bus && !has(now.ddr) && has(now.port),
            was_output: has(uses.outputs[port]),
            was_raised: has(uses.raised[port]),
            reads,
            is_measured: measured::<C>(spot).is_some_and(|input| uses.measured >> input & 1 == 1),
            is_on_bus,
        }
    }
}
