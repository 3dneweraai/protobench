//! Timers, PWM, interrupts and sleep, each to the cycle the datasheet says.
//!
//! The programs are written here, instruction by instruction, so that every
//! cycle on the way to what a test looks at can be counted by hand: the
//! comments beside them say where each instruction begins and ends.

use protobench_conformance::{Scenario, check};
use protobench_contracts::{Engine, Hertz, Input, PinId, Span, Time, Volt};
use protobench_core::{Bench, NetId};
use protobench_engine_avr::{Atmega328p, PINS, pb, pc, pd};
use protobench_parts::Button;

mod asm;
use asm::*;

fn uno(program: &[u16]) -> Atmega328p {
    Atmega328p::new(program, Hertz::new(16_000_000).unwrap(), Volt(5.0)).unwrap()
}

fn cycles(n: u64) -> Time {
    Time::from_ps(n * 62_500)
}

/// A chip alone on a bench, with a net on every pin.
fn bench(program: &[u16]) -> (Bench, Vec<NetId>) {
    wired(uno(program), None)
}

/// The same, with a button to ground on one of the pins.
fn wired(chip: impl Engine + 'static, button: Option<(PinId, Vec<Time>)>) -> (Bench, Vec<NetId>) {
    let mut bench = Bench::new();
    let chip = bench.add(chip);
    let nets: Vec<_> = (0..PINS)
        .map(|pin| {
            let net = bench.net(format!("pin {pin}"));
            bench.connect(net, chip, PinId(pin)).unwrap();
            net
        })
        .collect();
    if let Some((pin, toggles)) = button {
        let button = bench.add(Button::new(toggles));
        bench
            .connect(nets[usize::from(pin.0)], button, Button::PIN)
            .unwrap();
    }
    (bench, nets)
}

fn is_high(bench: &Bench, nets: &[NetId], pin: PinId) -> bool {
    bench
        .voltage(nets[usize::from(pin.0)])
        .is_some_and(|v| v.0 > 2.5)
}

/// Checks that `pin` changes level at each of these cycles, and at no other
/// up to the last.
fn changes_at(bench: &mut Bench, nets: &[NetId], pin: PinId, at: &[u64]) {
    let mut level = is_high(bench, nets, pin);
    let mut from = bench.now();
    for &cycle in at {
        // Cycle by cycle would take long: twice is enough to tell an edge
        // that came early, and the cycle before it tells one that came late.
        for before in [(cycle - 1).min(cycle / 2), cycle - 1] {
            if cycles(before) > from {
                bench.run_until(cycles(before)).unwrap();
                assert_eq!(is_high(bench, nets, pin), level, "before {cycle}");
            }
        }
        bench.run_until(cycles(cycle)).unwrap();
        level = !level;
        assert_eq!(is_high(bench, nets, pin), level, "at cycle {cycle}");
        from = bench.now();
    }
}

/// Timer 0 on the clock itself, its overflow flipping PB5.
fn overflow(wait: &[u16]) -> Vec<u16> {
    let mut main = words![
        sbi(DDRB, 5),    // 3 to 5
        ldi(16, 1),      // to 6
        sts(TIMSK0, 16), // to 8
        out(SMCR, 16),   // to 9: SLEEP may sleep, and lightly
        out(TCCR0B, 16), // to 10: the timer starts
        SEI,             // to 11
    ];
    main.extend(wait);
    program(&main, TIMER0_OVF, &[sbi(PINB, 5), RETI])
}

#[test]
fn an_overflow_interrupts_at_the_end_of_an_instruction() {
    // The count is 255 at cycle 265 and goes around at 266. `rjmp` is under
    // way from 265 to 267: the interrupt starts there, takes 4 cycles to get
    // to the vector, 3 in its `jmp` and 2 in `sbi`.
    let (mut bench, nets) = bench(&overflow(&[rjmp(-1)]));
    // After `reti`, 4 cycles, one `rjmp` runs before anything else: it is at
    // an even cycle now, and the next overflow, at 522, finds it between two.
    // The third, at 778, waits a cycle again.
    changes_at(&mut bench, &nets, pb(5), &[276, 531, 788]);
}

