//! The board of a project, as its folder in the library says.

use std::sync::LazyLock;

use protobench_contracts::{Hertz, Ohm, PinId, Volt};
use protobench_library::{Gives, OUR_BOARDS, OnDesk, our_boards};
use serde::{Deserialize, Serialize, de};

use crate::{COLUMNS, Chip, LedColor, Terminal};

/// A board a project can be on. The usual one is the Uno.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Board(usize);

/// What the program asks of a board all the time, found once.
#[derive(Debug)]
struct Known {
    chip: Chip,
    /// The pins that are pins of the chip, `D0` first, and which each is.
    pins: Vec<(Terminal, PinId)>,
    light: (Terminal, LedColor),
    hears: Terminal,
    tells: Terminal,
    /// `SDA` and `SCL` of its I²C.
    two_wire: [Terminal; 2],
    /// `SCK`, `MOSI`, `MISO` and `SS` of its SPI.
    spi: [Terminal; 4],
    /// Every pin something can be joined to, in order.
    takes: Vec<Terminal>,
    /// Those that give a voltage that is not the supply's.
    others: Vec<(Terminal, Volt)>,
    /// Where it stands on the breadboard, if it does.
    seat: Option<Seat>,
}

/// A board on the breadboard.
#[derive(Debug)]
struct Seat {
    /// The hole each of its pins is in, but for those that do nothing on the
    /// bench.
    pins: Vec<(Terminal, Terminal)>,
    /// The hole of every pin, in the order of the board.
    all: Vec<Terminal>,
    /// The holes nothing can go in, a bit for each column, row by row: those it
    /// is over, and those joined to a pin of it that does nothing here and
    /// would do something on a table.
    over: [u32; ROWS as usize],
}

/// The rows of the breadboard, `a` to `j`.
const ROWS: u8 = 10;

static KNOWN: LazyLock<Vec<Known>> = LazyLock::new(|| {
    let each = our_boards().iter().map(|board| {
        known(board).unwrap_or_else(|wrong| panic!("the board `{}` of ours: {wrong}", board.id))
    });
    each.collect()
});

/// Reads what is said in names.
fn known(board: &protobench_library::Board) -> Result<Known, String> {
    let chip = Chip::named(&board.chip)
        .ok_or_else(|| format!("the program has no chip called `{}`", board.chip))?;
    let terminal =
        |name: &str| Terminal::parse(name).ok_or_else(|| format!("no terminal is called `{name}`"));
    let (mut pins, mut takes, mut others) = (Vec::new(), Vec::new(), Vec::new());
    for pin in board.pins.iter().filter(|pin| pin.is_used()) {
        let at = terminal(&pin.name)?;
        if !at.is_on_board() {
            return Err(format!("`{}` is a place of the breadboard", pin.name));
        }
        takes.push(at);
        if let Some(Gives::Volts(volts)) = pin.gives {
            others.push((at, Volt(volts)));
        }
        if let Some(name) = &pin.chip {
            let of_chip = chip
                .pin_named(name)
                .ok_or_else(|| format!("the chip has no pin called `{name}`"))?;
            pins.push((at, of_chip));
        }
    }
    pins.sort_unstable();
    takes.sort_unstable();
    let color = &board.light.color;
    let color = serde_json::from_value(color.as_str().into());
    let color: LedColor = color.map_err(|_| format!("no light is `{}`", board.light.color))?;
    let (two_wire, spi) = buses(board, chip, &pins)?;
    let has_three = others.iter().any(|(at, _)| *at == Terminal::Three);
    if board.light.low && board.supply.chip.is_some() && !has_three {
        return Err("no pin gives what feeds its chip, and its light is lit from there".into());
    }
    Ok(Known {
        chip,
        two_wire,
        spi,
        pins,
        light: (terminal(&board.light.pin)?, color),
        hears: terminal(&board.usb.hears)?,
        tells: terminal(&board.usb.tells)?,
        takes,
        others,
        seat: match board.stands {
            OnDesk::Beside => None,
            OnDesk::Breadboard(row) => Some(seat(board, row)?),
        },
    })
}

