//! The chip of a board, of whichever family: what it has is told here with no
//! program and no chip.

use protobench_air::Air;
use protobench_contracts::{PinId, PinUse, Span, Time};
use protobench_core::{Bench, EngineId};
use protobench_engine_avr::{AnyAvr, Model};
use protobench_engine_esp::{Chip as _, Esp32c3};
use protobench_parts::{Framing, Line};

use crate::{Board, CHIP_LIMIT, PIN_VOLTS, Problem};

/// A chip the program simulates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chip {
    /// One of the AVR, which the debugger and the panels look inside.
    Avr(Model),
    /// The ESP32-C3 of Espressif, with its flash beside it.
    Esp32c3,
}

/// The timers of an AVR: none of them has more.
const TIMERS: usize = 6;
/// The pins of an ESP32-C3 that its flash is on.
const ITS_FLASH: std::ops::RangeInclusive<u16> = 12..=17;
/// The last of its pins.
const LAST: u16 = 21;
/// Those its first converter measures. The second has one more, which the
/// maker of the chip says not to use.
const MEASURED: std::ops::RangeInclusive<u16> = 0..=4;

impl Chip {
    /// The chip with this name, as a board has it: `atmega328p`, `esp32c3`.
    pub fn named(name: &str) -> Option<Self> {
        if name == "esp32c3" {
            return Some(Self::Esp32c3);
        }
        Model::named(name).map(Self::Avr)
    }

    /// What its maker calls it.
    pub fn called(self) -> &'static str {
        match self {
            Self::Avr(Model::Atmega328p) => "ATmega328P",
            Self::Avr(Model::Atmega2560) => "ATmega2560",
            Self::Esp32c3 => "ESP32-C3",
        }
    }

    /// The one of the AVR it is, if it is one.
    pub fn avr(self) -> Option<Model> {
        match self {
            Self::Avr(model) => Some(model),
            Self::Esp32c3 => None,
        }
    }

    /// A pin by its name in the datasheet: `PB5`, `GPIO8`. `None` when the chip
    /// has not that one, or needs it for itself.
    pub fn pin_named(self, name: &str) -> Option<PinId> {
        match self {
            Self::Avr(model) => model.pin_named(name),
            Self::Esp32c3 => {
                let digits = name.strip_prefix("GPIO")?;
                let is_plain = digits.len() == 1 || !digits.starts_with('0');
                let pin: u16 = digits.parse().ok().filter(|_| is_plain)?;
                (pin <= LAST && !ITS_FLASH.contains(&pin)).then_some(PinId(pin))
            }
        }
    }

    /// The pins of its I²C, `SDA` and `SCL`, and of its SPI, `SCK`, `MOSI`,
    /// `MISO` and `SS`. `None` of one that has them wherever a program says.
    pub(crate) fn buses(self) -> Option<([PinId; 2], [PinId; 4])> {
        self.avr().map(|model| (model.two_wire(), model.spi()))
    }

    /// The bytes of its flash.
    pub fn flash(self) -> u32 {
        match self {
            Self::Avr(model) => model.flash(),
            Self::Esp32c3 => 4 << 20,
        }
    }

    /// The bytes of memory it has.
    pub fn ram(self) -> usize {
        match self {
            Self::Avr(model) => model.ram().len(),
            Self::Esp32c3 => 400 << 10,
        }
    }

    /// The most volts a pin of it stands. An ESP32-C3 is fed with 3.3 V, and
    /// its data sheet has 3.6 V as the most of any pin.
    pub fn stands(self) -> f64 {
        match self {
            Self::Avr(_) => PIN_VOLTS,
            Self::Esp32c3 => 3.6,
        }
    }

    /// What all its pins together give, or take, at most, in amperes.
    pub fn gives(self) -> f64 {
        match self {
            Self::Avr(_) => CHIP_LIMIT,
            Self::Esp32c3 => 1.0,
        }
    }

    /// Whether a pin does more than measure.
    pub fn is_digital(self, pin: PinId) -> bool {
        self.avr().is_none_or(|model| model.place(pin).is_some())
    }

    /// Whether the voltage of a pin can be measured, where it is a fact of the
    /// chip and not of its name on a board.
    pub(crate) fn measures(self, pin: PinId) -> bool {
        self == Self::Esp32c3 && MEASURED.contains(&pin.0)
    }

    /// Whether a pin is of one of its serial ports, when each has pins of its
    /// own.
    pub fn talks(self, pin: PinId) -> bool {
        self.avr()
            .is_some_and(|model| model.serials().concat().contains(&pin))
    }

    /// Whether a pin can interrupt the program.
    pub fn interrupts(self, pin: PinId) -> bool {
        self.avr()
            .is_none_or(|model| model.interrupts().contains(&pin))
    }

    /// Whether a timer can have a pin up for a share of the time.
    pub fn dims(self, pin: PinId) -> bool {
        self.avr().is_none_or(|model| {
            let mut timers = 0..TIMERS;
            timers.any(|timer| model.outputs(timer).contains(&pin))
        })
    }

    /// Whether the chip can start this program. That of an AVR runs from its
    /// first word, whatever it is. An ESP32-C3 reads the program that starts
    /// the others at the very start of the flash, and that one reads a table of
    /// what is where: without the two, a file is only a piece of one.
    pub fn starts(self, program: &[u16]) -> bool {
        /// Where the table is, in words, and how it begins.
        const TABLE: (usize, u16) = (0x8000 / 2, 0x50aa);
        /// How the programs in a flash begin.
        const MAGIC: u16 = 0xe9;
        match self {
            Self::Avr(_) => true,
            Self::Esp32c3 => {
                program.first().is_some_and(|word| word & 0xff == MAGIC)
                    && program.get(TABLE.0) == Some(&TABLE.1)
            }
        }
    }

    /// Puts the chip of a board on a bench with a program in its flash, and
    /// gives the line to its serial port. One with a radio hears `air`.
    pub(crate) fn put(
        bench: &mut Bench,
        board: Board,
        program: &[u16],
        air: Option<Air>,
    ) -> Result<(EngineId, Line), Problem> {
        match board.chip() {
            Self::Avr(model) => {
                let avr = model.with(program, board.clock(), board.logic());
                let mut avr = avr.map_err(Problem::Flash)?;
                // What a program has no room for is what its fuses keep.
                let kept = (avr.flash_size() as usize).saturating_sub(board.flash());
                if kept.is_power_of_two() && (512..=8_192).contains(&kept) {
                    avr.fused_for(kept);
                }
                let port = avr.serial();
                let line = Line::new(move || {
                    let setup = port.setup();
                    Framing {
                        bit: setup.bit,
                        bits: setup.bits,
                        odd: setup.odd,
                        stops: setup.stops,
                        sends: setup.sends,
                        listens: setup.listens,
                    }
                });
                Ok((bench.add(avr), line))
            }
            Self::Esp32c3 => {
                let image: Vec<u8> = program.iter().flat_map(|word| word.to_le_bytes()).collect();
                let chip = Esp32c3::new(Esp32c3::ROM, &image, board.logic());
                let mut chip = chip.map_err(Problem::Chip)?;
                if let Some(air) = air {
                    chip.set_air(air);
                }
                Ok((bench.add(chip), Line::new(|| USUAL)))
            }
        }
    }

    /// What the program of a chip on a bench does with a pin.
    pub(crate) fn pin_use(self, bench: &Bench, id: EngineId, pin: PinId) -> PinUse {
        let does = match self {
            Self::Avr(_) => bench.engine::<AnyAvr>(id).map(|chip| chip.pin_use(pin)),
            Self::Esp32c3 => bench.engine::<Esp32c3>(id).map(|chip| chip.pin_use(pin)),
        };
        does.unwrap_or_default()
    }

    /// The instant a chip on a bench got to.
    pub(crate) fn time(self, bench: &Bench, id: EngineId) -> Option<Time> {
        match self {
            Self::Avr(_) => bench.engine(id).map(AnyAvr::time),
            Self::Esp32c3 => bench
                .engine::<Esp32c3>(id)
                .map(protobench_contracts::Engine::now),
        }
    }
}

