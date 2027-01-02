//! The EEPROM, the watchdog, the converter that starts by itself, the sleeps
//! deeper than idle, the comparator, a timer counting its pin and BREAK, each
//! to the cycle the datasheet says.
//!
//! The programs are written here, instruction by instruction, with the cycle
//! each one ends at beside it, as in the tests of the timers. The chip is
//! alone: what it does to its pins is read from what it tells, and nothing
//! reaches its pins but what a test puts there.

use protobench_conformance::{Scenario, Trace, check, trace};
use protobench_contracts::{Drive, Engine, Hertz, Input, Output, PinId, Span, Time, Volt};
use protobench_engine_avr::{ADC6, ADC7, Atmega328p, PINS, PinUse, pb, pc, pd};

mod asm;
use asm::serial::line;
use asm::*;

fn uno(program: &[u16]) -> Atmega328p {
    Atmega328p::new(program, Hertz::new(16_000_000).unwrap(), Volt(5.0)).unwrap()
}

fn cycle(n: u64) -> Time {
    Time::from_ps(n * 62_500)
}

fn scenario(inputs: Vec<(Time, Input)>, cycles: u64) -> Scenario {
    Scenario {
        length: Span::from_ps(cycles * 62_500),
        inputs,
    }
}

/// What a chip does to its pins in `cycles`, with `inputs` on the way.
fn follow(chip: &mut Atmega328p, inputs: Vec<(Time, Input)>, cycles: u64) -> Trace {
    let scenario = scenario(inputs, cycles);
    trace(chip, &scenario, scenario.length).unwrap()
}

fn run(program: &[u16], inputs: Vec<(Time, Input)>, cycles: u64) -> Trace {
    follow(&mut uno(program), inputs, cycles)
}

/// What stops a run of `program`, as the chip tells it.
fn stopped(program: &[u16], cycles: u64) -> String {
    let scenario = scenario(Vec::new(), cycles);
    let error = trace(&mut uno(program), &scenario, scenario.length).unwrap_err();
    error.detail
}

/// A voltage put on `pin` at the cycle `at`.
fn volts(at: u64, pin: PinId, volts: f64) -> (Time, Input) {
    let voltage = Some(Volt(volts));
    (cycle(at), Input::Pin { pin, voltage })
}

/// The cycles at which the chip moves `pin`, as an output, to another level.
fn flips(trace: &Trace, pin: PinId) -> Vec<u64> {
    let mut last = None;
    let mut flips = Vec::new();
    for (at, level) in line(trace, pin) {
        if level.is_some() && last.is_some() && level != last {
            flips.push(at);
        }
        last = level.or(last);
    }
    flips
}

/// The number on port D each time it changes, with the cycle: a pin it does
/// not hold counts as low.
fn shown(trace: &Trace) -> Vec<(u64, u8)> {
    shown_on(trace, pd(0))
}

/// The same on the eight pins that start at `first`.
fn shown_on(trace: &Trace, first: PinId) -> Vec<(u64, u8)> {
    let mut levels = [false; 8];
    let mut shown: Vec<(u64, u8)> = Vec::new();
    let mut events: Vec<(u64, usize, bool)> = Vec::new();
    for (n, level) in levels.iter().enumerate() {
        let pin = PinId(first.0 + u16::try_from(n).unwrap());
        let changes = line(trace, pin).into_iter();
        events.extend(changes.map(|(at, held)| (at, n, held.unwrap_or(*level))));
    }
    events.sort_unstable();
    let mut number = 0;
    for (at, n, level) in events {
        levels[n] = level;
        let now = (0..8).map(|n| u8::from(levels[n]) << n).sum();
        if now == number {
            continue;
        }
        number = now;
        match shown.last_mut() {
            Some(last) if last.0 == at => last.1 = now,
            _ => shown.push((at, now)),
        }
    }
    shown
}

/// Port D as an output, to show a number on.
fn showing() -> Vec<u16> {
    vec![ldi(16, 0xff), out(DDRD, 16)] // 3 to 5
}

#[test]
fn a_byte_written_to_the_eeprom_takes_3400_microseconds_and_reads_back() {
    let main = words![
        showing(),
        sbi(DDRB, 5),   // to 7
        ldi(16, 0x12),  // to 8
        out(EEARL, 16), // to 9
        ldi(16, 0xa5),  // to 10
        out(EEDR, 16),  // to 11
        sbi(EECR, 2),   // to 13: EEMPE, which stays up for four cycles
        sbi(EECR, 1),   // to 15: the write begins, and stops the processor for two
        sbi(PINB, 5),   // 17 to 19
        sbic(EECR, 1),  // every three cycles from 19, until EEPE is down
        rjmp(-2),
        sbi(PINB, 5),   // 54 417 to 54 419
        ldi(16, 0),     // to 54 420
        out(EEDR, 16),  // to 54 421
        sbi(EECR, 0),   // to 54 423: reading stops it for four
        sbi(PINB, 5),   // 54 427 to 54 429
        inp(17, EEDR),  // to 54 430
        out(PORTD, 17), // to 54 431
        rjmp(-1),
    ];
    let trace = run(&program(&main, EE_READY, &[RETI]), Vec::new(), 60_000);
    // 3 400 µs are 54 400 cycles, from 15: the loop finds EEPE down at
    // 54 415, the first of its looks that is not before it.
    assert_eq!(flips(&trace, pb(5)), [19, 54_419, 54_429]);
    assert_eq!(shown(&trace), [(54_431, 0xa5)]);
}

#[test]
fn eepe_too_long_after_eempe_writes_nothing() {
    let main = words![
        showing(),
        ldi(16, 0xa5),  // to 6
        out(EEDR, 16),  // to 7
        sbi(EECR, 2),   // to 9: EEMPE, up to 13
        NOP,            // to 10
        NOP,            // to 11
        NOP,            // to 12
        sbi(EECR, 1),   // to 14: too late
        sbi(EECR, 0),   // to 16, and four more
        inp(17, EEDR),  // 20 to 21
        out(PORTD, 17), // to 22: still erased
        rjmp(-1),
    ];
    let trace = run(&program(&main, EE_READY, &[RETI]), Vec::new(), 100);
    assert_eq!(shown(&trace), [(22, 0xff)]);
}

