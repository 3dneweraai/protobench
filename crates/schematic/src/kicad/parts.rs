//! What each part is in KiCad: its symbol, its footprint, and which pin of
//! them each of its legs is.

use std::sync::LazyLock;

use protobench_project::{Board, Kind, Terminal};

/// What KiCad has for one of our parts.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Entry {
    /// The library of its symbol, and what it is called there.
    pub(crate) library: &'static str,
    pub(crate) name: &'static str,
    /// What is soldered in its place, with its library.
    pub(crate) footprint: &'static str,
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
    let mut all = kind.package().symbol.kicad.iter();
    let own = all.find(|own| own.only_if_spare.is_none_or(&is_spare))?;
    Some(Entry {
        library: &own.library,
        name: &own.name,
        footprint: &own.footprint,
        pins: &own.pins,
        is_backwards: own.is_backwards,
        is_upright: own.is_upright,
        lead: own.lead,
    })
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
