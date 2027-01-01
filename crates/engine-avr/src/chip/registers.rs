//! Registers that more than one chip has, by the thing they are of.

use super::{Reg, Register};

pub(super) const OUTSIDE: &str = "the external interrupts";
pub(super) const CHANGES: &str = "the pin change interrupts";
pub(super) const CONVERTER: &str = "the analog converter";
const PLAIN: &str = "a register for the program's own use";
const EEPROM: &str = "the EEPROM";
const SPI: &str = "the SPI";
const COMPARATOR: &str = "the analog comparator";
const TWI: &str = "the two-wire interface";
const STACK: &str = "the stack";

/// Registers one after the other: what they are of, the address they are
/// counted from, and each by how far it is from there.
macro_rules! block {
    ($of:expr, from $first:expr, { $($by:literal: $name:expr => $reg:expr,)* }) => {
        &[$(($first + $by, $name, $of, $reg)),*]
    };
}

/// `PINx`, `DDRx` and `PORTx`: the letter, the address of the first, and the
/// number of the port.
macro_rules! port {
    ($letter:literal, $at:literal, $n:literal) => {
        block!(concat!("port ", $letter), from $at, {
            0: concat!("PIN", $letter) => Reg::Pins($n),
            1: concat!("DDR", $letter) => Reg::Direction($n),
            2: concat!("PORT", $letter) => Reg::Port($n),
        })
    };
}

/// The flags and the mask of a timer, which are next to those of the others.
macro_rules! timer {
    ($n:literal) => {
        block!(concat!("timer ", $n), from $n, {
            0x35: concat!("TIFR", $n) => Reg::TimerFlags($n),
            0x6e: concat!("TIMSK", $n) => Reg::TimerMask($n),
        })
    };
}

/// The rest of a timer of 8 bits.
macro_rules! narrow {
    ($n:literal, $at:literal) => {
        block!(concat!("timer ", $n), from $at, {
            0: concat!("TCCR", $n, "A") => Reg::Timer($n, 0),
            1: concat!("TCCR", $n, "B") => Reg::Timer($n, 1),
            2: concat!("TCNT", $n) => Reg::Timer($n, 2),
            3: concat!("OCR", $n, "A") => Reg::Timer($n, 3),
            4: concat!("OCR", $n, "B") => Reg::Timer($n, 4),
        })
    };
}

/// And of one of 16, whose fourth address is empty.
macro_rules! wide {
    ($n:literal, $at:literal) => {
        block!(concat!("timer ", $n), from $at, {
            0: concat!("TCCR", $n, "A") => Reg::Timer($n, 0),
            1: concat!("TCCR", $n, "B") => Reg::Timer($n, 1),
            2: concat!("TCCR", $n, "C") => Reg::Timer($n, 2),
            4: concat!("TCNT", $n, "L") => Reg::Timer($n, 4),
            5: concat!("TCNT", $n, "H") => Reg::Timer($n, 5),
            6: concat!("ICR", $n, "L") => Reg::Timer($n, 6),
            7: concat!("ICR", $n, "H") => Reg::Timer($n, 7),
            8: concat!("OCR", $n, "AL") => Reg::Timer($n, 8),
            9: concat!("OCR", $n, "AH") => Reg::Timer($n, 9),
            10: concat!("OCR", $n, "BL") => Reg::Timer($n, 10),
            11: concat!("OCR", $n, "BH") => Reg::Timer($n, 11),
        })
    };
}

/// The third output of a timer of 16 bits, on a chip whose timers have three.
macro_rules! third {
    ($n:literal, $at:literal) => {
        block!(concat!("timer ", $n), from $at, {
            0: concat!("OCR", $n, "CL") => Reg::Timer($n, 12),
            1: concat!("OCR", $n, "CH") => Reg::Timer($n, 13),
        })
    };
}

/// A serial port, whose fourth address is empty.
macro_rules! serial {
    ($n:literal, $at:literal) => {
        block!(concat!("serial port ", $n), from $at, {
            0: concat!("UCSR", $n, "A") => Reg::Serial($n, 0),
            1: concat!("UCSR", $n, "B") => Reg::Serial($n, 1),
            2: concat!("UCSR", $n, "C") => Reg::Serial($n, 2),
            4: concat!("UBRR", $n, "L") => Reg::Serial($n, 4),
            5: concat!("UBRR", $n, "H") => Reg::Serial($n, 5),
            6: concat!("UDR", $n) => Reg::Serial($n, 6),
        })
    };
}

