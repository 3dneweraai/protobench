//! A board as its `board.json` tells it.
//!
//! A board has no code: its chip is in the program, and a board names it. What
//! is here is what is around the chip: which pin of it is behind which pin of
//! the headers and where that one is, what feeds it, and what is soldered to
//! it.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::{
    FORMAT,
    drawing::{Drawing, Known},
};

/// The most pins a board has.
const PINS: usize = 120;
/// The longest a name in it is, in letters.
const NAME: usize = 40;
/// The longest a name of the compiler's is.
const LINE: usize = 80;
/// And what it is called in a shop.
const SHOPPING: usize = 100;
/// The farthest something on it is from its middle, in millimeters.
const FARTHEST: f64 = 500.0;
/// The widest it is, in mils: half a meter.
const WIDEST: u16 = 20_000;

/// What a board says of itself.
#[derive(Debug, Clone)]
pub struct Board {
    /// Its name in a project, such as `uno`.
    pub id: String,
    /// What it is called, in English and in Portuguese.
    pub name: [String; 2],
    /// What to ask for in a shop, in the two languages.
    pub shopping: [String; 2],
    /// The chip on it, by the name the program has for it.
    pub chip: String,
    /// How fast its crystal goes, in hertz.
    pub clock: u64,
    /// The program it takes, and how one is compiled for it.
    pub program: Program,
    /// What feeds what is joined to it.
    pub supply: Supply,
    /// The light on it that a program can turn on.
    pub light: Light,
    /// The pins the chip of its USB cable is on.
    pub usb: Usb,
    /// Where its buses are, when the chip does not say.
    pub buses: Option<Buses>,
    /// How wide and how deep it is, in mils: thousandths of an inch.
    pub size: [u16; 2],
    /// Where it is on the desk.
    pub stands: OnDesk,
    /// Its pins, header by header, each from the left to the right or from the
    /// front to the back.
    pub pins: Vec<BoardPin>,
    /// How high its top is over the holes it stands in, in millimeters.
    pub top: f64,
    /// What on it can be pointed at, beside its pins.
    pub pieces: Vec<Piece>,
    /// What it is in KiCad, when that has a symbol of it.
    pub kicad: Option<InKicad>,
    /// What it looks like, of one that stands on the breadboard: the program
    /// draws the others itself.
    pub drawing: Option<Drawing>,
}

/// What a board is in the libraries of KiCad.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InKicad {
    /// The library of its symbol, and what it is called there.
    pub library: String,
    /// The name of the symbol.
    pub name: String,
    /// What is soldered in its place, with its library.
    pub footprint: String,
    /// The number each of its pins has there, by its name here: those that
    /// something can be joined to.
    pub pins: BTreeMap<String, String>,
}

/// Something on a board that can be pointed at.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    /// What it is.
    pub is: PieceKind,
    /// Its middle and its foot, as in the drawing of the board: in millimeters
    /// from the middle of its pins.
    pub at: [f64; 3],
    /// Half its width, its height, and half its depth.
    pub room: [f64; 3],
}

/// What there is on a board to point at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PieceKind {
    /// The socket of the USB cable.
    Usb,
    /// The microcontroller.
    Chip,
    /// What the chip counts time by.
    Crystal,
    /// The button that starts the program over.
    Reset,
    /// The six programming pins.
    Programming,
    /// The light a program can turn on.
    Light,
    /// The one that shows there is power.
    PowerLight,
    /// The one that blinks as data goes to the computer.
    SendsLight,
    /// The one that blinks as data comes from it.
    HearsLight,
    /// The round socket of a power supply.
    PowerJack,
    /// The chip between the USB and the microcontroller.
    UsbChip,
    /// What makes 5 V of the power supply.
    Regulator,
}

/// The program a board takes, and how one is compiled for it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Program {
    /// How many bytes of it there is room for, beside its bootloader.
    pub flash: usize,
    /// How many bytes of memory it runs with.
    pub ram: usize,
    /// What arduino-cli calls the board, such as `arduino:avr:uno`.
    pub fqbn: String,
    /// The name a sketch knows it is on this board by, such as
    /// `ARDUINO_AVR_UNO`.
    pub define: String,
    /// The folder of the Arduino core that says which pin is which.
    pub variant: String,
}

