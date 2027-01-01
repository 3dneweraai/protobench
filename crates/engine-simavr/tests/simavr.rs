//! simavr against the contracts, and the Rust AVR against simavr.
//!
//! Needs the bridge: `make -C tools/simavr-bridge`, then
//! `cargo test -p protobench-engine-simavr -- --ignored`.

#[path = "../../engine-avr/tests/asm/mod.rs"]
mod asm;
#[path = "simavr/chip.rs"]
mod chip;
#[path = "simavr/ports.rs"]
mod ports;
#[path = "simavr/programs.rs"]
mod programs;
mod rig;
#[path = "simavr/serial.rs"]
mod serial;
#[path = "../../engine-avr/tests/slave/mod.rs"]
mod slave;

use std::path::{Path, PathBuf};

use asm::{
    CLI, DDRB, DDRC, DDRD, EICRA, EIMSK, NOP, PCICR, PCMSK2, PORTB, PORTC, PORTD, RETI, SEI, SLEEP,
    SMCR, TWBR, TWCR, TWDR, TWSR, inc, inp, ldi, lds, out, rjmp, sbrc, sbrs, sts, words,
};
use protobench_accuracy::{Case, Measure, Reference, Unit};
use protobench_conformance::{Scenario, Trace, check, trace};
use protobench_contracts::{EngineError, Hertz, Input, Ohm, PinId, Span, Time, Volt};
use protobench_core::{Bench, EngineId, NetId};
use protobench_engine_simavr::Simavr;
use protobench_parts::{Button, Device, I2c, Load};
use rig::{B, C, D, MEGA, Rig, UNO};

const SUPPLY: Volt = Volt(5.0);

fn bridge() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/simavr-bridge/simavr-bridge")
}

fn clock() -> Hertz {
    Hertz::new(16_000_000).unwrap()
}

fn simavr(program: &[u16]) -> Simavr {
    Simavr::new(bridge(), program, clock(), SUPPLY).unwrap()
}

/// Runs a comparison on both chips.
fn on_each(compare: fn(Rig)) {
    [UNO, MEGA].into_iter().for_each(compare);
}

/// Keeps what a comparison found, all of it having held: over how many
/// programs, how many things were compared, and the most cycles two of them
/// were apart. The tests run side by side, so each keeps a measure of its own.
fn agreed(rig: Rig, id: &str, name: &str, programs: u64, compared: usize, worst: u64) {
    let compared = u64::try_from(compared).unwrap();
    let mut case = Case::new(name);
    (case.compared, case.matched) = (compared, compared);
    case.worst = f64::from(u32::try_from(worst).unwrap());
    case.facts.insert("programs".into(), programs);
    let measure = Measure {
        id: if rig.is_mega() {
            format!("simavr-{id}-atmega2560")
        } else {
            format!("simavr-{id}")
        },
        against: Reference::Simavr,
        unit: Unit::Cycles,
        cases: vec![case],
    };
    println!("{}", measure.told());
    measure.keep().unwrap();
}

#[test]
#[ignore = "needs tools/simavr-bridge"]
fn simavr_conforms() {
    let press = |ns, volts| {
        let input = Input::Pin {
            pin: PinId(0),
            voltage: Some(Volt(volts)),
        };
        (Time::ZERO + Span::from_ns(ns), input)
    };
    // The blink and the copy of the engine-avr tests.
    let blink = [0x9a25, 0x9a1d, 0xe604, 0x950a, 0xf7f1, 0xcffb];
    let copy = [0x9a25, 0x9a28, 0xb103, 0xb905, 0xcffd];
    for program in [&blink[..], &copy[..]] {
        let scenario = Scenario {
            length: Span::from_us(200),
            inputs: vec![press(50_000, 5.0), press(100_031, 0.0), press(133_333, 5.0)],
        };
        check(|| Box::new(simavr(program)), &scenario).unwrap();
    }
}

/// A small xorshift, so a failure repeats from its seed, and the chip the
/// programs are for.
struct Random {
    state: u64,
    rig: Rig,
}

impl Random {
    fn below(&mut self, n: u16) -> u16 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        u16::try_from(self.state >> 33 & 0xffff).unwrap() % n
    }
}

/// Instructions before the jump back to the top.
const LENGTH: u16 = 60;
/// Then every register, the flags and the stack pointer go out on port D.
const SHOW: u16 = 36;

/// Any mix of the instructions the Rust engine has.
///
/// Except SBI and CBI on `PINx`: simavr 1.6 writes back the whole register, and
/// so flips every pin that reads high. On the chip only the bit named flips
/// (datasheet, "Toggling the Pin"), which the Rust engine tests by itself.
///
/// And ADIW and SBIW of a constant ending in 0xC to 0xF: when skipped, simavr
/// 1.6 takes them for a two-word CALL or JMP.
fn program(random: &mut Random) -> Vec<u16> {
    // The stack in the middle of the RAM: a jump can part a PUSH from its POP.
    let mut words = vec![0xe004, 0xbf0e, 0xe000, 0xbf0d];
    // Every register starts as something, and the pointers inside the RAM.
    for r in 16..32 {
        words.push(0xe000 | (r - 16) << 4 | random.below(16) | random.below(16) << 8);
    }
    for r in 0..16 {
        words.push(0x2c00 | r << 4 | (random.below(16) + 16) & 0x0f | 0x0200);
    }
    for high in [27, 29, 31] {
        words.push(0xe000 | random.rig.page() | (high - 16) << 4 | random.below(4));
    }
    let top = u16::try_from(words.len()).unwrap();
    while words.len() < usize::from(top + LENGTH) {
        let left = top + LENGTH - u16::try_from(words.len()).unwrap();
        instruction(random, left, &mut words);
    }
    for r in 0..32 {
        words.push(0xb80b | r << 4); // out PORTD, r
    }
    words.extend([0xb7ff, 0xb9fb]); // in r31, SREG; out PORTD, r31
    words.extend([0xb7fd, 0xb9fb]); // in r31, SPL; out PORTD, r31
    assert_eq!(words.len(), usize::from(top + LENGTH + SHOW));
    words.push(0xc000 | (0x1000 - (LENGTH + SHOW + 1 + 3))); // the pointers again
    words
}

