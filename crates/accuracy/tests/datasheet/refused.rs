//! What the chip does and this engine does not: a program that asks for any of
//! it is stopped and told what it was, and never goes on with a wrong answer.

use super::*;
use crate::asm::{serial::*, *};

#[test]
fn what_is_not_simulated_says_so_and_stops() {
    let with = |first: Vec<u16>, last: Vec<u16>| [first, last].concat();
    let cases = [
        ("timer 2 on a watch crystal", put(0xb6, 0x20)),
        ("the noise canceler of the capture", put(TCCR1B, 0x81)),
        ("the timers held together by TSM", put(0x43, 0x80)),
        ("a timer turned off in PRR", put(PRR, 0x20)),
        ("the serial port turned off in PRR", put(PRR, 0x02)),
        ("the SPI turned off in PRR", put(PRR, 0x04)),
        (
            "I2C turned off in PRR",
            with(put(PRR, 0x80), put(TWCR, 0x04)),
        ),
        (
            "the converter turned off in PRR",
            with(put(ADCSRA, 0x80), put(PRR, 0x01)),
        ),
        ("the interrupt vectors moved", put(0x55, 0x02)),
        (
            "a conversion started by the comparator",
            with(put(ADCSRB, 1), put(ADCSRA, 0xa0)),
        ),
        (
            "a conversion started by INT0",
            with(put(ADCSRB, 2), put(ADCSRA, 0xa0)),
        ),
        (
            "a conversion started by a capture",
            with(put(ADCSRB, 7), put(ADCSRA, 0xa0)),
        ),
        (
            "the temperature of the chip",
            with(put(ADMUX, 0xc8), put(ADCSRA, 0xc0)),
        ),
        ("the serial port with a clock", put(UCSR0C, 0x46)),
        ("the serial port as an SPI", put(UCSR0C, 0xc6)),
        ("the serial port among many", put(UCSR0A, 0x01)),
        ("the SPI as a slave", put(0x4c, 0x40)),
        ("the BREAK of a debugger", vec![BREAK]),
        ("SPM outside the bootloader", vec![SPM]),
        (
            "a sleep in the middle of a frame",
            [
                put(UCSR0B, 0x08),
                put(0x53, 0x05),
                put(UDR0, 0x55),
                vec![SLEEP],
            ]
            .concat(),
        ),
    ]
    .map(|(name, mut main)| {
        main.push(rjmp(-1));
        let mut case = Case::new(name);
        let stopped = tried(&program(&main, WDT, &[RETI]), Vec::new(), 1_000);
        let is_told = stopped
            .as_ref()
            .is_err_and(|error| error.starts_with("not simulated: "));
        case.saw(is_told, 0.0, || format!("{:?}", stopped.err()));
        case
    });
    keep("not-simulated", Unit::Cycles, cases.into(), &[]);
}