#[test]
fn the_eeprom_interrupts_for_as_long_as_it_is_ready() {
    let main = [
        sbi(DDRB, 5),  // 3 to 5
        ldi(16, 0x77), // to 6
        out(EEDR, 16), // to 7
        SEI,           // to 8
        sbi(EECR, 2),  // to 10
        sbi(EECR, 1),  // to 12: the write begins, to 54 412
        sbi(EECR, 3),  // 14 to 16: EERIE
        rjmp(-1),      // to 18, 20 and so on
    ];
    // It is ready at 54 412, where an `rjmp` ends: 4 cycles to the vector, 3
    // in its `jmp`, 2 in `sbi`. Left asking, it is back one instruction
    // after each `reti`: 4, 2, 4, 3 and 2 cycles later.
    let again = program(&main, EE_READY, &[sbi(PINB, 5), RETI]);
    let trace = run(&again, Vec::new(), 54_460);
    assert_eq!(flips(&trace, pb(5)), [54_421, 54_436, 54_451]);
    // With EERIE taken down in the handler, once.
    let once = program(&main, EE_READY, &[sbi(PINB, 5), cbi(EECR, 3), RETI]);
    let trace = run(&once, Vec::new(), 60_000);
    assert_eq!(flips(&trace, pb(5)), [54_421]);
}

#[test]
fn an_eeprom_write_in_a_mode_the_chip_has_not_stops_the_run() {
    let main = [ldi(16, 0x34), out(EECR, 16), sbi(EECR, 1), rjmp(-1)];
    assert_eq!(
        stopped(&program(&main, EE_READY, &[RETI]), 100),
        "not simulated: an EEPROM write in a mode the chip has not (EEPM 3), written to EECR \
         at 0x3f, by the instruction at 0x006c"
    );
}

/// Shows `MCUSR`, and turns the watchdog on at 32 ms unless it was the
/// watchdog that started the program.
fn guarded() -> Vec<u16> {
    words![
        showing(),
        inp(17, MCUSR),  // to 6
        out(PORTD, 17),  // to 7
        sbrc(17, 3),     // to 9 the first time, to 8 after a reset by the watchdog
        rjmp(6),         // to 10 then
        ldi(16, 0x18),   // to 10
        sts(WDTCSR, 16), // to 12: WDCE and WDE, which turns it on
        ldi(16, 0x09),   // to 13
        sts(WDTCSR, 16), // to 15: in time to make it 32 ms
        rjmp(-1),
    ]
}

#[test]
fn the_watchdog_resets_the_chip_and_mcusr_says_so() {
    let trace = run(&program(&guarded(), WDT, &[RETI]), Vec::new(), 1_100_000);
    // 32 ms are 512 000 cycles, from 12. The instruction under way ends at
    // 512 013 and the reset takes one more. The program starts again with
    // WDRF beside PORF, and leaves the watchdog as the reset left it: on, at
    // 16 ms, which are 256 000 cycles, again and again.
    assert_eq!(
        shown(&trace),
        [
            (7, 0x01),
            (512_014, 0),
            (512_021, 0x09),
            (768_015, 0),
            (768_022, 0x09),
            (1_024_016, 0),
            (1_024_023, 0x09),
        ]
    );
}

#[test]
fn wdr_keeps_the_watchdog_from_resetting() {
    let main = words![
        sbi(DDRB, 5),    // 3 to 5
        ldi(16, 0x18),   // to 6
        sts(WDTCSR, 16), // to 8: on, at 16 ms
        ldi(17, 3),      // to 9
        ldi(24, 0x50),   // to 10: 50 000 times around, 4 cycles each, less one
        ldi(25, 0xc3),   // to 11
        sbiw(24, 1),
        brne(-2),     // to 200 010
        WDR,          // to 200 011
        sbi(PINB, 5), // to 200 013
        dec(17),      // to 200 014
        brne(-8),     // to 200 016, and twice more: 400 023, then 600 029
        rjmp(-1),
    ];
    let trace = run(&program(&main, WDT, &[RETI]), Vec::new(), 900_000);
    // Fed at 200 011, 400 018 and 600 025, each before its 256 000 cycles
    // were over. Then no more: it resets 256 000 after the last, and the
    // chip lets go of its pins.
    assert_eq!(
        line(&trace, pb(5)),
        [
            (5, Some(false)),
            (200_013, Some(true)),
            (400_020, Some(false)),
            (600_027, Some(true)),
            (856_026, None),
            (856_031, Some(false)),
        ]
    );
}

#[test]
fn the_watchdog_interrupts_and_goes_on_or_warns_once_and_resets() {
    // Only its interrupt: every 16 ms, for as long as it is left.
    let main = words![
        sbi(DDRB, 5),    // 3 to 5
        ldi(16, 0x18),   // to 6
        sts(WDTCSR, 16), // to 8
        ldi(16, 0x40),   // to 9
        sts(WDTCSR, 16), // to 11: WDIE alone
        SEI,             // to 12
        rjmp(-1),        // to 14, 16 and so on
    ];
    let trace = run(
        &program(&main, WDT, &[sbi(PINB, 5), RETI]),
        Vec::new(),
        800_000,
    );
    // At 256 008 an `rjmp` ends: 4 to the vector, 3 in `jmp`, 2 in `sbi`.
    // After `reti` the loop is a cycle off, and the next waits one.
    assert_eq!(flips(&trace, pb(5)), [256_017, 512_018, 768_017]);

    // The interrupt and the reset: the first time is a warning, which takes
    // WDIE down, and the second resets.
    let main = words![
        showing(),
        inp(17, MCUSR),  // to 6
        out(PORTD, 17),  // to 7
        sbi(DDRB, 5),    // to 9
        ldi(16, 0x18),   // to 10
        sts(WDTCSR, 16), // to 12
        ldi(16, 0x48),   // to 13
        sts(WDTCSR, 16), // to 15: WDIE and WDE
        SEI,             // to 16
        rjmp(-1),
    ];
    let trace = run(
        &program(&main, WDT, &[sbi(PINB, 5), RETI]),
        Vec::new(),
        600_000,
    );
    assert_eq!(
        line(&trace, pb(5)),
        [
            (9, Some(false)),
            (256_021, Some(true)),
            (512_014, None),
            (512_023, Some(false))
        ]
    );
    assert_eq!(shown(&trace), [(7, 0x01), (512_014, 0), (512_021, 0x09)]);
}