/// Appends one instruction. `left` is how far a jump may go.
fn instruction(random: &mut Random, left: u16, words: &mut Vec<u16>) {
    let (d, r) = (random.below(32), random.below(32));
    let two = d << 4 | (r & 0x10) << 5 | r & 0x0f;
    let any = random.below(0x1000);
    // A pointer's own registers stay out of the way, or it leaves the RAM.
    let low = random.below(26) << 4;
    let ports = 3 + random.below(9);
    // Short of one, to leave room for a skip over it.
    let ahead = random.below(left.min(6));
    let word = match random.below(30) {
        0 => 0,
        // CPC, SBC, ADD, CPSE, CP, SUB, ADC, AND, EOR, OR, MOV
        1..=6 => (1 + random.below(11)) << 10 | low | two & 0x020f,
        // CPI, SBCI, SUBI, ORI, ANDI, LDI, on r16 to r25
        7..=9 => {
            [3, 4, 5, 6, 7, 14][usize::from(random.below(6))] << 12
                | any & 0x0f0f
                | random.below(10) << 4
        }
        10 => 0x0100 | random.below(13) << 4 | random.below(16), // MOVW
        // COM, NEG, SWAP, INC, ASR, LSR, ROR, DEC
        11..=13 => 0x9400 | low | [0, 1, 2, 3, 5, 6, 7, 10][usize::from(random.below(8))],
        14 => 0x9600 | random.below(2) << 8 | any & 0xc0 | random.below(12), // ADIW, SBIW
        15 => 0x9c00 | two,                                                  // MUL
        16 => 0x0200 | any & 0xff,                                           // MULS
        17 => 0x0300 | any & 0xff,                                           // MULSU, FMUL*
        18 => 0xb000 | low | ports,                                          // IN
        19 => 0xb800 | d << 4 | ports,                                       // OUT
        20 => {
            // SBI and CBI on a DDR or a PORT
            let a = 3 + 3 * random.below(3) + 1 + random.below(2);
            0x9800 | random.below(2) << 9 | a << 3 | random.below(8)
        }
        21 if left > 2 => 0x9900 | random.below(2) << 9 | ports << 3 | random.below(8), // SBIC, SBIS
        22 if left > 2 => 0xfc00 | random.below(2) << 9 | d << 4 | random.below(8), // SBRC, SBRS
        23 => 0xf000 | random.below(2) << 10 | ahead << 3 | random.below(8),        // BRBS, BRBC
        24 => 0x9408 | random.below(16) << 4,                                       // BSET, BCLR
        25 => 0xf800 | random.below(2) << 9 | low | random.below(8),                // BLD, BST
        26 => {
            // LD and ST through X, Y or Z, the pointer moving or not
            let way = [0x1, 0x2, 0x9, 0xa, 0xc, 0xd, 0xe][usize::from(random.below(7))];
            0x9000 | random.below(2) << 9 | low | way
        }
        27 => 0x8000 | any & 0x0e0f & !0x0200 | random.below(2) << 9 | low, // LDD, STD
        28 => 0x9004 | low | random.below(2),                               // LPM
        29 if left > 2 => {
            // LDS and STS
            words.push(0x9000 | random.below(2) << 9 | low);
            // A jump may land on the address: from 0x200 it reads as MULS or
            // CPC, below that as a MOVW that could move a pointer.
            0x0200 + random.below(0x600)
        }
        _ if left > 3 => {
            // PUSH and POP, one after the other
            words.push(0x920f | d << 4);
            0x900f | low
        }
        _ => 0xc000 | ahead, // RJMP
    };
    words.push(word);
}

/// A chip with a net for each of its pins, by their numbers, and a button on
/// PB0.
fn wire(
    rig: Rig,
    chip: impl FnOnce(&mut Bench) -> EngineId,
    toggles: Vec<Time>,
) -> (Bench, Vec<NetId>) {
    let mut bench = Bench::new();
    let chip = chip(&mut bench);
    let button = bench.add(Button::new(toggles));
    let nets = (0..)
        .zip(rig.pins())
        .map(|(pin, at)| {
            let net = bench.net(format!("{at:?}"));
            bench.connect(net, chip, PinId(pin)).unwrap();
            net
        })
        .collect::<Vec<_>>();
    let first = nets[rig.first(B)];
    bench.connect(first, button, Button::PIN).unwrap();
    (bench, nets)
}

#[test]
#[ignore = "needs tools/simavr-bridge"]
fn the_rust_engine_agrees_with_simavr() {
    on_each(pins_agree);
}

fn pins_agree(rig: Rig) {
    let mut compared = 0;
    for seed in 1..=1_000 {
        let mut random = rig.random(0x9e37_79b9_7f4a_7c15 ^ seed);
        let program = program(&mut random);
        // Any picosecond, not only on the edges of the clock.
        let toggles: Vec<_> = (0..12)
            .map(|_| Time::from_ps(u64::from(random.below(60_000)) * 1_009))
            .collect();
        let ours = |bench: &mut Bench| rig.put(bench, &program);
        let theirs = |bench: &mut Bench| bench.add(rig.simavr(&program));
        let (mut ours, nets) = wire(rig, ours, toggles.clone());
        let (mut theirs, _) = wire(rig, theirs, toggles);
        for cycle in 0..1_500 {
            let at = Time::from_ps(cycle * 62_500);
            ours.run_until(at)
                .unwrap_or_else(|e| panic!("{e}, seed {seed}, program {program:04x?}"));
            theirs
                .run_until(at)
                .unwrap_or_else(|e| panic!("{e}, seed {seed}, program {program:04x?}"));
            for &net in &nets {
                assert_eq!(
                    ours.voltage(net),
                    theirs.voltage(net),
                    "seed {seed}, cycle {cycle}, {}, program {program:04x?}",
                    ours.net_name(net).unwrap()
                );
                compared += 1;
            }
        }
    }
    agreed(rig, "pins", "every pin, at every cycle", 1_000, compared, 0);
}

/// A register nothing else here touches: the handlers count in it.
const GPIOR0: u16 = 0x1e;
const SPL: u16 = 0x3d;
const SPH: u16 = 0x3e;

