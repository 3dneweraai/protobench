use protobench_contracts::{Hertz, Span, Time, Volt};
use protobench_core::Moment;
use protobench_engine_avr::{Mark, Trail, parse_hex};

use super::super::tests::{all, hand};
use super::{Found, Look, Sought, last_change};
use crate::{Built, Project, Terminal, build};

const MS: Span = Span::from_ms(1);

/// Counts at 0x100 and turns pin 13 over, and waits, for ever:
/// 0 sbi DDRB,5; 2 inc r17; 4 sts 0x100,r17; 8 sbi PINB,5; 10 ldi r18,0;
/// 12 dec r18; 14 brne .-4; 16 rjmp to 2.
const COUNTS: [u16; 9] = [
    0x9a25, 0x9513, 0x9310, 0x0100, 0x9a1d, 0xe020, 0x952a, 0xf7f1, 0xcff8,
];
/// The cycles of a turn of it, and where its instructions begin in the first.
const TURN: u64 = 1 + 2 + 2 + 1 + (256 * 3 - 1) + 2;
const INC: u64 = 2;
const STS: u64 = 3;
const SBI: u64 = 5;
const LDI: u64 = 7;

fn time(cycle: u64) -> Time {
    protobench_contracts::Clock::new(Hertz::new(16_000_000).unwrap()).time_of(cycle)
}

fn ran(program: &[u16], ms: u32) -> Built {
    let (_, project, _) = all::EXAMPLES[0];
    let mut built = build(&Project::read(project).unwrap(), program).unwrap();
    built.remember(16 << 20);
    for _ in 0..ms {
        built.run_until(built.bench.now() + MS).unwrap();
        built.did();
    }
    built
}

fn state(built: &Built) -> Vec<u8> {
    let mut state = Vec::new();
    built.snapshot(&mut state).unwrap();
    state
}

fn writes(from: u16) -> Sought {
    Sought::Chip(Trail::Write { from, count: 1 })
}