#[test]
fn the_watchdog_is_turned_off_only_by_the_timed_sequence() {
    let look = || words![lds(17, WDTCSR), out(PORTD, 17)];
    let write = |value: u16| words![ldi(16, value), sts(WDTCSR, 16)];
    let main = words![
        showing(),
        write(0x08), // to 8: on
        write(0x00), // to 11: which does nothing
        look(),      // to 14
        write(0x18), // to 17: WDCE, up for four cycles
        look(),      // to 20: it reads as up
        write(0x00), // to 23: too late
        look(),      // to 26
        write(0x18), // to 29
        write(0x07), // to 32: in time, off and at two seconds
        look(),      // to 35
        rjmp(-1),
    ];
    let trace = run(&program(&main, WDT, &[RETI]), Vec::new(), 100);
    assert_eq!(
        shown(&trace),
        [(14, 0x08), (20, 0x18), (26, 0x08), (35, 0x07)]
    );
}

#[test]
fn a_watchdog_reset_keeps_the_eeprom_and_power_coming_on_does_not() {
    let main = words![
        showing(),
        sbi(EECR, 0),    // to 7: reads the byte at 0, and stops for four
        inp(17, EEDR),   // 11 to 12
        out(PORTD, 17),  // to 13
        ldi(16, 0x5a),   // to 14
        out(EEDR, 16),   // to 15
        sbi(EECR, 2),    // to 17
        sbi(EECR, 1),    // to 19: writes it, and stops for two
        ldi(16, 0x08),   // 21 to 22
        sts(WDTCSR, 16), // to 24: the watchdog, at 16 ms
        rjmp(-1),
    ];
    let mut chip = uno(&program(&main, WDT, &[RETI]));
    // It resets at 256 025, and the program finds what it wrote before.
    let trace = follow(&mut chip, Vec::new(), 300_000);
    assert_eq!(shown(&trace), [(13, 0xff), (256_025, 0), (256_038, 0x5a)]);
    // Power off and on: erased, as the task of this bench asks.
    chip.reset();
    let trace = follow(&mut chip, Vec::new(), 100);
    assert_eq!(shown(&trace), [(13, 0xff)]);
}

#[test]
fn pud_turns_every_pull_up_off() {
    let main = [
        sbi(PORTB, 0),  // 3 to 5: an input, pulled up
        ldi(16, 0x10),  // to 6
        out(MCUCR, 16), // to 7: PUD
        ldi(16, 0x00),  // to 8
        out(MCUCR, 16), // to 9
        rjmp(-1),
    ];
    let trace = run(&program(&main, WDT, &[RETI]), Vec::new(), 20);
    let mut pulls = Vec::new();
    for (at, outputs) in &trace {
        for output in outputs {
            if let Output::Drive { pin, drive } = output {
                pulls.push((at.as_ps() / 62_500, *pin, *drive != Drive::HighZ));
            }
        }
    }
    assert_eq!(
        pulls,
        [(5, pb(0), true), (7, pb(0), false), (9, pb(0), true)]
    );
    // The vectors moved to the boot section are not simulated.
    let main = [ldi(16, 0x02), out(MCUCR, 16)];
    assert_eq!(
        stopped(&program(&main, WDT, &[RETI]), 20),
        "not simulated: the interrupt vectors moved to the boot section, written to MCUCR at \
         0x55, by the instruction at 0x006a"
    );
}

#[test]
fn the_avr_conforms_with_the_watchdog_and_the_eeprom() {
    let main = words![
        showing(),
        sbi(EECR, 0),
        inp(17, EEDR),
        out(PORTD, 17),
        inc(17),
        out(EEDR, 17),
        sbi(EECR, 2),
        sbi(EECR, 1),
        ldi(16, 0x18),
        sts(WDTCSR, 16),
        ldi(16, 0x48),
        sts(WDTCSR, 16),
        ldi(16, 0x05),
        out(SMCR, 16),
        SEI,
        SLEEP,
        rjmp(-2),
    ];
    let program = program(&main, WDT, &[sbi(PIND, 7), RETI]);
    let scenario = scenario(vec![volts(100_000, pc(0), 2.0)], 1_200_000);
    check(|| Box::new(uno(&program)), &scenario).unwrap();
}

/// The converter on PC2 against the supply, the number to the left, and its
/// clock the chip's over four.
fn measuring(control: u16) -> Vec<u16> {
    words![
        showing(),
        ldi(16, 0x62),    // to 6
        sts(ADMUX, 16),   // to 8
        ldi(16, control), // to 9
        sts(ADCSRA, 16),  // to 11
    ]
}

/// The high byte of the number, on port D.
const TELLS: [u16; 4] = [0x9110, ADCH, 0xb91b, RETI];

#[test]
fn running_free_the_converter_measures_again_and_again() {
    // ADEN, ADSC, ADATE and ADIE: the first conversion begins at 9, where
    // the write to ADCSRA does, and its 25 clocks end at 109. Each of the
    // others takes 13, which are 52 cycles.
    let main = words![measuring(0xea), SEI, rjmp(-1)];
    assert_eq!(TELLS[..3], words![lds(17, ADCH), out(PORTD, 17)]);
    let inputs = vec![
        volts(0, pc(2), 1.0),
        // The second takes the voltage at 115, a clock and a half in: what
        // changed the cycle before is what it finds.
        volts(114, pc(2), 2.5),
        // And the third at 167, where this change comes too late for it.
        volts(167, pc(2), 4.0),
    ];
    let trace = run(&program(&main, ADC, &TELLS), inputs, 300);
    // An `rjmp` ends at 110: 4 cycles to the vector, 3 in `jmp`, 2 in `lds`
    // and 1 in `out`.
    assert_eq!(shown(&trace), [(120, 51), (172, 128), (276, 204)]);
}