/// Where the I²C and the SPI of a board are: where its chip has them, or where
/// its folder says programs have them.
fn buses(
    board: &protobench_library::Board,
    chip: Chip,
    pins: &[(Terminal, PinId)],
) -> Result<([Terminal; 2], [Terminal; 4]), String> {
    let named = |name: &String| {
        Terminal::parse(name).ok_or_else(|| format!("no terminal is called `{name}`"))
    };
    let all = |names: &[String]| names.iter().map(named).collect::<Result<Vec<_>, _>>();
    let on = |bus: &[PinId]| -> Result<Vec<Terminal>, String> {
        let pins = bus.iter().map(|pin| {
            let here = pins.iter().find(|(_, its)| its == pin);
            here.map(|(at, _)| *at)
        });
        let pins: Option<Vec<Terminal>> = pins.collect();
        pins.ok_or_else(|| "a pin of a bus of its chip is at no pin of it".into())
    };
    let (two_wire, spi) = match (chip.buses(), &board.buses) {
        (Some((two_wire, spi)), None) => (on(&two_wire)?, on(&spi)?),
        (None, Some(buses)) => (all(&buses.two_wire)?, all(&buses.spi)?),
        (Some(_), Some(_)) => return Err("`buses` is for a chip that has them on any pin".into()),
        (None, None) => return Err("its chip has its buses on any pin: `buses` says which".into()),
    };
    Ok(([two_wire[0], two_wire[1]], [spi[0], spi[1], spi[2], spi[3]]))
}

/// How far a row is from `a`, in tenths of an inch: the gap in the middle is as
/// wide as three.
fn height(row: u8) -> u16 {
    u16::from(row) + if row < 5 { 0 } else { 2 }
}

/// Finds the holes a board is in, with the pins of its front in this row and
/// the first of them in the first column.
fn seat(board: &protobench_library::Board, front: char) -> Result<Seat, String> {
    let front = Terminal::parse(&format!("{front}1"));
    let Some(Terminal::Hole { row: front, .. }) = front else {
        return Err("it stands on a row of the breadboard, from `a` to `j`".into());
    };
    let first = |side: usize| board.pins.iter().map(|pin| pin.at[side]).min().unwrap_or(0);
    let (left, near) = (first(0), first(1));
    let rows = 0..ROWS;
    let mut seat = Seat {
        pins: Vec::new(),
        all: Vec::new(),
        over: [0; ROWS as usize],
    };
    // Where each hole is on the board, which can be off its edges.
    for row in rows.clone() {
        let up = 100 * (i32::from(height(row)) - i32::from(height(front))) + i32::from(near);
        for column in 1..=COLUMNS {
            let across = 100 * i32::from(column - 1) + i32::from(left);
            let is_on = |at: i32, side: usize| (0..=i32::from(board.size[side])).contains(&at);
            if is_on(across, 0) && is_on(up, 1) {
                seat.over[usize::from(row)] |= 1 << column;
            }
        }
    }
    for pin in &board.pins {
        let nowhere = || format!("{} is in no hole of the breadboard", pin.name);
        let (across, up) = (pin.at[0] - left, pin.at[1] - near);
        let mut same = rows
            .clone()
            .filter(|row| height(*row) * 100 == up + height(front) * 100);
        let row = same.next().ok_or_else(nowhere)?;
        let column = u8::try_from(across / 100 + 1).map_err(|_| nowhere())?;
        if across % 100 != 0 || column > COLUMNS {
            return Err(nowhere());
        }
        let hole = Terminal::Hole { row, column };
        if seat.pins.iter().any(|(_, other)| other.is_joined_to(hole)) {
            return Err(format!("{} is joined to another pin", pin.name));
        }
        seat.all.push(hole);
        if pin.is_used() {
            let at = Terminal::parse(&pin.name).ok_or_else(nowhere)?;
            seat.pins.push((at, hole));
        } else {
            let first = usize::from(row / 5 * 5);
            for row in &mut seat.over[first..first + 5] {
                *row |= 1 << column;
            }
        }
    }
    Ok(seat)
}