pub(super) use {block, narrow, port, serial, third, timer, wide};

/// Registers a chip has that nothing here simulates yet: using one stops the
/// program, which is told its name. `N` is how many there are.
pub(super) const fn later<const N: usize>(all: &[&[Register]]) -> [Register; N] {
    let mut named = [(0, "", "", Reg::Unknown); N];
    let (mut n, mut count) = (0, 0);
    while n < all.len() {
        let mut m = 0;
        while m < all[n].len() {
            let (at, name, of, _) = all[n][m];
            named[count] = (at, name, of, Reg::Unknown);
            (m, count) = (m + 1, count + 1);
        }
        n += 1;
    }
    assert!(count == N);
    named
}

/// What is at the same address in every chip of the family.
pub(super) const COMMON: &[Register] = &[
    (0x3b, "PCIFR", CHANGES, Reg::ChangeFlags),
    (0x3c, "EIFR", OUTSIDE, Reg::OutsideFlags),
    (0x3e, "GPIOR0", PLAIN, Reg::Kept(0xff)),
    (0x3f, "EECR", EEPROM, Reg::Eeprom(0)),
    (0x40, "EEDR", EEPROM, Reg::Eeprom(1)),
    (0x41, "EEARL", EEPROM, Reg::Eeprom(2)),
    (0x42, "EEARH", EEPROM, Reg::Eeprom(3)),
    (
        0x43,
        "GTCCR",
        "the prescalers of the timers",
        Reg::Prescalers,
    ),
    (0x4a, "GPIOR1", PLAIN, Reg::Kept(0xff)),
    (0x4b, "GPIOR2", PLAIN, Reg::Kept(0xff)),
    (0x4c, "SPCR", SPI, Reg::Spi(0)),
    (0x4d, "SPSR", SPI, Reg::Spi(1)),
    (0x4e, "SPDR", SPI, Reg::Spi(2)),
    (0x50, "ACSR", COMPARATOR, Reg::Comparator),
    (0x53, "SMCR", "the sleep modes", Reg::Kept(0x0f)),
    (0x54, "MCUSR", "the cause of the last reset", Reg::Cause),
    (
        0x55,
        "MCUCR",
        "the pull-ups and the interrupt vectors",
        Reg::Control,
    ),
    (
        0x57,
        "SPMCSR",
        "the program writing to its own flash",
        Reg::Page,
    ),
    (0x5d, "SPL", STACK, Reg::StackLow),
    (0x5e, "SPH", STACK, Reg::StackHigh),
    (0x5f, "SREG", "the flags", Reg::Flags),
    (0x60, "WDTCSR", "the watchdog", Reg::Watchdog),
    (
        0x61,
        "CLKPR",
        "the clock divided for the whole chip",
        Reg::Unknown,
    ),
    (
        0x66,
        "OSCCAL",
        "the tuning of the internal oscillator",
        Reg::Unknown,
    ),
    (0x68, "PCICR", CHANGES, Reg::Kept(0x07)),
    (0x6b, "PCMSK0", CHANGES, Reg::Kept(0xff)),
    (0x6d, "PCMSK2", CHANGES, Reg::Kept(0xff)),
    // These two only turn input buffers off, to save power.
    (0x7e, "DIDR0", CONVERTER, Reg::Kept(0xff)),
    (0x7f, "DIDR1", COMPARATOR, Reg::Kept(0x03)),
    (0xb6, "ASSR", "timer 2", Reg::Crystal),
    (0xb8, "TWBR", TWI, Reg::Bus(0)),
    (0xb9, "TWSR", TWI, Reg::Bus(1)),
    (0xba, "TWAR", TWI, Reg::Bus(2)),
    (0xbb, "TWDR", TWI, Reg::Bus(3)),
    (0xbc, "TWCR", TWI, Reg::Bus(4)),
    (0xbd, "TWAMR", TWI, Reg::Bus(5)),
];

/// The converter.
pub(super) const CONVERTING: &[Register] = block!(CONVERTER, from 0x78, {
    0: "ADCL" => Reg::Converter(0),
    1: "ADCH" => Reg::Converter(1),
    2: "ADCSRA" => Reg::Converter(2),
    3: "ADCSRB" => Reg::Converter(3),
    4: "ADMUX" => Reg::Converter(4),
});
