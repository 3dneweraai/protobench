//! A project on file, and the bench it describes.
//!
//! Every project made with Protobench is open: the file names an open license,
//! and one without it does not open. Who made it may be told or not.

mod amount;
mod board;
mod build;
mod bus;
mod check;
mod chip;
mod copied;
mod cost;
mod edit;
mod findings;
mod generators;
mod harm;
mod heed;
mod kind;
mod lately;
mod libraries;
mod merge;
mod named;
mod needs;
mod netlist;
mod note;
mod paths;
mod record;
mod recording;
mod replay;
mod shopping;
mod story;
mod sweep;
mod terminal;
mod together;
mod twins;
mod why;

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

pub use amount::{BANDS, bands, capacitance};
pub use board::Board;
pub use build::{
    Act, Built, Found, Look, Moves, Past, Problem, Search, Sought, build, build_on, build_to_see,
};
pub use chip::{Chip, program_of_image};
pub use copied::{Copied, Pasted};
pub use cost::{Cost, Day, Estimate, Offer, Prices, Region, Span};
pub use edit::{Refusal, WIRE_COLORS};
pub use findings::{Finding, Pick, Severity, Trouble, Words, fill, findings, nominal, quantity};
pub use generators::Generator;
pub use harm::{Harm, Hurt, Suffers};
pub use heed::{CHIP_LIMIT, Did, PIN_LIMIT, PIN_VOLTS, PartDid, PinDid, SUPPLY_LIMIT};
pub use kind::Kind;
pub use merge::{Changes, Last, Merged};
pub use needs::{Deed, Need, Talk};
pub use netlist::{Net, NetKind, Netlist};
pub use note::{BENCH_NOTES, NOTE_LIMIT, Note, PART_NOTES, Paper};
pub use paths::{Along, Link, Paths, Route};
pub use protobench_contracts::{PinUse, Reads};
pub use protobench_core::Tally;
pub use protobench_instruments::Wave;
pub use protobench_library::{
    Choice, Hand, Keypad, Note as Advice, OUR_BOARDS, Pin, Range, Reversed, Shows, Side as Pole,
    Unit, date, guide,
};
pub use protobench_parts::{
    Asked, Disk, Framing, Hours, Keys, Knob, Line, Panel, Picture, Pixels, Screen, Steps, Tone,
};
pub use record::{Facts, Record};
pub use recording::Recording;
pub use replay::Replay;
pub use shopping::{Both, Buy, End, Good, Jumper, Placed, WIRE_NAMES, wire_color, wires_words};
pub use story::{Change, Edit, Lines, Side, Story, diff};
pub use sweep::{Sweep, Sweeping};
pub use terminal::{COLUMNS, Terminal};
pub use together::Moved;
pub use why::{Answer, Check, Proof, State, Step, Stray, Told, Wish, why};

/// The version of the file format this crate writes. Version 2 added
/// `repository` and `source`; a file of version 1 still opens.
pub const FORMAT: u32 = 2;
/// The one a project on another board than an Uno is written in: a program from
/// before there were others would take it for an Uno, and refuses it instead.
pub const FORMAT_OF_BOARDS: u32 = 3;
/// The one of a file that names libraries of parts, for the same reason. It is
/// only in the file: in a [`Project`] the libraries themselves say it.
pub const FORMAT_OF_LIBRARIES: u32 = 4;

/// The licenses a project may carry. All let anyone use, study, change and
/// share it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum License {
    /// For hardware, permissive.
    #[serde(rename = "CERN-OHL-P-2.0")]
    CernOhlP,
    /// For hardware, weakly reciprocal.
    #[serde(rename = "CERN-OHL-W-2.0")]
    CernOhlW,
    /// For hardware, reciprocal: what is made from it stays open.
    #[serde(rename = "CERN-OHL-S-2.0")]
    CernOhlS,
    /// Permissive.
    #[serde(rename = "MIT")]
    Mit,
    /// Permissive, with a patent grant.
    #[serde(rename = "Apache-2.0")]
    Apache,
    /// Creative Commons, by attribution.
    #[serde(rename = "CC-BY-4.0")]
    CcBy,
    /// Creative Commons, by attribution, share alike.
    #[serde(rename = "CC-BY-SA-4.0")]
    CcBySa,
    /// Public domain.
    #[serde(rename = "CC0-1.0")]
    Cc0,
}

impl License {
    /// Its SPDX identifier.
    pub fn spdx(self) -> &'static str {
        match self {
            Self::CernOhlP => "CERN-OHL-P-2.0",
            Self::CernOhlW => "CERN-OHL-W-2.0",
            Self::CernOhlS => "CERN-OHL-S-2.0",
            Self::Mit => "MIT",
            Self::Apache => "Apache-2.0",
            Self::CcBy => "CC-BY-4.0",
            Self::CcBySa => "CC-BY-SA-4.0",
            Self::Cc0 => "CC0-1.0",
        }
    }
}

