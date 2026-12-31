//! The six timers of an `ATmega2560`, by hand from the datasheet: two of 8
//! bits with two outputs, and four of 16 with three, each with its own pins,
//! its own vectors, and its own way in for what it counts and what it
//! catches.
//!
//! How a timer counts in each mode is in the tests of the timers of the
//! `ATmega328P`, which are the same.

use protobench_contracts::{Engine, PinId, Time};

mod asm;
use asm::mega::*;
use asm::serial::line;
use asm::*;

/// A timer, by where it is on the chip.
struct Timer {
    n: u16,
    /// `TCCRnA`, and with the others counted from it: B, then of 8 bits
    /// `TCNTn`, `OCRnA` and `OCRnB`, and of 16 `TCCRnC`, `TCNTn`, `ICRn`,
    /// `OCRnA` and those after it, in two bytes each.
    at: u16,
    outputs: &'static [(char, u16)],
    /// The vector of the match with A. That of the capture is before it, and
    /// those of the other matches and of the overflow after it.
    matches: usize,
    /// `Tn` and `ICPn`.
    clock: Option<(char, u16)>,
    capture: Option<(char, u16)>,
}

const TIMERS: [Timer; 6] = [
    Timer {
        n: 0,
        at: 0x44,
        outputs: &[('B', 7), ('G', 5)],
        matches: 21,
        clock: Some(('D', 7)),
        capture: None,
    },
    Timer {
        n: 1,
        at: 0x80,
        outputs: &[('B', 5), ('B', 6), ('B', 7)],
        matches: 17,
        clock: Some(('D', 6)),
        capture: Some(('D', 4)),
    },
    Timer {
        n: 2,
        at: 0xb0,
        outputs: &[('B', 4), ('H', 6)],
        matches: 13,
        clock: None,
        capture: None,
    },
    Timer {
        n: 3,
        at: 0x90,
        outputs: &[('E', 3), ('E', 4), ('E', 5)],
        matches: 32,
        clock: Some(('E', 6)),
        capture: Some(('E', 7)),
    },
    Timer {
        n: 4,
        at: 0xa0,
        outputs: &[('H', 3), ('H', 4), ('H', 5)],
        matches: 42,
        clock: Some(('H', 7)),
        capture: Some(('L', 0)),
    },
    Timer {
        n: 5,
        at: 0x120,
        outputs: &[('L', 3), ('L', 4), ('L', 5)],
        matches: 47,
        clock: Some(('L', 2)),
        capture: Some(('L', 1)),
    },
];

impl Timer {
    fn is_wide(&self) -> bool {
        self.outputs.len() == 3
    }

    fn output(&self, x: usize) -> PinId {
        let (port, bit) = self.outputs[x];
        pin(port, bit)
    }

    /// Writes `OCRnx`.
    fn compare(&self, x: usize, value: u16) -> Vec<u16> {
        let x = u16::try_from(x).unwrap();
        if self.is_wide() {
            wide(self.at + 8 + 2 * x, value)
        } else {
            set(self.at + 3 + x, value)
        }
    }

    /// Writes `TCCRnA` and then `TCCRnB`, for a mode, what each output does at
    /// a match, and the clock.
    fn start(&self, mode: u16, com: [u16; 3], clock: u16) -> Vec<u16> {
        let com = com[0] << 6 | com[1] << 4 | com[2] << 2;
        words![
            set(self.at, com | mode & 3),
            set(self.at + 1, mode >> 2 << 3 | clock)
        ]
    }
}

/// `DDRx` of a port, among the data.
fn ddr(port: char) -> u16 {
    match port {
        'A'..='G' => 0x21 + 3 * (u16::try_from(u32::from(port)).unwrap() - 0x41),
        'H' => 0x101,
        'J' => 0x104,
        'K' => 0x107,
        _ => 0x10a,
    }
}

/// Every port a timer has an output on, made outputs.
fn out_all() -> Vec<u16> {
    let ports = ['B', 'E', 'G', 'H', 'L'].map(|port| sts(ddr(port), 16));
    words![ldi(16, 0xff), ports.concat()]
}

#[test]
fn each_of_sixteen_outputs_makes_its_pulses_on_its_own_pin() {
    for timer in &TIMERS {
        for x in 0..timer.outputs.len() {
            // Fast PWM of 8 bits, which is high for one more than OCRnx.
            let width = 40 + 10 * u16::try_from(x).unwrap() + timer.n;
            let mut com = [0; 3];
            com[x] = 2;
            let main = words![
                out_all(),
                timer.compare(x, width),
                timer.start(if timer.is_wide() { 5 } else { 3 }, com, 1),
                rjmp(-1),
            ];
            let trace = run(&image(&main, &[]), Vec::new(), 2_000);
            let told = format!("OC{}{x}", timer.n);
            let edges = flips(&trace, timer.output(x));
            let widths: Vec<_> = edges.windows(2).map(|edge| edge[1] - edge[0]).collect();
            let (high, low) = (u64::from(width) + 1, 255 - u64::from(width));
            // From the second edge on, whichever of the two is first.
            assert!(widths.len() > 10, "{told}: {edges:?}");
            for pair in widths[1..].windows(2) {
                assert!(
                    pair == [high, low] || pair == [low, high],
                    "{told}: {pair:?}"
                );
            }
            // And on no other.
            for other in TIMERS.iter().flat_map(|timer| timer.outputs) {
                let other = pin(other.0, other.1);
                if other != timer.output(x) {
                    assert_eq!(flips(&trace, other), [], "{told}, {other:?}");
                }
            }
        }
    }
}

