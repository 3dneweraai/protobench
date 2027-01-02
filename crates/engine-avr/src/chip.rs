//! What one chip of the family has and another has not, as data: how much
//! memory, which registers and where, which interrupts and in what order, and
//! what is on which pin.
//!
//! The engine is one, and is written for any [`Chip`]. Which one it runs is
//! settled when it is compiled, so what a chip has is a number in the
//! instructions of the engine and not a question it asks as it goes: a chip
//! pays nothing for another being there.
//!
//! What two chips do the same way is no part of this, and is in the code of
//! each thing. So is where a few registers are that every chip of the family
//! has at the same address: [`crate::cpu::EIMSK`] and those next to it.

use std::{
    fmt::Debug,
    ops::{Index, IndexMut},
};

mod m2560;
mod m328p;
mod registers;

pub(crate) use m328p::M328p;
pub(crate) use m2560::M2560;

/// What a chip may have several of.
pub(crate) trait Item: Copy + Debug + Send + 'static {}
impl<T: Copy + Debug + Send + 'static> Item for T {}

/// One of something for each a chip has: a port, a timer, a byte. An array,
/// of a length only the chip knows.
pub(crate) trait Many<T>: Item + Index<usize, Output = T> + IndexMut<usize> {
    /// Makes each from its number.
    fn each(make: impl FnMut(usize) -> T) -> Self;
    fn all(&self) -> &[T];
    fn all_mut(&mut self) -> &mut [T];
}

impl<T: Item, const N: usize> Many<T> for [T; N] {
    #[inline]
    fn each(make: impl FnMut(usize) -> T) -> Self {
        std::array::from_fn(make)
    }

    #[inline]
    fn all(&self) -> &[T] {
        self
    }

    #[inline]
    fn all_mut(&mut self) -> &mut [T] {
        self
    }
}

/// An address of the flash, in bytes, as who looks from outside the chip
/// gives and gets it.
pub(crate) trait Address: Item {
    fn of(byte: usize) -> Self;
    fn byte(self) -> usize;
}

impl Address for u16 {
    fn of(byte: usize) -> Self {
        byte.try_into().unwrap_or(0)
    }

    fn byte(self) -> usize {
        self.into()
    }
}

impl Address for u32 {
    fn of(byte: usize) -> Self {
        byte.try_into().unwrap_or(0)
    }

    fn byte(self) -> usize {
        self.try_into().unwrap_or(0)
    }
}