/// A project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// Version of the format: [`FORMAT`], or [`FORMAT_OF_BOARDS`].
    pub format: u32,
    /// Its name.
    pub name: String,
    /// The open license it is under. Required.
    pub license: License,
    /// Who made it. Left out, the project is anonymous, and just as open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// The program, an Intel HEX file next to this one.
    pub firmware: String,
    /// What the program was made from, a file next to this one. Left out, the
    /// project carries only what was compiled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The public repository it is kept in, such as `ada/dimmer`. Left out, it
    /// was not published yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    /// Whether whoever made it let it go from their GitHub. It stays on the
    /// bench it is on, in no repository, and is not published by itself
    /// until they ask for that again. A published project never says this.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub apart: bool,
    /// The board it is on. Left out, an Uno.
    #[serde(default, skip_serializing_if = "Board::is_usual")]
    pub board: Board,
    /// Whether there is a breadboard on the desk. Without one, parts lie on the
    /// desk or go straight into the pins of the board.
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub breadboard: bool,
    /// The libraries it takes parts from besides ours, each at the version it
    /// was tried with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub libraries: Vec<Pin>,
    /// What is on the desk.
    pub parts: Vec<Part>,
    /// What joins it.
    pub wires: Vec<Wire>,
    /// What drives a point of it with no program for it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub generators: Vec<Generator>,
    /// What was written on the bench, and on no part of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
    /// What a later version wrote that this one does not know: it is kept as
    /// it came, for that version to find it again.
    #[serde(flatten)]
    pub rest: serde_json::Map<String, serde_json::Value>,
}

fn yes() -> bool {
    true
}

/// A part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    /// Its name on the schematic, such as `R1`.
    pub id: String,
    /// What it is.
    #[serde(flatten)]
    pub kind: Kind,
    /// Where its legs go, in the order of [`Kind::legs`].
    pub legs: Vec<Terminal>,
    /// Where it is on the desk, for something on a cable or with its legs loose:
    /// how far to the right and to the front, in millimeters. Without it, it
    /// takes the nearest free place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand: Option<[f64; 2]>,
    /// How many quarters it is turned by on the desk: with its legs loose, or
    /// at the end of its cable.
    #[serde(default, rename = "quarters", skip_serializing_if = "is_zero")]
    pub turn: u8,
    /// What whoever made it calls it, such as `Red light of the roof`. Wires,
    /// the program and assistants go on knowing it by its `id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Whether it stays where it is: it is not moved, turned or taken away
    /// until it is unlocked. All else about it can change.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// What was written on it. It goes where the part goes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
    /// The files on the memory card in its slot, by where they are on it, such
    /// as `LOGS/DAY1.TXT`, and their text. What a program writes on the card is
    /// of the run, and not of the project.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card: BTreeMap<String, String>,
}

/// How long the name a person gives a part is at most, in letters.
pub const NAME_LIMIT: usize = 40;

// Serde asks for a reference.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(turn: &u8) -> bool {
    *turn == 0
}

impl Part {
    /// Whether it lies on the desk, its legs plugged in nothing.
    pub fn is_loose(&self) -> bool {
        matches!(self.legs.first(), Some(Terminal::Loose(_)))
    }

    /// The files of its card, as a card takes them.
    pub(crate) fn files(&self) -> impl Iterator<Item = (&str, &[u8])> {
        let file = |(path, text): (&'_ String, &'_ String)| (path.as_str(), text.as_bytes());
        self.card.iter().map(file)
    }

    /// A name as it is kept, from what was typed: in one line, with nothing
    /// around it. Nothing typed is no name.
    pub fn name_from(typed: &str) -> Option<String> {
        let plain = |letter: char| if letter.is_control() { ' ' } else { letter };
        let typed: String = typed.chars().map(plain).collect();
        let words: Vec<&str> = typed.split_whitespace().collect();
        (!words.is_empty()).then(|| words.join(" "))
    }

    /// What it is called: by the name it was given, or by its `id`.
    pub fn called(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.id)
    }
}

/// The color of an LED.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedColor {
    /// About 1.8 V.
    Red,
    /// About 2 V.
    Yellow,
    /// About 2.1 V.
    Green,
    /// About 3 V.
    Blue,
    /// White.
    White,
}

impl LedColor {
    /// Its name, as a project has it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::White => "white",
        }
    }
}

/// A jumper wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wire {
    /// One end.
    pub from: Terminal,
    /// The other.
    pub to: Terminal,
    /// `#rrggbb`.
    pub color: String,
}

/// A project file that could not be read.
#[derive(Debug)]
pub enum ReadError {
    /// It names no license, so it is not an open project.
    NoLicense,
    /// It was written by a newer version.
    Newer(u32),
    /// Something else is wrong with it.
    Invalid(serde_json::Error),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoLicense => f.write_str(
                "the project names no license, and every Protobench project is open: \
                 add one, such as \"license\": \"CERN-OHL-P-2.0\"",
            ),
            Self::Newer(format) => write!(f, "format {format} needs a newer Protobench"),
            Self::Invalid(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ReadError {}

impl Project {
    /// Reads a project file, and refuses one that could not be on a table.
    pub fn read(text: &str) -> Result<Self, ReadError> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(ReadError::Invalid)?;
        let format = value.get("format").and_then(serde_json::Value::as_u64);
        if let Some(format) = format.and_then(|f| u32::try_from(f).ok())
            && format > FORMAT_OF_LIBRARIES
        {
            return Err(ReadError::Newer(format));
        }
        if value.get("license").is_none_or(serde_json::Value::is_null) {
            return Err(ReadError::NoLicense);
        }
        let mut project: Self = libraries::read(value).map_err(ReadError::Invalid)?;
        if project.format == FORMAT_OF_LIBRARIES {
            project.format = project.format_now();
        }
        let sound = project.check().map_err(serde::de::Error::custom);
        sound.map_err(ReadError::Invalid)?;
        Ok(project)
    }
}
