use protobench_contracts::state;

use crate::blocks::{Block, Kept, bit, bits};
use crate::pace::{NEVER, TICKS};

/// Ticks a measurement lasts: an estimate, of 9 periods to take the voltage
/// and 13 to weigh it, by half of the clock of the always-on part.
const LASTS: u64 = 22 * 2 * TICKS / 8_500_000;

/// Millivolts for each step it reads, times 65536, and those at 0, by its
/// attenuation, in each of the two converters. They are what ESP-IDF turns
/// what a typical chip reads into volts with, for a chip whose reference is of
/// 1100 mV: `esp_adc/esp32/adc_cali_line_fitting.c` (Apache-2.0).
const SCALES: [[f64; 4]; 2] = [
    [57_431.0, 76_236.0, 105_481.0, 196_602.0],
    [57_236.0, 76_175.0, 105_678.0, 197_170.0],
];
const AT_0: [[f64; 4]; 2] = [[75.0, 78.0, 107.0, 142.0], [63.0, 66.0, 89.0, 128.0]];
const REFERENCE: f64 = 1_100.0;

/// With the most attenuation it bends from this step on: millivolts at each 64
/// steps from there, half way between the two curves of the same file.
const BENDS_AT: u32 = 2_880;
const BEND: [[f64; 20]; 2] = [
    [
        2_453.5, 2_501.5, 2_548.5, 2_592.5, 2_635.0, 2_678.0, 2_718.5, 2_758.5, 2_796.0, 2_832.5,
        2_868.0, 2_900.5, 2_932.0, 2_963.5, 2_993.5, 3_023.5, 3_052.0, 3_080.0, 3_107.0, 3_134.5,
    ],
    [
        2_447.5, 2_495.5, 2_542.5, 2_586.5, 2_629.0, 2_672.5, 2_714.0, 2_753.5, 2_791.5, 2_828.0,
        2_862.5, 2_894.0, 2_925.5, 2_956.0, 2_985.5, 3_014.5, 3_042.0, 3_069.0, 3_095.5, 3_122.0,
    ],
];

/// The registers of the two that start a measurement and hold what it gave,
/// and of their attenuations and other settings.
const STARTS: [u32; 2] = [0x54, 0x94];
const ATTENUATIONS: [u32; 2] = [0x34, 0x38];
const SETTINGS: [u32; 2] = [0x00, 0x90];

const DONE: u32 = 16;
const START: u32 = 17;
const BY_PROGRAM: u32 = 18;

/// The pin of each channel of the two.
const CHANNELS: [&[usize]; 2] = [
    &[36, 37, 38, 39, 32, 33, 34, 35],
    &[4, 0, 2, 15, 13, 12, 14, 27, 25, 26],
];

/// The two analog converters of the ESP32 (chapter 29 of its manual), one
/// measurement at a time. They give the same for the same voltage: no noise.
#[derive(Debug)]
pub(super) struct Adc {
    kept: Kept,
    ends: [u64; 2],
    millivolts: [f64; 40],
    /// The pins it measured since power came, a bit for each.
    pub(super) measured: u64,
}

state!(struct Adc { kept, ends, millivolts, measured } leaves {});

/// What a converter reads.
#[allow(clippy::cast_sign_loss)] // It is not under zero.
fn reads(millivolts: f64, which: usize, attenuation: usize) -> u32 {
    let scale = SCALES[which][attenuation] * REFERENCE / 4_096.0 / 65_536.0;
    let line = (millivolts - AT_0[which][attenuation]) / scale;
    let bend = &BEND[which];
    let bent = f64::from(BENDS_AT);
    let read = if attenuation < 3 || line < bent {
        line
    } else {
        let n = bend.iter().rposition(|from| *from <= millivolts);
        let n = n.unwrap_or(0).min(bend.len() - 2);
        let part = (millivolts - bend[n]) / (bend[n + 1] - bend[n]);
        (bent + 64.0 * (f64::from(n as u32) + part)).max(bent)
    };
    read.round().clamp(0.0, 4_095.0) as u32
}

