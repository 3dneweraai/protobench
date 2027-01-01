//! A project as a project of KiCad, to make a real board of what works on the
//! bench.
//!
//! The circuit is the one [`Schematic`] draws, laid out by the same steps and
//! with the symbols of KiCad's own libraries, so all of them are still what
//! they are when they are changed there. Each has a footprint, and its pins are
//! the ones the parts have: from the schematic KiCad goes straight to a board.
//!
//! The board of the bench, an Arduino Uno, is there as KiCad has it, with
//! every one of its pins. The breadboard is not, as a board takes its place,
//! and neither is the program.

mod footprints;
mod library;
mod parts;
mod supply;
mod sx;
#[cfg(test)]
mod tests;
mod write;
mod zip;

use std::collections::BTreeSet;

use protobench_project::{NetKind, Netlist, Part, Project, Terminal};

use crate::{
    PinOf, Schematic,
    look::{Look, Outline, Tip},
    size::Spot,
};
pub use footprints::find as footprint;
use library::{Drawing, LibraryPin};
use parts::Entry;
pub use sx::Sx;
pub use write::{exactly, quoted};
pub use zip::zip;

/// A file of an export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// What it is called.
    pub name: String,
    /// What is in it.
    pub text: String,
}

/// The files of a project for KiCad, which all go in one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    /// What every file of the project is called, and its folder begins with.
    /// Any system takes it as the name of a file.
    pub name: String,
    /// The files, the one a person opens first.
    pub files: Vec<File>,
}

impl Export {
    /// What the folder of the files is called.
    #[must_use]
    pub fn folder(&self) -> String {
        format!("{}-kicad", self.name)
    }
}

/// A pad of something on a board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pad {
    /// Its number, in the footprint and in the symbol.
    pub number: String,
    /// What KiCad calls the net it is on, which may be only this pad.
    pub net: String,
    /// Whether it is joined to any other.
    pub is_joined: bool,
    /// What a person calls the leg that goes in it, or nothing.
    pub leg: String,
    /// Whether that leg takes more than a pin of the chip gives.
    pub is_heavy: bool,
}

/// Something that is soldered on a board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// The part it is, by its index in the project. The board of the bench,
    /// and what only a board has, are none.
    pub part: Option<usize>,
    /// What it is called: `R1`.
    pub reference: String,
    /// Its value, or nothing: `220`.
    pub value: String,
    /// What its symbol has for a value, which is never nothing.
    pub symbol_value: String,
    /// Its footprint, with its library: see [`footprint`].
    pub footprint: &'static str,
    /// The library of its symbol.
    pub library: &'static str,
    /// What it is.
    pub description: String,
    /// Where it is told of, or `~`.
    pub datasheet: String,
    /// The number of its symbol in the schematic, by which KiCad knows that
    /// both are the same.
    pub id: String,
    /// Its pads.
    pub pads: Vec<Pad>,
}

/// A project as what is on a board and what is joined there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Circuit {
    /// Its schematic and all that goes with it.
    pub export: Export,
    /// What is on it, the board of the bench first.
    pub pieces: Vec<Piece>,
}

impl Circuit {
    /// A number of its own for something of this project, the same every time.
    pub fn id(&self, of: &str) -> String {
        write::id(&self.export.name, of)
    }
}

/// Writes a project for KiCad 8 or a later one. `None` for one with nothing on
/// the bench, and for one that is not sound: see [`Project::check`].
pub fn export(project: &Project) -> Option<Export> {
    is_sound(project)
        .then(|| written(project, project.parts.len()))?
        .map(|circuit| circuit.export)
}

/// The same, to make a board of it: what is on it and what is joined, and in
/// its schematic, for a project with motors or anything else that takes much,
/// a terminal for a supply of their own. A jumper beside it, while it is on,
/// feeds them from the board as on the bench.
pub fn circuit(project: &Project) -> Option<Circuit> {
    if !is_sound(project) {
        return None;
    }
    let apart = supply::apart(project);
    written(apart.as_ref().unwrap_or(project), project.parts.len())
}

fn is_sound(project: &Project) -> bool {
    !project.parts.is_empty() && project.check().is_ok()
}

/// Writes a project whose first parts, so many of them, are of the bench. The
/// others are the jumper and the terminal.
fn written(project: &Project, own: usize) -> Option<Circuit> {
    let netlist = Netlist::new(project);
    let kit = Kit::new(project, &netlist, own)?;
    // It is drawn with the references of KiCad, and what a person calls a part
    // goes in a field of its own.
    let mut told = project.clone();
    let names = references(&project.parts);
    for (part, name) in told.parts.iter_mut().zip(&names) {
        part.id.clone_from(name);
        part.name = None;
    }
    let look = Look::Kicad {
        parts: &kit.outlines,
        board: &kit.board.1,
    };
    let drawing = Schematic::with(&told, &netlist, &parts::value, look);
    let sheet = write::Sheet {
        project: &told,
        names: project.parts.iter().map(|p| p.name.as_deref()).collect(),
        netlist: &netlist,
        kit: &kit,
        drawing: &drawing,
        file: file_name(&project.name),
    };
    let files = sheet.files()?;
    let pieces = pieces(&sheet);
    let name = sheet.file;
    let export = Export { name, files };
    Some(Circuit { export, pieces })
}