/// A program whose every vector leads to the same handler, after showing on
/// port C which vector it was. The handler counts on `shows`, runs `body`,
/// and goes back.
fn handled(rig: Rig, mut main: Vec<u16>, shows: u16, body: &[u16]) -> Vec<u16> {
    // The stack at the end of the RAM, far from where the pointers go.
    let mut start = words![
        ldi(16, rig.end() >> 8),
        out(SPH, 16),
        ldi(16, 0xff),
        out(SPL, 16)
    ];
    start.append(&mut main);
    let common = rig.main() + start.len() + (rig.vectors - 1) * 4;
    let jump = |to: usize| [0x940c, u16::try_from(to).unwrap()];
    let mut program: Vec<u16> = (0..rig.vectors)
        .flat_map(|vector| {
            jump(if vector == 0 {
                rig.main()
            } else {
                rig.main() - 4 + start.len() + 4 * vector
            })
        })
        .collect();
    program.append(&mut start);
    for vector in 1..rig.vectors {
        let vector = u16::try_from(vector).unwrap();
        program.extend(words![ldi(16, vector), out(PORTC, 16), jump(common)]);
    }
    program.extend(words![
        inp(16, GPIOR0),
        inc(16),
        out(GPIOR0, 16),
        out(shows, 16)
    ]);
    program.extend(body);
    // The body may end in a skip.
    program.extend([NOP, RETI]);
    program
}

/// Where the top of a timer's count comes from.
#[derive(Clone, Copy, PartialEq)]
enum Top {
    Fixed(u16),
    CompareA,
    Capture,
}

/// The modes simavr 1.6 gets right, of a timer of 16 bits or of one of 8: the
/// count going around, back to zero at a match with A, and fast PWM. And
/// whether the count goes back before its end, which is to say never
/// overflows.
///
/// Left out, and so checked against the datasheet alone: phase correct PWM,
/// where the count goes up and down, which simavr does not have; and mode 12
/// of one of 16 bits, where simavr takes `OCRnA` for the top and the chip takes
/// `ICRn`.
fn modes(wide: bool) -> &'static [(u16, Top, bool)] {
    use Top::{Capture, CompareA, Fixed};
    if wide {
        &[
            (0, Fixed(0xffff), false),
            (4, CompareA, true),
            (5, Fixed(0x00ff), false),
            (6, Fixed(0x01ff), false),
            (7, Fixed(0x03ff), false),
            (14, Capture, false),
            (15, CompareA, false),
        ]
    } else {
        &[
            (0, Fixed(0xff), false),
            (2, CompareA, true),
            (3, Fixed(0xff), false),
            (7, CompareA, false),
        ]
    }
}

/// One timer in any of those modes and on any clock, asking for one of its
/// interrupts, while the program sleeps. And the cycles a few rounds of it
/// take.
///
/// Only one interrupt, and a round long enough for its handler to be over:
/// of an interrupt that has to wait for another, simavr 1.6 and the chip tell
/// different stories. simavr runs two instructions after RETI and after SEI,
/// the chip one.
fn timed(random: &mut Random) -> (Vec<u16>, u64, String) {
    let below =
        |random: &mut Random, n: usize| usize::from(random.below(u16::try_from(n).unwrap()));
    loop {
        let timers = random.rig.timers();
        let timer = &timers[below(random, timers.len())];
        let wide = timer.wide;
        let modes = modes(wide);
        let (mode, from, cleared) = modes[below(random, modes.len())];
        let clocks: &[u64] = if timer.n == 2 {
            &[1, 8, 32, 64, 128, 256, 1_024]
        } else {
            &[1, 8, 64, 256, 1_024]
        };
        let select = below(random, clocks.len());
        let divide = clocks[select];
        let select = u16::try_from(select + 1).unwrap();
        let max = if wide { 0xffff } else { 0xff };
        let top = match from {
            Top::Fixed(top) => top,
            _ => 3 + random.below(max - 2),
        };
        let round = divide * (u64::from(top) + 1);
        if !(600..=30_000).contains(&round) {
            continue;
        }
        let outputs = 0..timer.outputs.len();
        let mut compare: Vec<u16> = outputs.map(|_| random.below(top) + 1).collect();
        if from == Top::CompareA {
            compare[0] = top;
        }
        // The overflow, or a match with A, B or C. Not the overflow of a
        // count that goes back at a match: it never gets to its end, but
        // simavr says it overflowed all the same. Nor the capture flag of the
        // count getting to ICR1, which simavr never raises.
        let enable = match below(random, 1 + compare.len()) {
            0 if cleared => continue,
            asks => 1 << asks,
        };

        let (a, b) = (timer.at, timer.at + 1);
        let set = |at: u16, value: u16| words![ldi(16, value), sts(at, 16)];
        let wide_set = |at: u16, value: u16| {
            words![
                ldi(16, value >> 8),
                sts(at + 1, 16),
                ldi(16, value & 0xff),
                sts(at, 16)
            ]
        };
        let mut main = words![ldi(16, 0xff), out(DDRB, 16), out(DDRC, 16), out(DDRD, 16)];
        // Every register starts as something, as the handler finds them.
        for r in 17..32 {
            main.push(ldi(r, random.below(256)));
        }
        for r in 0..16 {
            main.push(0x2c00 | r << 4 | (random.below(15) + 1) | 0x0200);
        }
        // The compare values first: outside PWM they count at once.
        for (x, value) in compare.iter().enumerate() {
            main.extend(if wide {
                wide_set(timer.compare(x), *value)
            } else {
                set(timer.compare(x), *value)
            });
        }
        main.extend(set(a, mode & 3));
        main.extend(set(b, mode >> 2 << 3));
        if from == Top::Capture {
            main.extend(wide_set(timer.capture(), top));
        }
        main.extend(set(timer.mask(), enable));
        main.extend(words![ldi(16, 1), out(SMCR, 16)]);
        main.extend(set(b, mode >> 2 << 3 | select));
        main.extend([SEI, SLEEP, rjmp(-2)]);

        // The handler: the pointers back inside the RAM, then anything that
        // neither jumps nor leaves something on the stack.
        let mut body = Vec::new();
        for high in [27, 29, 31] {
            body.push(ldi(high, random.rig.page() + random.below(2)));
        }
        for _ in 0..10 {
            instruction(random, 1, &mut body);
        }
        let what = format!(
            "timer {} in mode {mode} on the clock over {divide}, top {top}, compared with \
             {compare:?}, interrupts {enable:#04x}",
            timer.n
        );
        return (
            handled(random.rig, main, PORTD, &body),
            2_000 + 8 * round,
            what,
        );
    }
}

