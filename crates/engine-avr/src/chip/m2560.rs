//! The `ATmega2560`, the chip of an Arduino Mega 2560.

use super::{
    Channel, Chip, Group, Item, Measured, Reach, Reg, Register, Scale, SerialPins, Side, SpiPins,
    Spot, TwiPins, Vector,
    registers::{
        CHANGES, COMMON, CONVERTING, OUTSIDE, block, narrow, port, serial, third, timer, wide,
    },
};
use crate::{
    adc::BANDGAP,
    cpu::RAMPZ_KEPT,
    timer::{ICF, OCF, TOV},
    uart::{RXC, TXC, UDRE},
};

#[derive(Debug, Clone, Copy)]
pub(crate) struct M2560;

// Its ports, by their place among them. There is no port I.
const B: usize = 1;
const D: usize = 3;
const E: usize = 4;
const F: usize = 5;
const G: usize = 6;
const H: usize = 7;
const J: usize = 8;
const K: usize = 9;
const L: usize = 10;

const MEMORY: &str = "the external memory";

/// What it has and the others have elsewhere, or with other bits.
const OWN: &[Register] = &[
    (0x3d, "EIMSK", OUTSIDE, Reg::Kept(0xff)),
    (0x51, "OCDR", "the debugger inside the chip", Reg::Unknown),
    (
        0x5b,
        "RAMPZ",
        "the flash past its first 64 KB",
        Reg::Kept(RAMPZ_KEPT),
    ),
    (
        0x5c,
        "EIND",
        "the jumps past the first 128 KB",
        Reg::Kept(0x01),
    ),
    (0x64, "PRR0", "power reduction", Reg::Savings),
    (0x65, "PRR1", "power reduction", Reg::MoreSavings),
    (0x69, "EICRA", OUTSIDE, Reg::Kept(0xff)),
    (0x6a, "EICRB", OUTSIDE, Reg::Kept(0xff)),
    (0x6c, "PCMSK1", CHANGES, Reg::Kept(0xff)),
    (0x74, "XMCRA", MEMORY, Reg::Unknown),
    (0x75, "XMCRB", MEMORY, Reg::Unknown),
    (0x7d, "DIDR2", "the analog converter", Reg::Kept(0xff)),
];

/// A port, and which of its eight pins it has.
const fn side(letter: char, pins: u8) -> Side {
    Side { letter, pins }
}

impl Chip for M2560 {
    const NAME: &'static str = "atmega2560";
    const BOARD: &'static str = "a Mega 2560";
    const SIGNATURE: [u8; 3] = [0x1e, 0x98, 0x01];

    const FLASH: usize = 128 * 1024;
    type Address = u32;
    const PAGE: usize = 128;
    type Page<T: Item> = [T; Self::PAGE];
    /// The last 8 KB.
    const RESIDENT: usize = 0x1_f000;
    /// The same, as a Mega 2560 is fused.
    const BOOT: usize = 0x1_f000;

    type Data = [u8; 0x2200];
    const RAM: u16 = 0x200;
    const END: u16 = 0x2200;
    const STACK: u16 = 0xffff;
    type Eeprom = [u8; 4096];
    const EEPROM: u16 = 0x0fff;

