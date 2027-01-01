use protobench_contracts::state;

use super::{Block, Flags, Kept, bit, bits};
use crate::pace::NEVER;

/// Ticks a measurement lasts: 25 periods of a clock of 5 MHz, the fastest it
/// may have (chapter 34 of the manual).
const LASTS: u64 = 4_800;

/// Millivolts that read as 2000, for each attenuation: what the fuses of a
/// typical chip say, and Espressif's driver turns back into volts.
const AT_2000: [f64; 4] = [400.0, 550.0, 750.0, 1_370.0];

const ONCE: u32 = 0x20;
const START: u32 = 29;

/// The analog converter of the ESP32-C3, one measurement at a time. It gives
/// the same for the same voltage: no noise, and a straight line up to its end.
#[derive(Debug)]
pub(crate) struct Adc {
    kept: Kept,
    once: u32,
    data: [u32; 2],
    flags: Flags,
    ends: u64,
    /// The voltage on each of its channels, five and one, in millivolts.
    pub(crate) millivolts: [f64; 6],
    /// Those it measured since power came, a bit for each.
    pub(crate) measured: u8,
}

state!(struct Adc { kept, once, data, flags, ends, millivolts, measured } leaves {});

/// How far what it reads is from a straight line, in millivolts, by the
/// attenuation: a polynomial of what it reads, from the coefficients in
/// `esp_adc/esp32c3/curve_fitting_coefficients.c` of ESP-IDF (Apache-2.0).
const BEND: [[f64; 5]; 4] = [
    [
        -0.225_966_470_500_043,
        -7.265_418_501_948e-4,
        1.094_104_026_81e-5,
        0.0,
        0.0,
    ],
    [
        0.422_962_339_260_051_6,
        -7.315_274_909_03e-5,
        8.816_656_252_1e-6,
        0.0,
        0.0,
    ],
    [
        -1.017_859_239_236_435,
        -9.715_926_529_915_3e-3,
        1.497_940_280_38e-5,
        0.0,
        0.0,
    ],
    [
        -1.491_226_277_285_045_3,
        -2.285_499_755_640_99e-2,
        3.563_919_357_17e-5,
        -1.799_645_82e-8,
        4.204_6e-12,
    ],
];

impl Adc {
    pub(crate) fn new() -> Self {
        Self {
            kept: Kept::new(
                &[
                    (0, 0x1c),
                    (0x24, 0x28),
                    (0x34, 0x3c),
                    (0x50, 0x5c),
                    (0x3fc, 0x3fc),
                ],
                &[
                    (0x00, 1 << 30 | 7 << 15 | 4 << 7 | 1 << 6),
                    (0x04, 10 << 12 | 255 << 1),
                    (0x24, 2 << 10 | 1 << 8),
                    (0x28, 13 << 22 | 13 << 18),
                    (0x34, 0x1fff << 5 | 0xd),
                    (0x38, 0x1fff << 5 | 0xd),
                    (0x54, 4),
                    (0x58, 6 << 14),
                    (0x5c, 1 << 14 | 2),
                    (0x3fc, 0x0200_7171),
                ],
            ),
            once: 13 << 25,
            data: [0; 2],
            flags: Flags::default(),
            ends: NEVER,
            millivolts: [0.0; 6],
            measured: 0,
        }
    }

    pub(crate) fn reset(&mut self) {
        let (millivolts, measured) = (self.millivolts, self.measured);
        *self = Self {
            millivolts,
            measured,
            ..Self::new()
        };
    }

    #[allow(clippy::cast_sign_loss)] // It is not under zero.
    fn measure(&mut self, channel: usize) -> u32 {
        self.measured |= (1_u32 << channel) as u8 & 0x3f;
        let full = AT_2000[bits(self.once, 23, 2) as usize];
        let millivolts = self.millivolts.get(channel).copied().unwrap_or(0.0);
        // It reads a little off a straight line, which the driver of Espressif
        // sets right: `line - bend(line)` is what is on the pin.
        let bend = &BEND[bits(self.once, 23, 2) as usize];
        let bend = |line: f64| bend.iter().rev().fold(0.0, |sum, one| sum * line + one);
        let line = (0..6).fold(millivolts, |line, _| millivolts + bend(line));
        (line * 2_000.0 / full).round().clamp(0.0, 4_095.0) as u32
    }
}

impl Block for Adc {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        match at {
            ONCE => Some(self.once),
            0x2c | 0x30 => Some(self.data[at as usize / 4 - 11]),
            0x40 => Some(self.flags.let_through),
            0x44 => Some(self.flags.raw),
            0x48 => Some(self.flags.shown()),
            // Only to be written.
            0x4c => Some(0),
            // The thermometer inside, when it is on: 25 °C, as the driver of
            // Espressif reads it in the range it uses unless it is told.
            0x58 => {
                let word = self.kept.get(at);
                Some(word & !0xff | if bit(word, 22) { 104 } else { 0 })
            }
            _ => self.kept.read(at, now),
        }
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        match at {
            ONCE => {
                if bit(value, START) && !bit(self.once, START) && value >> 30 != 0 {
                    self.ends = now + LASTS;
                }
                self.once = value;
            }
            0x40 => self.flags.let_through = value,
            0x4c => self.flags.raw &= !value,
            // The bootloader has it measure all the time, for its noise to
            // make numbers random. Whoever wants those measurements has them
            // put in memory, which stops the run: that is not simulated.
            0x00 if value & 3 != 0 => return None,
            _ => return self.kept.write(at, value, now),
        }
        Some(())
    }

    fn next(&self) -> u64 {
        self.ends
    }

    fn turn(&mut self, _: u64) {
        self.ends = NEVER;
        let channel = bits(self.once, 25, 3) as usize;
        if bit(self.once, 31) {
            self.data[0] = if channel < 5 {
                self.measure(channel)
            } else {
                0
            };
            self.flags.raw |= 1 << 31;
        }
        if bit(self.once, 30) {
            self.data[1] = if channel == 0 { self.measure(5) } else { 0 };
            self.flags.raw |= 1 << 30;
        }
    }

    fn asks(&self) -> bool {
        self.flags.shown() != 0
    }
}
