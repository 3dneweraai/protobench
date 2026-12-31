//! What has a clock of its own or stops the one there is: the watchdog, a
//! write to the EEPROM, and waking from each sleep.

use super::*;
use crate::asm::*;
use protobench_engine_avr::{pb, pd};

#[test]
fn the_watchdog_the_eeprom_and_the_sleeps_take_what_the_datasheet_says() {
    let cases = vec![watchdog(), eeprom(), waking(), refusing_to_sleep()];
    keep("power", Unit::Cycles, cases, &[]);
}

/// The ten time-outs, 2 048 to 1 048 576 cycles of an oscillator of 128 kHz
/// (table 10-3): 125 cycles of the chip each. It counts in any sleep.
fn watchdog() -> Case {
    let mut case = Case::new("the time-outs of the watchdog");
    for depth in [0x01, 0x05] {
        for power in 0..10_u16 {
            let time = (2_048 * 125) << power;
            let main = [
                vec![sbi(DDRB, 5)],
                put(0x53, depth),
                put(WDTCSR, 0x18),
                // Within the four cycles: only its interrupt, and how long.
                put(WDTCSR, 0x40 | power >> 3 << 5 | power & 7),
                vec![SEI, SLEEP, rjmp(-2)],
            ]
            .concat();
            let program = program(&main, WDT, &[sbi(PINB, 5), RETI]);
            let trace = follow(&program, Vec::new(), 4 * time);
            let told = flips(&trace, pb(5));
            for n in 0..2 {
                let took = told.get(n + 1).map(|at| at - told[n]);
                same(&mut case, took, time, || {
                    format!("WDP {power}, sleep {depth:#x}")
                });
            }
        }
    }
    case
}

/// A byte erased and written, only erased, and only written (table 7-1).
fn eeprom() -> Case {
    let mut case = Case::new("a write to the EEPROM");
    for (mode, micros) in [(0, 3_400), (1, 1_800), (2, 1_800)] {
        let main = [
            vec![sbi(DDRB, 5)],
            put(0x53, 1),
            // The mode, and to be told when it is over. Up to cycle 11.
            put(0x3f, mode << 4 | 0x08),
            // EEMPE and EEPE: it begins at cycle 15.
            vec![sbi(EECR, 2), sbi(EECR, 1), SEI, SLEEP, rjmp(-1)],
        ]
        .concat();
        let handler = [sbi(PINB, 5), cbi(EECR, 3), RETI];
        let trace = follow(&program(&main, EE_READY, &handler), Vec::new(), 60_000);
        // 8 cycles to the vector, 3 of its jump, 2 of SBI.
        let said = 15 + micros * 16 + 13;
        let found = flips(&trace, pb(5)).first().copied();
        same(&mut case, found, said, || format!("EEPM {mode}"));
    }
    case
}

/// INT0 going low in each sleep: what the crystal takes to start, 16 384
/// cycles as an Uno is fused (table 8-4), six where it was left running
/// (9.7 and 9.8), and nothing where the clock never stopped.
fn waking() -> Case {
    let mut case = Case::new("waking from each sleep");
    for (depth, name, starts) in [
        (0x01, "idle", 0),
        (0x03, "ADC noise reduction", 0),
        (0x05, "power-down", 16_384),
        (0x07, "power-save", 16_384),
        (0x0d, "standby", 6),
        (0x0f, "extended standby", 6),
    ] {
        let main = [
            vec![sbi(DDRB, 5)],
            put(0x53, depth),
            put(0x3d, 1),
            vec![SEI, SLEEP, rjmp(-1)],
        ]
        .concat();
        // Its level would ask again and again.
        let handler = [out(EIMSK, 1), sbi(PINB, 5), RETI];
        let program = program(&main, INT0, &handler);
        for at in 1_000..1_008 {
            let inputs = vec![volts(0, pd(2), 5.0), volts(at, pd(2), 0.0)];
            let trace = follow(&program, inputs, 20_000);
            let found = flips(&trace, pb(5)).first().copied();
            // 4 to wake, 4 to the vector, 3 of its jump, 1 and 2 there.
            let said = at + starts + 14;
            same(&mut case, found, said, || format!("{name}, at {at}"));
        }
    }
    case
}

/// "To enter any of the sleep modes, the SE bit in SMCR must be written to
/// logic one": without it SLEEP is a cycle of nothing.
fn refusing_to_sleep() -> Case {
    let mut case = Case::new("SLEEP that is not let sleep");
    let main = [sbi(DDRB, 5), SLEEP, sbi(PINB, 5), rjmp(-1)];
    let trace = follow(&program(&main, WDT, &[RETI]), Vec::new(), 100);
    let found = flips(&trace, pb(5)).first().copied();
    same(&mut case, found, 8, || "SE at zero".to_owned());
    case
}