/// What the pins did from the first time a handler ran, counted from then.
/// Before that, what the program itself set up, at the cycle it did.
fn from_the_first_interrupt(mut trace: Trace, setup: usize) -> (Trace, Trace) {
    let mut after = trace.split_off(setup.min(trace.len()));
    if let Some(&(first, _)) = after.first() {
        for (at, _) in &mut after {
            *at = Time::ZERO + (*at - first);
        }
    }
    (trace, after)
}

/// What a program does to the pins, on the Rust engine and on simavr.
fn on_both(rig: Rig, program: &[u16], scenario: &Scenario, what: &str) -> (Trace, Trace) {
    let whole = scenario.length;
    let ours = trace(&mut *rig.ours(program), scenario, whole)
        .unwrap_or_else(|e| panic!("{e}, {what}, program {program:04x?}"));
    let theirs = trace(&mut rig.simavr(program), scenario, whole)
        .unwrap_or_else(|e| panic!("simavr: {e}, {what}, program {program:04x?}"));
    (ours, theirs)
}

/// Checks that two engines did the same to the pins, one after the other,
/// give or take `slack`. Answers the most cycles two of them were apart.
fn alike(ours: &Trace, theirs: &Trace, slack: Span, what: &str) -> u64 {
    let mut most = 0;
    for (n, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
        let apart = (ours.0 - Time::ZERO)
            .as_ps()
            .abs_diff((theirs.0 - Time::ZERO).as_ps());
        assert!(
            ours.1 == theirs.1 && apart <= slack.as_ps(),
            "change {n}: {ours:?} and {theirs:?}, {what}"
        );
        most = most.max(apart.div_ceil(62_500));
    }
    most
}

/// simavr 1.6 is not exact about when an interrupt comes: getting to the
/// vector takes it no time, where the chip takes 4 cycles; a register is
/// written when its instruction begins, not when it ends; the prescaler
/// starts over with the timer, where the chip's never stops; and it wakes
/// from sleep a cycle early or a cycle late. So this does not compare cycle
/// by cycle, as [`the_rust_engine_agrees_with_simavr`] does. It compares what
/// the tests of the Rust engine cannot count by hand: that in every mode, on
/// every clock, the interrupt comes as often, from the right vector, and
/// finds and leaves the chip in the same state.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn timers_interrupt_as_often_as_in_simavr() {
    on_each(timers_interrupt);
}

fn timers_interrupt(rig: Rig) {
    let (mut compared, mut worst) = (0, 0);
    for seed in 1..=600 {
        let mut random = rig.random(0x2545_f491_4f6c_dd1d ^ seed);
        let (program, cycles, what) = timed(&mut random);
        let scenario = Scenario {
            length: Span::from_ps(cycles * 62_500),
            inputs: Vec::new(),
        };
        let what = format!("{what}, seed {seed}, program {program:04x?}");
        let (ours, theirs) = on_both(rig, &program, &scenario, &what);
        // The three ports made outputs come before any interrupt.
        let (ours, ours_after) = from_the_first_interrupt(ours, 3);
        let (theirs, theirs_after) = from_the_first_interrupt(theirs, 3);
        assert_eq!(ours, theirs, "{what}");
        // One may get to its first a few cycles sooner, and so fit one more in.
        let both = ours_after.len().min(theirs_after.len());
        assert!(
            ours_after.len().abs_diff(theirs_after.len()) <= 4,
            "{} and {} changes, {what}",
            ours_after.len(),
            theirs_after.len()
        );
        // Two cycles: one of the first wake, one of each after it.
        let slack = Span::from_ps(125_000);
        worst = worst.max(alike(&ours_after, &theirs_after, slack, &what));
        compared += both;
    }
    assert!(compared > 600 * 10, "only {compared} changes compared");
    let name = if rig.is_mega() {
        "the interrupts of the six timers, in any mode"
    } else {
        "the interrupts of the three timers, in any mode"
    };
    agreed(rig, "timers", name, 600, compared, worst);
}

const EIFR: u16 = 0x1c;
const PCIFR: u16 = 0x1b;

/// The pins of port D of the smaller chip moving now and then, and a program
/// that lets some of them interrupt it: INT0 and INT1, at the edges each is
/// told to mind, and any change of the pins PCMSK2 picks.
///
/// Never INT0 or INT1 for as long as the pin is low: there the chip asks
/// again and again, as fast as the handler goes back, and how fast that is
/// is what simavr 1.6 does not tell as the chip does.
fn pinned(random: &mut Random) -> (Vec<u16>, Scenario, String) {
    let sense = [1 + random.below(3), 1 + random.below(3)];
    let outside = random.below(4);
    let change = random.below(2) * random.below(256);
    let asleep = random.below(2) == 1;

    let mut main = words![ldi(16, 0xff), out(DDRB, 16), out(DDRC, 16)];
    main.extend(words![ldi(16, sense[1] << 2 | sense[0]), sts(EICRA, 16)]);
    main.extend(words![ldi(16, outside), out(EIMSK, 16)]);
    main.extend(words![ldi(16, change), sts(PCMSK2, 16)]);
    main.extend(words![ldi(16, 4), sts(PCICR, 16)]);
    // Whatever the pins did up to here does not count.
    main.extend(words![
        ldi(16, 3),
        out(EIFR, 16),
        ldi(16, 7),
        out(PCIFR, 16)
    ]);
    main.extend(words![ldi(16, 1), out(SMCR, 16), SEI]);
    main.extend(if asleep {
        [SLEEP, rjmp(-2)]
    } else {
        [NOP, rjmp(-2)]
    });

    let level = |pin: u16, high: bool| Input::Pin {
        pin: PinId(15 + pin),
        voltage: Some(Volt(if high { 5.0 } else { 0.0 })),
    };
    let mut levels: Vec<bool> = (0..8).map(|_| random.below(2) == 1).collect();
    let mut inputs: Vec<(Time, Input)> = (0..8)
        .map(|pin| (Time::ZERO, level(pin, levels[usize::from(pin)])))
        .collect();
    // Far enough apart for a handler, or two, to be over; and at any moment
    // of a cycle.
    let mut at = 200 * 62_500;
    for _ in 0..40 {
        at += u64::from(400 + random.below(3_000)) * 62_500 + u64::from(random.below(62_500));
        // The pins that have an interrupt of their own, more often.
        let pin = if random.below(2) == 0 {
            2 + random.below(2)
        } else {
            random.below(8)
        };
        let high = &mut levels[usize::from(pin)];
        *high = !*high;
        inputs.push((Time::from_ps(at), level(pin, *high)));
    }
    let scenario = Scenario {
        length: Span::from_ps(at + 500 * 62_500),
        inputs,
    };
    let what = format!(
        "INT0 and INT1 minding {sense:?}, enabled {outside:#04b}, the pins {change:#010b} \
         watched for a change, {}",
        if asleep { "asleep" } else { "awake" }
    );
    (handled(random.rig, main, PORTB, &[]), scenario, what)
}