/// How the frames of a chip with the USB inside are, which nobody sees: the
/// bytes go by the cable as they are, and this is what programs ask for.
const USUAL: Framing = Framing {
    bit: Span::from_ps(1_000_000_000_000 / 115_200),
    bits: 8,
    odd: None,
    stops: 1,
    sends: true,
    listens: true,
};

/// A flash as its bytes, as a build of the ESP32 makes it, in the words a
/// project has its program in. What is erased at its end is left out.
pub fn program_of_image(image: &[u8]) -> Vec<u16> {
    let end = image.iter().rposition(|byte| *byte != 0xff);
    let image = &image[..end.map_or(0, |last| last + 1)];
    let words = image.chunks(2);
    words
        .map(|two| u16::from_le_bytes([two[0], two.get(1).copied().unwrap_or(0xff)]))
        .collect()
}

/// What the USB inside a chip sent and was sent since the last time, between
/// it and the line.
pub(crate) fn carry(bench: &mut Bench, id: EngineId, line: &Line) {
    let now = bench.now();
    let is_typed = line.next().is_some_and(|at| at <= now);
    let Some(chip) = bench.engine_mut::<Esp32c3>(id) else {
        return;
    };
    if is_typed {
        chip.type_usb(now, &line.typed(now));
    }
    line.hear(chip.take_usb().into_iter().map(|(_, byte)| byte));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_of_a_c3_is_one_its_flash_is_not_on() {
        let chip = Chip::named("esp32c3").unwrap();
        assert_eq!(chip.pin_named("GPIO8"), Some(PinId(8)));
        assert_eq!(chip.pin_named("GPIO21"), Some(PinId(21)));
        for not in ["GPIO12", "GPIO17", "GPIO22", "GPIO08", "GPIO", "PB5", "8"] {
            assert_eq!(chip.pin_named(not), None, "{not}");
        }
        assert!(chip.measures(PinId(4)) && !chip.measures(PinId(5)));
        assert_eq!(Chip::named("esp8266"), None);
    }

    #[test]
    fn a_piece_of_a_flash_is_no_program() {
        let whole = program_of_image(include_bytes!("../../engine-esp/programs/first.bin"));
        let chip = Chip::Esp32c3;
        assert!(chip.starts(&whole));
        // The program alone, as the IDE also exports it.
        assert!(!chip.starts(&whole[0x1_0000 / 2..]));
        assert!(!chip.starts(&[]) && !chip.starts(&[0xcfff]));
        assert!(Chip::Avr(Model::Atmega328p).starts(&[0xcfff]));
    }

    #[test]
    fn an_image_is_words_with_nothing_erased_at_its_end() {
        assert_eq!(program_of_image(&[1, 2, 3, 0xff, 0xff]), [0x0201, 0xff03]);
        assert_eq!(program_of_image(&[1, 2, 0xff, 3]), [0x0201, 0x03ff]);
        assert_eq!(program_of_image(&[0xff; 9]), [0_u16; 0]);
    }
}