#[test]
fn asleep_it_wakes_at_the_cycle_of_the_overflow() {
    // Nothing is under way to wait for, so each is 256 cycles after the
    // last: 8 to wake and get to the vector, 3 in `jmp`, 2 in `sbi`.
    let (mut bench, nets) = bench(&overflow(&[SLEEP, rjmp(-2)]));
    changes_at(&mut bench, &nets, pb(5), &[279, 535, 791, 1_047]);
    // And for a long time after: 10 000 more of them.
    bench.run_until(cycles(1_047 + 256 * 10_000)).unwrap();
    assert!(!is_high(&bench, &nets, pb(5)));
    bench.run_until(cycles(1_047 + 256 * 10_001)).unwrap();
    assert!(is_high(&bench, &nets, pb(5)));
}

#[test]
fn the_instruction_after_sei_runs_before_an_interrupt() {
    let main = words![
        ldi(16, 0xff),   // 3 to 4
        out(DDRB, 16),   // to 5
        ldi(16, 1),      // to 6
        sts(TIMSK0, 16), // to 8
        out(TCCR0B, 16), // to 9: the timer starts
        ldi(17, 100),    // to 10
        dec(17),         // 3 cycles a turn, 2 in the last: to 309,
        brne(-2),        // long after the overflow at 265
        SEI,             // to 310
        sbi(PORTB, 0),   // to 312, and only then the interrupt
        sbi(PORTB, 2),   // after it: 321, 4 of `reti`, and these 2
        rjmp(-1),
    ];
    let handler = [sbi(PORTB, 1), RETI]; // 312, 4 on the way, 3 of `jmp`, 2
    let (mut bench, nets) = bench(&program(&main, TIMER0_OVF, &handler));
    for (pin, cycle) in [(0, 312), (1, 321), (2, 327)] {
        bench.run_until(cycles(cycle - 1)).unwrap();
        assert!(!is_high(&bench, &nets, pb(pin)), "PB{pin} before {cycle}");
        bench.run_until(cycles(cycle)).unwrap();
        assert!(is_high(&bench, &nets, pb(pin)), "PB{pin} at {cycle}");
    }
}

#[test]
fn the_count_is_read_in_the_last_cycle_of_an_instruction() {
    let main = words![
        ldi(16, 0xff),   // 3 to 4
        out(DDRD, 16),   // to 5
        ldi(16, 1),      // to 6
        out(TCCR0B, 16), // to 7: the timer starts, and is 1 a cycle later
        NOP,             // to 8
        inp(17, TCNT0),  // 8 to 9: it is 1
        out(PORTD, 17),  // to 10
        lds(17, 0x46),   // 10 to 12, and reads from 11: it is 4
        out(PORTD, 17),  // to 13
        rjmp(-1),
    ];
    let (mut bench, nets) = bench(&program(&main, TIMER0_OVF, &[RETI]));
    let shown = |bench: &Bench| -> u8 {
        (0..8)
            .map(|n| u8::from(is_high(bench, &nets, pd(n))) << n)
            .sum()
    };
    bench.run_until(cycles(10)).unwrap();
    assert_eq!(shown(&bench), 1);
    bench.run_until(cycles(13)).unwrap();
    assert_eq!(shown(&bench), 4);
}

#[test]
fn fast_pwm_comes_out_on_the_pin() {
    let main = words![
        sbi(DDRD, 6),    // 3 to 5
        ldi(16, 63),     // to 6
        out(OCR0A, 16),  // to 7
        ldi(16, 0x83),   // to 8: fast PWM, OC0A low at a match
        out(TCCR0A, 16), // to 9
        ldi(16, 1),      // to 10
        out(TCCR0B, 16), // to 11: the timer starts
        rjmp(-1),
    ];
    let (mut bench, nets) = bench(&program(&main, TIMER0_OVF, &[RETI]));
    // Up when the count goes around, 256 cycles after 11, and down 64 cycles
    // later: (63 + 1) / 256 of the time, as the datasheet has it.
    changes_at(&mut bench, &nets, pd(6), &[267, 331, 523, 587, 779, 843]);
}

