//! The chip a comparison is on, and what of it a program has to know.
#![allow(dead_code)]

use protobench_contracts::{Engine, PinId, Volt};
use protobench_core::{Bench, EngineId};
use protobench_engine_avr::{Atmega328p, Atmega2560};
use protobench_engine_simavr::{Model, Simavr};

use super::{Random, bridge, clock};

/// The ports of both, A to H and J to L, as [`Did`](super::layout::Did) has
/// them. An `ATmega328P` has B, C and D.
pub(crate) const PORTS: usize = 11;
pub(crate) const B: usize = 1;
pub(crate) const C: usize = 2;
pub(crate) const D: usize = 3;
const E: usize = 4;
const G: usize = 6;
const H: usize = 7;
const L: usize = 10;
const LETTERS: [char; PORTS] = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'J', 'K', 'L'];

const SUPPLY: Volt = Volt(5.0);

/// A timer, by where it is on the chip.
#[derive(Debug, Clone)]
pub(crate) struct Timer {
    pub(crate) n: u16,
    /// `TCCRnA`, from which the others are counted.
    pub(crate) at: u16,
    /// Whether it is of 16 bits, and not of 8.
    pub(crate) wide: bool,
    /// The pins of its outputs.
    pub(crate) outputs: Vec<(usize, u16)>,
    /// `Tn`, whose edges it counts.
    pub(crate) clock: Option<(usize, u16)>,
}

impl Timer {
    /// `TIMSKn`.
    pub(crate) fn mask(&self) -> u16 {
        0x6e + self.n
    }

    /// `TCNTn`.
    pub(crate) fn count(&self) -> u16 {
        self.at + if self.wide { 4 } else { 2 }
    }

    /// `ICRn`, of one of 16 bits.
    pub(crate) fn capture(&self) -> u16 {
        self.at + 6
    }

    /// `OCRnA`, for 0, and those after it.
    pub(crate) fn compare(&self, x: usize) -> u16 {
        let x = u16::try_from(x).unwrap();
        self.at + if self.wide { 8 + 2 * x } else { 3 + x }
    }
}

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
    /// How many interrupt vectors, and that of the two-wire interface.
    pub(crate) vectors: usize,
    pub(crate) twi: usize,
    /// The port and the bits of SDA and SCL, and a port far from them to show
    /// something on.
    pub(crate) wires: (usize, [u16; 2]),
    pub(crate) free: usize,
    /// The bits of SCK, MOSI, MISO and SS, on port B.
    pub(crate) spi: [u16; 4],
    /// Bytes of the EEPROM.
    pub(crate) eeprom: u16,
}

pub(crate) const UNO: Rig = Rig {
    model: Model::Atmega328p,
    flash: 16 * 1024,
    ram: 0x100,
    room: 0x7a0,
    back: 2,
    vectors: 26,
    twi: 24,
    wires: (C, [4, 5]),
    free: D,
    spi: [5, 3, 4, 2],
    eeprom: 1_024,
};

pub(crate) const MEGA: Rig = Rig {
    model: Model::Atmega2560,
    flash: 128 * 1024,
    ram: 0x200,
    room: 0x1fa0,
    back: 3,
    vectors: 57,
    twi: 39,
    wires: (D, [1, 0]),
    free: C,
    spi: [1, 2, 3, 0],
    eeprom: 4_096,
};

impl Rig {
    pub(crate) fn is_mega(self) -> bool {
        self.model == Model::Atmega2560
    }

    /// How many cycles later than on an `ATmega328P` a handler begins, when it
    /// wakes the program: one more to put the third byte of the address on the
    /// stack, and one more to wake. simavr 1.6 counts neither.
    pub(crate) fn later(self) -> u64 {
        if self.is_mega() { 2 } else { 0 }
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

    pub(crate) fn simavr(self, program: &[u16]) -> Simavr {
        Simavr::of(self.model, bridge(), program, clock(), SUPPLY).unwrap()
    }

    /// Puts the Rust engine on a bench.
    pub(crate) fn put(self, bench: &mut Bench, program: &[u16]) -> EngineId {
        if self.is_mega() {
            bench.add(Atmega2560::new(program, clock(), SUPPLY).unwrap())
        } else {
            bench.add(Atmega328p::new(program, clock(), SUPPLY).unwrap())
        }
    }

    /// `DDRx` of a port, as OUT names it. `PORTx` is after it.
    pub(crate) fn ddr(port: usize) -> u16 {
        3 * u16::try_from(port).unwrap() + 1
    }

    /// The same, as STS names it.
    pub(crate) fn ddr_at(port: usize) -> u16 {
        // The ports from H on are past those the short instructions reach.
        let far = if port < 7 { 0x21 } else { 0x101 - 3 * 7 };
        far + 3 * u16::try_from(port).unwrap()
    }

    /// Its timers.
    pub(crate) fn timers(self) -> Vec<Timer> {
        let timer = |n, at, outputs: &[(usize, u16)], clock| Timer {
            n,
            at,
            wide: !matches!(n, 0 | 2),
            outputs: outputs.to_vec(),
            clock,
        };
        if self.is_mega() {
            vec![
                timer(0, 0x44, &[(B, 7), (G, 5)], Some((D, 7))),
                timer(1, 0x80, &[(B, 5), (B, 6), (B, 7)], Some((D, 6))),
                timer(2, 0xb0, &[(B, 4), (H, 6)], None),
                timer(3, 0x90, &[(E, 3), (E, 4), (E, 5)], Some((E, 6))),
                timer(4, 0xa0, &[(H, 3), (H, 4), (H, 5)], Some((H, 7))),
                timer(5, 0x120, &[(L, 3), (L, 4), (L, 5)], Some((L, 2))),
            ]
        } else {
            vec![
                timer(0, 0x44, &[(D, 6), (D, 5)], Some((D, 4))),
                timer(1, 0x80, &[(B, 1), (B, 2)], Some((D, 5))),
                timer(2, 0xb0, &[(B, 3), (D, 3)], None),
            ]
        }
    }

    /// The high byte of an address of the RAM that a pointer may start from,
    /// give or take the three after it.
    pub(crate) fn page(self) -> u16 {
        // The larger chip has no RAM yet at 0x100, and a pointer may go back.
        if self.is_mega() { 4 } else { 2 }
    }

    /// Where the RAM ends, and a stack begins.
    pub(crate) fn end(self) -> u16 {
        if self.is_mega() { 0x21ff } else { 0x08ff }
    }

    /// The first word after the vectors.
    pub(crate) fn main(self) -> usize {
        2 * self.vectors
    }

    /// A program that starts at `main`, with a handler at one vector. Any
    /// other interrupt stops the run at an instruction that does not exist.
    pub(crate) fn program(self, main: &[u16], vector: usize, handler: &[u16]) -> Vec<u16> {
        let mut words = vec![0xffff; self.main()];
        for (vector, to) in [(0, self.main()), (vector, self.main() + main.len())] {
            words[2 * vector] = 0x940c;
            words[2 * vector + 1] = u16::try_from(to).unwrap();
        }
        words.extend(main);
        words.extend(handler);
        words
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

    /// The number of the first pin of a port.
    pub(crate) fn first(self, port: usize) -> usize {
        self.pin(port, 0).unwrap().0.into()
    }

    /// Every pin, with its port and its bit there, by their number.
    pub(crate) fn pins(self) -> Vec<(usize, u16)> {
        let all = (0..PORTS).flat_map(|port| (0..8).map(move |bit| (port, bit)));
        all.filter(|(port, bit)| self.pin(*port, *bit).is_some())
            .collect()
    }
}