#[test]
fn a_flag_of_a_timer_starts_the_converter() {
    // Timer 0 goes around every 100 counts of the clock over 8, and OCF0A
    // goes up at 816, at 1 616 and so on. Each time is a conversion, if the
    // flag was taken down in between.
    let main = |handler: &[u16]| {
        let main = words![
            ldi(18, 0x02),   // 3 to 4
            showing(),       // to 6
            ldi(16, 0x62),   // to 7
            sts(ADMUX, 16),  // to 9
            ldi(16, 0x03),   // to 10
            sts(ADCSRB, 16), // to 12: started by OCF0A
            ldi(16, 0xaa),   // to 13
            sts(ADCSRA, 16), // to 15: ADEN, ADATE and ADIE
            ldi(16, 99),     // to 16
            out(OCR0A, 16),  // to 17
            ldi(16, 0x02),   // to 18
            out(TCCR0A, 16), // to 19
            out(TCCR0B, 16), // to 20
            SEI,             // to 21
            rjmp(-1),
        ];
        program(&main, ADC, handler)
    };
    let inputs = || {
        vec![
            volts(0, pc(2), 1.0),
            // One started this way begins three cycles after the flag, and
            // takes the voltage two clocks in: the second at 1 627, the third
            // at 2 427.
            volts(1_626, pc(2), 2.5),
            volts(2_427, pc(2), 4.0),
        ]
    };
    // The first, of 25 clocks, ends at 919, and the others take 13 and a
    // half, 54 cycles: 1 673, 2 473, 3 273. The handler shows each 11 or 12
    // cycles later, as an `rjmp` ends there or a cycle after.
    let clears = words![out(TIFR0, 18), TELLS.to_vec()];
    let trace = run(&main(&clears), inputs(), 3_300);
    assert_eq!(shown(&trace), [(930, 51), (1_685, 128), (3_285, 204)]);
    // With the flag left up there is no edge, and no other conversion.
    let trace = run(&main(&TELLS), inputs(), 3_300);
    assert_eq!(shown(&trace), [(929, 51)]);
}

#[test]
fn the_top_of_timer_1_starts_the_converter() {
    // As the one before, by ICF1, which goes up where the count is ICR1. So
    // the pedals for a guitar measure the sound once in each round of their PWM.
    let main = words![
        showing(),       // 3 to 5
        ldi(16, 0x62),   // to 6
        sts(ADMUX, 16),  // to 8
        ldi(16, 0x07),   // to 9
        sts(ADCSRB, 16), // to 11: started by ICF1
        ldi(16, 0xaa),   // to 12
        sts(ADCSRA, 16), // to 14: ADEN, ADATE and ADIE
        ldi(16, 0x18),   // to 15
        sts(TCCR1B, 16), // to 17: up to ICR1, and around
        ldi(16, 99),     // to 18
        sts(ICR1L, 16),  // to 20
        ldi(16, 0x1a),   // to 21
        sts(TCCR1B, 16), // to 23: on the clock over 8
        ldi(18, 0x20),   // to 24
        SEI,             // to 25
        rjmp(-1),
    ];
    let handler = words![out(TIFR1, 18), TELLS.to_vec()];
    let inputs = vec![
        volts(0, pc(2), 1.0),
        volts(1_626, pc(2), 2.5),
        volts(2_427, pc(2), 4.0),
    ];
    let trace = run(&program(&main, ADC, &handler), inputs, 3_300);
    assert_eq!(shown(&trace), [(930, 51), (1_685, 128), (3_285, 204)]);
}

#[test]
fn a_pin_starts_the_converter_by_a_capture_by_int0_and_by_the_comparator() {
    for (source, register, setup, pin, at) in [
        // ICP1 catches the count of timer 1 as it goes up.
        (7, TCCR1B, 0x41, pb(0), 816),
        // INT0 asks as it goes up, whether or not its interrupt is let in.
        (2, EICRA, 0x03, pd(2), 816),
        // ACI, as AIN0 goes above AIN1, two cycles after it does.
        (1, 0x50, 0x03, pd(6), 814),
    ] {
        let main = words![
            ldi(16, 0xbb),     // 3 to 4: PD2 and PD6 are inputs
            out(DDRD, 16),     // to 5
            ldi(16, 0x62),     // to 6
            sts(ADMUX, 16),    // to 8
            ldi(16, source),   // to 9
            sts(ADCSRB, 16),   // to 11
            ldi(16, setup),    // to 12
            sts(register, 16), // to 14
            ldi(16, 0xaa),     // to 15
            sts(ADCSRA, 16),   // to 17: ADEN, ADATE and ADIE
            NOP,               // to 18
            SEI,               // to 19
            rjmp(-1),
        ];
        let inputs = vec![
            volts(0, pc(2), 1.0),
            volts(0, pd(7), 2.0),
            volts(0, pin, 0.0),
            volts(at, pin, 5.0),
            // The flag is still up the second time: that is no edge of it.
            volts(1_500, pin, 0.0),
            volts(1_616, pin, 5.0),
        ];
        let trace = run(&program(&main, ADC, &TELLS), inputs, 3_300);
        assert_eq!(shown(&trace), [(930, 51)], "started by {source}");
    }
}

#[test]
fn going_over_to_a_flag_that_is_up_starts_the_converter() {
    let main = words![
        showing(),       // 3 to 5
        ldi(16, 0x01),   // to 6
        out(TCCR0B, 16), // to 7: timer 0 goes around at 263, and TOV0 stays up
        ldi(16, 0x62),   // to 8
        sts(ADMUX, 16),  // to 10
        ldi(16, 0x06),   // to 11
        sts(ADCSRB, 16), // to 13: started by TOV1, which is down
        ldi(16, 0xaa),   // to 14
        sts(ADCSRA, 16), // to 16
        ldi(24, 100),    // to 17
        dec(24),
        brne(-2),        // to 316
        ldi(16, 0x04),   // to 317
        sts(ADCSRB, 16), // to 319: by TOV0, which is up: that is an edge
        SEI,             // to 320
        rjmp(-1),
    ];
    let trace = run(
        &program(&main, ADC, &TELLS),
        vec![volts(0, pc(2), 1.0)],
        500,
    );
    // 100 cycles from 322, three after the write, then 4, 3, 2 and 1 from the
    // end of an `rjmp`.
    assert_eq!(shown(&trace), [(432, 51)]);
}

/// One conversion with `mux` in ADMUX, and its high byte.
fn measured(mux: u16, on_pin: f64) -> Result<u8, String> {
    let main = words![
        showing(),
        ldi(16, mux),
        sts(ADMUX, 16),
        ldi(16, 0xc2),
        sts(ADCSRA, 16),
        lds(17, ADCSRA),
        sbrc(17, 6),
        rjmp(-4),
        lds(17, ADCH),
        out(PORTD, 17),
        rjmp(-1),
    ];
    let scenario = scenario(vec![volts(0, pc(2), on_pin)], 300);
    let mut chip = uno(&program(&main, ADC, &[RETI]));
    let trace = trace(&mut chip, &scenario, scenario.length).map_err(|error| error.detail)?;
    Ok(shown(&trace).last().map_or(0, |(_, number)| *number))
}