#[test]
fn phase_correct_pwm_comes_out_on_the_pin() {
    let main = words![
        sbi(DDRD, 3),    // 3 to 5
        ldi(16, 100),    // to 6
        sts(OCR2B, 16),  // to 8
        ldi(16, 0x21),   // to 9: phase correct, OC2B low on the way up
        sts(TCCR2A, 16), // to 11
        ldi(16, 1),      // to 12
        sts(TCCR2B, 16), // to 14: the timer starts
        rjmp(-1),
    ];
    let (mut bench, nets) = bench(&program(&main, TIMER0_OVF, &[RETI]));
    // Up to 255 by cycle 269 and down again: it passes 100 at 424, and the
    // pin goes up a cycle later. Down to 0 and up to 100 takes 200 cycles,
    // 100 / 255 of the 510 of a whole turn.
    changes_at(&mut bench, &nets, pd(3), &[425, 625, 935, 1_135]);
}

/// In mode 9 a compare value counts from when the count is next at zero. One
/// that is the top itself, and was still zero, is under the count from the
/// first clock on: it is at zero again after going around.
#[test]
fn a_top_written_after_the_timer_started_counts_from_when_it_is_back_at_zero() {
    let main = words![
        sbi(DDRB, 2),    // 3 to 5
        ldi(16, 0x21),   // to 6: OC1B low on the way up, and mode 9
        sts(TCCR1A, 16), // to 8
        ldi(16, 0x11),   // to 9
        sts(TCCR1B, 16), // to 11: the timer starts
        ldi(16, 3),      // the top is 1000
        sts(OCR1AH, 16),
        ldi(16, 0xe8),
        sts(OCR1AL, 16),
        ldi(16, 0), // and OC1B is high for 250 of them
        sts(OCR1AH + 2, 16),
        ldi(16, 250),
        sts(OCR1AL + 2, 16),
        rjmp(-1),
    ];
    let (mut bench, nets) = bench(&program(&main, TIMER0_OVF, &[RETI]));
    // At zero again 65 536 cycles after 11. Then as any phase correct wave:
    // up to 1000, and down past 250 with the pin going up a cycle later.
    let up = 11 + 65_536 + 1_000 + 750 + 1;
    let changes = [up, up + 500, up + 2_000, up + 2_500];
    changes_at(&mut bench, &nets, pb(2), &changes);
}

#[test]
fn a_pin_the_program_holds_as_input_is_left_alone_by_its_timer() {
    // The same, without making PD3 an output.
    let main = words![
        ldi(16, 100),
        sts(OCR2B, 16),
        ldi(16, 0x21),
        sts(TCCR2A, 16),
        ldi(16, 1),
        sts(TCCR2B, 16),
        rjmp(-1),
    ];
    let (mut bench, nets) = bench(&program(&main, TIMER0_OVF, &[RETI]));
    bench.run_until(cycles(2_000)).unwrap();
    assert_eq!(bench.voltage(nets[usize::from(pd(3).0)]), None);
}

#[test]
fn a_compare_match_interrupts_every_thousand_cycles() {
    let main = words![
        ldi(16, 0xff),   // 3 to 4
        out(DDRD, 16),   // to 5
        ldi(16, 0x03),   // to 6
        sts(OCR1AH, 16), // to 8: the high byte waits
        ldi(16, 0xe7),   // to 9
        sts(OCR1AL, 16), // to 11: 999, both bytes at once
        ldi(16, 2),      // to 12
        sts(TIMSK1, 16), // to 14
        ldi(16, 0x09),   // to 15: back to zero at OCR1A
        sts(TCCR1B, 16), // to 17: the timer starts
        SEI,             // to 18
        rjmp(-1),
    ];
    // 4 cycles on the way, 3 of `jmp`, 1 of `inc` and 1 of `out`.
    let handler = [inc(17), out(PORTD, 17), RETI];
    let (mut bench, nets) = bench(&program(&main, TIMER1_COMPA, &handler));
    // The count is 999 at 1016 and zero at 1017, in the middle of an `rjmp`
    // that ends at 1018. The second finds the program at an odd cycle.
    changes_at(&mut bench, &nets, pd(0), &[1_027, 2_026, 3_027]);
    assert!(is_high(&bench, &nets, pd(1)));
}

