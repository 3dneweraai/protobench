//! The board of a project, as its folder in the library says.

use std::sync::LazyLock;

use protobench_contracts::{Hertz, Ohm, PinId, Volt};
use protobench_engine_avr::{pb, pc, pd};
use protobench_library::{OUR_BOARDS, our_boards};

use crate::{LedColor, Terminal};

/// A board a project can be on. The usual one is the Uno.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Board(usize);

/// What the program asks of a board all the time, found once.
#[derive(Debug)]
struct Known {
    /// The pins that are pins of the chip, `D0` first, and which each is.
    pins: Vec<(Terminal, PinId)>,
    light: (Terminal, LedColor),
    hears: Terminal,
    tells: Terminal,
}

static KNOWN: LazyLock<Vec<Known>> = LazyLock::new(|| {
    let each = our_boards().iter().map(|board| {
        known(board).unwrap_or_else(|wrong| panic!("the board `{}` of ours: {wrong}", board.id))
    });
    each.collect()
});

/// Reads what is said in names.
fn known(board: &protobench_library::Board) -> Result<Known, String> {
    if board.chip != "atmega328p" {
        return Err(format!("the program has no chip called `{}`", board.chip));
    }
    let terminal =
        |name: &str| Terminal::parse(name).ok_or_else(|| format!("no terminal is called `{name}`"));
    let mut pins = Vec::new();
    for pin in board.pins.iter().filter(|pin| pin.is_used()) {
        let at = terminal(&pin.name)?;
        if let Some(name) = &pin.chip {
            let of_chip =
                chip_pin(name).ok_or_else(|| format!("the chip has no pin called `{name}`"))?;
            pins.push((at, of_chip));
        }
    }
    pins.sort_unstable();
    let color = &board.light.color;
    let color = serde_json::from_value(color.as_str().into());
    let color: LedColor = color.map_err(|_| format!("no light is `{}`", board.light.color))?;
    Ok(Known {
        pins,
        light: (terminal(&board.light.pin)?, color),
        hears: terminal(&board.usb.hears)?,
        tells: terminal(&board.usb.tells)?,
    })
}

/// A pin of the chip by its name, such as `PB5`.
fn chip_pin(name: &str) -> Option<PinId> {
    let &[b'P', port, bit @ b'0'..=b'7'] = name.as_bytes() else {
        return None;
    };
    let bit = u16::from(bit - b'0');
    match port {
        b'B' if bit < 6 => Some(pb(bit)),
        b'C' if bit < 7 => Some(pc(bit)),
        b'D' => Some(pd(bit)),
        _ => None,
    }
}

impl Board {
    /// The board with this name, such as `uno`.
    pub fn named(id: &str) -> Option<Self> {
        OUR_BOARDS.iter().position(|one| *one == id).map(Self)
    }

    /// Every board there is.
    pub fn all() -> impl Iterator<Item = Self> {
        (0..OUR_BOARDS.len()).map(Self)
    }