/// `state!`, for a type that goes by the chip. What it has one of for each of
/// the chip's own is in `many`.
macro_rules! kept {
    (
        struct $name:ident { $($kept:ident),* $(,)? }
        many { $($many:ident),* $(,)? }
        leaves { $($(#[$when:meta])* $left:ident),* $(,)? }
    ) => {
        impl<C: $crate::chip::Chip> protobench_contracts::State for $name<C> {
            fn save(&self, to: &mut Vec<u8>) {
                #[allow(unused_imports, reason = "one may have nothing in `many`")]
                use $crate::chip::Many;
                // Never called: it does not compile while a field is missing.
                let _ = |all: Self| {
                    protobench_contracts::list_the_new_field_in_state_to_keep_it_or_in_its_leaves_not_to! {
                        $($kept: all.$kept,)*
                        $($many: all.$many,)*
                        $($(#[$when])* $left: all.$left,)*
                    }
                };
                $(protobench_contracts::State::save(&self.$kept, to);)*
                $(protobench_contracts::State::save(self.$many.all(), to);)*
            }

            fn restore(&mut self, from: &mut &[u8]) -> Result<(), protobench_contracts::Unfit> {
                #[allow(unused_imports, reason = "one may have nothing in `many`")]
                use $crate::chip::Many;
                $(protobench_contracts::State::restore(&mut self.$kept, from)?;)*
                $(protobench_contracts::State::restore(self.$many.all_mut(), from)?;)*
                Ok(())
            }
        }
    };
}
pub(crate) use kept;

/// A pin, by its port, as [`Chip::PORTS`] counts them, and its bit there.
pub(crate) type Spot = (usize, u16);

/// A port of the chip.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Side {
    pub(crate) letter: char,
    /// The pins it has: the first so many of eight.
    pub(crate) pins: u8,
}

/// Where a timer meets the pins.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reach {
    /// `OCnA`, `OCnB` and `OCnC`, as many as it has.
    pub(crate) outputs: &'static [Spot],
    /// `Tn`, the pin it counts the edges of, if it can.
    pub(crate) clock: Option<Spot>,
    /// `ICPn`, the pin that catches its count.
    pub(crate) capture: Option<Spot>,
}

/// Pins of a port that ask for the same interrupt when they change.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Group {
    pub(crate) port: usize,
    pub(crate) pins: u8,
    /// Which `PCMSK` picks among them, and the bit of it for bit 0 of the
    /// port.
    pub(crate) mask: usize,
    pub(crate) shift: u16,
}

/// Pins of a port the converter measures.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Measured {
    pub(crate) port: usize,
    pub(crate) pins: u8,
    /// The input that bit 0 of the port is.
    pub(crate) first: usize,
}

/// What the converter measures, as `MUX` picks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Channel {
    /// An input with a pin, by its number.
    Pin(u8),
    /// The 1.1 V of the chip.
    Bandgap,
    Ground,
    /// These are there, and not simulated.
    Thermometer,
    Difference,
    /// The chip has none here.
    Nothing,
}

/// What the converter measures against, as `REFS` picks it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Scale {
    /// `AREF`.
    Outside,
    Supply,
    /// A voltage the chip makes.
    Own(f64),
    /// The chip has none here.
    Nothing,
}

/// The pins of the SPI, all on one port, as masks there.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SpiPins {
    pub(crate) port: usize,
    pub(crate) ss: u8,
    pub(crate) mosi: u8,
    pub(crate) miso: u8,
    pub(crate) sck: u8,
    /// The timer that has an output where MOSI is, and which of them.
    pub(crate) shared: Option<(usize, usize)>,
}

/// The two wires of the two-wire interface, on one port.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TwiPins {
    pub(crate) port: usize,
    /// The bits of SDA and SCL.
    pub(crate) bits: [u8; 2],
}

/// The pins of a serial port.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SerialPins {
    /// `RXD` and `TXD`.
    pub(crate) receives: Spot,
    pub(crate) sends: Spot,
}

/// What asks for an interrupt. Each has a vector, and which one, and who is
/// served first, is its place in [`Chip::VECTORS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Vector {
    /// The first of all, which nothing asks for.
    Reset,
    /// `INT0` and those after it.
    Outside(u8),
    /// A pin that changed, of those one `PCMSK` picks.
    Change(u8),
    /// A timer, and its flag.
    Timer(u8, u8),
    /// A serial port, and its flag.
    Serial(u8, u8),
    Spi,
    Converter,
    /// The two-wire interface, which goes on asking until its flag is
    /// written down.
    Bus,
    Watchdog,
    /// The EEPROM, which goes on asking for as long as it is ready.
    Eeprom,
    Comparator,
    /// A page of the flash that was written, which is not simulated: letting
    /// it ask stops the program.
    Page,
}

/// What a register of the I/O is to the engine. A number after it says which
/// of them, from the first the thing has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reg {
    /// The chip has none here.
    Nothing,
    /// It has one, that nothing here simulates.
    Unknown,
    /// Holds the bits of it that the chip has, for the program or for what
    /// goes by them.
    Kept(u8),
    /// `PINx`, `DDRx` and `PORTx`, by the number of the port.
    Pins(u8),
    Direction(u8),
    Port(u8),
    /// `TIFRn`, `TIMSKn`, and one of the others of a timer.
    TimerFlags(u8),
    TimerMask(u8),
    Timer(u8, u8),
    /// `GTCCR`, and `ASSR`.
    Prescalers,
    Crystal,
    /// `EIFR` and `PCIFR`.
    OutsideFlags,
    ChangeFlags,
    Eeprom(u8),
    Spi(u8),
    Bus(u8),
    Converter(u8),
    /// One of the registers of a serial port.
    Serial(u8, u8),
    Comparator,
    Watchdog,
    /// `MCUSR`, `MCUCR` and `SPMCSR`.
    Cause,
    Control,
    Page,
    /// `PRR`, and the one after it.
    Savings,
    MoreSavings,
    StackLow,
    StackHigh,
    Flags,
}

