//! simavr against the contracts, and the Rust AVR against simavr.
//!
//! Needs the bridge: `make -C tools/simavr-bridge`, then
//! `cargo test -p protobench-engine-simavr -- --ignored`.

use std::path::{Path, PathBuf};

use protobench_conformance::{Scenario, check};
use protobench_contracts::{Engine, Hertz, Input, PinId, Span, Time, Volt};
use protobench_core::{Bench, NetId};
use protobench_engine_avr::{Atmega328p, PINS};
use protobench_engine_simavr::Simavr;
use protobench_parts::Button;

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

/// A small xorshift, so a failure repeats from its seed.
struct Random(u64);

impl Random {
    fn below(&mut self, n: u16) -> u16 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u16::try_from(self.0 >> 33 & 0xffff).unwrap() % n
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
        words.push(0xe002 | (high - 16) << 4 | random.below(4)); // ldi r27, 2 or 3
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

fn wire(chip: impl Engine + 'static, toggles: Vec<Time>) -> (Bench, Vec<NetId>) {
    let mut bench = Bench::new();
    let chip = bench.add(chip);
    let button = bench.add(Button::new(toggles));
    let nets = (0..PINS)
        .map(|pin| {
            let net = bench.net(format!("PB{pin}"));
            bench.connect(net, chip, PinId(pin)).unwrap();
            net
        })
        .collect::<Vec<_>>();
    bench.connect(nets[0], button, Button::PIN).unwrap();
    (bench, nets)
}

#[test]
#[ignore = "needs tools/simavr-bridge"]
fn the_rust_engine_agrees_with_simavr() {
    for seed in 1..=1_000 {
        let mut random = Random(0x9e37_79b9_7f4a_7c15 ^ seed);
        let program = program(&mut random);
        // Any picosecond, not only on the edges of the clock.
        let toggles: Vec<_> = (0..12)
            .map(|_| Time::from_ps(u64::from(random.below(60_000)) * 1_009))
            .collect();
        let rust = Atmega328p::new(&program, clock(), SUPPLY).unwrap();
        let (mut ours, nets) = wire(rust, toggles.clone());
        let (mut theirs, _) = wire(simavr(&program), toggles);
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
            }
        }
    }
}