impl Adc {
    pub(super) fn new() -> Self {
        Self {
            kept: Kept::new(
                &[(0, 0xfc)],
                &[
                    (0x00, 1 << 18 | 3 << 16 | 9 << 8 | 2),
                    (0x08, 0xa << 16 | 0xa),
                    (0x0c, 2 << 20 | 0xa),
                    (0x10, 0x0707_338f),
                    (0x2c, 0xf),
                    (0x34, !0),
                    (0x38, !0),
                    (0x58, 1 << 25 | 0x1000),
                    (0x84, 0x1000 << 14 | 1 << 11),
                    (0x90, 1 << 18 | 3 << 16 | 9 << 8 | 2),
                    (0x9c, 3 << 24),
                    (0xa0, 3),
                    (0xfc, 0x0160_5180),
                ],
            ),
            ends: [NEVER; 2],
            millivolts: [0.0; 40],
            measured: 0,
        }
    }

    pub(super) fn reset(&mut self) {
        let (millivolts, measured) = (self.millivolts, self.measured);
        *self = Self {
            millivolts,
            measured,
            ..Self::new()
        };
    }

    /// As when power comes, with nothing outside yet.
    pub(super) fn power(&mut self) {
        *self = Self::new();
    }

    /// The voltage on a pin, whether a channel is there or not.
    pub(super) fn hears(&mut self, pin: usize, volts: f64) {
        self.millivolts[pin] = 1_000.0 * volts;
    }

    fn measure(&mut self, which: usize) -> u32 {
        let settings = self.kept.get(SETTINGS[which]);
        // Of more than one channel it would read what is between them.
        let asked = bits(self.kept.get(STARTS[which]), 19, 12).trailing_zeros();
        let Some(pin) = CHANNELS[which].get(asked as usize) else {
            return 0;
        };
        self.measured |= 1 << pin;
        let attenuation = bits(self.kept.get(ATTENUATIONS[which]), 2 * asked, 2);
        let read = reads(self.millivolts[*pin], which, attenuation as usize);
        // It counts down from the end unless it is told to turn that round.
        let read = if bit(settings, 28 + which as u32) {
            read
        } else {
            4_095 - read
        };
        read >> (3 - bits(settings, 16, 2))
    }
}

impl Block for Adc {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        self.kept.read(at, now)
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        if let Some(which) = STARTS.iter().position(|start| *start == at) {
            let was = self.kept.get(at);
            let does = bit(value, START) && bit(value, BY_PROGRAM);
            let gave = if does && !bit(was, START) {
                self.ends[which] = now + LASTS;
                0
            } else {
                was & (1 << DONE | 0xffff)
            };
            self.kept.set(at, value & !(1 << DONE | 0xffff) | gave);
            return Some(());
        }
        match at {
            // The small processor of the always-on part, the touch pads, and
            // a wave out of the converter to analog.
            0x2c if bit(value, 9) => None,
            0x84 if bit(value, 12) => None,
            0x98 if bit(value, 16) || bit(value, 22) => None,
            _ => self.kept.write(at, value, now),
        }
    }

    fn next(&self) -> u64 {
        self.ends[0].min(self.ends[1])
    }

    fn turn(&mut self, now: u64) {
        for which in 0..2 {
            if self.ends[which] <= now {
                self.ends[which] = NEVER;
                let word = self.kept.get(STARTS[which]) & !0xffff;
                let read = self.measure(which);
                self.kept.set(STARTS[which], word | 1 << DONE | read);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_it_reads_is_the_voltage_again() {
        // As ESP-IDF turns it back, at 0 dB and over the bend at 12 dB.
        assert_eq!(reads(500.0, 0, 0), 1_806);
        assert_eq!(reads(1_650.0, 0, 3), 1_872);
        assert_eq!(reads(2_635.0, 0, 3), BENDS_AT + 4 * 64);
        assert_eq!(reads(3_300.0, 0, 3), 4_095);
        assert_eq!(reads(0.0, 0, 3), 0);
        let all: Vec<_> = (0..330).map(|n| reads(10.0 * f64::from(n), 0, 3)).collect();
        assert!(all.is_sorted());
    }
}
