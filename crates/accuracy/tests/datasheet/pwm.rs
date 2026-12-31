//! Pulses: how long each lasts and how much of it is high, for every timer,
//! every mode that makes them, every prescaler and both outputs.

use super::*;
use crate::asm::*;
use protobench_engine_avr::{pb, pd};

/// How the datasheet draws the wave of a mode.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// Its pin turns over once each time the count goes around (15.7.2, and
    /// the same for the others): `f / (2 N (1 + TOP))`.
    Toggle,
    /// Up at the bottom and down at the match (15.7.3): `f / (N (1 + TOP))`.
    Fast,
    /// Down on the way up and up on the way down (15.7.4): `f / (2 N TOP)`.
    Phase,
}

/// Where the count turns.
#[derive(Clone, Copy, PartialEq)]
enum Top {
    Fixed(u16),
    CompareA,
    Capture,
}

/// The two pins of each timer.
const OUTPUTS: [[PinId; 2]; 3] = [[pd(6), pd(5)], [pb(1), pb(2)], [pb(3), pd(3)]];

/// What to write to choose a prescaler, and what it divides by.
const SELECTS: [&[(u16, u64)]; 3] = [
    &[(1, 1), (2, 8), (3, 64), (4, 256), (5, 1_024)],
    &[(1, 1), (2, 8), (3, 64), (4, 256), (5, 1_024)],
    &[
        (1, 1),
        (2, 8),
        (3, 32),
        (4, 64),
        (5, 128),
        (6, 256),
        (7, 1_024),
    ],
];

/// `WGM`, its wave and its top, of the timers of 8 bits (table 14-8) and of
/// the one of 16 (table 15-5).
const EIGHT: [(u16, Shape, Top); 6] = [
    (0, Shape::Toggle, Top::Fixed(0xff)),
    (1, Shape::Phase, Top::Fixed(0xff)),
    (2, Shape::Toggle, Top::CompareA),
    (3, Shape::Fast, Top::Fixed(0xff)),
    (5, Shape::Phase, Top::CompareA),
    (7, Shape::Fast, Top::CompareA),
];
const SIXTEEN: [(u16, Shape, Top); 15] = [
    (0, Shape::Toggle, Top::Fixed(0xffff)),
    (1, Shape::Phase, Top::Fixed(0xff)),
    (2, Shape::Phase, Top::Fixed(0x01ff)),
    (3, Shape::Phase, Top::Fixed(0x03ff)),
    (4, Shape::Toggle, Top::CompareA),
    (5, Shape::Fast, Top::Fixed(0xff)),
    (6, Shape::Fast, Top::Fixed(0x01ff)),
    (7, Shape::Fast, Top::Fixed(0x03ff)),
    (8, Shape::Phase, Top::Capture),
    (9, Shape::Phase, Top::CompareA),
    (10, Shape::Phase, Top::Capture),
    (11, Shape::Phase, Top::CompareA),
    (12, Shape::Toggle, Top::Capture),
    (14, Shape::Fast, Top::Capture),
    (15, Shape::Fast, Top::CompareA),
];

/// Longer than this, a wave is not waited for: a quarter of a second.
const LONGEST: u64 = 4_000_000;
/// By when any of the programs has its timer running.
const READY: u64 = 100;

/// A timer set up to make a wave on one of its pins.
#[derive(Clone, Copy)]
struct Wave {
    timer: usize,
    mode: u16,
    select: u16,
    divided: u64,
    /// Which output, and its `COM` bits.
    output: usize,
    com: u16,
    compare: [u16; 2],
    capture: Option<u16>,
}

impl Wave {
    /// The program that sets it up and then sleeps, lightly, or goes around.
    fn program(&self, asleep: bool) -> Vec<u16> {
        let (control, compare) = [(0x44, 0x47), (0x80, 0x88), (0xb0, 0xb3)][self.timer];
        let mut main = [put(0x24, 0xff), put(0x2a, 0xff), put(0x53, 1)].concat();
        for (x, value) in (0..).zip(self.compare) {
            if self.timer == 1 {
                main.extend(put(compare + 2 * x + 1, value >> 8));
                main.extend(put(compare + 2 * x, value & 0xff));
            } else {
                main.extend(put(compare + x, value));
            }
        }
        // The mode comes before the top: ICR1 is only written in one that
        // counts to it. And the clock comes last.
        let high = self.mode >> 2 << 3;
        let com = self.com << if self.output == 0 { 6 } else { 4 };
        main.extend(put(control, com | self.mode & 3));
        main.extend(put(control + 1, high));
        if let Some(top) = self.capture {
            main.extend(put(ICR1H, top >> 8));
            main.extend(put(ICR1L, top & 0xff));
        }
        main.extend(put(control + 1, high | self.select));
        main.extend(if asleep {
            [SLEEP, rjmp(-2)]
        } else {
            [NOP, rjmp(-1)]
        });
        program(&main, WDT, &[RETI])
    }