impl Reg {
    /// Whether it can be told until when it reads the same, and reading it
    /// again changes nothing. Each bit of these either stays as it is until
    /// the program, a pin or an interrupt does something, or changes once.
    pub(crate) fn is_followed(self) -> bool {
        matches!(
            self,
            Self::Kept(_)
                | Self::Pins(_)
                | Self::Direction(_)
                | Self::Port(_)
                | Self::TimerFlags(_)
                | Self::TimerMask(_)
                | Self::Eeprom(_)
                | Self::Spi(1)
                | Self::Bus(_)
                | Self::Converter(2..)
                | Self::Serial(_, 0)
                | Self::StackLow
                | Self::StackHigh
                | Self::Flags
        )
    }
}

/// A register: its address among the data, the name the datasheet gives it,
/// what it belongs to, and what it is here.
pub(crate) type Register = (u16, &'static str, &'static str, Reg);

/// Addresses the table of registers covers: past the I/O of any chip here.
const ADDRESSES: usize = 0x200;

/// What is at each address, from the list a chip gives.
const fn table(registers: &[&[Register]]) -> [Reg; ADDRESSES] {
    let mut all = [Reg::Nothing; ADDRESSES];
    let mut n = 0;
    while n < registers.len() {
        let mut m = 0;
        while m < registers[n].len() {
            let (at, _, _, reg) = registers[n][m];
            all[at as usize] = reg;
            m += 1;
        }
        n += 1;
    }
    all
}

/// A chip.
pub(crate) trait Chip: Item {
    /// As avr-gcc calls it, and the board it comes on.
    const NAME: &'static str;
    const BOARD: &'static str;

    /// What it says it is, by which those who write to it know it: the
    /// signature.
    const SIGNATURE: [u8; 3];

    /// Words of flash: a power of two, which the program counter goes around.
    const FLASH: usize;
    /// What an address of it in bytes fits in.
    type Address: Address;
    /// Whether it has more than 16 bits reach: then the program counter takes
    /// another byte of the stack, and what goes past them has instructions of
    /// its own.
    const IS_FAR: bool = Self::FLASH > 0x1_0000;
    /// Bytes of the stack the program counter takes.
    const BACK: u16 = if Self::IS_FAR { 3 } else { 2 };
    /// Words in a page, which are written at once.
    const PAGE: usize;
    type Page<T: Item>: Many<T>;
    /// The first word of the part the program can be run from while the rest
    /// is written.
    const RESIDENT: usize;
    /// Where the boot section starts, as the fuses of the board it comes on
    /// say. SPM only works from there.
    const BOOT: usize;

    /// The registers, the I/O and the RAM, which share one address space; and
    /// where the RAM starts and ends in it.
    type Data: Many<u8>;
    const RAM: u16;
    const END: u16;
    /// The bits the stack pointer has.
    const STACK: u16;
    /// The EEPROM, and the last address of it, which has all the bits one
    /// can have.
    type Eeprom: Many<u8>;
    const EEPROM: u16;

