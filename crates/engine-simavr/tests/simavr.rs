//! simavr against the contracts, and the Rust AVR against simavr.
//!
//! Needs the bridge: `make -C tools/simavr-bridge`, then
//! `cargo test -p protobench-engine-simavr -- --ignored`.

use std::path::{Path, PathBuf};

use protobench_conformance::{Scenario, check};
use protobench_contracts::{Engine, Hertz, Input, PinId, Span, Time, Volt};
use protobench_core::{Bench, NetId};
use protobench_engine_avr::{Atmega328p, PORT_B_PINS};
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

/// Any mix of the instructions the Rust engine has, ending in a jump back.
///
/// Except SBI and CBI on PINB: simavr 1.6 writes back the whole register, and
/// so flips every pin that reads high. On the chip only the bit named flips
/// (datasheet, "Toggling the Pin"), which the Rust engine tests by itself.
fn program(random: &mut Random) -> Vec<u16> {
    const LENGTH: u16 = 40;
    let mut words: Vec<u16> = (0..LENGTH)
        .map(|at| {
            let (d, r) = (random.below(32), random.below(32));
            let io = 3 + random.below(3);
            match random.below(9) {
                0 => 0,
                1 => 0xe000 | random.below(0x1000),
                2 => 0x2400 | d << 4 | (r & 0x10) << 5 | r & 0x0f,
                3 => 0x940a | d << 4,
                4 => 0xb000 | d << 4 | io,
                5 => 0xb800 | d << 4 | io,
                6 => 0x9800 | random.below(2) << 9 | (4 + random.below(2)) << 3 | random.below(8),
                // Forward only, so every program keeps going around.
                7 => {
                    0xf000
                        | random.below(2) << 10
                        | random.below((LENGTH - at).min(6)) << 3
                        | random.below(8)
                }
                _ => 0xc000 | random.below((LENGTH - at).min(4)),
            }
        })
        .collect();
    words.push(0xc000 | (0x1000 - (LENGTH + 1)));
    words
}

fn wire(chip: impl Engine + 'static, toggles: Vec<Time>) -> (Bench, Vec<NetId>) {
    let mut bench = Bench::new();
    let chip = bench.add(chip);
    let button = bench.add(Button::new(toggles));
    let nets = (0..PORT_B_PINS)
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
        for cycle in 0..1_000 {
            let at = Time::from_ps(cycle * 62_500);
            ours.run_until(at).unwrap();
            theirs.run_until(at).unwrap();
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