#[test]
fn the_two_inputs_with_no_port_have_a_pin_each_after_all_the_others() {
    let main = words![
        ldi(16, 0x67), // the supply, the high byte alone, and ADC7
        sts(ADMUX, 16),
        ldi(16, 0xc2),
        sts(ADCSRA, 16),
        rjmp(-1),
    ];
    let mut chip = uno(&program(&main, ADC, &[RETI]));
    let names: Vec<_> = chip.descriptor().pins[usize::from(PINS)..]
        .iter()
        .map(|pin| pin.name.clone())
        .collect();
    assert_eq!(names, ["ADC6", "ADC7"]);
    assert_eq!((ADC6, ADC7), (PinId(23), PinId(24)));

    let on_pins = vec![volts(0, ADC6, 4.0), volts(0, ADC7, 1.0)];
    follow(&mut chip, on_pins, 200);
    assert_eq!(chip.data(ADCH), Some(51));
    // It measures that one, and that is all a program can do with them.
    let is_measured = |is_measured| PinUse {
        is_measured,
        ..PinUse::default()
    };
    assert_eq!(chip.pin_use(ADC7), is_measured(true));
    assert_eq!(chip.pin_use(ADC6), is_measured(false));
    assert_eq!(chip.pin_use(pc(2)), is_measured(false));

    // There is no third.
    let voltage = Some(Volt(1.0));
    let none = Input::Pin {
        pin: PinId(25),
        voltage,
    };
    assert!(chip.apply(cycle(200), none).is_err());
}

#[test]
fn each_reference_of_the_converter_gives_its_own_number() {
    // Against the supply of 5 V.
    assert_eq!(measured(0x62, 1.0), Ok(51));
    // Against the 1.1 V of the chip: half of it, and what is above it.
    assert_eq!(measured(0xe2, 0.55), Ok(128));
    assert_eq!(measured(0xe2, 2.0), Ok(255));
    // The 1.1 V itself, against the supply.
    assert_eq!(measured(0x6e, 0.0), Ok(56));
    // Against AREF, which has nothing on it here: no voltage to measure
    // against, and all that is above ground reads as the most.
    assert_eq!(measured(0x22, 1.0), Ok(255));
    assert_eq!(measured(0x22, 0.0), Ok(0));
    for (mux, what) in [
        (
            0xa2,
            "the converter measuring against a reference the chip has not",
        ),
        (0x68, "the converter reading the temperature of the chip"),
        (0x6b, "the converter reading an input the chip has not"),
    ] {
        let told = format!(
            "not simulated: {what}, written to ADCSRA at 0x7a, by the instruction at 0x0074"
        );
        assert_eq!(measured(mux, 1.0), Err(told));
    }
}

/// Goes to sleep as `SMCR` says with `INT0` let in, and flips PB5 when it
/// wakes with no interrupt.
fn sleeping(smcr: u16, sense: u16) -> Vec<u16> {
    let main = words![
        sbi(DDRB, 5),   // 3 to 5
        sbi(DDRB, 4),   // to 7
        ldi(16, sense), // to 8
        sts(EICRA, 16), // to 10
        ldi(16, 0x01),  // to 11
        out(EIMSK, 16), // to 12
        ldi(16, smcr),  // to 13
        out(SMCR, 16),  // to 14
        SEI,            // to 15
        SLEEP,          // to 16
        sbi(PINB, 5),
        rjmp(-1),
    ];
    // The handler takes INT0 out, so its level asks once, and flips PB4.
    program(&main, INT0, &[out(EIMSK, 1), sbi(PINB, 4), RETI])
}

#[test]
fn power_down_wakes_by_the_level_of_int0_after_the_crystal_starts() {
    let low = |at: u64| vec![volts(0, pd(2), 5.0), volts(at, pd(2), 0.0)];
    // Low at 1 000. The crystal of an Uno takes 16 384 cycles to be steady,
    // then 4 to wake, 4 to the vector, 3 in `jmp`, 1 in `out`, 2 in `sbi`.
    // `reti` ends at 17 402, and the `sbi` after SLEEP at 17 404.
    let trace = run(&sleeping(0x05, 0), low(1_000), 30_000);
    assert_eq!(flips(&trace, pb(4)), [17_398]);
    assert_eq!(flips(&trace, pb(5)), [17_404]);
    // Power-save is the same, and standby wakes in 6 cycles, the crystal
    // never having stopped.
    let trace = run(&sleeping(0x07, 0), low(1_000), 30_000);
    assert_eq!(flips(&trace, pb(4)), [17_398]);
    for standby in [0x0d, 0x0f] {
        let trace = run(&sleeping(standby, 0), low(1_000), 30_000);
        assert_eq!(flips(&trace, pb(4)), [1_020]);
    }
    // Idle, and the sleep of the converter, have nothing to start.
    for light in [0x01, 0x03] {
        let trace = run(&sleeping(light, 0), low(1_000), 30_000);
        assert_eq!(flips(&trace, pb(4)), [1_014]);
    }
}

#[test]
fn an_edge_of_int0_wakes_idle_and_no_deeper_sleep() {
    let falls = || vec![volts(0, pd(2), 5.0), volts(1_000, pd(2), 0.0)];
    let trace = run(&sleeping(0x01, 0x02), falls(), 30_000);
    assert_eq!(flips(&trace, pb(4)), [1_014]);
    // Deeper, the clock that would find the edge is stopped.
    for deep in [0x03, 0x05, 0x07, 0x0d, 0x0f] {
        let trace = run(&sleeping(deep, 0x02), falls(), 30_000);
        assert_eq!(flips(&trace, pb(4)), [], "SMCR {deep:#04x}");
        assert_eq!(flips(&trace, pb(5)), [], "SMCR {deep:#04x}");
    }
}

#[test]
fn a_level_gone_before_the_crystal_is_steady_wakes_with_no_interrupt() {
    let inputs = vec![
        volts(0, pd(2), 5.0),
        volts(1_000, pd(2), 0.0),
        volts(5_000, pd(2), 5.0),
    ];
    let trace = run(&sleeping(0x05, 0), inputs, 30_000);
    // Awake at 17 388, it goes on with the `sbi` after SLEEP.
    assert_eq!(flips(&trace, pb(4)), []);
    assert_eq!(flips(&trace, pb(5)), [17_390]);
}