    const REGISTERS: &'static [&'static [Register]] = &[
        port!("A", 0x20, 0),
        port!("B", 0x23, 1),
        port!("C", 0x26, 2),
        port!("D", 0x29, 3),
        port!("E", 0x2c, 4),
        port!("F", 0x2f, 5),
        port!("G", 0x32, 6),
        port!("H", 0x100, 7),
        port!("J", 0x103, 8),
        port!("K", 0x106, 9),
        port!("L", 0x109, 10),
        timer!(0),
        timer!(1),
        timer!(2),
        timer!(3),
        timer!(4),
        timer!(5),
        narrow!(0, 0x44),
        wide!(1, 0x80),
        narrow!(2, 0xb0),
        wide!(3, 0x90),
        wide!(4, 0xa0),
        wide!(5, 0x120),
        third!(1, 0x8c),
        third!(3, 0x9c),
        third!(4, 0xac),
        third!(5, 0x12c),
        serial!(0, 0xc0),
        serial!(1, 0xc8),
        serial!(2, 0xd0),
        serial!(3, 0x130),
        COMMON,
        OWN,
        CONVERTING,
    ];
    const VECTORS: &'static [Vector] = &[
        Vector::Reset,
        Vector::Outside(0),
        Vector::Outside(1),
        Vector::Outside(2),
        Vector::Outside(3),
        Vector::Outside(4),
        Vector::Outside(5),
        Vector::Outside(6),
        Vector::Outside(7),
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
        Vector::Timer(1, OCF[2]),
        Vector::Timer(1, TOV),
        Vector::Timer(0, OCF[0]),
        Vector::Timer(0, OCF[1]),
        Vector::Timer(0, TOV),
        Vector::Spi,
        Vector::Serial(0, RXC),
        Vector::Serial(0, UDRE),
        Vector::Serial(0, TXC),
        Vector::Comparator,
        Vector::Converter,
        Vector::Eeprom,
        Vector::Timer(3, ICF),
        Vector::Timer(3, OCF[0]),
        Vector::Timer(3, OCF[1]),
        Vector::Timer(3, OCF[2]),
        Vector::Timer(3, TOV),
        Vector::Serial(1, RXC),
        Vector::Serial(1, UDRE),
        Vector::Serial(1, TXC),
        Vector::Bus,
        Vector::Page,
        Vector::Timer(4, ICF),
        Vector::Timer(4, OCF[0]),
        Vector::Timer(4, OCF[1]),
        Vector::Timer(4, OCF[2]),
        Vector::Timer(4, TOV),
        Vector::Timer(5, ICF),
        Vector::Timer(5, OCF[0]),
        Vector::Timer(5, OCF[1]),
        Vector::Timer(5, OCF[2]),
        Vector::Timer(5, TOV),
        Vector::Serial(2, RXC),
        Vector::Serial(2, UDRE),
        Vector::Serial(2, TXC),
        Vector::Serial(3, RXC),
        Vector::Serial(3, UDRE),
        Vector::Serial(3, TXC),
    ];

    type Ports<T: Item> = [T; 11];
    const PORTS: [Side; 11] = [
        side('A', 0xff),
        side('B', 0xff),
        side('C', 0xff),
        side('D', 0xff),
        side('E', 0xff),
        side('F', 0xff),
        side('G', 0x3f),
        side('H', 0xff),
        side('J', 0xff),
        side('K', 0xff),
        side('L', 0xff),
    ];
    type Timers<T: Item> = [T; 6];
    type Outputs<T: Item> = [T; 3];
    const OUTPUTS: usize = 3;
    const MODULATED: Option<Spot> = Some((B, 7));
    const TIMERS: [Reach; 6] = [
        Reach {
            outputs: &[(B, 7), (G, 5)],
            clock: Some((D, 7)),
            capture: None,
        },
        Reach {
            outputs: &[(B, 5), (B, 6), (B, 7)],
            clock: Some((D, 6)),
            capture: Some((D, 4)),
        },
        Reach {
            outputs: &[(B, 4), (H, 6)],
            clock: None,
            capture: None,
        },
        Reach {
            outputs: &[(E, 3), (E, 4), (E, 5)],
            clock: Some((E, 6)),
            capture: Some((E, 7)),
        },
        Reach {
            outputs: &[(H, 3), (H, 4), (H, 5)],
            clock: Some((H, 7)),
            capture: Some((L, 0)),
        },
        Reach {
            outputs: &[(L, 3), (L, 4), (L, 5)],
            clock: Some((L, 2)),
            capture: Some((L, 1)),
        },
    ];

    const OUTSIDE: &'static [(usize, u16)] = &[
        (D, 0),
        (D, 1),
        (D, 2),
        (D, 3),
        (E, 4),
        (E, 5),
        (E, 6),
        (E, 7),
    ];
    const UNCLOCKED: u8 = 0x0f;
    /// The second mask is of a pin of port E and of the first seven of port J.
    const CHANGES: &'static [Group] = &[
        Group {
            port: B,
            pins: 0xff,
            mask: 0,
            shift: 0,
        },
        Group {
            port: E,
            pins: 0x01,
            mask: 1,
            shift: 0,
        },
        Group {
            port: J,
            pins: 0x7f,
            mask: 1,
            shift: 1,
        },
        Group {
            port: K,
            pins: 0xff,
            mask: 2,
            shift: 0,
        },
    ];
    const MEASURED: &'static [Measured] = &[
        Measured {
            port: F,
            pins: 0xff,
            first: 0,
        },
        Measured {
            port: K,
            pins: 0xff,
            first: 8,
        },
    ];
    const ALONE: &'static [u8] = &[];
    const MUX: u8 = 0xff;
    const ADCSRB: u8 = 0x4f;
    const SCALES: [Scale; 4] = [
        Scale::Outside,
        Scale::Supply,
        Scale::Own(BANDGAP),
        Scale::Own(2.56),
    ];

    fn channel(mux: u8) -> Channel {
        match mux {
            0..=7 => Channel::Pin(mux),
            // The other eight are where `MUX5` is up.
            32..=39 => Channel::Pin(mux - 24),
            30 => Channel::Bandgap,
            31 => Channel::Ground,
            8..=29 | 40..=61 => Channel::Difference,
            _ => Channel::Nothing,
        }
    }

    const COMPARED: [(usize, u16); 2] = [(E, 2), (E, 3)];
    const SPI: SpiPins = SpiPins {
        port: B,
        ss: 1 << 0,
        mosi: 1 << 2,
        miso: 1 << 3,
        sck: 1 << 1,
        shared: None,
    };
    const TWI: TwiPins = TwiPins {
        port: D,
        bits: [1, 0],
    };
    type Serials<T: Item> = [T; 4];
    const SERIALS: [SerialPins; 4] = [
        SerialPins {
            receives: (E, 0),
            sends: (E, 1),
        },
        SerialPins {
            receives: (D, 2),
            sends: (D, 3),
        },
        SerialPins {
            receives: (H, 0),
            sends: (H, 1),
        },
        SerialPins {
            receives: (J, 0),
            sends: (J, 1),
        },
    ];
}