impl Program {
    /// What is wrong with it. Its names go in the command that compiles, so
    /// nothing that a shell would take for more than a name is in one.
    fn wrong(&self) -> Option<String> {
        let is_small = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        let is_large = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_';
        let is_named = |text: &str| (1..=LINE).contains(&text.len());
        let is_fqbn = self.fqbn.split(':').count() >= 3
            && self
                .fqbn
                .split([':', '=', ','])
                .all(|word| !word.is_empty())
            && self.fqbn.chars().all(|c| is_small(c) || ":=,".contains(c));
        if self.flash == 0 || self.ram == 0 {
            Some("`program.flash` and `program.ram` are above 0".into())
        } else if !is_named(&self.fqbn) || !is_fqbn {
            Some(format!(
                "`program.fqbn` is as arduino-cli has it, `arduino:avr:uno`, not `{}`",
                self.fqbn
            ))
        } else if !is_named(&self.define) || !self.define.chars().all(is_large) {
            Some(format!(
                "`program.define` is large letters, digits and `_`, not `{}`",
                self.define
            ))
        } else if !is_named(&self.variant) || !self.variant.chars().all(is_small) {
            Some(format!(
                "`program.variant` is small letters, digits and `_`, not `{}`",
                self.variant
            ))
        } else {
            None
        }
    }
}

/// What feeds what is joined to a board.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Supply {
    /// Its voltage.
    pub volts: f64,
    /// What is between it and a pin of the headers.
    pub ohms: f64,
    /// What its chip runs at, when a regulator makes that of it, which is then
    /// at a pin of the headers too. Left out, the chip is on the supply.
    pub chip: Option<f64>,
}

/// The light on a board.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Light {
    /// The pin that turns it on.
    pub pin: String,
    /// Its color, by the name an LED has it by.
    pub color: String,
    /// The resistor before it.
    pub ohms: f64,
    /// Whether it is from the supply of the chip to the pin, and so lit while
    /// the pin is low. The others are from the pin to the ground.
    #[serde(default)]
    pub low: bool,
}

/// The pins the chip of the USB cable is on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Usb {
    /// The pin it hears the board by, where the program prints.
    pub hears: String,
    /// The pin it tells the board by, where the program reads.
    pub tells: String,
    /// Whether there is no such chip, for the cable goes to the chip of the
    /// board: those two are its serial port, and what the program prints by
    /// the cable is on no pin.
    #[serde(default)]
    pub inside: bool,
}

/// Where the buses of a board are, when its chip can have them on any pins.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Buses {
    /// `SDA` and `SCL`.
    pub two_wire: [String; 2],
    /// `SCK`, `MOSI`, `MISO` and `SS`.
    pub spi: [String; 4],
}

/// Where a board is on the desk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnDesk {
    /// Beside the breadboard, with wires that go into its headers.
    Beside,
    /// On the breadboard, over the gap, from its first column: its pins are in
    /// the holes. This is the row those of its front are in, from `a`.
    Breadboard(char),
}

/// A pin of the headers of a board.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardPin {
    /// Its name in a project, such as `D13`.
    pub name: String,
    /// What is printed beside it.
    pub print: String,
    /// The pin of the chip behind it, such as `PB5`.
    pub chip: Option<String>,
    /// What it gives, where it is one of those that feed.
    pub gives: Option<Gives>,
    /// The most it gives, in amperes, where that is less than the supply does.
    pub amps: Option<f64>,
    /// Where it is, in mils from the corner of the board at its left and to its
    /// front.
    pub at: [u16; 2],
}

/// What a pin that feeds gives.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gives {
    /// The ground.
    Ground,
    /// The voltage of the supply.
    Supply,
    /// Another voltage, lower than that one.
    Volts(f64),
}

/// The file as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    format: u32,
    #[serde(rename = "is")]
    what: String,
    id: String,
    name: [String; 2],
    shopping: [String; 2],
    chip: String,
    clock: u64,
    program: Program,
    supply: Supply,
    light: Light,
    usb: Usb,
    buses: Option<Buses>,
    size: [u16; 2],
    stands: OnDesk,
    #[serde(default)]
    top: f64,
    #[serde(default)]
    pieces: Vec<Piece>,
    kicad: Option<InKicad>,
    headers: Vec<Header>,
}

/// Pins in a row, a tenth of an inch from each other.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    /// Where the first of them is.
    at: [u16; 2],
    /// Whether they go from the front of the board to its back, and not from
    /// its left to its right.
    #[serde(default)]
    up: bool,
    pins: Vec<WrittenPin>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenPin {
    name: String,
    /// Left out, its name.
    print: Option<String>,
    chip: Option<String>,
    gives: Option<Gives>,
    amps: Option<f64>,
}

/// From a pin of a header to the next, in mils.
const PITCH: usize = 100;