#[test]
fn a_pin_that_changes_wakes_power_down() {
    let main = words![
        sbi(DDRB, 5),    // 3 to 5
        ldi(16, 0x04),   // to 6
        sts(PCICR, 16),  // to 8
        ldi(16, 0x80),   // to 9
        sts(PCMSK2, 16), // to 11: PD7
        ldi(16, 0x05),   // to 12
        out(SMCR, 16),   // to 13
        SEI,             // to 14
        SLEEP,           // to 15
        rjmp(-2),
    ];
    let inputs = vec![volts(2_000, pd(7), 5.0), volts(2_010, pd(7), 0.0)];
    let trace = run(
        &program(&main, PCINT2, &[sbi(PINB, 5), RETI]),
        inputs,
        40_000,
    );
    // However short: 2 000 and 16 384, 8 to the vector, 3 in `jmp`, 2 in
    // `sbi`. The way back is asked for once, though the pin moved twice.
    assert_eq!(flips(&trace, pb(5)), [18_397]);
}

#[test]
fn a_pin_that_changes_is_noticed_three_cycles_later() {
    let main = words![
        sbi(DDRB, 5),
        ldi(16, 0x04),
        sts(PCICR, 16),
        ldi(16, 0x80),
        sts(PCMSK2, 16),
        ldi(16, 0x01),
        out(SMCR, 16),
        SEI,
        SLEEP,
        rjmp(-2),
    ];
    let program = program(&main, PCINT2, &[sbi(PINB, 5), RETI]);
    let twice = |second| vec![volts(2_000, pd(7), 5.0), volts(second, pd(7), 0.0)];
    // From 2 003, 8 to the vector, 3 in `jmp`, 2 in `sbi`. The way back is
    // noticed by 2 011, where the vector is reached, and asks for no more.
    let trace = run(&program, twice(2_008), 3_000);
    assert_eq!(flips(&trace, pb(5)), [2_016]);
    // A cycle later it asks again: 4 in `reti`, 2 in the `rjmp` that always
    // runs after it, and then 4, 3 and 2.
    let trace = run(&program, twice(2_009), 3_000);
    assert_eq!(flips(&trace, pb(5)), [2_016, 2_031]);
}

#[test]
fn turning_the_converter_off_to_save_power_stops_the_run_if_it_is_on() {
    let on = words![ldi(16, 0x80), sts(ADCSRA, 16)];
    let saved = words![ldi(16, 0x01), sts(PRR, 16)];
    let what = "not simulated: the converter turned off to save power, written to";
    let after = stopped(
        &program(&words![on.clone(), saved.clone(), rjmp(-1)], WDT, &[RETI]),
        100,
    );
    assert!(after.starts_with(&format!("{what} PRR at 0x64")), "{after}");
    let before = stopped(
        &program(&words![saved.clone(), on, rjmp(-1)], WDT, &[RETI]),
        100,
    );
    assert!(
        before.starts_with(&format!("{what} ADCSRA at 0x7a")),
        "{before}"
    );
    // Off, as it is told to be first, there is nothing to stop.
    run(
        &program(&words![saved, rjmp(-1)], WDT, &[RETI]),
        Vec::new(),
        100,
    );
}

#[test]
fn the_watchdog_wakes_power_down_and_a_stopped_timer_goes_on_from_where_it_was() {
    let main = words![
        sbi(DDRD, 6),    // 3 to 5
        ldi(16, 99),     // to 6
        out(OCR0A, 16),  // to 7
        ldi(16, 0x42),   // to 8
        out(TCCR0A, 16), // to 9: around every 100, flipping OC0A
        ldi(16, 0x01),   // to 10
        out(TCCR0B, 16), // to 11
        ldi(16, 0x18),   // to 12
        sts(WDTCSR, 16), // to 14
        ldi(16, 0x40),   // to 15
        sts(WDTCSR, 16), // to 17: the watchdog interrupts at 16 ms
        ldi(16, 0x05),   // to 18
        out(SMCR, 16),   // to 19
        SEI,             // to 20
        ldi(24, 200),    // to 21
        dec(24),
        brne(-2), // to 620
        SLEEP,    // to 621
        rjmp(-1),
    ];
    let trace = run(&program(&main, WDT, &[RETI]), Vec::new(), 272_700);
    // OC0A flips at 111 and every 100 cycles. Asleep at 621, timer 0 stops
    // at a count of 10. The watchdog asks at 256 014, the clock is back at
    // 272 398, and the 90 counts left to the next flip go on from there.
    assert_eq!(
        flips(&trace, pd(6)),
        [111, 211, 311, 411, 511, 611, 272_488, 272_588, 272_688]
    );
}

#[test]
fn timer_2_wakes_power_save_and_not_power_down() {
    let main = |smcr: u16| {
        let main = words![
            sbi(DDRB, 5),    // 3 to 5
            ldi(16, 0x01),   // to 6
            sts(TIMSK2, 16), // to 8
            ldi(16, 0x07),   // to 9
            sts(TCCR2B, 16), // to 11: the clock over 1 024
            ldi(16, smcr),   // to 12
            out(SMCR, 16),   // to 13
            SEI,             // to 14
            SLEEP,           // to 15
            rjmp(-2),
        ];
        program(&main, TIMER2_OVF, &[sbi(PINB, 5), RETI])
    };
    // It goes around every 262 144 cycles; 16 384 for the crystal, 8 to the
    // vector, 3 in `jmp`, 2 in `sbi`.
    let trace = run(&main(0x07), Vec::new(), 600_000);
    assert_eq!(flips(&trace, pb(5)), [278_541, 540_685]);
    let trace = run(&main(0x0f), Vec::new(), 600_000);
    assert_eq!(flips(&trace, pb(5)), [262_163, 524_307]);
    // In power-down it is stopped with the others.
    let trace = run(&main(0x05), Vec::new(), 600_000);
    assert_eq!(flips(&trace, pb(5)), []);
}

