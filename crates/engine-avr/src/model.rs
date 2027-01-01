//! What a chip has, by its name, for who asks before there is one: a board that
//! names the pins of its chip, a listing of a program, a table of registers.

use std::ops::Range;

use protobench_contracts::{Hertz, PinId, Volt};

use crate::{
    AnyAvr, Atmega328p, Atmega2560, FlashError,
    chip::{Chip, M328p, M2560, Many},
};

/// Which of the chips of this crate: what one has is told here with no program
/// and no chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    /// The one of an Uno and of a Nano.
    Atmega328p,
    /// The one of a Mega 2560.
    Atmega2560,
}

impl Model {
    /// The chip with this name, as avr-gcc has it: `atmega328p`.
    pub fn named(name: &str) -> Option<Self> {
        [Self::Atmega328p, Self::Atmega2560]
            .into_iter()
            .find(|model| model.name() == name)
    }

    /// Its name, as avr-gcc has it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Atmega328p => M328p::NAME,
            Self::Atmega2560 => M2560::NAME,
        }
    }

    /// The bytes of its flash.
    pub fn flash(self) -> u32 {
        let words = match self {
            Self::Atmega328p => M328p::FLASH,
            Self::Atmega2560 => M2560::FLASH,
        };
        u32::try_from(words * 2).unwrap_or(u32::MAX)
    }

    /// Where its RAM is among the data: after the registers and the I/O.
    pub fn ram(self) -> Range<u16> {
        match self {
            Self::Atmega328p => M328p::RAM..M328p::END,
            Self::Atmega2560 => M2560::RAM..M2560::END,
        }
    }

    /// The letters of its ports.
    pub fn ports(self) -> Vec<char> {
        match self {
            Self::Atmega328p => M328p::PORTS.iter().map(|port| port.letter).collect(),
            Self::Atmega2560 => M2560::PORTS.iter().map(|port| port.letter).collect(),
        }
    }

    /// A pin, by the letter of its port and its bit there. `None` when the
    /// chip has not that one.
    pub fn pin(self, port: char, bit: u16) -> Option<PinId> {
        match self {
            Self::Atmega328p => Atmega328p::pin(port, bit),
            Self::Atmega2560 => Atmega2560::pin(port, bit),
        }
    }

    /// A pin by its name in the datasheet: `PB5`, or `ADC6` for an input of the
    /// converter with no port behind it. `None` when the chip has not that one.
    pub fn pin_named(self, name: &str) -> Option<PinId> {
        if let Some(input) = name.strip_prefix("ADC") {
            let input = input.parse().ok()?;
            return match self {
                Self::Atmega328p => alone::<M328p>(input),
                Self::Atmega2560 => alone::<M2560>(input),
            };
        }
        let &[b'P', port, bit @ b'0'..=b'7'] = name.as_bytes() else {
            return None;
        };
        self.pin(port.into(), (bit - b'0').into())
    }

    /// Where a pin is: the letter of its port and its bit there. `None` for
    /// one of no port.
    pub fn place(self, pin: PinId) -> Option<(char, u16)> {
        let here = match self {
            Self::Atmega328p => place::<M328p>(pin),
            Self::Atmega2560 => place::<M2560>(pin),
        };
        here.filter(|(port, bit)| self.pin(*port, *bit) == Some(pin))
    }

    /// The pins the outputs of a timer are on, `OCnA` first.
    pub fn outputs(self, timer: usize) -> Vec<PinId> {
        match self {
            Self::Atmega328p => outputs::<M328p>(timer),
            Self::Atmega2560 => outputs::<M2560>(timer),
        }
    }

    /// The pins of the two-wire interface: `SDA`, and `SCL`.
    pub fn two_wire(self) -> [PinId; 2] {
        match self {
            Self::Atmega328p => two_wire::<M328p>(),
            Self::Atmega2560 => two_wire::<M2560>(),
        }
    }

    /// The pins of the SPI: `SCK`, `MOSI`, `MISO`, and `SS`.
    pub fn spi(self) -> [PinId; 4] {
        match self {
            Self::Atmega328p => spi::<M328p>(),
            Self::Atmega2560 => spi::<M2560>(),
        }
    }

    /// The pins of each serial port: `RXD`, and `TXD`.
    pub fn serials(self) -> Vec<[PinId; 2]> {
        match self {
            Self::Atmega328p => serials::<M328p>(),
            Self::Atmega2560 => serials::<M2560>(),
        }
    }

    /// The pins with an interrupt each of their own, `INT0` first.
    pub fn interrupts(self) -> Vec<PinId> {
        match self {
            Self::Atmega328p => M328p::OUTSIDE.iter().map(at::<M328p>).collect(),
            Self::Atmega2560 => M2560::OUTSIDE.iter().map(at::<M2560>).collect(),
        }
    }

    /// The registers of the I/O: the address of each among the data, and the
    /// name the datasheet gives it.
    pub fn registers(self) -> impl Iterator<Item = (u16, &'static str)> {
        let all = match self {
            Self::Atmega328p => M328p::REGISTERS,
            Self::Atmega2560 => M2560::REGISTERS,
        };
        all.iter()
            .copied()
            .flatten()
            .map(|(at, name, ..)| (*at, *name))
    }

    /// The name the datasheet gives a register of the I/O, by its address
    /// among the data.
    pub fn register_name(self, at: u16) -> Option<&'static str> {
        match self {
            Self::Atmega328p => Atmega328p::register_name(at),
            Self::Atmega2560 => Atmega2560::register_name(at),
        }
    }

    /// An instruction as text, as [`crate::disassemble`] writes it, with the
    /// registers of this chip.
    pub fn disassemble(self, word: u16, next: u16, at: u32) -> (String, u16) {
        match self {
            // A program of the smaller one has none past its end.
            Self::Atmega328p => {
                Atmega328p::disassemble(word, next, u16::try_from(at).unwrap_or(u16::MAX))
            }
            Self::Atmega2560 => Atmega2560::disassemble(word, next, at),
        }
    }

    /// A chip with `program` in its flash, in 16-bit words from address 0.
    pub fn with(self, program: &[u16], clock: Hertz, supply: Volt) -> Result<AnyAvr, FlashError> {
        match self {
            Self::Atmega328p => Atmega328p::new(program, clock, supply).map(AnyAvr::Atmega328p),
            Self::Atmega2560 => Atmega2560::new(program, clock, supply).map(AnyAvr::Atmega2560),
        }
    }
}