    /// Its name in a project, such as `uno`.
    pub fn id(self) -> &'static str {
        OUR_BOARDS[self.0]
    }

    /// What it says of itself, in its folder of the library.
    pub fn package(self) -> &'static protobench_library::Board {
        &our_boards()[self.0]
    }

    fn known(self) -> &'static Known {
        &KNOWN[self.0]
    }

    /// Its pins that are pins of the chip, `D0` first, and which each is.
    pub fn pins(self) -> &'static [(Terminal, PinId)] {
        &self.known().pins
    }

    /// The chip's pin behind a pin of the board.
    pub fn chip_pin(self, terminal: Terminal) -> Option<PinId> {
        let pins = self.pins();
        let at = pins.binary_search_by_key(&terminal, |(at, _)| *at).ok()?;
        Some(pins[at].1)
    }

    /// The pin that turns on the light soldered to it.
    pub fn light(self) -> Terminal {
        self.known().light.0
    }

    /// The color of that light, and the resistor before it.
    pub(crate) fn lit(self) -> (LedColor, Ohm) {
        (self.known().light.1, Ohm(self.package().light.ohms))
    }

    /// The pin the program prints by, which the chip of the USB cable hears.
    pub fn prints(self) -> Terminal {
        self.known().hears
    }

    /// The pin the program reads what is typed by.
    pub fn listens(self) -> Terminal {
        self.known().tells
    }

    /// How fast its crystal goes.
    pub(crate) fn clock(self) -> Hertz {
        // It is read as above 0.
        let clock = std::num::NonZeroU64::new(self.package().clock);
        Hertz(clock.unwrap_or(std::num::NonZeroU64::MIN))
    }

    /// The voltage it feeds what is joined to it with, and what is between that
    /// and a pin of the headers.
    pub(crate) fn supply(self) -> (Volt, Ohm) {
        let supply = self.package().supply;
        (Volt(supply.volts), Ohm(supply.ohms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_board_of_ours_can_be_put_on_the_bench() {
        for board in Board::all() {
            assert_eq!(Board::named(board.id()), Some(board));
            assert!(board.chip_pin(board.light()).is_some());
            assert!(board.chip_pin(board.prints()).is_some());
            assert!(board.chip_pin(board.listens()).is_some());
        }
        assert_eq!(Board::named("due"), None);
        assert_eq!(Board::default().id(), "uno");
    }

    #[test]
    fn the_uno_is_the_one_it_always_was() {
        let uno = Board::default();
        let digital = (0..14).map(Terminal::Digital);
        let all: Vec<Terminal> = digital.chain((0..6).map(Terminal::Analog)).collect();
        let pins: Vec<Terminal> = uno.pins().iter().map(|(at, _)| *at).collect();
        assert_eq!(pins, all);
        for (n, at) in (0..).zip(all) {
            let pin = match n {
                0..8 => pd(n),
                8..14 => pb(n - 8),
                _ => pc(n - 14),
            };
            assert_eq!(uno.chip_pin(at), Some(pin), "{at}");
        }
        for at in ["GND", "5V", "a1", "T+1", "~1"] {
            assert_eq!(uno.chip_pin(Terminal::parse(at).unwrap()), None);
        }
        assert_eq!(uno.light(), Terminal::Digital(13));
        assert_eq!(uno.lit(), (LedColor::Yellow, Ohm(1_000.0)));
        assert_eq!(uno.prints(), Terminal::Digital(1));
        assert_eq!(uno.listens(), Terminal::Digital(0));
        assert_eq!(uno.clock().0.get(), 16_000_000);
        assert_eq!(uno.supply(), (Volt(5.0), Ohm(0.05)));
    }

    #[test]
    fn a_pin_the_chip_has_not_is_no_pin() {
        assert_eq!(chip_pin("PC6"), Some(pc(6)));
        for name in ["PB6", "PC7", "PD8", "PA0", "B5", "PB55", ""] {
            assert_eq!(chip_pin(name), None, "{name}");
        }
        let text = r#"{
            "format": 1, "is": "board", "id": "odd", "name": ["Odd", "Estranha"],
            "chip": "atmega328p", "clock": 1, "supply": {"volts": 5, "ohms": 1},
            "light": {"pin": "D0", "color": "red", "ohms": 1},
            "usb": {"hears": "D0", "tells": "D1"},
            "size": [900, 100], "stands": "beside",
            "headers": [{"at": [0, 0], "pins": [
                {"name": "D0", "chip": "PD0"}, {"name": "D1", "chip": "PD1"},
                {"name": "GND", "gives": "ground"}, {"name": "5V", "gives": "supply"}
            ]}]
        }"#;
        let read = |from: &str, to: &str| {
            assert!(text.contains(from), "{from}");
            let board = protobench_library::Board::read(&text.replace(from, to)).unwrap();
            known(&board)
        };
        assert!(read("Odd", "Even").is_ok());
        for (from, to, told) in [
            ("atmega328p", "z80", "no chip called `z80`"),
            ("\"PD1\"", "\"PZ1\"", "no pin called `PZ1`"),
            ("\"5V\"", "\"12V\"", "no terminal is called `12V`"),
            ("\"red\"", "\"pink\"", "no light is `pink`"),
        ] {
            let wrong = read(from, to).unwrap_err();
            assert!(wrong.contains(told), "{wrong}");
        }
    }
}