/// The interrupts a pin asks for, by an edge or by any change, against
/// simavr: the same ones, from the same vectors, in the same order, each
/// within thirteen cycles of the other's.
///
/// Ten cycles, because simavr 1.6 is not exact here either, as
/// [`timers_interrupt_as_often_as_in_simavr`] says, and three that the chip
/// takes to notice a pin that changed, and simavr does not: the chip takes 4
/// cycles to get to the vector, and 4 more to wake up, and of two interrupts
/// that come together the second waits for one instruction, not for two.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn pins_interrupt_as_in_simavr() {
    on_each(pins_interrupt);
}

fn pins_interrupt(rig: Rig) {
    let (mut compared, mut worst) = (0, 0);
    for seed in 1..=300 {
        let mut random = rig.random(0x9e37_79b9_7f4a_7c15 ^ seed);
        let (program, scenario, what) = if rig.is_mega() {
            ports::pinned(&mut random)
        } else {
            pinned(&mut random)
        };
        let what = format!("{what}, seed {seed}, program {program:04x?}");
        let (ours, theirs) = on_both(rig, &program, &scenario, &what);
        assert_eq!(ours.len(), theirs.len(), "{what}");
        // The larger chip has nine of them to serve one after the other, when
        // they all come together, and each begins five cycles after simavr's.
        let slack = if rig.is_mega() { 13 + 9 * 5 } else { 13 };
        let slack = Span::from_ps(slack * 62_500);
        worst = worst.max(alike(&ours, &theirs, slack, &what));
        compared += ours.len();
    }
    assert!(compared > 300 * 10, "only {compared} changes compared");
    agreed(
        rig,
        "edges",
        "the interrupts of the pins",
        300,
        compared,
        worst,
    );
}

/// A timer going back to zero at a match with A, and turning its pins over
/// at each match: a square wave, which is all of a timer's waves that simavr
/// 1.6 puts on the pins. PWM it only tells as a number, so the PWM of the
/// Rust engine is checked against the datasheet alone.
///
/// Counted from the first edge, as the prescaler of simavr starts over with
/// the timer. And give or take a cycle: the edges of simavr come a cycle
/// early or late now and then, where the chip's are a whole round apart.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn a_timer_turns_its_pins_over_as_in_simavr() {
    on_each(timer_turns);
}

fn timer_turns(rig: Rig) {
    let timers = rig.timers();
    let (mut compared, mut worst) = (0, 0);
    for seed in 1..=200 {
        let mut random = rig.random(0x6a09_e667_f3bc_c908 ^ seed);
        let timer = &timers[usize::from(random.below(timers.len().try_into().unwrap()))];
        let wide = timer.wide;
        let clocks: &[u64] = if timer.n == 2 {
            &[1, 8, 32, 64]
        } else {
            &[1, 8, 64]
        };
        let select = usize::from(random.below(u16::try_from(clocks.len()).unwrap()));
        let top = 2 + random.below(if wide { 2_000 } else { 254 });
        let other = random.below(top + 1);
        // Any of A, B and C, one at least.
        let pins = 1 + random.below((1 << timer.outputs.len()) - 1);
        let set = |at: u16, value: u16| words![ldi(16, value), sts(at, 16)];
        let mut main = words![ldi(16, 0xff)];
        let mut ports: Vec<usize> = timer.outputs.iter().map(|(port, _)| *port).collect();
        ports.dedup();
        for port in &ports {
            main.extend(sts(Rig::ddr_at(*port), 16));
        }
        let compare = [top, other, top - other];
        for (x, value) in compare.into_iter().enumerate().take(timer.outputs.len()) {
            let at = timer.compare(x);
            if wide {
                main.extend(set(at + 1, value >> 8));
            }
            main.extend(set(at, value & 0xff));
        }
        let turns = (pins & 1) << 6 | (pins & 2) << 3 | (pins & 4);
        let select = u16::try_from(select + 1).unwrap();
        main.extend(set(timer.at, if wide { turns } else { turns | 2 }));
        main.extend(set(timer.at + 1, if wide { 0x08 | select } else { select }));
        main.push(rjmp(-1));
        let program = handled(random.rig, main, PORTC, &[]);
        let round = clocks[usize::from(select - 1)] * (u64::from(top) + 1);
        let scenario = Scenario {
            length: Span::from_ps((200 + 12 * round) * 62_500),
            inputs: Vec::new(),
        };
        let what = format!(
            "timer {} on the clock over {}, top {top}, B at {other}, pins {pins:#04b}, \
             seed {seed}, program {program:04x?}",
            timer.n,
            clocks[usize::from(select - 1)]
        );
        let (ours, theirs) = on_both(rig, &program, &scenario, &what);
        // The ports made outputs come before any edge.
        let (ours, ours_after) = from_the_first_interrupt(ours, ports.len());
        let (theirs, theirs_after) = from_the_first_interrupt(theirs, ports.len());
        assert_eq!(ours, theirs, "{what}");
        let both = ours_after.len().min(theirs_after.len());
        assert!(ours_after.len().abs_diff(theirs_after.len()) <= 2, "{what}");
        let slack = Span::from_ps(62_500);
        worst = worst.max(alike(&ours_after, &theirs_after, slack, &what));
        compared += both;
    }
    assert!(compared > 200 * 10, "only {compared} edges compared");
    let name = "the pins a timer turns over";
    agreed(rig, "outputs", name, 200, compared, worst);
}