impl Board {
    /// Reads a `board.json`.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with it, for whoever wrote it.
    pub fn read(text: &str) -> Result<Self, String> {
        let written: Written = serde_json::from_str(text).map_err(|wrong| wrong.to_string())?;
        if written.format != FORMAT {
            return Err(format!(
                "it is in the format {}, and this reads {FORMAT}",
                written.format
            ));
        }
        if written.what != "board" {
            return Err(format!("`is` is `board`, not `{}`", written.what));
        }
        let is_plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        for (key, name) in [("id", &written.id), ("chip", &written.chip)] {
            if !(1..=NAME).contains(&name.len()) || !name.chars().all(is_plain) {
                return Err(format!(
                    "`{key}` is up to {NAME} small letters, digits and `_`, not `{name}`"
                ));
            }
        }
        if written.clock == 0 {
            return Err("`clock` is above 0".into());
        }
        if let Some(wrong) = written.program.wrong() {
            return Err(wrong);
        }
        let chip = written.supply.chip.unwrap_or(written.supply.volts);
        for (key, value) in [
            ("supply.volts", written.supply.volts),
            ("supply.chip", chip),
            ("supply.ohms", written.supply.ohms),
            ("light.ohms", written.light.ohms),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(format!("`{key}` is above 0, not {value}"));
            }
        }
        if written.size.iter().any(|side| !(1..=WIDEST).contains(side)) {
            return Err(format!("`size` is from 1 to {WIDEST} mils each way"));
        }
        let pins = laid(written.headers, written.size)?;
        let board = Self {
            id: written.id,
            name: written.name,
            shopping: written.shopping,
            chip: written.chip,
            clock: written.clock,
            program: written.program,
            supply: written.supply,
            light: written.light,
            usb: written.usb,
            buses: written.buses,
            size: written.size,
            stands: written.stands,
            pins,
            top: written.top,
            pieces: written.pieces,
            kicad: written.kicad,
            drawing: None,
        };
        if let Some(wrong) = board.wrong_in_kicad() {
            return Err(wrong);
        }
        let is_off = |piece: &Piece| {
            piece
                .room
                .iter()
                .any(|side| *side <= 0.0 || *side >= FARTHEST)
                || piece.at.iter().any(|at| at.abs() >= FARTHEST)
        };
        if !(0.0..FARTHEST).contains(&board.top) || board.pieces.iter().any(is_off) {
            return Err(format!(
                "`top` and `pieces` are in millimeters, below {FARTHEST}"
            ));
        }
        for (key, words, most) in [
            ("name", &board.name, NAME),
            ("shopping", &board.shopping, SHOPPING),
        ] {
            let is_long = |text: &String| !(1..=most).contains(&text.chars().count());
            if words.iter().any(is_long) {
                return Err(format!("`{key}` is up to {most} letters in each language"));
            }
        }
        for (key, name) in [
            ("light.pin", &board.light.pin),
            ("usb.hears", &board.usb.hears),
            ("usb.tells", &board.usb.tells),
        ] {
            if board.pin(name).is_none_or(|pin| pin.chip.is_none()) {
                return Err(format!("`{key}` is a pin of the chip, not `{name}`"));
            }
        }
        for name in board
            .buses
            .iter()
            .flat_map(|buses| buses.two_wire.iter().chain(&buses.spi))
        {
            if board.pin(name).is_none_or(|pin| pin.chip.is_none()) {
                return Err(format!("`buses` are on pins of the chip, not `{name}`"));
            }
        }
        for gives in [Gives::Ground, Gives::Supply] {
            if !board.pins.iter().any(|pin| pin.gives == Some(gives)) {
                return Err(format!("no pin gives the {gives:?}").to_lowercase());
            }
        }
        Ok(board)
    }

    /// The same with what its `drawing.json` says, where the legs are its pins
    /// in order.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with it, for whoever wrote it.
    pub fn drawn(mut self, text: &str) -> Result<Self, String> {
        let known = Known {
            legs: self.pins.len(),
            is_apart: false,
            is_number: &|_| false,
            choice: &|_| None,
            lights: 0,
            seen: std::cell::RefCell::default(),
        };
        let drawing = Drawing::read(text, &known);
        self.drawing = Some(drawing.map_err(|wrong| format!("drawing.json: {wrong}"))?);
        Ok(self)
    }

    /// What is wrong with what it is in KiCad: there every pin that is used has
    /// a number of its own.
    fn wrong_in_kicad(&self) -> Option<String> {
        let kicad = self.kicad.as_ref()?;
        let used = self.pins.iter().filter(|pin| pin.is_used());
        let mut none = used.filter(|pin| !kicad.pins.contains_key(&pin.name));
        if let Some(pin) = none.next() {
            return Some(format!("`kicad.pins` has no number for {}", pin.name));
        }
        let mut numbers: Vec<&String> = Vec::new();
        for (name, number) in &kicad.pins {
            if self.pin(name).is_none_or(|pin| !pin.is_used()) {
                return Some(format!("`kicad.pins` has {name}, which is no pin to use"));
            }
            if numbers.contains(&number) {
                return Some(format!("two pins are {number} in `kicad.pins`"));
            }
            numbers.push(number);
        }
        None
    }

    /// The pin with this name.
    pub fn pin(&self, name: &str) -> Option<&BoardPin> {
        self.pins.iter().find(|pin| pin.name == name)
    }
}

