//! What each part is in KiCad: its symbol, its footprint, and which pin of
//! them each of its legs is.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{LazyLock, Mutex, PoisonError},
};

use protobench_library::symbol::Kicad;
use protobench_project::{Board, Kind, Terminal};

use super::{
    footprints,
    library::{self, Drawing},
    made,
    sx::Sx,
};

/// What KiCad has for one of our parts.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Entry {
    /// The library of its symbol, and what it is called there.
    pub(crate) library: &'static str,
    pub(crate) name: &'static str,
    /// What is soldered in its place, with its library.
    pub(crate) footprint: &'static str,
    /// The file of that, where it is not one that KiCad alone has.
    pub(crate) pads: Option<&'static str>,
    /// Its symbol, where it was made here and is in no library.
    made: Option<&'static Drawing>,
    /// Whether what each pad is for is printed by it.
    pub(crate) is_told: bool,
    /// The pins of the symbol each leg is, in the order of [`Kind::legs`]. The
    /// pads of the footprint have the same numbers.
    pub(crate) pins: &'static [Vec<String>],
    /// Whether what goes to the board is on the right of the symbol.
    pub(crate) is_backwards: bool,
    /// Whether what stands out of it goes over it when it lies.
    pub(crate) is_upright: bool,
    /// How much of a wire each leg has, where the symbol needs it to be clear
    /// of what it is joined to.
    pub(crate) lead: i32,
}

impl Entry {
    /// Its symbol.
    pub(crate) fn drawing(&self) -> Option<Drawing> {
        match self.made {
            Some(made) => Some(made.clone()),
            None => library::find(self.library, self.name),
        }
    }

    /// The lines of its symbol, where it was made here.
    pub(crate) fn made(&self) -> Option<&'static str> {
        self.made.map(|made| made.text)
    }
}

/// The library of the symbols KiCad has none for.
pub(crate) const OWN: &str = "Protobench";

/// What KiCad has for a board, when it has any.
pub(crate) fn board(board: Board) -> Option<Entry> {
    let own = board.package().kicad.as_ref()?;
    Some(as_it_is(&own.library, &own.name, &own.footprint))
}

/// One that is drawn as KiCad has it, with no pin of ours told.
fn as_it_is(library: &'static str, name: &'static str, footprint: &'static str) -> Entry {
    Entry {
        library,
        name,
        footprint,
        pads: footprints::find(footprint),
        made: None,
        is_told: footprint.starts_with(OWN),
        pins: &[],
        is_backwards: false,
        is_upright: false,
        lead: 0,
    }
}

/// Where a supply of their own comes in, for motors and all that takes much.
pub(crate) fn supply() -> Entry {
    Entry {
        pins: &IN_ORDER,
        ..as_it_is(
            OWN,
            "Supply_5V",
            "TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-1,5-2_1x02_P5.00mm_Horizontal",
        )
    }
}

/// What feeds them from the board instead, while it is on.
pub(crate) fn jumper() -> Entry {
    Entry {
        pins: &IN_ORDER,
        ..as_it_is(
            "Jumper",
            "Jumper_2_Open",
            "Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical",
        )
    }
}

/// Two pins, the first leg on the first.
static IN_ORDER: LazyLock<Vec<Vec<String>>> =
    LazyLock::new(|| ["1", "2"].map(|pin| vec![pin.to_owned()]).to_vec());

/// The pins of the symbol of a board that a pin of ours is, with the number of
/// each. KiCad has every `GND` of it, and ours is all of them, `GND` the first.
pub(crate) fn board_pins(board: Board, terminal: Terminal) -> Vec<&'static str> {
    let own = numbers(board).filter(|(at, _)| at.strip() == terminal.strip());
    own.map(|(_, number)| number).collect()
}

/// The pins of a board, each with its number in KiCad.
pub(crate) fn numbers(board: Board) -> impl Iterator<Item = (Terminal, &'static str)> {
    let own = board.package().kicad.as_ref();
    let pins = own.into_iter().flat_map(|own| &own.pins);
    pins.filter_map(|(name, number)| Some((Terminal::parse(name)?, &number[..])))
}