/// The memory the bridge has on simavr's I²C bus, for the Rust engine: the
/// same four bytes at the same address, on the two wires bit by bit.
#[derive(Debug)]
struct Memory {
    bytes: [u8; 4],
    at: usize,
}

impl Memory {
    const ADDRESS: u16 = 0x52;

    fn new() -> Self {
        Self {
            bytes: [0x3c, 0xa5, 0x0f, 0xf0],
            at: 0,
        }
    }
}

impl Device for Memory {
    fn answers(&self, address: u8) -> bool {
        u16::from(address) == Self::ADDRESS
    }

    fn called(&mut self, _: Time, _: bool) -> Result<(), EngineError> {
        self.at = 0;
        Ok(())
    }

    fn take(&mut self, _: Time, byte: u8) -> Result<bool, EngineError> {
        let Some(place) = self.bytes.get_mut(self.at) else {
            return Ok(false);
        };
        *place = byte;
        self.at += 1;
        Ok(true)
    }

    fn give(&mut self, _: Time) -> Result<u8, EngineError> {
        self.at += 1;
        Ok(self.bytes[(self.at - 1) % 4])
    }

    fn reset(&mut self) {
        *self = Self::new();
    }
}

/// What a program shows of the two-wire interface: its status, that of an
/// address to write to among them, or the byte in TWDR.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shows {
    Status,
    Written,
    Data,
}

/// How a program waits for the flag of the two-wire interface.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Waits {
    /// Reading TWCR over and over.
    Looking,
    /// For its interrupt, awake.
    Interrupted,
    /// And asleep.
    Asleep,
}

/// A master talking on the bus: STARTs, addresses, bytes sent and read, and
/// STOPs, in any order a program may put them, to the memory and to addresses
/// where nobody is. After each step that raises the flag it shows TWSR and
/// then TWDR on port D, counting on port B. Also what each thing it shows
/// is.
///
/// Only what a master does that the datasheet defines and a device can
/// follow: TWDR is written before a byte is sent, a master that reads goes on
/// reading until it refuses a byte, and after a refusal it starts again or
/// stops.
///
/// TWDR is not shown after the first START: nothing was written to it yet,
/// and it is 0xFF out of reset on the chip and zero in simavr 1.6.
fn talked(random: &mut Random) -> (Vec<u16>, Vec<Shows>, String) {
    #[derive(Clone, Copy, PartialEq)]
    enum At {
        Free,
        Started,
        Sent,
        Reading,
        Refused,
    }
    let waits = [Waits::Looking, Waits::Interrupted, Waits::Asleep][usize::from(random.below(3))];
    let (rate, prescaler) = (random.below(24), random.below(2));
    let enabled = if waits == Waits::Looking { 0x84 } else { 0x85 };
    let wait = match waits {
        // simavr 1.6 leaves the flag as the program wrote it, up, and only
        // changes the status when the step is over: 9 µs later at most, on
        // any clock. So this waits longer than that before it looks.
        Waits::Looking => words![
            ldi(17, 70),
            asm::dec(17),
            asm::brne(-2),
            lds(17, TWCR),
            sbrs(17, 7),
            rjmp(-4)
        ],
        // The handler leaves a one in r22.
        Waits::Interrupted => words![sbrs(22, 0), rjmp(-2), ldi(22, 0)],
        // Nothing may come between the look and the sleep.
        Waits::Asleep => words![
            CLI,
            sbrc(22, 0),
            rjmp(3),
            SEI,
            SLEEP,
            rjmp(-6),
            SEI,
            ldi(22, 0)
        ],
    };
    let rig = random.rig;
    let (wires, [sda, scl]) = rig.wires;
    let shows = Rig::ddr(rig.free);
    let show = |register: u16| {
        words![
            lds(18, register),
            out(shows + 1, 18),
            inc(21),
            out(PORTB, 21)
        ]
    };

    let mut main = words![
        ldi(16, rig.end() >> 8),
        out(0x3e, 16),
        ldi(16, 0xff),
        out(0x3d, 16),
        out(DDRB, 16),
        out(shows, 16),
        ldi(16, 1 << sda | 1 << scl), // the pull-ups of the two wires
        out(Rig::ddr(wires) + 1, 16),
        ldi(16, rate),
        sts(TWBR, 16),
        ldi(16, prescaler),
        sts(TWSR, 16),
        ldi(16, 1),
        out(SMCR, 16),
        SEI,
    ];
    let mut told = Vec::new();
    let mut shown = Vec::new();
    let mut at = At::Free;
    for _ in 0..6 + random.below(14) {
        // TWEA changes nothing for a master that sends.
        let answering = random.below(2) << 6;
        let (name, data, control, flagged, next) = match at {
            At::Free => ("START", None, 0x20, true, At::Started),
            At::Started => {
                let address = if random.below(4) == 0 {
                    random.below(0x52)
                } else {
                    Memory::ADDRESS
                };
                let reads = random.below(2);
                let next = match (reads, address == Memory::ADDRESS) {
                    (0, _) => At::Sent,
                    (_, true) => At::Reading,
                    (_, false) => At::Refused,
                };
                ("address", Some(address << 1 | reads), answering, true, next)
            }
            At::Sent if random.below(2) == 0 => {
                ("byte", Some(random.below(256)), answering, true, At::Sent)
            }
            At::Reading if random.below(3) == 0 => ("read and refuse", None, 0, true, At::Refused),
            At::Reading => ("read", None, 0x40, true, At::Reading),
            At::Sent | At::Refused => match random.below(3) {
                0 => ("START again", None, 0x20, true, At::Started),
                1 => ("STOP", None, 0x10, false, At::Free),
                _ => ("STOP and START", None, 0x30, true, At::Started),
            },
        };
        if let Some(data) = data {
            main.extend(words![ldi(16, data), sts(TWDR, 16)]);
        }
        main.extend(words![ldi(16, enabled | control), sts(TWCR, 16)]);
        if flagged {
            main.extend(&wait);
            main.extend(show(TWSR));
            shown.push(if name == "address" && next == At::Sent {
                Shows::Written
            } else {
                Shows::Status
            });
            if !told.is_empty() {
                main.extend(show(TWDR));
                shown.push(Shows::Data);
            }
        }
        told.push(data.map_or(name.to_owned(), |data| format!("{name} {data:#04x}")));
        at = next;
    }
    main.push(rjmp(-1));
    // The interrupt is turned off with the flag left up, for the program to
    // write it down as it asks for the next step.
    let handler = words![ldi(22, 1), ldi(23, 0x04), sts(TWCR, 23), RETI];
    let what = format!(
        "{waits:?}, TWBR {rate}, prescaler {prescaler}: {}",
        told.join(", ")
    );
    (rig.program(&main, rig.twi, &handler), shown, what)
}