impl BoardPin {
    /// Whether anything can be plugged into it: one that is there and does
    /// nothing on the bench is only to be seen.
    pub fn is_used(&self) -> bool {
        self.chip.is_some() || self.gives.is_some()
    }
}

/// Each pin of the headers of a board of this size, where it is.
fn laid(headers: Vec<Header>, size: [u16; 2]) -> Result<Vec<BoardPin>, String> {
    let mut pins: Vec<BoardPin> = Vec::new();
    for header in headers {
        for (n, pin) in header.pins.into_iter().enumerate() {
            let name = pin.name;
            if !(1..=NAME).contains(&name.chars().count()) {
                return Err(format!("the name of a pin is up to {NAME} letters"));
            }
            let print = pin.print.unwrap_or_else(|| name.clone());
            if print.chars().count() > NAME {
                return Err(format!("{name}: `print` is up to {NAME} letters"));
            }
            if pins.iter().any(|other| other.name == name) {
                return Err(format!("two pins are called `{name}`"));
            }
            if let Some(Gives::Volts(volts)) = pin.gives
                && !(volts.is_finite() && volts > 0.0)
            {
                return Err(format!("{name} gives a voltage above 0, not {volts}"));
            }
            if let Some(amps) = pin.amps {
                if !matches!(pin.gives, Some(Gives::Volts(_))) {
                    return Err(format!("{name}: `amps` is for one that gives `volts`"));
                }
                if !(amps.is_finite() && amps > 0.0) {
                    return Err(format!("{name} gives more than 0 A, not {amps}"));
                }
            }
            if let Some(chip) = &pin.chip {
                if pin.gives.is_some() {
                    return Err(format!("{name} is a pin of the chip, or gives, not both"));
                }
                if pins.iter().any(|other| other.chip.as_ref() == Some(chip)) {
                    return Err(format!("two pins are `{chip}` of the chip"));
                }
            }
            let mut at = header.at;
            let along = &mut at[usize::from(header.up)];
            *along = u16::try_from(usize::from(*along) + n * PITCH).unwrap_or(u16::MAX);
            if at[0] > size[0] || at[1] > size[1] {
                return Err(format!("{name} is off the board"));
            }
            pins.push(BoardPin {
                name,
                print,
                chip: pin.chip,
                gives: pin.gives,
                amps: pin.amps,
                at,
            });
            if pins.len() > PINS {
                return Err(format!("a board has up to {PINS} pins"));
            }
        }
    }
    Ok(pins)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{
            "format": 1, "is": "board", "id": "tiny", "name": ["Tiny", "Pequena"],
            "shopping": ["Tiny board", "Placa pequena"],
            "chip": "atmega328p", "clock": 8000000,
            "program": {"flash": 30000, "ram": 2048, "fqbn": "arduino:avr:tiny:cpu=slow",
                        "define": "ARDUINO_AVR_TINY", "variant": "standard"},
            "supply": {"volts": 3.3, "ohms": 0.05},
            "light": {"pin": "D2", "color": "red", "ohms": 470},
            "usb": {"hears": "D1", "tells": "D0"},
            "size": [500, 400], "stands": "beside",
            "headers": [
                {"at": [100, 50], "pins": [
                    {"name": "D0", "chip": "PD0"},
                    {"name": "D1", "chip": "PD1", "print": "TX"},
                    {"name": "D2", "chip": "PD2"}
                ]},
                {"at": [100, 350], "pins": [
                    {"name": "GND", "gives": "ground"},
                    {"name": "NC"},
                    {"name": "3V", "gives": "supply"}
                ]}
            ]
        }"#;

    fn with(changed: &str, to: &str) -> Result<Board, String> {
        assert!(GOOD.contains(changed), "{changed}");
        Board::read(&GOOD.replacen(changed, to, 1))
    }

    #[test]
    fn each_pin_is_a_tenth_of_an_inch_from_the_one_before_it() {
        let tiny = Board::read(GOOD).unwrap();
        let at: Vec<_> = tiny.pins.iter().map(|pin| (&*pin.name, pin.at)).collect();
        assert_eq!(at[0], ("D0", [100, 50]));
        assert_eq!(at[2], ("D2", [300, 50]));
        assert_eq!(at[5], ("3V", [300, 350]));
        assert_eq!(tiny.pin("D1").unwrap().print, "TX");
        assert_eq!(tiny.pin("D2").unwrap().print, "D2");
        assert_eq!(tiny.pin("D2").unwrap().chip.as_deref(), Some("PD2"));
        assert!(tiny.pin("D3").is_none());
        // One that does nothing is there to be seen, and takes no wire.
        let used: Vec<_> = tiny.pins.iter().map(BoardPin::is_used).collect();
        assert_eq!(used, [true, true, true, true, false, true]);
    }

    #[test]
    fn a_header_goes_to_the_right_or_up() {
        let up = r#"{"at": [100, 50], "up": true, "pins""#;
        let tiny = with(r#"{"at": [100, 50], "pins""#, up).unwrap();
        assert_eq!(tiny.pin("D0").unwrap().at, [100, 50]);
        assert_eq!(tiny.pin("D2").unwrap().at, [100, 250]);
        // And not off the board: it is 400 mils deep.
        let far = with(r#"{"at": [100, 350], "pins""#, &up.replace("50]", "350]"));
        assert!(far.unwrap_err().contains("off the board"));
    }

    #[test]
    fn what_is_wrong_with_a_board_is_told_to_whoever_wrote_it() {
        for (changed, to, told) in [
            ("\"format\": 1", "\"format\": 9", "format 9"),
            ("\"board\"", "\"part\"", "`is` is `board`"),
            ("\"id\": \"tiny\"", "\"id\": \"Tiny!\"", "`id`"),
            ("atmega328p", "ATmega328P", "`chip`"),
            ("8000000", "0", "`clock`"),
            ("30000", "0", "`program.flash`"),
            (":cpu=slow", " && rm", "`program.fqbn`"),
            ("arduino:avr:tiny:cpu=slow", "tiny", "`program.fqbn`"),
            ("AVR_TINY", "AVR_TINY -x", "`program.define`"),
            ("\"standard\"", "\"../else\"", "`program.variant`"),
            ("3.3", "0", "`supply.volts`"),
            ("470", "-1", "`light.ohms`"),
            ("[500, 400]", "[500, 0]", "`size`"),
            ("[500, 400]", "[250, 400]", "D2 is off the board"),
            ("\"beside\"", "\"above\"", "above"),
            ("Pequena", "", "`name`"),
            ("Tiny board", "", "`shopping`"),
            ("{\"pin\": \"D2\"", "{\"pin\": \"D9\"", "`light.pin`"),
            ("\"hears\": \"D1\"", "\"hears\": \"GND\"", "`usb.hears`"),
            ("\"NC\"", "\"D1\"", "two pins are called `D1`"),
            ("\"PD2\"", "\"PD1\"", "two pins are `PD1`"),
            ("\"PD2\"", "\"PD2\", \"gives\": \"ground\"", "not both"),
            ("\"NC\"", "\"NC\", \"gives\": {\"volts\": 0}", "NC gives"),
            (", \"gives\": \"ground\"", "", "gives the ground"),
            (", \"gives\": \"supply\"", "", "gives the supply"),
            ("\"clock\"", "\"clocks\"", "clocks"),
            ("\"stands\"", "\"top\": 900, \"stands\"", "`top`"),
            (
                "\"stands\"",
                "\"kicad\": {\"library\": \"A\", \"name\": \"B\", \"footprint\": \"C:D\", \
                 \"pins\": {\"D0\": \"1\"}}, \"stands\"",
                "no number for D1",
            ),
            (
                "\"stands\"",
                "\"pieces\": [{\"is\": \"usb\", \"at\": [0, 1, 0], \"room\": [1, 0, 1]}], \"stands\"",
                "`pieces`",
            ),
        ] {
            let wrong = with(changed, to).unwrap_err();
            assert!(wrong.contains(told), "{to}: {wrong}");
        }
    }

    #[test]
    fn a_board_is_drawn_from_its_pins() {
        let with = |along: &str| {
            let text = format!(
                r#"{{"along": {along}, "body": {{"half": [6, 5], "tall": [0, 8]}},
                    "paints": {{}}, "shapes": [{{"pins": 5}}]}}"#
            );
            Board::read(GOOD).unwrap().drawn(&text)
        };
        assert!(with("[1, 3]").unwrap().drawing.is_some());
        let wrong = with("[1, 99]").unwrap_err();
        assert!(wrong.starts_with("drawing.json: "), "{wrong}");
    }
}
