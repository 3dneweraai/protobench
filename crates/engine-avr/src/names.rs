//! The names of the chip's registers, for a refusal to say which one it was.

/// The name the datasheet gives the I/O register at `at`, and what it belongs
/// to. `None` where the chip has no register.
pub(crate) fn register(at: u16) -> Option<(&'static str, &'static str)> {
    const PORTS: [&str; 3] = ["port B", "port C", "port D"];
    const TIMERS: [&str; 3] = ["timer 0", "timer 1", "timer 2"];
    let (pins, outside, plain) = (
        "the pin change interrupts",
        "the external interrupts",
        "a register for the program's own use",
    );
    let (eeprom, spi, sleep) = ("the EEPROM", "the SPI", "the sleep modes");
    let (converter, comparator) = ("the analog converter", "the analog comparator");
    let (twi, serial, stack) = ("the two-wire interface", "the serial port", "the stack");
    Some(match at {
        0x23 => ("PINB", PORTS[0]),
        0x24 => ("DDRB", PORTS[0]),
        0x25 => ("PORTB", PORTS[0]),
        0x26 => ("PINC", PORTS[1]),
        0x27 => ("DDRC", PORTS[1]),
        0x28 => ("PORTC", PORTS[1]),
        0x29 => ("PIND", PORTS[2]),
        0x2a => ("DDRD", PORTS[2]),
        0x2b => ("PORTD", PORTS[2]),
        0x35 => ("TIFR0", TIMERS[0]),
        0x36 => ("TIFR1", TIMERS[1]),
        0x37 => ("TIFR2", TIMERS[2]),
        0x3b => ("PCIFR", pins),
        0x3c => ("EIFR", outside),
        0x3d => ("EIMSK", outside),
        0x3e => ("GPIOR0", plain),
        0x3f => ("EECR", eeprom),
        0x40 => ("EEDR", eeprom),
        0x41 => ("EEARL", eeprom),
        0x42 => ("EEARH", eeprom),
        0x43 => ("GTCCR", "the prescalers of the timers"),
        0x44 => ("TCCR0A", TIMERS[0]),
        0x45 => ("TCCR0B", TIMERS[0]),
        0x46 => ("TCNT0", TIMERS[0]),
        0x47 => ("OCR0A", TIMERS[0]),
        0x48 => ("OCR0B", TIMERS[0]),
        0x4a => ("GPIOR1", plain),
        0x4b => ("GPIOR2", plain),
        0x4c => ("SPCR", spi),
        0x4d => ("SPSR", spi),
        0x4e => ("SPDR", spi),
        0x50 => ("ACSR", comparator),
        0x53 => ("SMCR", sleep),
        0x54 => ("MCUSR", "the cause of the last reset"),
        0x55 => ("MCUCR", "the pull-ups and the interrupt vectors"),
        0x57 => ("SPMCSR", "the program writing to its own flash"),
        0x5d => ("SPL", stack),
        0x5e => ("SPH", stack),
        0x5f => ("SREG", "the flags"),
        0x60 => ("WDTCSR", "the watchdog"),
        0x61 => ("CLKPR", "the clock divided for the whole chip"),
        0x64 => ("PRR", "power reduction"),
        0x66 => ("OSCCAL", "the tuning of the internal oscillator"),
        0x68 => ("PCICR", pins),
        0x69 => ("EICRA", outside),
        0x6b => ("PCMSK0", pins),
        0x6c => ("PCMSK1", pins),
        0x6d => ("PCMSK2", pins),
        0x6e => ("TIMSK0", TIMERS[0]),
        0x6f => ("TIMSK1", TIMERS[1]),
        0x70 => ("TIMSK2", TIMERS[2]),
        0x78 => ("ADCL", converter),
        0x79 => ("ADCH", converter),
        0x7a => ("ADCSRA", converter),
        0x7b => ("ADCSRB", converter),
        0x7c => ("ADMUX", converter),
        0x7e => ("DIDR0", converter),
        0x7f => ("DIDR1", comparator),
        0x80 => ("TCCR1A", TIMERS[1]),
        0x81 => ("TCCR1B", TIMERS[1]),
        0x82 => ("TCCR1C", TIMERS[1]),
        0x84 => ("TCNT1L", TIMERS[1]),
        0x85 => ("TCNT1H", TIMERS[1]),
        0x86 => ("ICR1L", TIMERS[1]),
        0x87 => ("ICR1H", TIMERS[1]),
        0x88 => ("OCR1AL", TIMERS[1]),
        0x89 => ("OCR1AH", TIMERS[1]),
        0x8a => ("OCR1BL", TIMERS[1]),
        0x8b => ("OCR1BH", TIMERS[1]),
        0xb0 => ("TCCR2A", TIMERS[2]),
        0xb1 => ("TCCR2B", TIMERS[2]),
        0xb2 => ("TCNT2", TIMERS[2]),
        0xb3 => ("OCR2A", TIMERS[2]),
        0xb4 => ("OCR2B", TIMERS[2]),
        0xb6 => ("ASSR", TIMERS[2]),
        0xb8 => ("TWBR", twi),
        0xb9 => ("TWSR", twi),
        0xba => ("TWAR", twi),
        0xbb => ("TWDR", twi),
        0xbc => ("TWCR", twi),
        0xbd => ("TWAMR", twi),
        0xc0 => ("UCSR0A", serial),
        0xc1 => ("UCSR0B", serial),
        0xc2 => ("UCSR0C", serial),
        0xc4 => ("UBRR0L", serial),
        0xc5 => ("UBRR0H", serial),
        0xc6 => ("UDR0", serial),
        _ => return None,
    })
}

/// A register nothing here simulates, read or written: `doing` is "read of"
/// or "write to".
pub(crate) fn unknown(doing: &str, at: u16) -> String {
    match register(at) {
        Some((name, of)) => format!("{doing} {name}, of {of}, at {at:#04x}"),
        None => format!("{doing} the I/O address {at:#04x}, where the chip has no register"),
    }
}

/// What a write asked for that is not simulated, with the register it was
/// written to.
pub(crate) fn written(what: &str, at: u16) -> String {
    match register(at) {
        Some((name, _)) => format!("{what}, written to {name} at {at:#04x}"),
        None => what.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_register_is_told_by_its_name_what_it_is_of_and_where_it_is() {
        assert_eq!(
            unknown("write to", 0x57),
            "write to SPMCSR, of the program writing to its own flash, at 0x57"
        );
        assert_eq!(
            unknown("read of", 0x61),
            "read of CLKPR, of the clock divided for the whole chip, at 0x61"
        );
        assert_eq!(
            unknown("write to", 0x83),
            "write to the I/O address 0x83, where the chip has no register"
        );
        assert_eq!(
            written("timer 0 in mode 4, which the chip has not", 0x45),
            "timer 0 in mode 4, which the chip has not, written to TCCR0B at 0x45"
        );
    }

    #[test]
    fn every_register_of_the_datasheet_has_a_name_and_no_other_address_has() {
        // The gaps of the register summary, from 0x23 to 0xC6.
        let named = (0x20..0x100).filter(|at| register(*at).is_some()).count();
        assert_eq!(named, 87);
        for at in [
            0x20, 0x2c, 0x38, 0x49, 0x4f, 0x56, 0x62, 0x83, 0xb5, 0xc3, 0xff,
        ] {
            assert_eq!(register(at), None, "{at:#04x}");
        }
        // No name twice.
        let mut names: Vec<_> = (0x20..0x100).filter_map(register).map(|r| r.0).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 87);
    }
}
