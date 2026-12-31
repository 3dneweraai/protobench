//! What each part is in KiCad: its symbol, its footprint, and which pin of
//! them each of its legs is.

use std::sync::LazyLock;

use protobench_project::{Kind, Terminal};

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

/// The board, which the one that is made of the project stands on.
pub(crate) const BOARD: Entry = Entry {
    library: "MCU_Module",
    name: "Arduino_UNO_R3",
    footprint: "Protobench:Arduino_UNO_R3_Shield",
    pins: &[],
    is_backwards: false,
    is_upright: false,
    lead: 0,
};

/// Where a supply of their own comes in, for motors and all that takes much.
pub(crate) fn supply() -> Entry {
    Entry {
        library: OWN,
        name: "Supply_5V",
        footprint: "TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-1,5-2_1x02_P5.00mm_Horizontal",
        pins: &IN_ORDER,
        ..BOARD
    }
}

/// What feeds them from the board instead, while it is on.
pub(crate) fn jumper() -> Entry {
    Entry {
        library: "Jumper",
        name: "Jumper_2_Open",
        footprint: "Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical",
        pins: &IN_ORDER,
        ..BOARD
    }
}

/// Two pins, the first leg on the first.
static IN_ORDER: LazyLock<Vec<Vec<String>>> =
    LazyLock::new(|| ["1", "2"].map(|pin| vec![pin.to_owned()]).to_vec());

/// The pins of the symbol of the board that a pin of ours is. KiCad has each
/// `GND` of it, and ours is all of them.
pub(crate) fn board_pins(terminal: Terminal) -> &'static [&'static str] {
    const DIGITAL: [&[&str]; 14] = [
        &["15"],
        &["16"],
        &["17"],
        &["18"],
        &["19"],
        &["20"],
        &["21"],
        &["22"],
        &["23"],
        &["24"],
        &["25"],
        &["26"],
        &["27"],
        &["28"],
    ];
    const ANALOG: [&[&str]; 6] = [&["9"], &["10"], &["11"], &["12"], &["13"], &["14"]];
    match terminal {
        Terminal::Digital(n) => DIGITAL.get(usize::from(n)).copied().unwrap_or(&[]),
        Terminal::Analog(n) => ANALOG.get(usize::from(n)).copied().unwrap_or(&[]),
        Terminal::Five => &["5"],
        Terminal::Ground => &["6", "7", "29"],
        _ => &[],
    }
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