    /// The registers of the I/O.
    const REGISTERS: &'static [&'static [Register]];
    const TABLE: &'static [Reg; ADDRESSES] = &table(Self::REGISTERS);
    /// What asks for each interrupt, from vector 0: the lowest is served
    /// first.
    const VECTORS: &'static [Vector];

    type Ports<T: Item>: Many<T>;
    const PORTS: Self::Ports<Side>;
    type Timers<T: Item>: Many<T>;
    const TIMERS: Self::Timers<Reach>;
    /// One of something for each output of a timer of 16 bits. One of 8 has
    /// two on every chip.
    type Outputs<T: Item>: Many<T>;
    const OUTPUTS: usize;
    /// The pin that timer 0 and timer 1 both have an output on, `OC0A` and
    /// `OC1C`. With both there, `PORTx` says how the two become one.
    const MODULATED: Option<Spot>;

    /// `INT0` and those after it.
    const OUTSIDE: &'static [Spot];
    /// Those of them, a bit each, whose edges are found with no clock, and so
    /// in any sleep. A level always is.
    const UNCLOCKED: u8;
    const CHANGES: &'static [Group];
    const MEASURED: &'static [Measured];
    /// The inputs of the converter that have a pin with no port behind it,
    /// numbered after those of the ports.
    const ALONE: &'static [u8];
    /// The bits `ADMUX` and `ADCSRB` have.
    const MUX: u8;
    const ADCSRB: u8;
    /// `REFS`, in order.
    const SCALES: [Scale; 4];
    /// What a number of `MUX` picks, `MUX5` the highest of its bits.
    fn channel(mux: u8) -> Channel;
    /// `AIN0` and `AIN1`.
    const COMPARED: [Spot; 2];
    const SPI: SpiPins;
    const TWI: TwiPins;
    type Serials<T: Item>: Many<T>;
    const SERIALS: Self::Serials<SerialPins>;

    /// What is at an address of the I/O.
    #[inline]
    fn reg(at: u16) -> Reg {
        let place = Self::TABLE.get(usize::from(at));
        place.copied().unwrap_or(Reg::Nothing)
    }

    /// The register at an address, as the datasheet has it. `None` where the
    /// chip has none.
    fn register(at: u16) -> Option<Register> {
        let mut all = Self::REGISTERS.iter().copied().flatten();
        all.find(|register| register.0 == at).copied()
    }

    /// How many pins its ports have.
    fn pins() -> u16 {
        let ports = Self::PORTS;
        ports.all().iter().map(|port| count(port.pins)).sum()
    }

    /// The input of the converter that a pin with no port is, by its number.
    #[inline]
    fn alone(pin: u16) -> Option<u8> {
        let n = pin.checked_sub(Self::pins())?;
        Self::ALONE.get(usize::from(n)).copied()
    }

    /// The number of the first pin of a port: they go port by port.
    #[inline]
    fn first(port: usize) -> u16 {
        let ports = Self::PORTS;
        ports.all()[..port]
            .iter()
            .map(|port| count(port.pins))
            .sum()
    }

    /// The number of a pin, by the letter of its port and its bit there.
    fn pin(letter: char, bit: u16) -> Option<u16> {
        let ports = Self::PORTS;
        let port = ports.all().iter().position(|port| port.letter == letter)?;
        (bit < count(ports[port].pins)).then(|| Self::first(port) + bit)
    }

    /// Where the pin of a number is.
    #[inline]
    fn place(pin: u16) -> Spot {
        let ports = Self::PORTS;
        let (mut last, mut left) = (0, pin);
        for (n, port) in ports.all().iter().enumerate() {
            let pins = count(port.pins);
            if left < pins {
                return (n, left);
            }
            (last, left) = (n, left - pins);
        }
        (last, left)
    }
}