/// What is on a board, and on which net each of its pads is.
fn pieces(sheet: &write::Sheet<'_>) -> Vec<Piece> {
    let joined = sheet.joined();
    let piece = |part: Option<usize>,
                 reference: &str,
                 value: String,
                 (entry, drawing): (&Entry, &Drawing)| {
        let legs = part.and_then(|n| sheet.project.parts.get(n));
        let heavy = legs.map_or(&[][..], |part| &part.kind.package().heavy);
        let legs = legs.map_or(&[][..], |part| part.kind.legs());
        let pad = |pin: &LibraryPin| {
            let is_it =
                |own: &&write::Joined| own.reference == reference && own.number == pin.number;
            let net = joined
                .iter()
                .find(|(_, pins)| pins.iter().any(|own| is_it(&own)));
            let alone = write::Joined::of(reference, drawing, &pin.number);
            let leg = entry.pins.iter().position(|own| own.contains(&pin.number));
            Pad {
                number: pin.number.clone(),
                net: net.map_or_else(
                    || {
                        alone
                            .map(|own| own.net_name("unconnected"))
                            .unwrap_or_default()
                    },
                    |(name, _)| name.clone(),
                ),
                is_joined: net.is_some(),
                is_heavy: part.and(leg).is_some_and(|leg| heavy.contains(&leg)),
                leg: match part {
                    Some(_) => leg.and_then(|n| legs.get(n)).map_or("", |leg| *leg),
                    None => &pin.name,
                }
                .to_owned(),
            }
        };
        Piece {
            part,
            reference: reference.to_owned(),
            symbol_value: if value.is_empty() {
                entry.name.to_owned()
            } else {
                value.clone()
            },
            value,
            footprint: entry.footprint,
            library: entry.library,
            description: drawing.description.clone(),
            datasheet: drawing.datasheet.clone(),
            id: write::id(&sheet.file, &format!("symbol {reference}")),
            pads: drawing.pins.iter().map(pad).collect(),
        }
    };
    let [reference, value] = crate::look::BOARD;
    let kit = &sheet.kit;
    let board = (&parts::BOARD, &kit.board.0);
    let mut pieces = vec![piece(None, reference, value.to_owned(), board)];
    for (n, (own, (entry, drawing))) in sheet.project.parts.iter().zip(&kit.parts).enumerate() {
        let part = (n < kit.own).then_some(n);
        pieces.push(piece(
            part,
            &own.id,
            parts::value(own.kind),
            (entry, drawing),
        ));
    }
    pieces
}

/// What KiCad has for everything of a project.
#[derive(Debug)]
struct Kit {
    parts: Vec<(Entry, Drawing)>,
    /// The room and the pins of each of them.
    outlines: Vec<Outline>,
    board: (Drawing, Outline),
    /// How many of its parts are of the bench. After them come the jumper and
    /// the terminal of a supply of their own.
    own: usize,
}

impl Kit {
    fn new(project: &Project, netlist: &Netlist, own: usize) -> Option<Self> {
        let board = library::find(parts::BOARD.library, parts::BOARD.name)?;
        let outline = Outline {
            tips: board_tips(&board.pins),
            body: board.body,
            is_backwards: false,
            is_upright: false,
        };
        let mut kit = Self {
            parts: Vec::new(),
            outlines: Vec::new(),
            board: (board, outline),
            own,
        };
        for (n, part) in project.parts.iter().enumerate() {
            let entry = match n.checked_sub(own) {
                None => parts::of(part.kind, |legs| is_spare(netlist, n, legs))?,
                Some(0) => parts::jumper(),
                Some(_) => parts::supply(),
            };
            let drawing = library::find(entry.library, entry.name)?;
            let is_open = |leg| {
                let net = netlist.of_leg(n, leg).and_then(|n| netlist.nets().get(n));
                net.is_some_and(|net| net.kind == NetKind::Open)
            };
            kit.outlines.push(outlined(&entry, &drawing, &is_open)?);
            kit.parts.push((entry, drawing));
        }
        Some(kit)
    }
}

/// Whether the first of two legs is joined to nothing, or to the second: the
/// third of a DHT22, which nothing is on inside, is a second ground in KiCad.
fn is_spare(netlist: &Netlist, part: usize, [leg, other]: [usize; 2]) -> bool {
    let net = netlist.of_leg(part, leg);
    let kind = net.and_then(|net| netlist.nets().get(net)).map(|n| n.kind);
    kind == Some(NetKind::Open) || net == netlist.of_leg(part, other)
}