/// What KiCad has for a part: the first of what its folder tells that suits.
/// `is_spare` is whether the first of two legs is joined to nothing, or to the
/// second.
pub(crate) fn of(kind: Kind, is_spare: impl Fn([usize; 2]) -> bool) -> Option<Entry> {
    /// What was found for each of them, by where it is in memory: what a
    /// package says is there for as long as the program runs.
    static KNOWN: Mutex<BTreeMap<usize, Option<Entry>>> = Mutex::new(BTreeMap::new());

    let mut all = kind.package().symbol.kicad.iter().enumerate();
    let (nth, own) = all.find(|(_, own)| own.only_if_spare.is_none_or(&is_spare))?;
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    *known
        .entry(std::ptr::from_ref(own).addr())
        .or_insert_with(|| found(kind, nth, own))
}

/// The same, the first time: what its folder names where it is here, and where
/// it is not, one that is made of what the folder says of it.
fn found(kind: Kind, nth: usize, own: &'static Kicad) -> Option<Entry> {
    let numbers = || own.pins.iter().flatten().map(String::as_str);
    let once: BTreeSet<&str> = numbers().collect();
    // One that lacks a pad or a pin would be a board with a leg in the air.
    let pads = footprints::find(&own.footprint).filter(|text| {
        let read = Sx::read(text);
        let there = read.iter().flat_map(|all| all.all("pad"));
        let there: BTreeSet<&str> = there.filter_map(|pad| pad.text(1)).collect();
        once.is_subset(&there)
    });
    let symbol = library::find(&own.library, &own.name).filter(|drawing| {
        let there = drawing.pins.iter().map(|pin| &pin.number[..]);
        there.collect::<BTreeSet<&str>>() == once
    });
    let is_whole = once.len() == numbers().count() && own.pins.iter().all(|pins| !pins.is_empty());
    let as_told = Entry {
        pads,
        pins: &own.pins,
        is_backwards: own.is_backwards,
        is_upright: own.is_upright,
        lead: own.lead,
        ..as_it_is(&own.library, &own.name, &own.footprint)
    };
    if symbol.is_some() && pads.is_some() {
        return Some(as_told);
    }

    let kind = Kind::of(kind.package());
    let package = kind.package();
    // Two libraries may have a part with the same name.
    let from = package.id.split_once(':').map_or("", |(from, _)| from);
    let words = [from, &own.name];
    let words = words.map(|word| word.replace(|c: char| !is_plain(c), "_"));
    let mut name = words.join("_").trim_matches('_').to_owned();
    if name.is_empty() {
        name = package.id.replace(|c: char| !is_plain(c), "_");
    }
    if nth > 0 {
        name = format!("{name}_{}", nth + 1);
    }
    let what = package.shopping.name.as_ref().map_or("", |name| &name[0]);

    // Its legs have the numbers it is told with, where one pad each will do.
    let is_one_each = is_whole && own.pins.iter().all(|pins| pins.len() == 1);
    let is_same = is_whole && pads.is_some() || is_one_each;
    let pins: &'static [Vec<String>] = if is_same {
        &own.pins
    } else {
        let legs = 1..=kind.legs().len();
        legs.map(|n| vec![n.to_string()]).collect::<Vec<_>>().leak()
    };
    let name: &'static str = name.leak();
    let mut entry = if is_same && symbol.is_some() {
        as_told
    } else {
        Entry {
            library: OWN,
            name,
            made: Some(Box::leak(Box::new(made::symbol(kind, name, what, pins)?))),
            // What stands out of ours is over it.
            is_upright: true,
            is_backwards: false,
            lead: 0,
            ..as_told
        }
    };
    entry.pins = pins;
    if !is_same || pads.is_none() {
        entry.footprint = format!("{OWN}:{name}").leak();
        entry.pads = Some(made::footprint(kind, name, what, pins).leak());
        entry.is_told = made::is_told(kind);
    }
    Some(entry)
}

/// Whether a letter may be in the name of something of KiCad, and of a file.
fn is_plain(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || matches!(letter, '-' | '_')
}

/// What is written as the value of a part, as people do in KiCad, where a
/// value is matched letter by letter and has no spaces: `220`, `4.7k`,
/// `100nF`. Nothing where the symbol already tells.
pub(crate) fn value(kind: Kind) -> String {
    let mut own = kind.package().symbol.kicad.iter();
    if let Some(value) = own.find_map(|own| own.value.clone()) {
        return value;
    }
    let mut text = crate::value(kind);
    for (from, to) in [
        (" kΩ", "k"),
        (" MΩ", "M"),
        (" Ω", ""),
        (" µF", "uF"),
        (" nF", "nF"),
        (" pF", "pF"),
        (" × ", "x"),
    ] {
        text = text.replace(from, to);
    }
    text
}
