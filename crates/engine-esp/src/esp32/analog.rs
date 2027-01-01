use protobench_contracts::state;

use crate::blocks::{self, Block, Kept};

/// The way to the registers of the analog part of the ESP32: five small serial
/// buses in place of two, and among its settings those of the radio, each of
/// whose comparisons is over at once and found nothing to correct. What they
/// mean is taken from esp32sim (<https://github.com/mikroverk/esp32sim>), file
/// `esp32/src/wifi.rs`, under the MIT license, whose text is in
/// `licenses/esp32sim.txt`.
#[derive(Debug)]
pub(super) struct Analog {
    registers: blocks::Analog,
    kept: Kept,
}

state!(struct Analog { registers, kept } leaves {});

/// The register that says that the PLL of the radio found its frequency.
const RADIO_PLL: u32 = 0x0762;

/// A register, the bits of it that are up when what it does is over, and those
/// that are down.
const OVER: &[(u32, u32, u32)] = &[
    (0x4c, 1 << 24, 3 << 30),
    (0x50, 0, 7 << 24),
    (0xc4, 0, 1 << 8),
    (0x168, 0, 1 << 31),
];

impl Analog {
    pub(super) fn new() -> Self {
        Self {
            registers: blocks::Analog::default(),
            kept: Kept::new(&[(0, 0x3fc)], &[]),
        }
    }
}

impl Block for Analog {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        let word = self.kept.read(at, now)?;
        if at == 4 && word & 0xffff == RADIO_PLL {
            return Some(word | 1 << 23);
        }
        let over = OVER.iter().find(|over| over.0 == at);
        Some(over.map_or(word, |over| word & !over.2 | over.1))
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        let mut kept = value;
        if at <= 0x10 {
            self.registers.write(0, value, now)?;
            kept = self.registers.read(0, now)?;
        }
        self.kept.write(at, kept, now)
    }
}