/// How many pins there are in a byte of them.
#[allow(clippy::cast_possible_truncation)]
const fn count(pins: u8) -> u16 {
    pins.count_ones() as u16
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu;

    /// What the engine takes for granted of a chip that no type says.
    fn holds_together<C: Chip>() {
        assert!(C::FLASH.is_power_of_two() && C::BOOT < C::FLASH);
        assert_eq!(C::RESIDENT % C::PAGE, 0);
        // An address of the flash goes there and back.
        let last = C::FLASH * 2 - 1;
        assert_eq!(C::Address::of(last).byte(), last);
        assert_eq!(C::Page::each(|n| n).all().len(), C::PAGE);
        assert_eq!(C::Data::each(|_| 0).all().len(), usize::from(C::END));
        assert_eq!(
            C::Eeprom::each(|_| 0).all().len(),
            usize::from(C::EEPROM) + 1
        );
        assert_eq!((C::END - 1) & C::STACK, C::END - 1);
        // The registers it goes by are where it looks for them, one of each,
        // and none past where the RAM begins.
        for (at, name) in cpu::CELLS {
            let register = C::register(at).unwrap();
            assert!(register.1.starts_with(name), "{register:?}");
        }
        let mut all: Vec<_> = C::REGISTERS.iter().copied().flatten().collect();
        all.sort_by_key(|register| register.0);
        for pair in all.windows(2) {
            assert_ne!(pair[0].0, pair[1].0, "{pair:?}");
        }
        for &&(at, _, _, reg) in &all {
            assert!((cpu::IO..C::RAM).contains(&at), "{at:#x}");
            assert_eq!(C::reg(at), reg);
        }
        // Pins are counted port by port, and each is somewhere.
        for port in 0..C::PORTS.all().len() {
            assert_eq!(C::place(C::first(port)), (port, 0));
        }
        let (last, bit) = C::place(C::pins() - 1);
        assert_eq!(last + 1, C::PORTS.all().len());
        assert_eq!(bit + 1, count(C::PORTS[last].pins));
        for side in C::PORTS.all() {
            assert!((side.pins.wrapping_add(1) & side.pins) == 0, "{side:?}");
        }
    }

    #[test]
    fn each_chip_is_what_the_engine_takes_a_chip_to_be() {
        holds_together::<M328p>();
        holds_together::<M2560>();
    }

    #[test]
    fn what_the_atmega2560_asks_with_is_at_the_vectors_of_its_datasheet() {
        let place = |vector| M2560::VECTORS.iter().position(|one| *one == vector);
        assert_eq!(M2560::VECTORS.len(), 57);
        for (vector, at) in [
            (Vector::Outside(7), 8),
            (Vector::Change(2), 11),
            (Vector::Watchdog, 12),
            (Vector::Timer(2, crate::timer::TOV), 15),
            (Vector::Timer(1, crate::timer::ICF), 16),
            (Vector::Timer(1, crate::timer::TOV), 20),
            (Vector::Timer(0, crate::timer::TOV), 23),
            (Vector::Spi, 24),
            (Vector::Serial(0, crate::uart::TXC), 27),
            (Vector::Comparator, 28),
            (Vector::Converter, 29),
            (Vector::Eeprom, 30),
            (Vector::Timer(3, crate::timer::TOV), 35),
            (Vector::Serial(1, crate::uart::RXC), 36),
            (Vector::Bus, 39),
            (Vector::Page, 40),
            (Vector::Timer(4, crate::timer::TOV), 45),
            (Vector::Timer(5, crate::timer::TOV), 50),
            (Vector::Serial(2, crate::uart::RXC), 51),
            (Vector::Serial(3, crate::uart::TXC), 56),
        ] {
            assert_eq!(place(vector), Some(at), "{vector:?}");
        }
    }

    #[test]
    fn what_the_atmega328p_asks_with_is_at_the_vectors_of_its_datasheet() {
        let place = |vector| M328p::VECTORS.iter().position(|one| *one == vector);
        assert_eq!(M328p::VECTORS.len(), 26);
        for (vector, at) in [
            (Vector::Outside(1), 2),
            (Vector::Watchdog, 6),
            (Vector::Timer(1, crate::timer::ICF), 10),
            (Vector::Timer(0, crate::timer::TOV), 16),
            (Vector::Converter, 21),
            (Vector::Page, 25),
        ] {
            assert_eq!(place(vector), Some(at), "{vector:?}");
        }
    }
}
