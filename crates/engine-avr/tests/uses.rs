//! What the program does with each pin is told from outside, whichever way it
//! asks: a bit of a port, a port read whole and masked, as `digitalRead` does,
//! the converter, an interrupt.

use protobench_contracts::{Engine, Hertz, PinId, Span, Time, Volt};
use protobench_engine_avr::{Atmega328p, PinUse, Reads, pb, pc, pd};

mod asm;
use asm::*;

/// `ld r24, Z`.
const LD_R24_Z: u16 = 0x8180;
/// `rjmp .-2`.
const FOREVER: u16 = 0xcfff;

fn and(d: u16, r: u16) -> u16 {
    0x2000 | (r >> 4) << 9 | d << 4 | r & 0x0f
}

fn andi(d: u16, k: u16) -> u16 {
    0x7000 | (k >> 4) << 8 | (d - 16) << 4 | k & 0x0f
}

fn lsr(d: u16) -> u16 {
    0x9406 | d << 4
}

/// A chip that ran this for a millisecond, with nothing on its pins.
fn ran(program: &[u16]) -> Atmega328p {
    let clock = Hertz::new(16_000_000).unwrap();
    let mut program = program.to_vec();
    program.push(FOREVER);
    let mut chip = Atmega328p::new(&program, clock, Volt(5.0)).unwrap();
    let until = Time::ZERO + Span::from_ms(1);
    let mut out = Vec::new();
    while chip.now() < until {
        chip.advance(until, &mut out).unwrap();
    }
    chip
}

/// The pins of a port the program is known to look at.
fn read(chip: &Atmega328p, first: PinId) -> Vec<u16> {
    let is_read = |n: &u16| chip.pin_use(PinId(first.0 + n)).reads == Reads::Yes;
    (0..8).filter(is_read).collect()
}

#[test]
fn a_program_that_does_nothing_uses_no_pin() {
    let chip = ran(&[]);
    for pin in 0..23 {
        let does = chip.pin_use(PinId(pin));
        assert_eq!(does, PinUse::default());
        assert!(!does.is_used());
    }
}

#[test]
fn what_a_pin_is_and_what_it_was_are_told_apart() {
    // Pin 9 an output, and an input again; pin 8 one that stays; pin 2 pulled
    // up.
    let chip = ran(&[
        sbi(DDRB, 1),
        cbi(DDRB, 1),
        sbi(DDRB, 0),
        sbi(PORTB, 0),
        sbi(PORTD, 2),
    ]);
    let (was, is, up) = (
        chip.pin_use(pb(1)),
        chip.pin_use(pb(0)),
        chip.pin_use(pd(2)),
    );
    assert!(was.was_output && !was.is_output && !was.was_raised);
    assert!(is.is_output && is.was_output && is.was_raised && !is.is_pulled_up);
    assert!(up.is_pulled_up && !up.was_output && up.is_used());
}

#[test]
fn the_pin_a_program_reads_is_found_in_what_it_does_with_the_port() {
    // One bit asked for by itself.
    assert_eq!(read(&ran(&[sbic(PIND, 2), NOP]), pd(0)), [2]);
    // The port, and a mask known when it was compiled.
    assert_eq!(read(&ran(&[inp(24, PIND), andi(24, 0x10)]), pd(0)), [4]);
    // Shifted down first: bits 2 and 3.
    let shifted = [inp(24, PIND), lsr(24), lsr(24), andi(24, 0x03)];
    assert_eq!(read(&ran(&shifted), pd(0)), [2, 3]);
    // By a pointer, and a mask in a register, on either side: digitalRead.
    for masked in [and(24, 18), and(18, 24)] {
        let program = [
            ldi(30, 0x29),
            ldi(31, 0),
            ldi(18, 0x80),
            LD_R24_Z,
            ldi(25, 0),
            masked,
        ];
        let chip = ran(&program);
        assert_eq!(read(&chip, pd(0)), [7]);
        assert_eq!(chip.pin_use(pd(6)).reads, Reads::No);
        assert_eq!(chip.pin_use(pb(7)).reads, Reads::No);
    }
}

#[test]
fn a_port_kept_whole_says_nothing_sure_of_its_pins() {
    // It goes to a variable.
    let chip = ran(&[inp(24, PIND), 0x9380, 0x0100]);
    assert_eq!(read(&chip, pd(0)), []);
    assert_eq!(chip.pin_use(pd(3)).reads, Reads::Perhaps);
    assert!(chip.pin_use(pd(3)).is_used());
    assert_eq!(chip.pin_use(pb(3)).reads, Reads::No);
    // Of one that looks at a bit and keeps the rest, only that bit is sure.
    let chip = ran(&[inp(24, PIND), sbrs(24, 5), NOP]);
    assert_eq!(read(&chip, pd(0)), [5]);
    assert_eq!(chip.pin_use(pd(3)).reads, Reads::Perhaps);
}

#[test]
fn what_is_measured_or_waited_for_is_used_too() {
    // ADMUX = AVcc and A3; ADCSRA = on, start.
    let chip = ran(&words![
        ldi(16, 0x43),
        sts(ADMUX, 16),
        ldi(16, 0xc7),
        sts(ADCSRA, 16),
    ]);
    let measured = |n| chip.pin_use(pc(n)).is_measured;
    assert_eq!(
        [0, 1, 2, 3, 4, 5].map(measured),
        [false, false, false, true, false, false]
    );
    assert!(!chip.pin_use(pb(3)).is_measured && !chip.pin_use(pd(3)).is_measured);
    // INT1 is on pin 3.
    let chip = ran(&[ldi(16, 2), out(EIMSK, 16)]);
    assert_eq!(read(&chip, pd(0)), [3]);
}

#[test]
fn a_bus_has_its_pins_for_as_long_as_it_is_on() {
    // TWCR = TWEN.
    let chip = ran(&words![ldi(16, 0x04), sts(TWCR, 16)]);
    let is_on_bus = |pin| chip.pin_use(pin).is_on_bus;
    assert_eq!([pc(3), pc(4), pc(5)].map(is_on_bus), [false, true, true]);
    assert!(![pb(3), pb(5), pd(0), pd(1)].into_iter().any(is_on_bus));
}