/// PB5 flips in the handler of `vector`; PD2 has its pull-up and a button.
fn pressed(setup: &[u16], vector: usize) -> (Bench, Vec<NetId>) {
    let mut main = words![
        sbi(DDRB, 5),  // 3 to 5
        sbi(PORTD, 2), // to 7
    ];
    main.extend(setup); // 5 cycles: to 12
    main.extend([SEI, rjmp(-1)]); // to 13, then two by two
    let chip = uno(&program(&main, vector, &[sbi(PINB, 5), RETI]));
    // Down at cycle 1600 and up at 3200.
    let toggles = vec![cycles(1_600), cycles(3_200)];
    wired(chip, Some((pd(2), toggles)))
}

#[test]
fn a_falling_edge_on_int0_interrupts() {
    let setup = words![ldi(16, 2), sts(EICRA, 16), ldi(16, 1), out(EIMSK, 16)];
    let (mut bench, nets) = pressed(&setup, INT0);
    // The `rjmp` under way ends at 1601; 4 on the way, 3 of `jmp`, 2 of `sbi`.
    changes_at(&mut bench, &nets, pb(5), &[1_610]);
    // Letting go is a rising edge, which it was not asked for.
    bench.run_until(cycles(5_000)).unwrap();
    assert!(is_high(&bench, &nets, pb(5)));
}

#[test]
fn a_low_level_on_int0_interrupts_for_as_long_as_it_lasts() {
    // EICRA is zero from the start: the level, not an edge. Each time around
    // is 4 on the way, 3 of `jmp`, 2 of `sbi`, 4 of `reti` and the one
    // instruction that always runs after it, the 2 of `rjmp`.
    let setup = words![NOP, NOP, NOP, ldi(16, 1), out(EIMSK, 16)];
    let (mut bench, nets) = pressed(&setup, INT0);
    changes_at(&mut bench, &nets, pb(5), &[1_610, 1_625, 1_640, 1_655]);
    bench.run_until(cycles(3_210)).unwrap();
    let level = is_high(&bench, &nets, pb(5));
    bench.run_until(cycles(5_000)).unwrap();
    assert_eq!(is_high(&bench, &nets, pb(5)), level);
}

#[test]
fn a_pin_that_changes_interrupts_both_ways() {
    let setup = words![ldi(16, 4), sts(PCMSK2, 16), sts(PCICR, 16)];
    let (mut bench, nets) = pressed(&setup, PCINT2);
    // The flag goes up three cycles later. At 1 603 the program is between two
    // instructions, and does not wait; at 3 203 an `rjmp` is under way.
    changes_at(&mut bench, &nets, pb(5), &[1_612, 3_213]);
}

#[test]
fn the_converter_interrupts_when_it_is_done() {
    let main = words![
        sbi(DDRB, 5),    // 3 to 5
        ldi(16, 0x40),   // to 6: against the supply, pin A0
        sts(ADMUX, 16),  // to 8
        ldi(16, 1),      // to 9
        out(SMCR, 16),   // to 10
        SEI,             // to 11
        ldi(16, 0xc9),   // to 12: on, start, interrupt, the clock over 2
        sts(ADCSRA, 16), // to 14
        SLEEP,           // to 15
        rjmp(-2),
    ];
    let (mut bench, nets) = bench(&program(&main, ADC, &[sbi(PINB, 5), RETI]));
    // The first conversion takes 25 of its clocks, from cycle 12 to 62. Then
    // 8 to wake and get to the vector, 3 in `jmp`, 2 in `sbi`.
    changes_at(&mut bench, &nets, pb(5), &[75]);
    // Being served took the request back: it asks once.
    bench.run_until(cycles(10_000)).unwrap();
    assert!(is_high(&bench, &nets, pb(5)));
}

#[test]
fn timer_1_catches_its_count_when_its_pin_falls() {
    let main = words![
        ldi(16, 0xff),   // 3 to 4
        out(DDRD, 16),   // to 5
        out(DDRC, 16),   // to 6
        sbi(PORTB, 0),   // to 8: the pull-up of the pin it catches on
        ldi(16, 1),      // to 9
        sts(TCCR1B, 16), // to 11: the timer starts, catching falling edges
        sbis(TIFR1, 5),  // until it has caught one
        rjmp(-2),
        lds(17, ICR1L), // the low byte takes the high one along
        lds(18, ICR1H),
        out(PORTD, 17),
        out(PORTC, 18),
        rjmp(-1),
    ];
    let chip = uno(&program(&main, TIMER0_OVF, &[RETI]));
    let (mut bench, nets) = wired(chip, Some((pb(0), vec![cycles(20_000)])));
    bench.run_until(cycles(20_100)).unwrap();
    let low: u16 = (0..8)
        .map(|n| u16::from(is_high(&bench, &nets, pd(n))) << n)
        .sum();
    let high: u16 = (0..7)
        .map(|n| u16::from(is_high(&bench, &nets, pc(n))) << n)
        .sum();
    // Started at cycle 11, it was 19 989 at cycle 20 000.
    assert_eq!(high << 8 | low, 19_989);
}

