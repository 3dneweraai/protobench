use super::{Block, Kept, bits};
use crate::pace::{BUS, CRYSTAL};

/// The clocks, which blocks have one and which are held in reset, and the
/// interrupts a program asks of itself (chapters 6 and 14 of the manual).
///
/// A block without its clock is still one that works here, which on the chip
/// it is not.
#[derive(Debug)]
pub(crate) struct Clocks {
    kept: Kept,
}

protobench_contracts::state!(struct Clocks { kept } leaves {});

/// Where the program asks itself for an interrupt.
const CALLS: u32 = 0x28;
const PROCESSOR: u32 = 0x08;
const SOURCE: u32 = 0x58;

impl Clocks {
    pub(crate) fn new() -> Self {
        Self {
            kept: Kept::new(
                &[(0, 0x68), (0xffc, 0xffc)],
                &[
                    (0x04, 0xc0),
                    (PROCESSOR, 0x0c),
                    (0x0c, 1),
                    (0x10, 0xf9c1_e06f),
                    (0x1c, 0x1fe),
                    (0x20, 0xff),
                    (0x24, 0x0200_1001),
                    (0x38, 1),
                    (0x3c, 1),
                    (0x40, 5),
                    (0x48, 0x7ff0_0000),
                    (0x54, 1),
                    (SOURCE, 1),
                    (0x5c, 3),
                    (0x60, 3),
                    (0x64, 3),
                    (0x68, 3),
                    (0xffc, 0x0200_7150),
                ],
            ),
        }
    }

    pub(crate) fn reset(&mut self) {
        self.kept.reset();
    }

    /// Ticks of the processor's clock and of the peripherals', `None` for one
    /// that is not a whole number of them.
    pub(crate) fn ticks(&self) -> Option<(u64, u64)> {
        let source = self.kept.get(SOURCE);
        let divider = u64::from(bits(source, 0, 10)) + 1;
        match bits(source, 10, 2) {
            0 => {
                let each = CRYSTAL * divider;
                Some((each, each))
            }
            1 => match bits(self.kept.get(PROCESSOR), 0, 2) {
                0 => Some((BUS, BUS)),
                1 => Some((BUS / 2, BUS)),
                _ => None,
            },
            _ => None,
        }
    }

    /// Which of the four calls to itself ask.
    pub(crate) fn calls(&self) -> u32 {
        (0..4).fold(0, |calls, n| {
            calls | (self.kept.get(CALLS + 4 * n) & 1) << n
        })
    }

    /// The blocks held in reset, a bit each: those of the first word, and
    /// from bit 32 on those of the second.
    pub(crate) fn held(&self) -> u64 {
        u64::from(self.kept.get(0x1c)) << 32 | u64::from(self.kept.get(0x18))
    }
}

impl Block for Clocks {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        // The crystal of 40 MHz is told where the clock is chosen.
        let crystal = if at == SOURCE { 40 << 12 } else { 0 };
        self.kept.read(at, now).map(|word| word | crystal)
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        self.kept.write(at, value, now)
    }
}
