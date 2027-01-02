//! The `ATmega328P`, the chip of an Arduino Uno.

use super::{
    Channel, Chip, Group, Item, Measured, Reach, Reg, Register, Scale, SerialPins, Side, SpiPins,
    Spot, TwiPins, Vector,
    registers::{CHANGES, COMMON, CONVERTING, OUTSIDE, block, narrow, port, timer, wide},
};
use crate::{
    adc::BANDGAP,
    timer::{ICF, OCF, TOV},
    uart::{RXC, TXC, UDRE},
};

#[derive(Debug, Clone, Copy)]
pub(crate) struct M328p;

const B: usize = 0;
const C: usize = 1;
const D: usize = 2;

const SERIAL: &str = "the serial port";

/// What it has and the others have elsewhere, or with other bits.
const OWN: &[Register] = &[
    (0x3d, "EIMSK", OUTSIDE, Reg::Kept(0x03)),
    (0x64, "PRR", "power reduction", Reg::Savings),
    (0x69, "EICRA", OUTSIDE, Reg::Kept(0x0f)),
    // Port C has no eighth pin.
    (0x6c, "PCMSK1", CHANGES, Reg::Kept(0x7f)),
    (0xc0, "UCSR0A", SERIAL, Reg::Serial(0, 0)),
    (0xc1, "UCSR0B", SERIAL, Reg::Serial(0, 1)),
    (0xc2, "UCSR0C", SERIAL, Reg::Serial(0, 2)),
    (0xc4, "UBRR0L", SERIAL, Reg::Serial(0, 4)),
    (0xc5, "UBRR0H", SERIAL, Reg::Serial(0, 5)),
    (0xc6, "UDR0", SERIAL, Reg::Serial(0, 6)),
];

impl Chip for M328p {
    const NAME: &'static str = "atmega328p";
    const BOARD: &'static str = "an Uno";
    const SIGNATURE: [u8; 3] = [0x1e, 0x95, 0x0f];

    const FLASH: usize = 16 * 1024;
    type Address = u16;
    const PAGE: usize = 64;
    type Page<T: Item> = [T; Self::PAGE];
    /// The last 4 KB.
    const RESIDENT: usize = 0x3800;
    /// The last 512 bytes, as an Uno is fused.
    const BOOT: usize = 0x3f00;

    type Data = [u8; 0x900];
    const RAM: u16 = 0x100;
    const END: u16 = 0x900;
    const STACK: u16 = 0x0fff;
    type Eeprom = [u8; 1024];
    const EEPROM: u16 = 0x03ff;

    const REGISTERS: &'static [&'static [Register]] = &[
        port!("B", 0x23, 0),
        port!("C", 0x26, 1),
        port!("D", 0x29, 2),
        timer!(0),
        timer!(1),
        timer!(2),
        narrow!(0, 0x44),
        wide!(1, 0x80),
        narrow!(2, 0xb0),
        COMMON,
        CONVERTING,
        OWN,
    ];
    const VECTORS: &'static [Vector] = &[
        Vector::Reset,
        Vector::Outside(0),
        Vector::Outside(1),
        Vector::Change(0),
        Vector::Change(1),
        Vector::Change(2),
        Vector::Watchdog,
        Vector::Timer(2, OCF[0]),
        Vector::Timer(2, OCF[1]),
        Vector::Timer(2, TOV),
        Vector::Timer(1, ICF),
        Vector::Timer(1, OCF[0]),
        Vector::Timer(1, OCF[1]),
        Vector::Timer(1, TOV),
        Vector::Timer(0, OCF[0]),
        Vector::Timer(0, OCF[1]),
        Vector::Timer(0, TOV),
        Vector::Spi,
        Vector::Serial(0, RXC),
        Vector::Serial(0, UDRE),
        Vector::Serial(0, TXC),
        Vector::Converter,
        Vector::Eeprom,
        Vector::Comparator,
        Vector::Bus,
        Vector::Page,
    ];

    type Ports<T: Item> = [T; 3];
    const PORTS: [Side; 3] = [
        Side {
            letter: 'B',
            pins: 0xff,
        },
        Side {
            letter: 'C',
            pins: 0x7f,
        },
        Side {
            letter: 'D',
            pins: 0xff,
        },
    ];
    type Timers<T: Item> = [T; 3];
    type Outputs<T: Item> = [T; 2];
    const OUTPUTS: usize = 2;
    const MODULATED: Option<Spot> = None;
    const TIMERS: [Reach; 3] = [
        Reach {
            outputs: &[(D, 6), (D, 5)],
            clock: Some((D, 4)),
            capture: None,
        },
        Reach {
            outputs: &[(B, 1), (B, 2)],
            clock: Some((D, 5)),
            capture: Some((B, 0)),
        },
        Reach {
            outputs: &[(B, 3), (D, 3)],
            clock: None,
            capture: None,
        },
    ];

    const OUTSIDE: &'static [(usize, u16)] = &[(D, 2), (D, 3)];
    /// Each port has a mask of its own.
    const UNCLOCKED: u8 = 0;
    const CHANGES: &'static [Group] = &[
        Group {
            port: B,
            pins: 0xff,
            mask: 0,
            shift: 0,
        },
        Group {
            port: C,
            pins: 0x7f,
            mask: 1,
            shift: 0,
        },
        Group {
            port: D,
            pins: 0xff,
            mask: 2,
            shift: 0,
        },
    ];
    const MEASURED: &'static [Measured] = &[Measured {
        port: C,
        pins: 0x3f,
        first: 0,
    }];
    /// On the package of 32 pins, which an Arduino Nano has. That of 28, of an
    /// Uno, leaves them out, and here nothing is wired to them.
    const ALONE: &'static [u8] = &[6, 7];
    const MUX: u8 = 0xef;
    const ADCSRB: u8 = 0x47;
    const SCALES: [Scale; 4] = [
        Scale::Outside,
        Scale::Supply,
        Scale::Nothing,
        Scale::Own(BANDGAP),
    ];

    fn channel(mux: u8) -> Channel {
        match mux {
            0..=7 => Channel::Pin(mux),
            8 => Channel::Thermometer,
            14 => Channel::Bandgap,
            15 => Channel::Ground,
            _ => Channel::Nothing,
        }
    }

    const COMPARED: [(usize, u16); 2] = [(D, 6), (D, 7)];
    const SPI: SpiPins = SpiPins {
        port: B,
        ss: 1 << 2,
        mosi: 1 << 3,
        miso: 1 << 4,
        sck: 1 << 5,
        shared: Some((2, 0)),
    };
    const TWI: TwiPins = TwiPins {
        port: C,
        bits: [4, 5],
    };
    type Serials<T: Item> = [T; 1];
    const SERIALS: [SerialPins; 1] = [SerialPins {
        receives: (D, 0),
        sends: (D, 1),
    }];
}
