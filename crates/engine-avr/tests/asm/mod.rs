//! A few instructions and registers of the `ATmega328P`, to write test
//! programs by hand: each can be counted, cycle by cycle.
#![allow(dead_code)]

// Registers, as IN and OUT name them.
pub(crate) const DDRB: u16 = 0x04;
pub(crate) const PORTB: u16 = 0x05;
pub(crate) const PINB: u16 = 0x03;
pub(crate) const DDRC: u16 = 0x07;
pub(crate) const PORTC: u16 = 0x08;
pub(crate) const PIND: u16 = 0x09;
pub(crate) const DDRD: u16 = 0x0a;
pub(crate) const PORTD: u16 = 0x0b;
pub(crate) const TIFR0: u16 = 0x15;
pub(crate) const TIFR1: u16 = 0x16;
pub(crate) const PCIFR: u16 = 0x1b;
pub(crate) const EIMSK: u16 = 0x1d;
pub(crate) const EECR: u16 = 0x1f;
pub(crate) const EEDR: u16 = 0x20;
pub(crate) const EEARL: u16 = 0x21;
pub(crate) const EEARH: u16 = 0x22;
pub(crate) const TCCR0A: u16 = 0x24;
pub(crate) const TCCR0B: u16 = 0x25;
pub(crate) const TCNT0: u16 = 0x26;
pub(crate) const OCR0A: u16 = 0x27;
pub(crate) const OCR0B: u16 = 0x28;
pub(crate) const ACSR: u16 = 0x30;
pub(crate) const SPCR: u16 = 0x2c;
pub(crate) const SPSR: u16 = 0x2d;
pub(crate) const SPDR: u16 = 0x2e;
pub(crate) const SMCR: u16 = 0x33;
pub(crate) const MCUSR: u16 = 0x34;
pub(crate) const MCUCR: u16 = 0x35;
pub(crate) const SPMCSR: u16 = 0x37;
// And those further up, which only LDS and STS reach.
pub(crate) const WDTCSR: u16 = 0x60;
pub(crate) const PRR: u16 = 0x64;
pub(crate) const PCICR: u16 = 0x68;
pub(crate) const EICRA: u16 = 0x69;
pub(crate) const PCMSK0: u16 = 0x6b;
pub(crate) const PCMSK2: u16 = 0x6d;
pub(crate) const TIMSK0: u16 = 0x6e;
pub(crate) const TIMSK1: u16 = 0x6f;
pub(crate) const TIMSK2: u16 = 0x70;
pub(crate) const ADCL: u16 = 0x78;
pub(crate) const ADCH: u16 = 0x79;
pub(crate) const ADCSRA: u16 = 0x7a;
pub(crate) const ADCSRB: u16 = 0x7b;
pub(crate) const ADMUX: u16 = 0x7c;
pub(crate) const TCCR1A: u16 = 0x80;
pub(crate) const TCCR1B: u16 = 0x81;
pub(crate) const TCNT1L: u16 = 0x84;
pub(crate) const TCNT1H: u16 = 0x85;
pub(crate) const ICR1L: u16 = 0x86;
pub(crate) const ICR1H: u16 = 0x87;
pub(crate) const OCR1AL: u16 = 0x88;
pub(crate) const OCR1AH: u16 = 0x89;
pub(crate) const OCR1BL: u16 = 0x8a;
pub(crate) const OCR1BH: u16 = 0x8b;
pub(crate) const TCCR2A: u16 = 0xb0;
pub(crate) const TCCR2B: u16 = 0xb1;
pub(crate) const OCR2A: u16 = 0xb3;
pub(crate) const OCR2B: u16 = 0xb4;
pub(crate) const TWBR: u16 = 0xb8;
pub(crate) const TWSR: u16 = 0xb9;
pub(crate) const TWAR: u16 = 0xba;
pub(crate) const TWDR: u16 = 0xbb;
pub(crate) const TWCR: u16 = 0xbc;
pub(crate) const TWAMR: u16 = 0xbd;

// Vectors, counted from the reset's 0.
pub(crate) const INT0: usize = 1;
pub(crate) const INT1: usize = 2;
pub(crate) const PCINT0: usize = 3;
pub(crate) const PCINT2: usize = 5;
pub(crate) const WDT: usize = 6;
pub(crate) const TIMER2_OVF: usize = 9;
pub(crate) const TIMER1_CAPT: usize = 10;
pub(crate) const TIMER1_COMPA: usize = 11;
pub(crate) const TIMER1_COMPB: usize = 12;
pub(crate) const TIMER1_OVF: usize = 13;
pub(crate) const TIMER0_COMPA: usize = 14;
pub(crate) const TIMER0_OVF: usize = 16;
pub(crate) const SPI_STC: usize = 17;
pub(crate) const ADC: usize = 21;
pub(crate) const EE_READY: usize = 22;
pub(crate) const ANALOG_COMP: usize = 23;
pub(crate) const TWI: usize = 24;