    /// Compares what comes out of its pin with a wave of this period, high for
    /// this long: awake too, where it is short enough.
    fn compare(&self, case: &mut Case, period: u64, high: u64) {
        let (from, until) = (READY + 2 * period, READY + 6 * period);
        for asleep in [true, false] {
            if !asleep && until > 30_000 {
                continue;
            }
            let what = format!(
                "mode {}, over {}, OCR {:?}, ICR {:?}, output {}, COM {}, asleep {asleep}",
                self.mode, self.divided, self.compare, self.capture, self.output, self.com,
            );
            let trace = follow(&self.program(asleep), Vec::new(), until);
            let pin = OUTPUTS[self.timer][self.output];
            let mut edges = edges(&trace, pin);
            edges.retain(|(at, _)| *at >= from);
            if high == 0 || high == period {
                let is_right = level_at(&line(&trace, pin), until) == (high != 0);
                case.saw(edges.is_empty() && is_right, 0.0, || {
                    format!("{what}: {} edges, and none was to be", edges.len())
                });
                continue;
            }
            let rises: Vec<u64> = edges.iter().filter(|e| e.1).map(|e| e.0).collect();
            // Four of them fit, so three begin and end in there.
            for n in 0..3 {
                let begins = rises.get(n).copied();
                let ends = rises.get(n + 1).copied();
                let falls = edges
                    .iter()
                    .find(|(at, level)| !level && begins.is_some_and(|from| *at > from));
                let since = |at: Option<u64>| Some(at? - begins?);
                same(case, since(ends), period, || format!("{what}, period"));
                let falls = falls.map(|(at, _)| *at);
                same(case, since(falls), high, || format!("{what}, high"));
            }
        }
    }
}

/// How long a wave is, and how much of it is high with `COM` at 2, and at 3 the
/// rest of it is.
fn said(shape: Shape, divided: u64, top: u16, compare: u16, com: u16) -> (u64, u64) {
    let (top, compare) = (u64::from(top), u64::from(compare));
    let (period, high) = match shape {
        Shape::Toggle => return (2 * divided * (top + 1), divided * (top + 1)),
        Shape::Fast => (divided * (top + 1), divided * (compare + 1)),
        Shape::Phase => (2 * divided * top, 2 * divided * compare),
    };
    (period, if com == 3 { period - high } else { high })
}

#[test]
fn every_wave_is_as_long_and_as_high_as_the_datasheet_says() {
    let mut cases = Vec::new();
    for (timer, selects) in SELECTS.into_iter().enumerate() {
        for (shape, name) in [
            (Shape::Toggle, "a square wave"),
            (Shape::Fast, "fast PWM"),
            (Shape::Phase, "phase correct PWM"),
        ] {
            let mut case = Case::new(format!("timer {timer}, {name}"));
            let modes: &[(u16, Shape, Top)] = if timer == 1 { &SIXTEEN } else { &EIGHT };
            for &(mode, _, top) in modes.iter().filter(|mode| mode.1 == shape) {
                let tops = match top {
                    Top::Fixed(top) => vec![top],
                    _ if timer == 1 => vec![99, 1_023, 19_999, 39_999],
                    _ => vec![99, 200, 254],
                };
                for count in tops {
                    for &(select, divided) in selects {
                        for output in 0..2 {
                            // Counting to OCRnA, output A has no pulse of its
                            // own to make.
                            if top == Top::CompareA && output == 0 && shape != Shape::Toggle {
                                continue;
                            }
                            for compare in [0, 1, count / 3, count - 1, count] {
                                let mut both = [compare; 2];
                                if top == Top::CompareA {
                                    both[0] = count;
                                }
                                let coms: &[u16] = match shape {
                                    Shape::Toggle => &[1],
                                    _ => &[2, 3],
                                };
                                for &com in coms {
                                    let wave = Wave {
                                        timer,
                                        mode,
                                        select,
                                        divided,
                                        output,
                                        com,
                                        compare: both,
                                        capture: (top == Top::Capture).then_some(count),
                                    };
                                    let (period, high) = said(shape, divided, count, compare, com);
                                    if period <= LONGEST {
                                        wave.compare(&mut case, period, high);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            cases.push(case);
        }
    }
    keep("pwm", Unit::Cycles, cases, &[]);
}

/// `analogWrite` as the core of an Uno sets the timers up: all of them on the
/// clock over 64, timer 0 in fast PWM and the others phase correct. Its 0 and
/// its 255 are `digitalWrite`, and no wave.
#[test]
fn analog_write_makes_the_wave_the_datasheet_says_at_every_value() {
    let mut cases = Vec::new();
    for (pin, timer, output) in [
        (3, 2, 1),
        (5, 0, 1),
        (6, 0, 0),
        (9, 1, 0),
        (10, 1, 1),
        (11, 2, 0),
    ] {
        let (mode, shape) = match timer {
            0 => (3, Shape::Fast),
            _ => (1, Shape::Phase),
        };
        let mut case = Case::new(format!("analogWrite on pin {pin}"));
        for value in 1..=254 {
            let wave = Wave {
                timer,
                mode,
                select: if timer == 2 { 4 } else { 3 },
                divided: 64,
                output,
                com: 2,
                compare: [value; 2],
                capture: None,
            };
            let (period, high) = said(shape, 64, 0xff, value, 2);
            wave.compare(&mut case, period, high);
        }
        cases.push(case);
    }
    keep("analog-write", Unit::Cycles, cases, &[]);
}