#[test]
fn the_third_output_does_what_the_second_does_in_every_mode() {
    for timer in TIMERS.iter().filter(|timer| timer.is_wide()) {
        for mode in (0..16).filter(|mode| *mode != 13) {
            for com in 1..4 {
                // The top is 300, where it is not a number of the mode.
                let main = words![
                    out_all(),
                    timer.compare(0, 300),
                    timer.compare(1, 77),
                    timer.compare(2, 77),
                    timer.start(mode, [0, com, com], 0),
                    wide(timer.at + 6, 300),
                    timer.start(mode, [0, com, com], 1),
                    rjmp(-1),
                ];
                let trace = run(&image(&main, &[]), Vec::new(), 5_000);
                let [second, third] = [1, 2].map(|x| flips(&trace, timer.output(x)));
                let told = format!("timer {} in mode {mode}, COM {com}", timer.n);
                assert_eq!(second, third, "{told}");
                // A match that turns the pin over does it outside PWM alone,
                // and there one that sets or clears it does it once.
                let is_pwm = !matches!(mode, 0 | 4 | 12);
                let moves = third.len();
                let expected = match (is_pwm, com) {
                    (true, 1) => moves == 0,
                    (true, _) => moves >= 4,
                    (false, 1) if mode == 0 => moves == 1,
                    (false, 1) => moves > 10,
                    (false, _) => moves <= 1,
                };
                assert!(expected, "{told}: {moves} moves");
            }
        }
    }
}

#[test]
fn each_timer_asks_from_vectors_of_its_own() {
    for timer in &TIMERS {
        let outputs = timer.outputs.len();
        // The overflow is after the last match.
        let asks = (0..outputs)
            .map(|x| (1 << (x + 1), timer.matches + x))
            .chain([(1, timer.matches + outputs)]);
        for (mask, vector) in asks {
            let mut main = out_all();
            for x in 0..outputs {
                main.extend(timer.compare(x, 100 + u16::try_from(x).unwrap()));
            }
            // Any other interrupt stops the run.
            main.extend(words![
                set(0x6e + timer.n, mask),
                timer.start(if timer.is_wide() { 5 } else { 3 }, [0; 3], 1),
                SEI,
                rjmp(-1),
            ]);
            let handler = [sbi(PINB, 0), RETI];
            let trace = run(&image(&main, &[(vector, &handler)]), Vec::new(), 1_500);
            let edges = flips(&trace, pin('B', 0));
            let told = format!("timer {}, TIMSK {mask:#04x}", timer.n);
            assert!(edges.len() >= 4, "{told}: {edges:?}");
        }
    }
}

#[test]
fn the_flag_of_a_third_match_is_there_only_where_there_is_one() {
    for timer in &TIMERS {
        let main = words![timer.start(0, [0; 3], 1), rjmp(-1)];
        let mut chip = mega(&image(&main, &[]));
        follow(&mut chip, Vec::new(), 70_000);
        let flags = chip.data(0x35 + timer.n).unwrap();
        let all = if timer.is_wide() { 0x0f } else { 0x07 };
        assert_eq!(flags, all, "timer {}", timer.n);
    }
}

#[test]
fn each_timer_of_16_bits_catches_its_count_from_a_pin_of_its_own() {
    for timer in &TIMERS {
        let Some((port, bit)) = timer.capture else {
            continue;
        };
        // ICESn: at a rise. On the clock, so the count goes with the cycles.
        let main = words![timer.start(0, [0; 3], 0x41), rjmp(-1)];
        let words = image(&main, &[]);
        let caught = |at| {
            let inputs = vec![
                volts(0, pin(port, bit), 0.0),
                volts(at, pin(port, bit), 5.0),
            ];
            let mut chip = mega(&words);
            follow(&mut chip, inputs, 3_000);
            let [low, high] = [6, 7].map(|by| chip.data(timer.at + by).unwrap());
            let flags = chip.data(0x35 + timer.n).unwrap();
            assert_eq!(flags & 0x20, 0x20, "timer {}", timer.n);
            u16::from_le_bytes([low, high])
        };
        assert_eq!(caught(2_000) - caught(1_000), 1_000, "timer {}", timer.n);
    }
}

