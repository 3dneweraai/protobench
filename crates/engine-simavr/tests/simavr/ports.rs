//! The ports only the larger chip has, and the interrupts of its pins: eight
//! of their own and one of a group.
//!
//! It has two groups more, on ports E, J and K. simavr 1.6 has not, so those
//! are checked against the datasheet alone, in the tests of the Rust engine.

use protobench_conformance::Scenario;
use protobench_contracts::{Input, Span, Time, Volt};
use protobench_core::Bench;

use super::asm::{
    DDRC, EICRA, EIMSK, NOP, PCICR, PORTC, SEI, SLEEP, SMCR, brne, dec, ldi, lds, out, rjmp, sts,
    words,
};
use super::rig::{B, C, D, MEGA, PORTS};
use super::{EIFR, PCIFR, Random, agreed, handled, wire};

// Its ports, as [`super::rig`] counts them.
const A: usize = 0;
const E: usize = 4;

/// `EICRB`, for `INT4` to `INT7`, and `PCMSK0`.
const EICRB: u16 = 0x6a;
const PCMSK0: u16 = 0x6b;
/// `DDRA`, as OUT names it, and `PORTA`.
const DDRA: u16 = 0x01;
const PORTA: u16 = 0x02;

/// The pins of `INT0` to `INT7`.
const OUTSIDE: [(usize, u16); 8] = [
    (D, 0),
    (D, 1),
    (D, 2),
    (D, 3),
    (E, 4),
    (E, 5),
    (E, 6),
    (E, 7),
];

/// As [`super::pinned`], on all the pins of this chip that may interrupt a
/// program. Now and then it only lets them after they have all moved, so that
/// many ask at once and are served in the order of their vectors.
///
/// Port C shows the vector, and port A counts.
pub(super) fn pinned(random: &mut Random) -> (Vec<u16>, Scenario, String) {
    let sense: Vec<u16> = (0..8).map(|_| 1 + random.below(3)).collect();
    let outside = random.below(256);
    let change = random.below(2) * random.below(256);
    let (asleep, together) = (random.below(2) == 1, random.below(3) == 0);

    let half = |sense: &[u16]| (0..).zip(sense).map(|(n, s)| s << (2 * n)).sum::<u16>();
    let mut main = words![
        ldi(16, 0xff),
        out(DDRA, 16),
        out(DDRC, 16),
        ldi(16, half(&sense[..4])),
        sts(EICRA, 16),
        ldi(16, half(&sense[4..])),
        sts(EICRB, 16),
        ldi(16, outside),
        out(EIMSK, 16),
        ldi(16, change),
        sts(PCMSK0, 16),
        ldi(16, 1),
        sts(PCICR, 16),
        // Whatever the pins did up to here does not count.
        out(PCIFR, 16),
        ldi(16, 0xff),
        out(EIFR, 16),
        ldi(16, 1),
        out(SMCR, 16),
    ];
    if together {
        // 255 rounds of 255 rounds of three cycles: longer than all there is
        // to come takes.
        main.extend([
            ldi(17, 255),
            ldi(18, 255),
            dec(18),
            brne(-2),
            dec(17),
            brne(-5),
        ]);
    }
    main.push(SEI);
    main.extend(if asleep {
        [SLEEP, rjmp(-2)]
    } else {
        [NOP, rjmp(-2)]
    });

    let changing = (0..8).map(|bit| (B, bit));
    let all: Vec<_> = OUTSIDE.into_iter().chain(changing).collect();
    let level = |(port, bit): (usize, u16), high: bool| Input::Pin {
        pin: MEGA.pin(port, bit).unwrap(),
        voltage: Some(Volt(if high { 5.0 } else { 0.0 })),
    };
    let mut levels: Vec<bool> = all.iter().map(|_| random.below(2) == 1).collect();
    let mut inputs: Vec<(Time, Input)> = all
        .iter()
        .zip(&levels)
        .map(|(pin, high)| (Time::ZERO, level(*pin, *high)))
        .collect();
    let mut at = 200 * 62_500;
    for _ in 0..40 {
        at += u64::from(400 + random.below(3_000)) * 62_500 + u64::from(random.below(62_500));
        // Half of them on the pins that have an interrupt of their own.
        let pin = if random.below(2) == 0 {
            random.below(8)
        } else {
            8 + random.below(8)
        };
        let pin = usize::from(pin);
        levels[pin] = !levels[pin];
        inputs.push((Time::from_ps(at), level(all[pin], levels[pin])));
    }
    let length = if together {
        at.max(200_000 * 62_500)
    } else {
        at
    };
    let scenario = Scenario {
        length: Span::from_ps(length + 2_000 * 62_500),
        inputs,
    };
    let what = format!(
        "INT0 to INT7 minding {sense:?}, enabled {outside:#010b}, the pins {change:#010b} \
         watched for a change, {}{}",
        if asleep { "asleep" } else { "awake" },
        if together { ", all at once" } else { "" }
    );
    (handled(MEGA, main, PORTA, &[]), scenario, what)
}

/// A program that writes anything to `DDRx`, `PORTx` and `PINx` of any port,
/// and shows what it reads of any on port C.
fn written(random: &mut Random) -> Vec<u16> {
    // `PINx` of each, among the data: L is the last, and there is no I.
    let place = |port: usize| {
        let port = u16::try_from(port).unwrap();
        if port < 7 {
            0x20 + 3 * port
        } else {
            0x100 + 3 * (port - 7)
        }
    };
    let mut words = words![ldi(16, 0xff), out(DDRC, 16)];
    for _ in 0..150 {
        let (to, from) = loop {
            let to = usize::from(random.below(11));
            if to != C {
                break (to, usize::from(random.below(11)));
            }
        };
        // The pins of port G that are not there read as zero, and what is
        // written to them is lost.
        let value = random.below(if to == 6 { 64 } else { 256 });
        words.extend(words![
            ldi(16, value),
            sts(place(to) + random.below(3), 16),
            lds(17, place(from) + random.below(3)),
            out(PORTC, 17),
        ]);
    }
    words.push(rjmp(-1));
    words
}

/// Every port of the larger chip, all of its 86 pins at every cycle.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn every_port_does_what_it_does_in_simavr() {
    const _: () = assert!(PORTS == 11 && A == 0);
    let mut compared = 0;
    for seed in 1..=100 {
        let mut random = MEGA.random(0x2545_f491_4f6c_dd1d ^ seed);
        let program = written(&mut random);
        let toggles: Vec<_> = (0..12)
            .map(|_| Time::from_ps(u64::from(random.below(60_000)) * 1_009))
            .collect();
        let ours = |bench: &mut Bench| MEGA.put(bench, &program);
        let theirs = |bench: &mut Bench| bench.add(MEGA.simavr(&program));
        let (mut ours, nets) = wire(MEGA, ours, toggles.clone());
        let (mut theirs, _) = wire(MEGA, theirs, toggles);
        for cycle in 0..950 {
            let at = Time::from_ps(cycle * 62_500);
            for bench in [&mut ours, &mut theirs] {
                bench
                    .run_until(at)
                    .unwrap_or_else(|e| panic!("{e}, seed {seed}, program {program:04x?}"));
            }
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
    agreed(MEGA, "ports", "every pin of every port", 100, compared, 0);
}