fn mark(found: Option<Found>) -> Mark<u32> {
    match found {
        Some(Found::Chip(mark)) => mark,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_last_write_to_a_variable_is_gone_back_to_and_the_one_before_it() {
    let mut built = ran(&COUNTS, 330);
    let (end, last) = (built.bench.now(), state(&built));
    // The last that was over by then, which takes two cycles.
    let turn = (330 * 16_000 - STS - 2) / TURN;
    let byte = |n: u64| n.to_le_bytes()[0];
    for back in 0..5 {
        let n = turn - back;
        let found = mark(built.find_back(writes(0x100)).unwrap());
        assert_eq!(found.at, time(STS + TURN * n));
        assert_eq!(found.address, 4);
        assert_eq!(
            (found.before, found.after),
            (vec![byte(n)], vec![byte(n + 1)])
        );
        // The bench is there, with the old value in it still.
        let chip = built.avr().unwrap();
        assert_eq!(built.bench.now(), found.at);
        assert_eq!(
            (chip.program_counter(), chip.data(0x100)),
            (4, Some(byte(n)))
        );
    }
    // What was after it is there.
    built.seek(end).unwrap();
    assert!(state(&built) == last);

    // A write that leaves what there was, and a register of the processor.
    let found = mark(built.find_back(writes(0x23)).unwrap());
    assert_eq!((found.at, found.address), (time(SBI + TURN * turn), 8));
    let found = mark(built.find_back(writes(17)).unwrap());
    assert_eq!((found.at, found.address), (time(INC + TURN * turn), 2));
}

#[test]
fn an_instruction_is_stepped_back_as_it_is_stepped_on() {
    let mut built = ran(&COUNTS, 130);
    built.find_back(writes(0x100)).unwrap();
    let step = Sought::Chip(Trail::Step);
    let mut way = Vec::new();
    for _ in 0..12 {
        let found = mark(built.find_back(step.clone()).unwrap());
        assert_eq!(built.bench.now(), found.at);
        assert_eq!(built.avr().unwrap().program_counter(), found.address);
        way.push((found.address, built.avr().unwrap().cycles()));
    }
    // The one before the write; and before that, the wait.
    assert_eq!(way[0].0, 2);
    assert_eq!(way[1].0, 16);
    assert_eq!([way[2].0, way[3].0, way[4].0], [14, 12, 14]);
    // And on again, by the same way.
    for (address, cycles) in way.iter().rev().skip(1) {
        built.step(MS).unwrap();
        let chip = built.avr().unwrap();
        assert_eq!((chip.program_counter(), chip.cycles()), (*address, *cycles));
    }
}

#[test]
fn a_port_that_is_turned_over_by_its_pins_is_written_to() {
    let mut built = ran(&COUNTS, 130);
    let n = (130 * 16_000 - LDI) / TURN;
    let (high, low) = (vec![0x20], vec![0]);
    for back in 0..2 {
        let found = mark(built.find_back(writes(0x25)).unwrap());
        assert_eq!(
            (found.at, found.address),
            (time(SBI + TURN * (n - back)), 8)
        );
        let is_high = (n - back).is_multiple_of(2);
        let (before, after) = if is_high {
            (&low, &high)
        } else {
            (&high, &low)
        };
        assert_eq!((&found.before, &found.after), (before, after));
    }
}

#[test]
fn a_write_of_what_was_there_already_is_no_change() {
    // sbi DDRB,5, and then over and over: sbi DDRB,5; rjmp to 1.
    let mut built = ran(&[0x9a25, 0x9a25, 0xcffe], 3);
    let end = built.bench.now();
    let of = |trail: fn(u16, u16) -> Trail<u32>| Sought::Chip(trail(0x24, 1));
    let write = of(|from, count| Trail::Write { from, count });
    let last = mark(built.find_back(write).unwrap());
    assert_eq!((last.address, last.before), (2, last.after));
    built.seek(end).unwrap();
    let change = of(|from, count| Trail::Change { from, count });
    let only = mark(built.find_back(change).unwrap());
    assert_eq!((only.at, only.address), (Time::ZERO, 0));
    assert_eq!((only.before, only.after), (vec![0], vec![0x20]));
}

#[test]
fn a_pin_that_changed_is_gone_back_to_as_it_changed() {
    let mut built = ran(&COUNTS, 130);
    let pin = Sought::Pins(vec![Terminal::Digital(13)]);
    let turn = (130 * 16_000 - LDI) / TURN;
    for back in 0..3 {
        let n = turn - back;
        // The instruction moves it as it ends. The first makes it high.
        let is_high = n.is_multiple_of(2);
        let wants = Found::Pin {
            pin: Terminal::Digital(13),
            at: time(LDI + TURN * n),
            before: Some(!is_high),
            after: Some(is_high),
        };
        assert_eq!(built.find_back(pin.clone()).unwrap(), Some(wants));
        assert_eq!(built.bench.now(), time(LDI + TURN * n));
        let volts = built
            .bench
            .voltage(built.net(Terminal::Digital(13)).unwrap());
        assert_eq!(volts.unwrap().0 > 2.5, is_high);
    }
}

#[test]
fn what_was_only_once_is_found_and_what_never_was_is_not() {
    let mut built = ran(&COUNTS, 420);
    let end = built.bench.now();
    assert_eq!(built.find_back(writes(0x200)).unwrap(), None);
    assert_eq!(built.bench.now(), end);
    let nothing_there = Sought::Pins(vec![Terminal::Digital(7)]);
    assert_eq!(built.find_back(nothing_there).unwrap(), None);
    assert_eq!(built.bench.now(), end);

    // Piece by piece, and the pieces are not long.
    let mut search = built.search(Sought::Chip(Trail::At(vec![0])));
    let mut before = end;
    let found = loop {
        match built.look(&mut search).unwrap() {
            Look::Further(at) => {
                assert!(at < before && before - at <= Span::from_ms(101));
                before = at;
            }
            Look::Found(found) => break found,
            Look::Nowhere => panic!("it was the first of all"),
        }
    };
    assert_eq!(found.at(), Time::ZERO);
    assert_eq!(built.bench.now(), Time::ZERO);
    // Before that there was nothing.
    let first = Sought::Chip(Trail::Step);
    assert_eq!(built.find_back(first).unwrap(), None);

    // One that is given up leaves the bench where it was.
    built.seek(end).unwrap();
    let last = state(&built);
    let mut search = built.search(writes(0x200));
    built.look(&mut search).unwrap();
    built.seek(search.from()).unwrap();
    assert!(state(&built) == last);
    // One that remembers nothing finds nothing.
    let (_, project, _) = all::EXAMPLES[0];
    let mut other = build(&Project::read(project).unwrap(), &COUNTS).unwrap();
    other.run_until(Time::ZERO + MS).unwrap();
    assert_eq!(other.find_back(writes(0x100)).unwrap(), None);
}

#[test]
fn looking_changes_nothing_of_what_any_example_does() {
    for (name, project, hex) in all::EXAMPLES {
        let (project, program) = (Project::read(project).unwrap(), parse_hex(hex).unwrap());
        let [mut plain, mut looked] = [(); 2].map(|()| build(&project, &program).unwrap());
        looked.look_for(Some(Trail::Write {
            from: 0x100,
            count: 0x800,
        }));
        for n in 0..80 {
            for built in [&mut plain, &mut looked] {
                hand::does(n, &project, built).unwrap();
                built.run_until(built.bench.now() + MS).unwrap();
            }
        }
        let seen = |built: &Built| {
            let chip = built.avr().unwrap();
            let data: Vec<_> = (0..0x900).map(|at| chip.data(at)).collect();
            (
                chip.cycles(),
                chip.program_counter(),
                built.bench.events(),
                data,
            )
        };
        assert!(seen(&plain) == seen(&looked), "{name}");
        assert!(plain.did() == looked.did(), "{name}");
        assert_eq!(plain.serial.take(), looked.serial.take(), "{name}");
    }
}

#[test]
fn a_voltage_that_slides_changes_where_it_is_read_as_another() {
    let at = |ms| Time::ZERO + Span::from_ms(ms);
    let moment = |ms, before, after| Moment {
        at: at(ms),
        before: Some(Volt(before)),
        after: Some(Volt(after)),
    };
    let fills = [0.0, 1.0, 2.0, 2.9, 3.4, 4.8, 2.0, 1.6, 1.2, 0.1];
    let fills: Vec<_> = (0..).zip(fills).map(|(n, v)| moment(n, v, v)).collect();
    let change = |at, after| {
        Some(Found::Pin {
            pin: Terminal::Digital(13),
            at,
            before: Some(!after),
            after: Some(after),
        })
    };
    assert_eq!(last_change(Terminal::Digital(13), &fills, at(4)), None);
    assert_eq!(
        last_change(Terminal::Digital(13), &fills, at(5)),
        change(at(4), true)
    );
    assert_eq!(
        last_change(Terminal::Digital(13), &fills, at(8)),
        change(at(4), true)
    );
    assert_eq!(
        last_change(Terminal::Digital(13), &fills, at(20)),
        change(at(8), false)
    );
    // Let go of, it is neither.
    let let_go = Moment {
        at: at(3),
        before: Some(Volt(5.0)),
        after: None,
    };
    let found = last_change(Terminal::Digital(13), &[let_go], at(9));
    let wants = Found::Pin {
        pin: Terminal::Digital(13),
        at: at(3),
        before: Some(true),
        after: None,
    };
    assert_eq!(found, Some(wants));
}