#[test]
fn each_timer_with_a_way_in_counts_the_edges_on_it() {
    for timer in &TIMERS {
        let Some((port, bit)) = timer.clock else {
            continue;
        };
        let main = words![timer.start(0, [0; 3], 7), rjmp(-1)];
        let mut chip = mega(&image(&main, &[]));
        let mut inputs = vec![volts(0, pin(port, bit), 0.0)];
        for n in 0..9 {
            inputs.push(volts(100 + 20 * n, pin(port, bit), 5.0));
            inputs.push(volts(110 + 20 * n, pin(port, bit), 0.0));
        }
        follow(&mut chip, inputs, 1_000);
        let count = timer.at + if timer.is_wide() { 4 } else { 2 };
        assert_eq!(chip.data(count), Some(9), "timer {}", timer.n);
    }
}

#[test]
fn five_timers_share_a_prescaler_and_timer_2_has_its_own() {
    for (value, moved) in [
        (0x01, [true, true, false, true, true, true]),
        (0x02, [false, false, true, false, false, false]),
    ] {
        for (timer, moved) in TIMERS.iter().zip(moved) {
            // On the clock over 64, in both kinds of timer.
            let clock = if timer.n == 2 { 4 } else { 3 };
            let first = |main: &[u16]| {
                let handler = [sbi(PINB, 0), RETI];
                let handlers: &[(usize, &[u16])] = &[(timer.matches, &handler)];
                let trace = run(&image(main, handlers), Vec::new(), 200);
                flips(&trace, pin('B', 0))[0]
            };
            let begin = |strike: u16| {
                words![
                    sbi(DDRB, 0),
                    timer.compare(0, 1),
                    set(0x6e + timer.n, 0x02),
                    timer.start(0, [0; 3], clock),
                    SEI,
                    set(0x43, strike),
                    rjmp(-1),
                ]
            };
            let (left, struck) = (first(&begin(0)), first(&begin(value)));
            // The write is well before the first clock at 64.
            assert_eq!(struck > left, moved, "timer {}, GTCCR {value}", timer.n);
        }
    }
}

/// The level on PB7 at each cycle from `from`.
fn levels(program: &[u16], from: u64, count: u64) -> Vec<bool> {
    let trace = run(program, Vec::new(), from + count);
    let told = line(&trace, light());
    (from..from + count)
        .map(|at| {
            let before = told.iter().take_while(|(when, _)| *when <= at);
            before.last().unwrap().1.unwrap()
        })
        .collect()
}

#[test]
fn two_timers_on_one_pin_are_both_or_either_as_its_port_says() {
    // OC0A and OC1C are both PB7: a round of 256 cycles high for 101, and one
    // of 512 high for 301.
    let begin = |com: [u16; 2], port: u16| {
        let [zero, one] = [&TIMERS[0], &TIMERS[1]];
        let main = words![
            set(0x25, port),
            out_all(),
            zero.compare(0, 100),
            one.compare(2, 300),
            zero.start(3, [com[0], 0, 0], 1),
            one.start(6, [0, 0, com[1]], 1),
            rjmp(-1),
        ];
        levels(&image(&main, &[]), 1_000, 1_024)
    };
    for port in [0, 0x80] {
        let (first, second) = (begin([2, 0], port), begin([0, 2], port));
        let both = begin([2, 2], port);
        for (n, level) in both.iter().enumerate() {
            let expected = if port == 0 {
                first[n] && second[n]
            } else {
                first[n] || second[n]
            };
            assert_eq!(*level, expected, "cycle {n}, PORTB {port:#04x}");
        }
        assert!(both.contains(&true) && both.contains(&false));
    }
}

#[test]
fn the_three_outputs_are_told_from_outside() {
    let timer = &TIMERS[5];
    let main = words![
        out_all(),
        timer.compare(2, 63),
        timer.start(5, [0, 0, 2], 3),
        rjmp(-1)
    ];
    let mut chip = mega(&image(&main, &[]));
    follow(&mut chip, Vec::new(), 100);
    let look = chip.timers()[5];
    assert_eq!((look.number, look.top), (5, 255));
    assert_eq!(
        look.outputs.map(|output| output.drives),
        [false, false, true]
    );
    // The clock over 64 and over 256, a quarter of it high.
    let (rate, high) = look.outputs[2].pulses.unwrap();
    assert!((rate - 976.562_5).abs() < 1e-6 && (high - 0.25).abs() < 1e-6);
}

#[test]
fn a_timer_turned_off_to_save_power_stops_the_run() {
    let main = words![set(0x65, 0x08), rjmp(-1)];
    let mut chip = mega(&image(&main, &[]));
    let error = chip
        .advance(Time::from_ps(100 * 62_500), &mut Vec::new())
        .unwrap_err();
    let error = error.to_string();
    assert!(
        error.contains("a timer turned off to save power"),
        "{error}"
    );
    assert!(error.contains("PRR1"), "{error}");
}