/// What a chip shows each time it counts on port B, until it has shown
/// `count` or `cycles` have gone by.
fn shown(
    rig: Rig,
    bench: &mut Bench,
    nets: &[NetId],
    count: usize,
    cycles: u64,
    what: &str,
) -> Vec<u8> {
    let port = |bench: &Bench, first: usize| -> u8 {
        (0..8)
            .map(|bit| u8::from(bench.voltage(nets[first + bit]).is_some_and(|v| v.0 > 2.5)) << bit)
            .sum()
    };
    let mut seen = Vec::new();
    let mut counted = 0;
    for cycle in 1..=cycles {
        bench
            .run_until(Time::from_ps(cycle * 62_500))
            .unwrap_or_else(|e| panic!("{e}, at cycle {cycle}, {what}"));
        let now = port(bench, rig.first(B));
        if now != counted {
            counted = now;
            seen.push(port(bench, rig.first(rig.free)));
            if seen.len() == count {
                break;
            }
        }
    }
    seen
}

/// The two-wire interface against simavr: the status after every step of a
/// master, and the byte in TWDR, in the same order.
///
/// Not when. simavr 1.6 does not put the bus on the pins: it hands whole
/// bytes to the devices, and has every step take a fixed time whatever TWBR
/// says. The times, the bits on SDA and SCL, clock stretching and losing the
/// bus are checked against the datasheet alone, in the tests of the Rust
/// engine.
///
/// And one status is not the chip's: after an address to write to, simavr
/// 1.6 says what it says after a byte of data, 0x28 or 0x30, where the
/// datasheet has 0x18 and 0x20. Acknowledged or not is still compared.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn the_two_wire_interface_tells_what_simavr_tells() {
    on_each(two_wire_tells);
}

fn two_wire_tells(rig: Rig) {
    let mut compared = 0;
    let mut statuses = std::collections::BTreeSet::new();
    for seed in 1..=300 {
        let mut random = rig.random(0xbb67_ae85_84ca_a73b ^ seed);
        let (program, shows, what) = talked(&mut random);
        let count = shows.len();
        let what = format!("{what}, seed {seed}, program {program:04x?}");

        // Ours with the memory on its two wires, fed from 5 V.
        let rust = |bench: &mut Bench| rig.put(bench, &program);
        let (mut ours, nets) = wire(rig, rust, Vec::new());
        let memory = ours.add(I2c::new("memory", Memory::new()));
        let supply = ours.add(Load::new(SUPPLY, Ohm(0.1)));
        let fed = ours.net("5 V");
        ours.connect(fed, supply, Load::PIN).unwrap();
        ours.connect(fed, memory, I2c::<Memory>::VCC).unwrap();
        let (port, wires) = rig.wires;
        for (bit, of_memory) in wires
            .into_iter()
            .zip([I2c::<Memory>::SDA, I2c::<Memory>::SCL])
        {
            let net = nets[rig.first(port) + usize::from(bit)];
            ours.connect(net, memory, of_memory).unwrap();
        }
        let ours = shown(rig, &mut ours, &nets, count, 40_000, &what);

        let (mut theirs, nets) = wire(
            rig,
            |bench: &mut Bench| bench.add(rig.simavr(&program)),
            Vec::new(),
        );
        let theirs = shown(rig, &mut theirs, &nets, count, 40_000, &what);
        assert_eq!(ours.len(), count, "{what}");
        let as_simavr: Vec<u8> = ours
            .iter()
            .zip(&shows)
            .map(|(shown, shows)| shown + if *shows == Shows::Written { 0x10 } else { 0 })
            .collect();
        assert_eq!(as_simavr, theirs, "{ours:02x?}, {what}");
        compared += count;
        let status =
            |(shown, shows): (&u8, &Shows)| (*shows != Shows::Data).then_some(shown & 0xf8);
        statuses.extend(ours.iter().zip(&shows).filter_map(status));
    }
    assert!(compared > 300 * 10, "only {compared} compared");
    // Every status a master gets when it is alone on the bus.
    let all = [0x08, 0x10, 0x18, 0x20, 0x28, 0x30, 0x40, 0x48, 0x50, 0x58];
    assert_eq!(statuses.into_iter().collect::<Vec<_>>(), all);
    let name = "I2C, the status and the byte at every step, not the time";
    agreed(rig, "i2c", name, 300, compared, 0);
}

