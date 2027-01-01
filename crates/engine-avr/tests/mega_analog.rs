//! The converter and the comparator of an `ATmega2560`, by hand from the
//! datasheet: sixteen inputs, picked by a bit that is in another register,
//! and two references of its own.
//!
//! The time a conversion takes and what starts one are in the tests of the
//! `ATmega328P`, and are the same.

use protobench_contracts::{Engine, Input, PinId, Time};

mod asm;
use asm::mega::*;
use asm::*;

/// `MUX5`, in `ADCSRB`.
const MUX5: u16 = 1 << 3;

/// The pin of an input of the converter, as the board numbers them.
fn input(n: u16) -> PinId {
    pin(if n < 8 { 'F' } else { 'K' }, n % 8)
}

/// Turned on with `ADMUX` and `ADCSRB` as they are given, one conversion.
fn convert(admux: u16, adcsrb: u16) -> Vec<u16> {
    words![
        set(ADCSRB, adcsrb),
        set(ADMUX, admux),
        set(ADCSRA, 0xc1),
        rjmp(-1)
    ]
}

/// The number a conversion makes of the voltages on the pins.
fn number(admux: u16, adcsrb: u16, inputs: Vec<(Time, Input)>) -> u16 {
    let mut chip = mega(&image(&convert(admux, adcsrb), &[]));
    follow(&mut chip, inputs, 200);
    assert_eq!(chip.data(ADCSRA).unwrap() & 0x50, 0x10, "not over");
    let look = chip.converter();
    let [low, high] = [ADCL, ADCH].map(|at| chip.data(at).unwrap());
    let number = u16::from_le_bytes([low, high]);
    assert_eq!(look.value, number);
    number
}

#[test]
fn each_of_sixteen_inputs_is_the_voltage_of_its_own_pin() {
    let volts_on = |n: u16| 0.3 * f64::from(n) + 0.1;
    for n in 0..16 {
        let inputs = (0..16).map(|n| volts(0, input(n), volts_on(n))).collect();
        let found = number(0x40 | (n % 8), n / 8 * MUX5, inputs);
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let expected = (volts_on(n) / 5.0 * 1_024.0) as u16;
        assert_eq!(found, expected, "input {n}");
    }
}

#[test]
fn it_measures_against_the_supply_and_two_voltages_of_its_own() {
    let on = |volts_on| vec![volts(0, input(3), volts_on)];
    // 0.55 V against 5 V, 1.1 V and 2.56 V.
    assert_eq!(number(0x43, 0, on(0.55)), 112);
    assert_eq!(number(0x83, 0, on(0.55)), 512);
    assert_eq!(number(0xc3, 0, on(0.55)), 220);
    // Nothing on AREF: all that is above ground is the most.
    assert_eq!(number(0x03, 0, on(0.55)), 1_023);
    // The 1.1 V and the ground, against 5 V and 2.56 V.
    assert_eq!(number(0x5e, 0, Vec::new()), 225);
    assert_eq!(number(0xde, 0, Vec::new()), 440);
    assert_eq!(number(0x5f, 0, on(5.0)), 0);
}

#[test]
fn a_debugger_is_told_the_input_by_the_number_on_the_board() {
    for (admux, adcsrb, told) in [(0x42, 0, 2), (0x42, MUX5, 10), (0x5e, 0, 30)] {
        let mut chip = mega(&image(&convert(admux, adcsrb), &[]));
        follow(&mut chip, Vec::new(), 200);
        assert_eq!(chip.converter().input, told);
        assert_eq!(chip.converter().reference, 1);
    }
}

#[test]
fn the_pin_it_measured_is_told_from_the_others() {
    let mut chip = mega(&image(&convert(0x42, MUX5), &[]));
    follow(&mut chip, Vec::new(), 200);
    for n in 0..16 {
        assert_eq!(chip.pin_use(input(n)).is_measured, n == 10, "input {n}");
    }
}

#[test]
fn the_end_of_a_conversion_has_a_vector_of_its_own() {
    let main = words![
        sbi(DDRB, 0),
        SEI,
        set(ADMUX, 0x40),
        set(ADCSRA, 0xc9),
        rjmp(-1),
    ];
    let handler = [sbi(PINB, 0), RETI];
    let trace = run(&image(&main, &[(29, &handler)]), Vec::new(), 300);
    assert_eq!(flips(&trace, pin('B', 0)).len(), 1);
}

#[test]
fn what_it_does_not_measure_stops_the_run() {
    for (admux, adcsrb, what) in [
        (0x49, 0, "the difference of two inputs"),
        (0x50, 0, "the difference of two inputs"),
        (0x5d, MUX5, "the difference of two inputs"),
        (0x5e, MUX5, "an input the chip has not"),
    ] {
        let mut chip = mega(&image(&convert(admux, adcsrb), &[]));
        let error = chip.advance(Time::from_ps(200 * 62_500), &mut Vec::new());
        let error = error.unwrap_err().to_string();
        assert!(error.contains(what), "{error}");
        assert!(error.contains("ADCSRA"), "{error}");
    }
}

/// The cycles PB0 turns over in, with the comparator asking at each change of
/// its output, and any voltage of a converter that is off in the place of
/// `AIN1`.
fn compared(lent: Option<u16>, inputs: Vec<(Time, Input)>) -> usize {
    let lend = lent.map_or(Vec::new(), |n| {
        words![set(ADMUX, n % 8), set(ADCSRB, 0x40 | (n / 8 * MUX5))]
    });
    let main = words![
        sbi(DDRB, 0),
        lend,
        vec![NOP; 8],
        set(0x50, 0x18),
        SEI,
        rjmp(-1)
    ];
    let handler = [sbi(PINB, 0), RETI];
    let trace = run(&image(&main, &[(28, &handler)]), inputs, 1_000);
    flips(&trace, pin('B', 0)).len()
}

#[test]
fn the_comparator_compares_its_two_pins_or_one_of_the_sixteen() {
    let (ain0, ain1) = (pin('E', 2), pin('E', 3));
    let moves = |low: PinId, high: PinId| {
        vec![
            volts(0, low, 1.0),
            volts(0, high, 2.0),
            volts(300, high, 0.5),
            volts(600, high, 3.0),
        ]
    };
    assert_eq!(compared(None, moves(ain0, ain1)), 2);
    assert_eq!(compared(None, moves(ain1, ain0)), 2);
    for n in [0, 5, 8, 15] {
        assert_eq!(compared(Some(n), moves(ain0, input(n))), 2, "input {n}");
        // And its own pin no longer matters.
        assert_eq!(compared(Some(n), moves(ain0, ain1)), 0, "input {n}");
    }
}
