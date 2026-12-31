use std::collections::BTreeMap;

use protobench_contracts::{State, Unfit, Value};

use super::{Block, Kept, bits};

/// The way to the registers of the analog part: the PLL, the references, the
/// converter's own. Each is behind a small serial bus inside the chip, by the
/// number of who has it and its own; here they keep what they are told. The
/// same page has settings of the radio, which are kept too.
#[derive(Debug)]
pub(crate) struct Analog {
    registers: BTreeMap<(u32, u32), u8>,
    last: [u32; 2],
    conf: [u32; 8],
    radio: Kept,
}

impl Default for Analog {
    fn default() -> Self {
        Self {
            registers: BTreeMap::new(),
            last: [0; 2],
            conf: [0; 8],
            radio: Kept::new(&[(0x60, 0x17c)], &[]),
        }
    }
}

impl State for Analog {
    fn save(&self, to: &mut Vec<u8>) {
        let all: Vec<_> = self
            .registers
            .iter()
            .map(|(at, value)| (*at, *value))
            .collect();
        all.to_state(to);
        self.last.to_state(to);
        self.conf.to_state(to);
        self.radio.save(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        let all = Vec::<((u32, u32), u8)>::from_state(from)?;
        self.registers = all.into_iter().collect();
        self.last.restore(from)?;
        self.conf.restore(from)?;
        self.radio.restore(from)
    }
}

/// The PLL has found its frequency, and each comparison of the radio's analog
/// part is over and found nothing to correct.
const FOUND: u32 = 7 << 24;
const APART: u32 = 3 << 30;

impl Block for Analog {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        match at {
            // Never busy.
            0 | 4 => Some(self.last[at as usize / 4]),
            0x40..=0x5c => Some(self.conf[at as usize / 4 - 16] & !APART | FOUND),
            _ => self.radio.read(at, now),
        }
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        match at {
            0 | 4 => {
                let to = (bits(value, 0, 8), bits(value, 8, 8));
                let byte = bits(value, 16, 8) as u8;
                let register = self.registers.entry(to).or_default();
                if value >> 24 & 1 == 1 {
                    *register = byte;
                }
                self.last[at as usize / 4] =
                    value & 0xffff | u32::from(*register) << 16 | value & 1 << 24;
            }
            0x40..=0x5c => self.conf[at as usize / 4 - 16] = value,
            _ => return self.radio.write(at, value, now),
        }
        Some(())
    }
}