/// The pin of a symbol with a number.
fn numbered<'a>(pins: &'a [LibraryPin], number: &str) -> Option<&'a LibraryPin> {
    pins.iter().find(|pin| pin.number == number)
}

/// The pins of the board, each with what it is of ours.
fn board_tips(pins: &[LibraryPin]) -> Vec<Tip> {
    let digital = (0..14).map(Terminal::Digital);
    let known = digital.chain((0..6).map(Terminal::Analog));
    let known: Vec<Terminal> = known.chain([Terminal::Five, Terminal::Ground]).collect();
    let mut grounds = 1;
    let tip = |pin: &LibraryPin| {
        let is_it = |t: &&Terminal| parts::board_pins(**t).contains(&&pin.number[..]);
        let mut of = known.iter().find(is_it).copied();
        if of == Some(Terminal::Ground) {
            // The first of them is the one all are joined to.
            if parts::board_pins(Terminal::Ground).first() != Some(&&pin.number[..]) {
                grounds += 1;
                of = Some(Terminal::GroundAlso(grounds));
            }
        }
        Tip {
            of: of.map(PinOf::Board),
            pin: pin.at,
            at: pin.at,
            face: pin.face,
        }
    };
    // One that is joined to nothing inside is not marked as such outside.
    let pins = pins.iter().filter(|pin| pin.role != "no_connect");
    pins.map(tip).collect()
}

/// The room of a part, and its pins as legs.
fn outlined(entry: &Entry, drawing: &Drawing, is_open: &dyn Fn(usize) -> bool) -> Option<Outline> {
    let mut tips: Vec<Tip> = Vec::new();
    for (leg, numbers) in entry.pins.iter().enumerate() {
        for number in numbers {
            let pin = numbered(&drawing.pins, number)?;
            if pin.role == "no_connect" && is_open(leg) {
                continue;
            }
            let of = Some(PinOf::Leg(leg));
            if tips.iter().any(|tip| tip.of == of && tip.pin == pin.at) {
                // Two pins that are one over the other.
                continue;
            }
            tips.push(Tip {
                of,
                pin: pin.at,
                at: pin.at,
                face: pin.face,
            });
        }
    }
    if let [one, other] = &mut tips[..] {
        let way: Spot = (
            (one.pin.0 - other.pin.0).signum() * entry.lead,
            (one.pin.1 - other.pin.1).signum() * entry.lead,
        );
        one.at = (one.at.0 + way.0, one.at.1 + way.1);
        other.at = (other.at.0 - way.0, other.at.1 - way.1);
    }
    Some(Outline {
        tips,
        body: drawing.body,
        is_backwards: entry.is_backwards,
        is_upright: entry.is_upright,
    })
}

/// Whether KiCad takes something as a reference as it is: letters, and then a
/// number.
fn is_reference(id: &str) -> bool {
    let number = id.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    number.len() < id.len()
        && (1..=6).contains(&number.len())
        && !number.starts_with('0')
        && number.bytes().all(|digit| digit.is_ascii_digit())
}

/// What each part is called in KiCad: as here, where it can be. The board is
/// `A1`.
fn references(parts: &[Part]) -> Vec<String> {
    let is_kept = |part: &Part| is_reference(&part.id) && part.id != "A1";
    let mut taken: BTreeSet<String> = parts
        .iter()
        .filter(|part| is_kept(part))
        .map(|part| part.id.clone())
        .collect();
    taken.insert("A1".to_owned());
    let name = |part: &Part| {
        if is_kept(part) {
            return part.id.clone();
        }
        let letter = part.kind.letter();
        // Among one more than are taken, one is free.
        let names = (1..=taken.len() + 1).map(|n| format!("{letter}{n}"));
        let mut free = names.filter(|name| !taken.contains(name));
        let name = free.next().unwrap_or_else(|| letter.to_owned());
        taken.insert(name.clone());
        name
    };
    parts.iter().map(name).collect()
}

/// The name of a project as the name of a file, on any system.
fn file_name(name: &str) -> String {
    let mut file = String::new();
    for letter in name.chars().take(60).map(plain) {
        if letter.is_ascii_alphanumeric() || letter == '_' {
            file.push(letter);
        } else if !file.is_empty() && !file.ends_with('-') {
            file.push('-');
        }
    }
    let file = file.trim_end_matches('-');
    let file = if file.is_empty() { "project" } else { file };
    file.to_owned()
}

/// A letter without its accent, for the ones of Portuguese and Spanish.
fn plain(letter: char) -> char {
    match letter {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'A',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
        'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
        'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
        'Ç' => 'C',
        'Ñ' => 'N',
        letter => letter,
    }
}