pub(crate) const NOP: u16 = 0x0000;
pub(crate) const SEI: u16 = 0x9478;
pub(crate) const CLI: u16 = 0x94f8;
pub(crate) const RETI: u16 = 0x9518;
pub(crate) const SLEEP: u16 = 0x9588;
pub(crate) const WDR: u16 = 0x95a8;
pub(crate) const BREAK: u16 = 0x9598;
pub(crate) const SPM: u16 = 0x95e8;
pub(crate) const IJMP: u16 = 0x9409;

pub(crate) fn ldi(d: u16, k: u16) -> u16 {
    0xe000 | (k >> 4) << 8 | (d - 16) << 4 | k & 0x0f
}

pub(crate) fn out(a: u16, r: u16) -> u16 {
    0xb800 | (a >> 4) << 9 | r << 4 | a & 0x0f
}

pub(crate) fn inp(d: u16, a: u16) -> u16 {
    0xb000 | (a >> 4) << 9 | d << 4 | a & 0x0f
}

pub(crate) fn sbi(a: u16, bit: u16) -> u16 {
    0x9a00 | a << 3 | bit
}

pub(crate) fn cbi(a: u16, bit: u16) -> u16 {
    0x9800 | a << 3 | bit
}

pub(crate) fn sbis(a: u16, bit: u16) -> u16 {
    0x9b00 | a << 3 | bit
}

/// Skips the next instruction if a bit of an I/O register is clear.
pub(crate) fn sbic(a: u16, bit: u16) -> u16 {
    0x9900 | a << 3 | bit
}

/// Takes `k` from the pair of registers that starts at `d`: 24, 26, 28 or 30.
pub(crate) fn sbiw(d: u16, k: u16) -> u16 {
    0x9700 | (k >> 4) << 6 | ((d - 24) / 2) << 4 | k & 0x0f
}

/// Skips the next instruction if a bit of a register is set.
pub(crate) fn sbrs(r: u16, bit: u16) -> u16 {
    0xfe00 | r << 4 | bit
}

/// Or if it is clear.
pub(crate) fn sbrc(r: u16, bit: u16) -> u16 {
    0xfc00 | r << 4 | bit
}

pub(crate) fn inc(d: u16) -> u16 {
    0x9403 | d << 4
}

pub(crate) fn dec(d: u16) -> u16 {
    0x940a | d << 4
}

/// Back or forth by `k` words from the instruction after it.
pub(crate) fn rjmp(k: i16) -> u16 {
    0xc000 | k.cast_unsigned() & 0x0fff
}

pub(crate) fn brne(k: i16) -> u16 {
    0xf401 | (k.cast_unsigned() & 0x7f) << 3
}

/// Two words.
pub(crate) fn sts(k: u16, r: u16) -> [u16; 2] {
    [0x9200 | r << 4, k]
}

pub(crate) fn lds(d: u16, k: u16) -> [u16; 2] {
    [0x9000 | d << 4, k]
}

/// Where `main` begins: after the 26 vectors, of two words each.
pub(crate) const MAIN: usize = 52;

/// A program as avr-gcc lays it out: the reset vector jumps to `main`, which
/// starts at cycle 3, and the vector named to `handler`. Any other interrupt
/// stops the run at an instruction that does not exist.
pub(crate) fn program(main: &[u16], vector: usize, handler: &[u16]) -> Vec<u16> {
    let mut words = vec![0xffff; MAIN];
    let jump = |to: usize| [0x940c, u16::try_from(to).unwrap()];
    words[..2].copy_from_slice(&jump(MAIN));
    words[2 * vector..2 * vector + 2].copy_from_slice(&jump(MAIN + main.len()));
    words.extend(main);
    words.extend(handler);
    words
}

/// The same with a handler at each of the vectors named, one after another
/// after `main`.
pub(crate) fn vectored(main: &[u16], handlers: &[(usize, &[u16])]) -> Vec<u16> {
    let mut words = vec![0xffff; MAIN];
    let jump = |to: usize| [0x940c, u16::try_from(to).unwrap()];
    words[..2].copy_from_slice(&jump(MAIN));
    words.extend(main);
    for (vector, handler) in handlers {
        let at = words.len();
        words[2 * vector..2 * vector + 2].copy_from_slice(&jump(at));
        words.extend(*handler);
    }
    words
}

/// Words in a row, from instructions of one word and of two.
macro_rules! words {
    ($($part:expr),* $(,)?) => {{
        let mut words: Vec<u16> = Vec::new();
        $(words.extend($crate::asm::Words::from($part).0);)*
        words
    }};
}

pub(crate) use words;

pub(crate) struct Words(pub(crate) Vec<u16>);

impl From<u16> for Words {
    fn from(word: u16) -> Self {
        Self(vec![word])
    }
}

impl From<[u16; 2]> for Words {
    fn from(words: [u16; 2]) -> Self {
        Self(words.to_vec())
    }
}

impl From<Vec<u16>> for Words {
    fn from(words: Vec<u16>) -> Self {
        Self(words)
    }
}

pub(crate) mod mega;
pub(crate) mod serial;