#[test]
fn the_sleep_of_the_converter_starts_a_conversion_and_wakes_at_its_end() {
    // ADEN and ADIE, with nothing started.
    let main = words![
        measuring(0x8a),
        ldi(16, 0x03), // to 12
        out(SMCR, 16), // to 13
        SEI,           // to 14
        SLEEP,         // to 15
        rjmp(-2),
    ];
    let inputs = vec![volts(0, pc(2), 1.0), volts(146, pc(2), 2.5)];
    let trace = run(&program(&main, ADC, &TELLS), inputs, 300);
    // The clock of the converter has an edge every 4 cycles from 9, where the
    // write to ADCSRA begins. The first conversion begins at 17 and ends at
    // 117: 8 to the vector, 3 in `jmp`, 2 in `lds`, 1 in `out`. `reti` ends at
    // 135, `rjmp` at 137, SLEEP at 138, and the second begins at 141 and ends
    // 52 cycles later.
    assert_eq!(shown(&trace), [(131, 51), (207, 128)]);
}

#[test]
fn a_sleep_that_would_cut_a_frame_stops_the_run() {
    use asm::serial::{UCSR0B, UDR0};
    let main = words![
        ldi(16, 0x08),
        sts(UCSR0B, 16),
        ldi(16, 0x05),
        out(SMCR, 16),
        sts(UDR0, 16),
        SLEEP,
        rjmp(-1),
    ];
    assert_eq!(
        stopped(&program(&main, WDT, &[RETI]), 100),
        "not simulated: a sleep that stops the serial port in the middle of a frame, by the \
         instruction at 0x0076"
    );
}

/// The comparator interrupting as `ACIS` says, and flipping PB5.
fn comparing(acsr: u16) -> Vec<u16> {
    let main = [
        sbi(DDRB, 5),  // 3 to 5
        ldi(16, acsr), // to 6
        out(ACSR, 16), // to 7
        SEI,           // to 8
        rjmp(-1),      // to 10, 12 and so on
    ];
    program(&main, ANALOG_COMP, &[sbi(PINB, 5), RETI])
}

#[test]
fn the_comparator_interrupts_on_the_change_it_was_asked_for() {
    // AIN0 goes above AIN1 at 100 and below it at 200, and the output
    // follows two cycles later.
    let inputs = || {
        vec![
            volts(0, pd(7), 2.0),
            volts(100, pd(6), 3.0),
            volts(200, pd(6), 1.0),
        ]
    };
    // Any change: 4 cycles to the vector from 102, 3 in `jmp`, 2 in `sbi`;
    // then the loop is a cycle off, and the second waits one.
    let trace = run(&comparing(0x08), inputs(), 300);
    assert_eq!(flips(&trace, pb(5)), [111, 212]);
    // The fall alone, and the rise alone.
    let trace = run(&comparing(0x0a), inputs(), 300);
    assert_eq!(flips(&trace, pb(5)), [211]);
    let trace = run(&comparing(0x0b), inputs(), 300);
    assert_eq!(flips(&trace, pb(5)), [111]);
    // A change that does not last two cycles is not seen.
    let spike = vec![
        volts(0, pd(7), 2.0),
        volts(100, pd(6), 3.0),
        volts(101, pd(6), 1.0),
    ];
    let trace = run(&comparing(0x08), spike, 300);
    assert_eq!(flips(&trace, pb(5)), []);
}

/// Shows `ACSR` on port D, every four cycles.
fn watching(setup: Vec<u16>) -> Vec<u16> {
    let main = words![showing(), setup, inp(17, ACSR), out(PORTD, 17), rjmp(-3),];
    program(&main, ANALOG_COMP, &[RETI])
}

#[test]
fn the_bandgap_takes_the_place_of_ain0() {
    // ACBG at 7: 1.1 V against the 1.0 V on AIN1, then against 1.2 V.
    let setup = vec![ldi(16, 0x40), out(ACSR, 16)];
    let inputs = vec![volts(0, pd(7), 1.0), volts(100, pd(7), 1.2)];
    let trace = run(&watching(setup), inputs, 200);
    // The program looks at 7, 11 and so on, and shows two cycles later:
    // ACBG alone, then ACO and ACI with it from 9, then ACO down from 102.
    assert_eq!(shown(&trace), [(9, 0x40), (13, 0x70), (105, 0x50)]);
}

#[test]
fn an_input_of_the_converter_takes_the_place_of_ain1() {
    // ACME at 11, with the converter off and ADMUX on PC1.
    let setup = words![
        ldi(16, 0x01),
        sts(ADMUX, 16),
        ldi(16, 0x40),
        sts(ADCSRB, 16),
    ];
    let inputs = vec![
        volts(0, pd(6), 2.0),
        volts(0, pc(1), 3.0),
        volts(100, pc(1), 1.0),
    ];
    let trace = run(&watching(setup), inputs, 200);
    // Against AIN1, at 0 V, the output was up. From 11 it is against the
    // 3 V on PC1, and from 100 against 1 V.
    assert_eq!(shown(&trace), [(13, 0x30), (17, 0x10), (105, 0x30)]);
}

#[test]
fn the_comparator_catches_the_count_of_timer_1() {
    let main = words![
        showing(),       // 3 to 5
        ldi(16, 0x04),   // to 6
        out(ACSR, 16),   // to 7: ACIC
        ldi(16, 0x41),   // to 8
        sts(TCCR1B, 16), // to 10: timer 1 on the clock, catching a rise
        sbis(TIFR1, 5),
        rjmp(-2),
        lds(17, ICR1L),
        out(PORTD, 17),
        rjmp(-1),
    ];
    let inputs = vec![
        volts(0, pd(7), 2.0),
        // PB0 is not where the count is caught now.
        volts(500, pb(0), 5.0),
        volts(1_000, pd(6), 3.0),
    ];
    let trace = run(&program(&main, TIMER1_CAPT, &[RETI]), inputs, 1_100);
    // Started at 10, the count is 990 at 1 000: 0x03de.
    assert_eq!(shown(&trace).last().map(|shown| shown.1), Some(0xde));
}

/// A pulse on `pin`: up at `at`, down four cycles later.
fn pulse(pin: PinId, at: u64) -> [(Time, Input); 2] {
    [volts(at, pin, 5.0), volts(at + 4, pin, 0.0)]
}