/// Those that are on the bench and nobody is offered yet, for something of
/// them is missing elsewhere: how a program gets to each, what the checker has
/// to know of it, and how it is assembled and drawn as a schematic.
const COMING: [&str; 1] = ["esp32c3_supermini"];

impl Board {
    /// The board with this name, such as `uno`.
    pub fn named(id: &str) -> Option<Self> {
        OUR_BOARDS.iter().position(|one| *one == id).map(Self)
    }

    /// Every board a project can be made for.
    pub fn all() -> impl Iterator<Item = Self> {
        let all = (0..OUR_BOARDS.len()).map(Self);
        all.filter(|board| !COMING.contains(&board.id()))
    }

    /// Its name in a project, such as `uno`.
    pub fn id(self) -> &'static str {
        OUR_BOARDS[self.0]
    }

    /// What it says of itself, in its folder of the library.
    pub fn package(self) -> &'static protobench_library::Board {
        &our_boards()[self.0]
    }

    /// What it is called, in English and in Portuguese.
    pub fn called(self) -> [&'static str; 2] {
        self.package().name.each_ref().map(String::as_str)
    }

    /// How many bytes of program it takes, beside its bootloader.
    pub fn flash(self) -> usize {
        self.package().program.flash
    }

    /// How many bytes the file of a program for it can be. That of a chip with
    /// its flash beside it is all of that flash, with what starts the program.
    pub fn largest(self) -> usize {
        match self.chip() {
            Chip::Avr(_) => self.flash(),
            chip @ Chip::Esp32c3 => chip.flash() as usize,
        }
    }

    /// Whether it is the one a project is on when it says none.
    #[allow(clippy::trivially_copy_pass_by_ref)] // `serde` asks for it so.
    pub fn is_usual(&self) -> bool {
        *self == Self::default()
    }

    /// Whether a project can join something to this pin of a board, being on
    /// this one.
    pub fn has(self, pin: Terminal) -> bool {
        self.known().takes.binary_search(&pin).is_ok()
    }

    /// Every pin of it that something can be joined to, in order.
    pub fn takes(self) -> &'static [Terminal] {
        &self.known().takes
    }

    /// The pins that give a voltage that is not the supply's, and which.
    pub(crate) fn others(self) -> &'static [(Terminal, Volt)] {
        &self.known().others
    }

    /// The most a pin that gives a voltage of its own gives, in amperes, where
    /// that is known.
    pub fn most_from(self, at: Terminal) -> Option<f64> {
        let name = at.to_string();
        self.package().pin(&name)?.amps
    }

    /// Whether it stands on the breadboard, with its pins in the holes, and not
    /// beside it.
    pub fn is_on_breadboard(self) -> bool {
        self.known().seat.is_some()
    }

    /// Each of its pins with the hole it is in: none of a board that is beside
    /// the breadboard.
    pub fn seats(self) -> &'static [(Terminal, Terminal)] {
        self.known().seat.as_ref().map_or(&[], |seat| &seat.pins)
    }

    /// Every pin of it with the hole it is in, those that do nothing on the
    /// bench too, in the order of the board.
    pub fn stands_in(
        self,
    ) -> impl ExactSizeIterator<Item = (&'static protobench_library::BoardPin, Terminal)> {
        let all: &[Terminal] = self.known().seat.as_ref().map_or(&[], |seat| &seat.all);
        self.package().pins.iter().zip(all.iter().copied())
    }

    /// The hole a pin of it is in.
    pub fn seat(self, pin: Terminal) -> Option<Terminal> {
        let mut seats = self.seats().iter();
        seats.find(|(at, _)| *at == pin).map(|(_, hole)| *hole)
    }

    /// The pin of it that the breadboard joins to this hole.
    pub fn pin_by(self, hole: Terminal) -> Option<Terminal> {
        let mut seats = self.seats().iter();
        seats
            .find(|(_, seat)| seat.is_joined_to(hole))
            .map(|(pin, _)| *pin)
    }

    /// Whether nothing can go there because of the board: it is over the hole,
    /// or it stands on that pin, or a pin of it that does nothing on the bench
    /// is joined to the hole and would do something on a table.
    pub fn is_over(self, at: Terminal) -> bool {
        let Some(seat) = &self.known().seat else {
            return false;
        };
        match at {
            Terminal::Hole { row, column } => seat.over[usize::from(row)] & (1 << column) != 0,
            _ => at.is_on_board(),
        }
    }

    fn known(self) -> &'static Known {
        &KNOWN[self.0]
    }

    /// The chip it has.
    pub fn chip(self) -> Chip {
        self.known().chip
    }

    /// What it has written at a pin of the chip: the terminal it goes to.
    pub fn at(self, pin: PinId) -> Option<Terminal> {
        let found = self.pins().iter().find(|(_, its)| *its == pin);
        found.map(|(at, _)| *at)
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

    /// Whether that light is lit while its pin is low.
    pub fn lights_low(self) -> bool {
        self.package().light.low
    }

    /// Whether its USB cable goes to its chip, and what the program prints by
    /// it is on no pin.
    pub fn is_usb_inside(self) -> bool {
        self.package().usb.inside
    }

    /// Whether the voltage of a pin of it can be measured.
    pub fn measures(self, pin: Terminal) -> bool {
        matches!(pin, Terminal::Analog(_)) && self.has(pin)
            || self
                .chip_pin(pin)
                .is_some_and(|pin| self.chip().measures(pin))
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

    /// Where its I²C is: `SDA` and `SCL`.
    pub fn two_wire(self) -> [Terminal; 2] {
        self.known().two_wire
    }

    /// Where its SPI is: `SCK`, `MOSI`, `MISO` and `SS`.
    pub fn spi(self) -> [Terminal; 4] {
        self.known().spi
    }

    /// The last of its pins that measure, which begin at `A0`.
    pub fn last_analog(self) -> Terminal {
        let measures = |at: &&Terminal| matches!(at, Terminal::Analog(_));
        let last = self.takes().iter().filter(measures).max();
        last.copied().unwrap_or(Terminal::Analog(0))
    }

    /// How many steps its chip does in a second.
    pub fn clock(self) -> Hertz {
        // It is read as above 0.
        let clock = std::num::NonZeroU64::new(self.package().clock);
        Hertz(clock.unwrap_or(std::num::NonZeroU64::MIN))
    }

    /// The pin its chip is fed from, which is another than that of the supply
    /// when a regulator makes it.
    pub(crate) fn feeds_chip(self) -> Terminal {
        if self.package().supply.chip.is_some() {
            Terminal::Three
        } else {
            Terminal::Five
        }
    }

    /// What its chip runs at, and a pin of it that is high gives.
    pub fn logic(self) -> Volt {
        let supply = self.package().supply;
        Volt(supply.chip.unwrap_or(supply.volts))
    }

    /// The voltage it feeds what is joined to it with, and what is between that
    /// and a pin of the headers.
    pub(crate) fn supply(self) -> (Volt, Ohm) {
        let supply = self.package().supply;
        (Volt(supply.volts), Ohm(supply.ohms))
    }
}

impl Serialize for Board {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.id())
    }
}