#[test]
fn what_is_not_simulated_stops_the_run() {
    // A write says the register it was to, and SLEEP is no write.
    for (register, value, what) in [
        (
            TCCR0B,
            0x09,
            "timer 0 in mode 4, which the chip has not, written to TCCR0B at 0x45, by the \
             instruction at 0x006a",
        ),
        (
            TCCR0B,
            0x0e,
            "timer 0 in mode 4, which the chip has not, written to TCCR0B at 0x45, by the \
             instruction at 0x006a",
        ),
        (
            SMCR,
            0x09,
            "a sleep the chip has not (SM 4 or 5), by the instruction at 0x006c",
        ),
    ] {
        let main = words![ldi(16, value), out(register, 16), SLEEP, rjmp(-1)];
        let (mut bench, _) = bench(&program(&main, TIMER0_OVF, &[RETI]));
        let error = bench.run_until(cycles(100)).unwrap_err().to_string();
        assert_eq!(error, format!("atmega328p: not simulated: {what}"));
    }
}

#[test]
fn asleep_with_nothing_to_wake_it_the_chip_has_no_next_event() {
    let main = words![ldi(16, 1), out(SMCR, 16), SLEEP, rjmp(-1)];
    let mut chip = uno(&program(&main, TIMER0_OVF, &[RETI]));
    let mut out = Vec::new();
    chip.advance(cycles(100), &mut out).unwrap();
    assert_eq!(chip.next_event(), None);
    // An edge it was not told to listen to leaves it asleep.
    let input = Input::Pin {
        pin: pd(2),
        voltage: Some(Volt(5.0)),
    };
    chip.apply(cycles(200), input).unwrap();
    assert_eq!(chip.next_event(), None);
}

#[test]
fn the_avr_conforms_with_timers_and_interrupts() {
    // PWM on two timers, an overflow that flips a pin, sleep, and a button on
    // INT0 that flips another: however the run is cut, it is the same run.
    let main = words![
        ldi(16, 0xff),
        out(DDRB, 16),
        ldi(16, 0x68), // PD6, PD5 and PD3 out; PD2 in, with its pull-up
        out(DDRD, 16),
        sbi(PORTD, 2),
        ldi(16, 77),
        out(OCR0A, 16),
        ldi(16, 0x83),
        out(TCCR0A, 16),
        ldi(16, 2), // timer 0 on the clock over 8
        out(TCCR0B, 16),
        ldi(16, 30),
        sts(OCR2B, 16),
        ldi(16, 0x21),
        sts(TCCR2A, 16),
        ldi(16, 1),
        sts(TCCR2B, 16),
        sts(TIMSK0, 16),
        out(SMCR, 16),
        ldi(16, 2),
        sts(EICRA, 16),
        ldi(16, 1),
        out(EIMSK, 16),
        SEI,
        SLEEP,
        rjmp(-2),
    ];
    let mut words = program(&main, TIMER0_OVF, &[sbi(PINB, 5), RETI]);
    // INT0 flips PB4, from after the other handler.
    let other = u16::try_from(words.len()).unwrap();
    words[2 * INT0..2 * INT0 + 2].copy_from_slice(&[0x940c, other]);
    words.extend([sbi(PINB, 4), RETI]);

    let press = |us, volts| {
        let input = Input::Pin {
            pin: pd(2),
            voltage: Some(Volt(volts)),
        };
        (Time::ZERO + Span::from_us(us), input)
    };
    let scenario = Scenario {
        length: Span::from_us(900),
        inputs: vec![
            press(1, 5.0),
            press(150, 0.0),
            press(333, 5.0),
            press(700, 0.0),
        ],
    };
    check(|| Box::new(uno(&words)), &scenario).unwrap();
}