/// A master on the SPI in any mode, order and rate, sending a few bytes to
/// the slave of [`slave`], which the bridge has a copy of: waiting for the
/// flag, or from the interrupt, asleep or awake. Port D shows each byte that
/// came back, and port C the vector and the count of each interrupt. And
/// the cycles to run it for.
///
/// Each byte sent from the interrupt is made from the one that just came,
/// and each answer of the slave from all it was sent, so one bit wrong
/// either way changes everything after it.
fn spoken(random: &mut Random) -> (Vec<u16>, u16, u64, String) {
    use asm::{SPCR, SPDR, SPSR, cbi, sbrs};

    let mode = random.below(4) << 2;
    let order = random.below(2) << 5;
    let (rate, double) = (random.below(4), random.below(2));
    let driven = random.below(3);
    let control = 0x50 | order | mode | rate;
    let count = 3 + random.below(5);
    let [sck, mosi, _, ss] = random.rig.spi;
    let mut main = words![
        ldi(16, 0xff),
        out(DDRC, 16),
        out(DDRD, 16),
        // SS high before it is an output, and low once the clock rests.
        ldi(16, 1 << ss),
        out(PORTB, 16),
        ldi(16, 1 << ss | 1 << mosi | 1 << sck),
        out(DDRB, 16),
        ldi(16, double),
        out(SPSR, 16),
        ldi(16, control | if driven == 0 { 0 } else { 0x80 }),
        out(SPCR, 16),
        cbi(PORTB, ss),
    ];
    let how = if driven == 0 {
        for _ in 0..count {
            main.extend([
                ldi(16, random.below(256)),
                out(SPDR, 16),
                inp(17, SPSR),
                sbrs(17, 7),
                rjmp(-3),
                inp(17, SPDR),
                out(PORTD, 17),
            ]);
        }
        // And how it leaves the flags.
        main.extend([inp(17, SPSR), out(PORTD, 17), rjmp(-1)]);
        "waiting for the flag"
    } else {
        main.extend([
            ldi(20, 0),
            ldi(16, 1),
            out(SMCR, 16),
            SEI,
            ldi(17, random.below(256)),
            out(SPDR, 17),
            if driven == 1 { NOP } else { SLEEP },
            rjmp(-2),
        ]);
        if driven == 1 {
            "from the interrupt"
        } else {
            "from the interrupt, asleep"
        }
    };
    // CPI and SUBI are LDI with other first four bits; BRSH is BRNE on carry.
    let body = [
        inp(17, SPDR),
        out(PORTD, 17),
        inc(20),
        ldi(20, count) & 0x0fff | 0x3000,
        asm::brne(2) & !0x0007,
        ldi(17, 1 + random.below(255)) & 0x0fff | 0x5000,
        out(SPDR, 17),
    ];
    let program = handled(
        random.rig,
        main,
        PORTC,
        if driven == 0 { &[] } else { &body },
    );
    let divided = [4, 16, 64, 128][usize::from(rate)] >> double;
    let what = format!("{count} bytes {how}, SPCR {control:#04x}, the clock over {divided}");
    // simavr takes 1600 cycles a byte, whatever the rate.
    (program, control, 1_000 + 1_800 * u64::from(count), what)
}

/// Ports C and D after each change of either, without the times.
fn ports_of(rig: Rig, trace: &Trace) -> Vec<(u8, u8)> {
    let (mut c, mut d) = (0_u8, 0_u8);
    let mut all = vec![(c, d)];
    let pins = rig.pins();
    for (_, outputs) in trace {
        for output in outputs {
            let protobench_contracts::Output::Drive { pin, drive } = *output else {
                continue;
            };
            let high = matches!(drive, protobench_contracts::Drive::Source { voltage, .. } if voltage.0 > 2.5);
            let (port, bit) = match pins[usize::from(pin.0)] {
                (C, bit) => (&mut c, bit),
                (D, bit) => (&mut d, bit),
                _ => continue,
            };
            *port = *port & !(1 << bit) | u8::from(high) << bit;
        }
        if all.last() != Some(&(c, d)) {
            all.push((c, d));
        }
    }
    all
}

/// The SPI against simavr: the same bytes come back in every mode, order
/// and rate, the interrupt comes from the same vector as often, and the
/// flags are left the same.
///
/// simavr 1.6 has the SPI byte by byte only. A byte takes it 100 µs whatever
/// the rate, so no time is compared here, only what happens and in which
/// order; and it puts nothing on MOSI or SCK, so here the bits go through a
/// slave on the bench that reads the pins, and there through its copy in
/// the bridge, which is handed whole bytes. That the two tell the same
/// story says the bits were on the pins, in the right order, when the mode
/// says they should.
///
/// Left out, and so checked against the datasheet and against what people
/// measured on the chip, in the tests of the Rust engine: the cycle of each
/// edge and of the flag; a byte written over another, which simavr lets
/// through with no WCOL; the flag going down only after SPSR was read with
/// it up, where simavr takes it down at any touch of SPDR; and SS pulling
/// the chip out of master mode, which simavr does not have.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn the_spi_talks_as_in_simavr() {
    on_each(spi_talks);
}

fn spi_talks(rig: Rig) {
    let mut compared = 0;
    for seed in 1..=300 {
        let mut random = rig.random(0xbb67_ae85_84ca_a73b ^ seed);
        let (program, control, cycles, what) = spoken(&mut random);
        let what = format!("{what}, seed {seed}, program {program:04x?}");
        let scenario = Scenario {
            length: Span::from_ps(cycles * 62_500),
            inputs: Vec::new(),
        };
        let theirs = trace(&mut rig.simavr(&program), &scenario, scenario.length)
            .unwrap_or_else(|e| panic!("simavr: {e}, {what}"));
        let theirs = ports_of(rig, &theirs);

        let rust = |bench: &mut Bench| rig.put(bench, &program);
        let (mut bench, nets) = wire(rig, rust, Vec::new());
        let (slave, _) = slave::Slave::talking(control);
        let slave = bench.add(slave);
        // SCK, MOSI, MISO and SS.
        for (pin, of_chip) in (0..).zip(rig.spi) {
            let net = nets[rig.first(B) + usize::from(of_chip)];
            bench.connect(net, slave, PinId(pin)).unwrap();
        }
        let port = |bench: &Bench, first: usize, pins: usize| {
            (0..pins).fold(0, |all, n| {
                let high = bench.voltage(nets[first + n]).is_some_and(|v| v.0 > 2.5);
                all | u8::from(high) << n
            })
        };
        let mut ours = vec![(0, 0)];
        for cycle in 1..=cycles {
            bench
                .run_until(Time::from_ps(cycle * 62_500))
                .unwrap_or_else(|e| panic!("{e}, {what}"));
            let now = (
                port(&bench, rig.first(C), rig.first(D) - rig.first(C)),
                port(&bench, rig.first(D), 8),
            );
            if ours.last() != Some(&now) {
                ours.push(now);
            }
        }
        assert_eq!(ours, theirs, "{what}");
        compared += ours.len();
    }
    assert!(compared > 300 * 8, "only {compared} changes compared");
    let name = "the SPI, what comes and goes, not the time";
    agreed(rig, "spi", name, 300, compared, 0);
}