impl<'de> Deserialize<'de> for Board {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let id = String::deserialize(deserializer)?;
        Self::named(&id).ok_or_else(|| {
            let all: Vec<&str> = Self::all().map(Self::id).collect();
            let all = all.join(", ");
            de::Error::custom(format!("no board is called {id:?}: there are {all}"))
        })
    }
}

#[cfg(test)]
mod tests {
    use protobench_engine_avr::{Model, pb, pc, pd};

    use super::*;

    fn at(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    #[test]
    fn a_nano_stands_across_the_gap_with_its_pins_in_the_holes() {
        let nano = Board::named("nano").unwrap();
        assert!(nano.is_on_breadboard());
        for (pin, hole) in [
            ("D13", "c1"),
            ("3V3", "c2"),
            ("A0", "c4"),
            ("5V", "c12"),
            ("GND", "c14"),
            ("D12", "g1"),
            ("D5", "g8"),
            ("GND2", "g12"),
            ("D1", "g15"),
        ] {
            assert_eq!(nano.seat(at(pin)), Some(at(hole)), "{pin}");
            assert_eq!(nano.pin_by(at(hole)), Some(at(pin)));
        }
        assert_eq!(nano.pin_by(at("j8")), Some(at("D5")));
        assert_eq!(nano.pin_by(at("a8")), Some(at("A4")));
        for free in [
            "a1", "b1", "h1", "j15", "a16", "j16", "c17", "g17", "T+1", "~1",
        ] {
            assert!(!nano.is_over(at(free)), "{free}");
        }
        // Under it, one of its pins, and what is joined to its reset, to its
        // reference and to its input, which do nothing here.
        for not in [
            "c1", "e1", "f9", "g16", "D5", "GND", "a3", "a13", "b15", "h13",
        ] {
            assert!(nano.is_over(at(not)), "{not}");
        }
        assert!(nano.has(at("3V3")) && nano.has(at("GND2")) && !nano.has(at("GND3")));
        assert!(nano.has(at("A7")) && !nano.has(at("A8")) && !nano.has(at("a1")));
        assert_eq!(nano.chip_pin(at("A6")), Some(protobench_engine_avr::ADC6));
        assert_eq!(nano.chip_pin(at("A7")), Some(protobench_engine_avr::ADC7));
        assert_eq!(nano.others(), [(at("3V3"), Volt(3.3))]);

        for board in Board::all() {
            assert_eq!(board.others(), [(at("3V3"), Volt(3.3))], "{}", board.id());
            assert_eq!(board.most_from(at("3V3")), Some(0.05));
            assert_eq!(board.most_from(at("5V")), None);
        }

        let uno = Board::default();
        assert!(!uno.is_on_breadboard() && uno.seats().is_empty());
        assert!(!uno.is_over(at("c1")) && !uno.is_over(at("D5")));
        assert_eq!((uno.seat(at("D5")), uno.pin_by(at("g8"))), (None, None));
        assert!(uno.has(at("GND3")) && !uno.has(at("D14")) && uno.has(at("3V3")));
        assert!(!uno.has(at("A6")) && !uno.has(at("A7")));
    }

    #[test]
    fn every_board_of_ours_can_be_put_on_the_bench() {
        for board in Board::all() {
            assert_eq!(Board::named(board.id()), Some(board));
            assert!(board.chip_pin(board.light()).is_some());
            assert!(board.chip_pin(board.prints()).is_some());
            assert!(board.chip_pin(board.listens()).is_some());
        }
        for id in ["uno", "nano"] {
            let board = Board::named(id).unwrap();
            assert_eq!(board.two_wire(), ["A4", "A5"].map(at));
            assert_eq!(board.spi(), ["D13", "D11", "D12", "D10"].map(at));
        }
        let last = |id| Board::named(id).unwrap().last_analog();
        assert_eq!([last("uno"), last("nano")], ["A5", "A7"].map(at));
        assert_eq!(Board::named("due"), None);
        // One that is coming is found by its name, and is offered to nobody.
        for id in COMING {
            let board = Board::named(id).unwrap();
            assert!(Board::all().all(|offered| offered != board), "{id}");
        }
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
        assert_eq!(uno.chip(), Chip::Avr(Model::Atmega328p));
        assert_eq!(uno.at(pc(5)), Some(Terminal::Analog(5)));
        assert_eq!(uno.at(pc(6)), None, "the reset is on no pin of the bench");
        assert_eq!(uno.light(), Terminal::Digital(13));
        assert_eq!(uno.lit(), (LedColor::Yellow, Ohm(1_000.0)));
        assert_eq!(uno.prints(), Terminal::Digital(1));
        assert_eq!(uno.listens(), Terminal::Digital(0));
        assert_eq!(uno.clock().0.get(), 16_000_000);
        assert_eq!(uno.supply(), (Volt(5.0), Ohm(0.05)));
    }

    #[test]
    fn a_mega_has_each_of_its_pins() {
        let mega = Board::named("mega").unwrap();
        assert_eq!(
            (mega.chip(), mega.flash()),
            (Chip::Avr(Model::Atmega2560), 253_952)
        );
        assert_eq!(mega.pins().len(), 54 + 16);
        for (name, port, bit) in [
            ("D0", 'E', 0),
            ("D4", 'G', 5),
            ("D13", 'B', 7),
            ("D21", 'D', 0),
            ("D44", 'L', 5),
            ("D53", 'B', 0),
            ("A7", 'F', 7),
            ("A15", 'K', 7),
        ] {
            let pin = Model::Atmega2560.pin(port, bit).unwrap();
            assert_eq!(mega.chip_pin(at(name)), Some(pin), "{name}");
            assert_eq!(mega.at(pin), Some(at(name)), "{name}");
        }
        for (one, other) in [("5V", "5V3"), ("GND", "GND5")] {
            assert!(mega.has(at(one)) && mega.has(at(other)));
            assert!(at(one).is_joined_to(at(other)), "joined inside the board");
        }
        assert!(!at("5V").is_joined_to(at("GND")));
        assert!(!mega.is_on_breadboard() && !mega.has(at("5V4")));
        // The two rows at its right go up, an odd pin beside each even one.
        let place = |name| mega.package().pin(name).unwrap().at;
        assert_eq!(
            (place("D22"), place("D23")),
            ([3_700, 1_900], [3_800, 1_900])
        );
        assert_eq!((place("D52"), place("D53")), ([3_700, 400], [3_800, 400]));
    }

    #[test]
    fn a_pin_the_chip_has_not_is_no_pin() {
        let text = r#"{
            "format": 1, "is": "board", "id": "odd", "name": ["Odd", "Estranha"],
            "shopping": ["Odd", "Estranha"],
            "chip": "atmega328p", "clock": 1, "supply": {"volts": 5, "ohms": 1},
            "light": {"pin": "D0", "color": "red", "ohms": 1},
            "usb": {"hears": "D0", "tells": "D0"},
            "size": [900, 100], "stands": "beside",
            "program": {"flash": 1, "ram": 1, "fqbn": "a:b:c", "define": "A", "variant": "a"},
            "headers": [{"at": [0, 0], "pins": [
                {"name": "D0", "chip": "PD0"}, {"name": "D1", "chip": "PD1"},
                {"name": "D2", "chip": "PB2"}, {"name": "D3", "chip": "PB3"},
                {"name": "D4", "chip": "PB4"}, {"name": "D5", "chip": "PB5"},
                {"name": "D6", "chip": "PC4"}, {"name": "D7", "chip": "PC5"},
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
            ("\"PC4\"", "\"PC3\"", "a pin of a bus of its chip"),
            ("\"5V\"", "\"12V\"", "no terminal is called `12V`"),
            ("\"red\"", "\"pink\"", "no light is `pink`"),
            (
                "\"D1\", \"chip\"",
                "\"a1\", \"chip\"",
                "a place of the breadboard",
            ),
            ("\"beside\"", "{\"breadboard\": \"k\"}", "from `a` to `j`"),
        ] {
            let wrong = read(from, to).unwrap_err();
            assert!(wrong.contains(told), "{wrong}");
        }
    }
}
