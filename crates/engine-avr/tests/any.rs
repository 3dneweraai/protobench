//! Either chip, by the name a board gives it: the same as the chip itself,
//! with what goes by the chip as the larger one has it.

use protobench_conformance::{Scenario, trace};
use protobench_contracts::{Engine, Hertz, Span, Volt};
use protobench_engine_avr::{AnyAvr, Atmega328p, Atmega2560, Trail};

mod asm;
use asm::*;

fn hertz() -> Hertz {
    Hertz::new(16_000_000).unwrap()
}

fn any(name: &str, program: &[u16]) -> AnyAvr {
    AnyAvr::new(name, program, hertz(), Volt(5.0))
        .unwrap()
        .unwrap()
}

/// Runs it for `cycles`, and gives what it did to its pins.
fn run(chip: &mut dyn Engine, cycles: u64) -> String {
    let scenario = Scenario {
        length: Span::from_ps(cycles * 62_500),
        inputs: Vec::new(),
    };
    format!("{:?}", trace(chip, &scenario, scenario.length).unwrap())
}

/// Turns PB5 over for ever.
fn blinking() -> Vec<u16> {
    words![
        ldi(16, 0x20),
        out(DDRB, 16),
        out(PORTB, 16),
        ldi(17, 0),
        out(PORTB, 17),
        rjmp(-4),
    ]
}

#[test]
fn a_chip_by_its_name_does_what_that_chip_does() {
    let program = blinking();
    let mut small = Atmega328p::new(&program, hertz(), Volt(5.0)).unwrap();
    let mut large = Atmega2560::new(&program, hertz(), Volt(5.0)).unwrap();
    let mut both = AnyAvr::NAMES.map(|name| any(name, &program));
    for (chip, name) in both.iter().zip(AnyAvr::NAMES) {
        assert_eq!(chip.name(), name);
    }
    assert_eq!(run(&mut both[0], 100), run(&mut small, 100));
    assert_eq!(run(&mut both[1], 100), run(&mut large, 100));
    assert_eq!(both[0].cycles(), small.cycles());
    assert_eq!(both[1].cycles(), large.cycles());
    assert_eq!(both[0].time(), small.time());
    assert_eq!(both[1].time(), large.time());
    assert!(AnyAvr::new("atmega32u4", &program, hertz(), Volt(5.0)).is_none());
}

#[test]
fn what_goes_by_the_chip_is_told_by_the_one_it_is() {
    let [small, large] = AnyAvr::NAMES.map(|name| any(name, &blinking()));
    assert_eq!(small.pin('B', 5), Atmega328p::pin('B', 5));
    assert_eq!(large.pin('B', 5), Atmega2560::pin('B', 5));
    assert_eq!(small.pin('L', 3), None);
    assert!(large.pin('L', 3).is_some());
    assert_eq!((small.eeprom().len(), large.eeprom().len()), (1_024, 4_096));
    assert_eq!((small.serials().len(), large.serials().len()), (1, 4));
    let outputs = |chip: &AnyAvr| -> Vec<usize> {
        chip.timers()
            .iter()
            .map(|timer| timer.outputs.len())
            .collect()
    };
    assert_eq!(outputs(&small), [2, 2, 2]);
    assert_eq!(outputs(&large), [2, 3, 2, 3, 3, 3]);
    for chip in [&small, &large] {
        // The RAM ends where it says, and so does the flash.
        assert!(chip.data(chip.data_size() - 1).is_some());
        assert_eq!(chip.data(chip.data_size()), None);
        assert_eq!(chip.flash(chip.flash_size() - 1), 0xff);
        assert_eq!(chip.flash(chip.flash_size()), chip.flash(0));
        assert_eq!(chip.instruction(0), ("ldi r16, 0x20".into(), 2));
    }
    assert_eq!(small.register_name(0x10b), None);
    assert_eq!(large.register_name(0x10b), Some("PORTL"));
}

#[test]
fn either_stops_where_it_is_told_and_marks_what_is_looked_for() {
    for name in AnyAvr::NAMES {
        let mut chip = any(name, &blinking());
        // The second write to PORTB; and an address no flash here has.
        chip.stop_at(&[8, 0x4_0008]);
        assert_eq!(chip.stops().first(), Some(&8), "{name}");
        chip.look_for(Some(Trail::At(vec![4])));
        let mut out = Vec::new();
        let end = protobench_contracts::Time::from_ps(100 * 62_500);
        let error = loop {
            match chip.advance(end, &mut out) {
                Ok(_) => assert!(chip.now() < end, "{name} did not stop"),
                Err(error) => break error,
            }
        };
        assert!(
            matches!(error, protobench_contracts::EngineError::Paused),
            "{name}: {error:?}"
        );
        assert_eq!(chip.program_counter(), 8, "{name}");
        let mark = chip.last_mark().unwrap();
        assert_eq!((mark.address, mark.at.as_ps()), (4, 2 * 62_500), "{name}");
    }
}

#[test]
fn either_starts_in_a_bootloader_of_the_size_it_is_given() {
    for (name, end) in AnyAvr::NAMES.into_iter().zip([0x8000, 0x4_0000]) {
        let chip = any(name, &blinking()).with_bootloader_of(2_048);
        assert_eq!(chip.program_counter(), end - 2_048, "{name}");
    }
}

#[test]
fn either_goes_back_to_where_it_was() {
    for name in AnyAvr::NAMES {
        let mut chip = any(name, &blinking());
        run(&mut chip, 50);
        let mut kept = Vec::new();
        chip.snapshot(&mut kept).unwrap();
        let (cycles, at) = (chip.cycles(), chip.program_counter());
        chip.reset();
        assert_eq!(chip.cycles(), 0, "{name}");
        chip.rewind(&mut &*kept).unwrap();
        assert_eq!((chip.cycles(), chip.program_counter()), (cycles, at));
    }
}