fn place<C: Chip>(pin: PinId) -> Option<(char, u16)> {
    let (port, bit) = C::place(pin.0);
    let ports = C::PORTS;
    Some((ports.all().get(port)?.letter, bit))
}

/// The pin of an input of the converter that no port has.
fn alone<C: Chip>(input: u8) -> Option<PinId> {
    let n = C::ALONE.iter().position(|its| *its == input)?;
    Some(PinId(C::pins() + u16::try_from(n).ok()?))
}

fn outputs<C: Chip>(timer: usize) -> Vec<PinId> {
    let timers = C::TIMERS;
    let outputs = timers.all().get(timer).map_or(&[][..], |its| its.outputs);
    outputs.iter().map(at::<C>).collect()
}

/// The pin that is at a bit of a port.
fn at<C: Chip>((port, bit): &(usize, u16)) -> PinId {
    PinId(C::first(*port) + bit)
}

fn two_wire<C: Chip>() -> [PinId; 2] {
    C::TWI.bits.map(|bit| at::<C>(&(C::TWI.port, bit.into())))
}

fn spi<C: Chip>() -> [PinId; 4] {
    let pins = C::SPI;
    let bits = [pins.sck, pins.mosi, pins.miso, pins.ss];
    bits.map(|mask| at::<C>(&(pins.port, bit_of(mask))))
}

/// Which bit a mask of one is.
fn bit_of(mask: u8) -> u16 {
    u16::try_from(mask.trailing_zeros()).unwrap_or_default()
}

fn serials<C: Chip>() -> Vec<[PinId; 2]> {
    let ports = C::SERIALS;
    let pins = ports.all().iter();
    pins.map(|port| [at::<C>(&port.receives), at::<C>(&port.sends)])
        .collect()
}

impl AnyAvr {
    /// Which of them it is.
    pub fn model(&self) -> Model {
        match self {
            Self::Atmega328p(_) => Model::Atmega328p,
            Self::Atmega2560(_) => Model::Atmega2560,
        }
    }
}