#[test]
fn timer_0_counts_the_edges_of_t0_three_cycles_after_each() {
    let main = |select: u16| {
        let main = words![
            ldi(16, 0xff),   // 3 to 4
            out(DDRB, 16),   // to 5
            ldi(16, select), // to 6
            out(TCCR0B, 16), // to 7
            inp(17, TCNT0),  // looks at 7, 11 and so on
            out(PORTB, 17),  // and shows two cycles later
            rjmp(-3),
        ];
        program(&main, TIMER0_OVF, &[RETI])
    };
    let inputs: Vec<_> = [100, 108, 113]
        .into_iter()
        .flat_map(|at| pulse(pd(4), at))
        .collect();
    // The rising ones: counted at 103, 111 and 116, and the look at 115
    // comes before the third.
    let trace = run(&main(0x07), inputs.clone(), 200);
    assert_eq!(shown_on(&trace, pb(0)), [(105, 1), (113, 2), (121, 3)]);
    // The falling ones, four cycles after each: at 107, 115 and 120.
    let trace = run(&main(0x06), inputs, 200);
    assert_eq!(shown_on(&trace, pb(0)), [(109, 1), (117, 2), (125, 3)]);
}

#[test]
fn timer_1_counting_t1_flips_its_pin_and_interrupts() {
    let main = words![
        sbi(DDRB, 1), // OC1A
        sbi(DDRB, 5),
        sts(OCR1AH, 1),
        ldi(16, 2),
        sts(OCR1AL, 16), // around every three edges
        ldi(16, 0x40),
        sts(TCCR1A, 16), // flipping OC1A as it goes
        ldi(16, 0x02),
        sts(TIMSK1, 16),
        ldi(16, 0x01),
        out(SMCR, 16),
        ldi(16, 0x0f),
        sts(TCCR1B, 16), // the rising edges of T1
        SEI,
        SLEEP,
        rjmp(-2),
    ];
    let inputs: Vec<_> = (0..9).flat_map(|n| pulse(pd(5), 100 + 20 * n)).collect();
    let trace = run(
        &program(&main, TIMER1_COMPA, &[sbi(PINB, 5), RETI]),
        inputs,
        400,
    );
    // The edges at 140, 200 and 260 are each the third, counted three
    // cycles later. Asleep, it is 8 cycles to the vector, 3 in `jmp` and 2
    // in `sbi`.
    assert_eq!(flips(&trace, pb(1)), [143, 203, 263]);
    assert_eq!(flips(&trace, pb(5)), [156, 216, 276]);
}

#[test]
fn the_avr_conforms_with_what_it_measures_and_how_it_sleeps() {
    // The converter by a flag of timer 0, which counts T0; the comparator
    // catching the count of timer 1; and power-save between interrupts,
    // woken by the watchdog, by a pin and by the level of INT0.
    let main = words![
        ldi(18, 0x02),
        showing(),
        ldi(16, 0x62),
        sts(ADMUX, 16),
        ldi(16, 0x03),
        sts(ADCSRB, 16),
        ldi(16, 0xaa),
        sts(ADCSRA, 16),
        ldi(16, 3),
        out(OCR0A, 16),
        ldi(16, 0x02),
        out(TCCR0A, 16),
        ldi(16, 0x07),
        out(TCCR0B, 16),
        ldi(16, 0x0c),
        out(ACSR, 16),
        ldi(16, 0x41),
        sts(TCCR1B, 16),
        ldi(16, 0x18),
        sts(WDTCSR, 16),
        ldi(16, 0x40),
        sts(WDTCSR, 16),
        ldi(16, 0x01),
        sts(PCICR, 16),
        sts(PCMSK0, 16),
        out(EIMSK, 16),
        SEI,
        ldi(24, 0),
        dec(24),
        brne(-2),
        ldi(16, 0x07),
        out(SMCR, 16),
        SLEEP,
        ldi(16, 0x01),
        out(SMCR, 16),
        SLEEP,
        rjmp(-7),
    ];
    let flip = |bit: u16| vec![sbi(PIND, bit), RETI];
    let adc = words![out(TIFR0, 18), TELLS.to_vec()];
    let once = words![out(EIMSK, 1), sbi(PIND, 3), RETI];
    let program = vectored(
        &main,
        &[
            (INT0, &once),
            (PCINT0, &flip(4)),
            (WDT, &flip(5)),
            (ADC, &adc),
            (ANALOG_COMP, &flip(6)),
        ],
    );
    let mut inputs = vec![
        volts(0, pd(2), 5.0),
        volts(0, pc(2), 1.0),
        volts(0, pd(7), 2.0),
    ];
    for n in 0..440 {
        inputs.extend(pulse(pd(4), 50 + 2_011 * n));
    }
    inputs.extend([
        volts(2_000, pd(6), 3.0),
        volts(2_500, pc(2), 3.3),
        volts(3_000, pd(6), 1.0),
        volts(40_000, pb(0), 5.0),
        volts(300_000, pd(2), 0.0),
        volts(301_000, pd(6), 4.0),
        volts(400_000, pc(2), 0.4),
        volts(600_000, pb(0), 0.0),
        volts(700_000, pd(6), 0.5),
    ]);
    inputs.sort_by_key(|(at, _)| *at);
    let scenario = scenario(inputs, 900_000);
    check(|| Box::new(uno(&program)), &scenario).unwrap();
    // And it is not a silent run.
    let trace = trace(&mut uno(&program), &scenario, scenario.length).unwrap();
    assert!(trace.len() > 12, "{}", trace.len());
}

#[test]
fn the_inputs_of_the_converter_that_have_no_pin_read_as_ground() {
    // The chip of 28 pins has ADC6 and ADC7 inside and no pin for them.
    // Neither the reset pin, which comes after PC5, nor PD0 is one.
    let main = |mux: u16| {
        words![
            showing(),
            ldi(16, mux),
            sts(ADMUX, 16),
            ldi(16, 0xc2),
            sts(ADCSRA, 16),
            lds(17, ADCSRA),
            sbrc(17, 6),
            rjmp(-4),
            lds(17, ADCH),
            // One more, so that nothing is something to show.
            inc(17),
            out(PORTD, 17),
            rjmp(-1),
        ]
    };
    let inputs = || {
        vec![
            volts(0, pc(5), 2.5),
            volts(0, pc(6), 5.0),
            volts(0, pd(0), 5.0),
        ]
    };
    for mux in [0x66, 0x67] {
        let trace = run(&program(&main(mux), ADC, &[RETI]), inputs(), 300);
        assert_eq!(shown(&trace).last().map(|shown| shown.1), Some(1));
    }
    // And PC5 is the last that is.
    let trace = run(&program(&main(0x65), ADC, &[RETI]), inputs(), 300);
    assert_eq!(shown(&trace).last().map(|shown| shown.1), Some(129));
}
