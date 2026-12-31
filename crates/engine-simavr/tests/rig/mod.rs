//! The chip the instructions are tried on, and what of it a case has to know.

use protobench_contracts::{Engine, PinId, Volt};
use protobench_engine_avr::{Atmega328p, Atmega2560};
use protobench_engine_simavr::{Model, Simavr};

use super::{Random, bridge, clock};

/// The ports of both, A to H and J to L, as [`Did`](super::layout::Did) has
/// them. An `ATmega328P` has B, C and D.
pub(crate) const PORTS: usize = 11;
pub(crate) const B: usize = 1;
pub(crate) const C: usize = 2;
pub(crate) const D: usize = 3;
const LETTERS: [char; PORTS] = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'J', 'K', 'L'];

const SUPPLY: Volt = Volt(5.0);

/// A chip.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rig {
    pub(crate) model: Model,
    /// Words of the flash.
    pub(crate) flash: usize,
    /// Where the RAM starts, and how many bytes from 64 past there cases may
    /// use.
    pub(crate) ram: u16,
    pub(crate) room: u16,
    /// Bytes of the stack a call takes.
    pub(crate) back: u16,
}

pub(crate) const UNO: Rig = Rig {
    model: Model::Atmega328p,
    flash: 16 * 1024,
    ram: 0x100,
    room: 0x7a0,
    back: 2,
};

pub(crate) const MEGA: Rig = Rig {
    model: Model::Atmega2560,
    flash: 128 * 1024,
    ram: 0x200,
    room: 0x1fa0,
    back: 3,
};

impl Rig {
    pub(crate) fn is_mega(self) -> bool {
        self.model == Model::Atmega2560
    }

    pub(crate) fn random(self, seed: u64) -> Random {
        Random {
            state: seed,
            rig: self,
        }
    }

    pub(crate) fn ours(self, program: &[u16]) -> Box<dyn Engine> {
        if self.is_mega() {
            Box::new(Atmega2560::new(program, clock(), SUPPLY).unwrap())
        } else {
            Box::new(Atmega328p::new(program, clock(), SUPPLY).unwrap())
        }
    }

    pub(crate) fn simavr(self, program: &[u16]) -> Box<dyn Engine> {
        Box::new(Simavr::of(self.model, bridge(), program, clock(), SUPPLY).unwrap())
    }

    /// An instruction as text.
    pub(crate) fn text(self, word: u16, next: u16) -> String {
        if self.is_mega() {
            Atmega2560::disassemble(word, next, 0).0
        } else {
            Atmega328p::disassemble(word, next, 0).0
        }
    }

    pub(crate) fn pin(self, port: usize, bit: u16) -> Option<PinId> {
        if self.is_mega() {
            Atmega2560::pin(LETTERS[port], bit)
        } else {
            Atmega328p::pin(LETTERS[port], bit)
        }
    }

    /// Every pin, with its port and its bit there, by their number.
    pub(crate) fn pins(self) -> Vec<(usize, u16)> {
        let all = (0..PORTS).flat_map(|port| (0..8).map(move |bit| (port, bit)));
        all.filter(|(port, bit)| self.pin(*port, *bit).is_some())
            .collect()
    }
}
