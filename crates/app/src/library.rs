//! The parts there are to build with, and how they are found.

use std::{cell::RefCell, sync::LazyLock};

use protobench_project::{Kind, Unit, guide::Shelf};

use crate::{
    guide::{alike, say, words_of},
    text::{Language, describe, language, tr},
};

/// One line of the list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    pub(crate) kind: Kind,
    pub(crate) name: String,
    /// What it is for, in a few words.
    pub(crate) hint: &'static str,
    /// Which picture shows it.
    pub(crate) picture: usize,
}

/// What parts are kept together by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    Basics,
    Inputs,
    Shows,
    Power,
    Chips,
}

impl Group {
    pub(crate) const ALL: [Self; 5] = [
        Self::Basics,
        Self::Inputs,
        Self::Shows,
        Self::Power,
        Self::Chips,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Basics => tr("Basics", "Básicos"),
            Self::Inputs => tr("Inputs and sensors", "Entradas e sensores"),
            Self::Shows => tr("Light and sound", "Luz e som"),
            Self::Power => tr("Movement and power", "Movimento e potência"),
            Self::Chips => "Chips",
        }
    }

    /// The same where there is little room for it.
    pub(crate) fn short(self) -> &'static str {
        match self {
            Self::Inputs => tr("Inputs", "Entradas"),
            Self::Shows => tr("Light", "Luz"),
            Self::Power => tr("Power", "Potência"),
            Self::Basics | Self::Chips => self.title(),
        }
    }

    fn of(shelf: Shelf) -> Self {
        match shelf {
            Shelf::Basics => Self::Basics,
            Shelf::Inputs => Self::Inputs,
            Shelf::Shows => Self::Shows,
            Shelf::Power => Self::Power,
            Shelf::Chips => Self::Chips,
        }
    }

    /// The part that stands for it, by its picture.
    pub(crate) fn picture(self) -> usize {
        let stands = |kind: &Kind| group(*kind) == self && kind.package().guide.stands_for_shelf;
        ALL.iter().position(stands).unwrap_or(0)
    }
}

/// See [`kinds`].
static ALL: LazyLock<Vec<Kind>> = LazyLock::new(Kind::all_new);

/// Every kind there is, as it comes out of the box. The index of each is the
/// index of its picture.
pub(crate) fn kinds() -> Vec<Kind> {
    let mut all = pictured();
    all.retain(|kind| !kind.package().is_missing);
    all
}

thread_local! {
    /// The parts of the libraries that the project on the bench names, and at
    /// the end what stands for those that are missing. The window is on one
    /// thread, and whoever else asks for parts has ours.
    static LENT: RefCell<Vec<Kind>> = const { RefCell::new(Vec::new()) };
}

/// Changes the parts of the libraries. What is missing goes last.
pub(crate) fn lend(mut lent: Vec<Kind>) {
    lent.sort_by_key(|kind| kind.package().is_missing);
    LENT.set(lent);
}

/// How many are ours: they come first.
pub(crate) fn ours() -> usize {
    ALL.len()
}

/// Every kind there is a picture of, in the order of the pictures.
pub(crate) fn pictured() -> Vec<Kind> {
    LENT.with_borrow(|lent| ALL.iter().chain(lent).copied().collect())
}

/// The library it is of, when it is not ours: `ada/lamps`.
pub(crate) fn origin(kind: Kind) -> Option<&'static str> {
    let (from, _) = kind.package().id.split_once(':')?;
    Some(from)
}

/// Some words about a part, after whose it is when it is not ours.
pub(crate) fn with_origin(kind: Kind, words: &str) -> String {
    match origin(kind) {
        Some(from) => format!("{from} · {words}"),
        None => words.to_owned(),
    }
}

/// What it does, in both languages: in a few words that need no other part to
/// be understood.
pub(crate) fn hints(kind: Kind) -> [&'static str; 2] {
    words_of(&kind.package().guide.hint)
}

fn hint(kind: Kind) -> &'static str {
    say(hints(kind))
}

/// What it has to have around it to work, a line for each thing: the same
/// that is told of it at length once it is on the bench.
pub(crate) fn needs(kind: Kind) -> Vec<&'static str> {
    let needs = kind.package().guide.needs.iter();
    needs.map(|line| say(words_of(line))).collect()
}

/// What one is called with what it is set to, when that is not the usual:
/// the value of a resistor, the color of an LED.
pub(crate) fn called(kind: Kind) -> String {
    if is_chosen(kind) && kind.is_the_usual() {
        whole(kind)
    } else {
        describe(kind)
    }
}

/// Whether it is one of a few, as an LED is by its color.
fn is_chosen(kind: Kind) -> bool {
    !kind.package().choices.is_empty()
}

/// What it is called whatever it is set to.
pub(crate) fn whole(kind: Kind) -> String {
    let title = kind.package().guide.title.as_ref();
    title.map_or_else(|| describe(kind), |title| say(words_of(title)).to_owned())
}

/// What it is called in the list, without a value: that is chosen later.
pub(crate) fn title(kind: Kind) -> String {
    if is_chosen(kind) {
        describe(kind)
    } else {
        whole(kind)
    }
}

/// What it is called in the language the window does not speak.
pub(crate) fn whole_elsewhere(kind: Kind) -> String {
    let guide = &kind.package().guide;
    let title = guide.title.clone();
    let [english, portuguese] = title.unwrap_or_else(|| kind.named(&guide.name));
    match language() {
        Language::English => portuguese,
        Language::Portuguese => english,
    }
}

/// What it is called where there is room for one word: what tells it from the
/// others, which for some is the value.
pub(crate) fn short(kind: Kind) -> String {
    kind.filled(say(words_of(&kind.package().guide.short)))
}

/// More words someone may look for, in both languages.
pub(crate) fn words(kind: Kind) -> &'static str {
    &kind.package().guide.search
}

/// The words of what is chosen of it, such as the color of an LED.
fn chosen_words(kind: Kind) -> &'static str {
    let mut choices = kind.package().choices.iter();
    let chosen = choices.find_map(|choice| {
        let is = kind.chosen(&choice.name)?;
        choice.of.iter().find(|one| one.is == is)
    });
    chosen.map_or("", |one| &one.search)
}

pub(crate) fn group(kind: Kind) -> Group {
    Group::of(kind.package().guide.shelf)
}

/// Lower case with no accents, so `botao` finds `Botão`.
fn plain(text: &str) -> String {
    let bare = |c: char| match c {
        'á' | 'à' | 'â' | 'ã' => 'a',
        'é' | 'ê' => 'e',
        'í' => 'i',
        'ó' | 'ô' | 'õ' => 'o',
        'ú' | 'ü' => 'u',
        'ç' => 'c',
        '²' => '2',
        c => c,
    };
    text.chars()
        .flat_map(char::to_lowercase)
        .map(bare)
        .collect()
}

/// Reads a resistance as people write it: `220`, `4.7k`, `4k7`, `1M`, `10 kΩ`.
pub(crate) fn ohms(text: &str) -> Option<f64> {
    let text = text.trim().trim_end_matches(['Ω', 'Ω']).trim();
    let text = plain(text)
        .trim_end_matches("ohms")
        .trim_end_matches("ohm")
        .replace(' ', "")
        .replace(',', ".");
    let (digits, times) = match text.find(['k', 'm', 'r']) {
        Some(at) => {
            let times = match text.as_bytes()[at] {
                b'k' => 1e3,
                b'm' => 1e6,
                _ => 1.0,
            };
            let (before, after) = (&text[..at], &text[at + 1..]);
            // `4k7` is 4.7k.
            let point = if after.is_empty() { "" } else { "." };
            (format!("{before}{point}{after}"), times)
        }
        None => (text, 1.0),
    };
    let numeric = digits.starts_with(|c: char| c.is_ascii_digit())
        && digits.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let value = digits.parse::<f64>().ok().filter(|_| numeric)? * times;
    (0.1..=100e6).contains(&value).then_some(value)
}

/// Reads a capacitance as people write it: `100n`, `4n7`, `10 uF`, `22 pF`.
/// With no prefix it is not one: nobody means a farad.
pub(crate) fn farads(text: &str) -> Option<f64> {
    let text = plain(text).replace(' ', "").replace(',', ".");
    let text = text.strip_suffix('f').unwrap_or(&text);
    let at = text.find(['p', 'n', 'u', 'µ', 'μ'])?;
    let prefix = text[at..].chars().next()?;
    let times = match prefix {
        'p' => 1e-12,
        'n' => 1e-9,
        _ => 1e-6,
    };
    let (before, after) = (&text[..at], &text[at + prefix.len_utf8()..]);
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    if !before.starts_with(|c: char| c.is_ascii_digit()) || !digits(before) || !digits(after) {
        return None;
    }
    let point = if after.is_empty() { "" } else { "." };
    let value = format!("{before}{point}{after}").parse::<f64>().ok()? * times;
    (1e-12..=0.1).contains(&value).then_some(value)
}

/// One line of the list, for a kind as it is.
pub(crate) fn entry(kind: Kind) -> Entry {
    Entry {
        name: whole(kind),
        hint: hint(kind),
        picture: picture_of(kind),
        kind,
    }
}

/// The picture of a kind, whatever it is set to.
pub(crate) fn picture_of(kind: Kind) -> usize {
    let is_it = |k: &Kind| alike(*k, kind) && chosen_words(*k) == chosen_words(kind);
    pictured().iter().position(is_it).unwrap_or(0)
}

/// Every kind once: an LED is one, for its color changes later.
fn once() -> impl Iterator<Item = Kind> {
    kinds().into_iter().filter(|kind| kind.is_the_usual())
}

/// Everything there is, each under what it is kept with.
pub(crate) fn all() -> Vec<(Group, Vec<Entry>)> {
    let of = |wanted: Group| {
        let kinds = once().filter(|kind| group(*kind) == wanted);
        kinds.map(entry).collect()
    };
    Group::ALL.map(|group| (group, of(group))).into()
}

/// How many there are.
#[cfg(test)]
pub(crate) fn all_of_them() -> usize {
    once().count()
}

/// How far what a word was found in is from being the name of the part: the
/// less the better, and none when it is not found.
fn far(word: &str, name: &str, more: &str, hints: &str) -> Option<u32> {
    let parts = |text: &str| -> Vec<String> {
        let split = text.split(|c: char| !c.is_alphanumeric());
        split.filter(|w| !w.is_empty()).map(str::to_owned).collect()
    };
    // One letter is in nearly everything.
    let long = word.len() > 1;
    if name == word {
        Some(0)
    } else if name.starts_with(word) {
        Some(1)
    } else if parts(name).iter().any(|w| w.starts_with(word)) {
        Some(2)
    } else if more.split_whitespace().any(|w| w == word) {
        Some(3)
    } else if more.split_whitespace().any(|w| w.starts_with(word)) || long && name.contains(word) {
        Some(5)
    } else if long && more.contains(word) {
        Some(6)
    } else if long && hints.split_whitespace().any(|w| w.starts_with(word)) {
        Some(8)
    } else {
        None
    }
}

/// The part with the value that is looked for, where it is made in that one.
fn made_of(kind: Kind, resistance: Option<f64>, capacity: Option<f64>) -> Option<Kind> {
    kind.package().settings.iter().find_map(|range| {
        let [from, to] = range.made?;
        let value = match range.unit? {
            Unit::Ohm => resistance,
            Unit::Farad => capacity,
            _ => None,
        };
        let value = value.filter(|value| (from..=to).contains(value))?;
        Some(kind.with(&range.name, value))
    })
}

/// What a search finds, the best first: by name, by other words for it in
/// either language, by what it is for, and by value. A resistance or a
/// capacitance finds a part of that value, ready to be put down.
pub(crate) fn find(query: &str) -> Vec<Entry> {
    let resistance = ohms(query);
    let capacity = farads(query);
    // `470` alone may be the name of something: `470 Ω` is not.
    let bare = query.trim().bytes().all(|b| b.is_ascii_digit());
    let query = plain(query);
    let wanted: Vec<&str> = query.split_whitespace().collect();
    let mut found: Vec<(u32, Entry)> = Vec::new();
    for mut kind in kinds() {
        // One line for LEDs, unless a color is asked for.
        let chosen = is_chosen(kind).then(|| chosen_words(kind));
        let asked = chosen.filter(|chosen| {
            let is_its = |w: &&str| w.len() > 2 && chosen.contains(*w);
            wanted.iter().any(is_its)
        });
        if !kind.is_the_usual() && asked.is_none() {
            continue;
        }
        let made = made_of(kind, resistance, capacity);
        kind = made.unwrap_or(kind);
        // These come in one value each.
        let has =
            kind.package().guide.comes_in_ohms.is_some_and(|ohms| {
                resistance.is_some_and(|value| (value / ohms - 1.0).abs() < 1e-6)
            });
        let mut entry = entry(kind);
        if made.is_some() || asked.is_some() {
            entry.name = describe(kind);
        }
        let name = plain(&entry.name);
        let other = plain(&whole_elsewhere(kind));
        let mut more = words(kind).to_owned();
        if let Some(chosen) = asked {
            more = format!("{more} {chosen}");
        }
        let hints = plain(&with_origin(kind, &hints(kind).join(" ")));
        let named = wanted
            .iter()
            .map(|word| {
                let named = far(word, &name, &more, &hints);
                let elsewhere = far(word, &other, "", "");
                named.into_iter().chain(elsewhere).min()
            })
            .sum::<Option<u32>>();
        let valued = match (made.is_some(), has) {
            (true, _) => Some(if bare { 4 } else { 0 }),
            (_, true) => Some(5),
            _ => None,
        };
        // Its name has the value in it by now, which would count twice.
        let Some(far) = valued.or(named) else {
            continue;
        };
        found.push((far, entry));
    }
    // It keeps the order they come in among those that are as near.
    found.sort_by_key(|(far, _)| *far);
    found.into_iter().map(|(_, entry)| entry).collect()
}

/// How many letters are to be changed, put in or taken out to make one word
/// of another.
fn apart(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (n, letter) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = n + 1;
        for (m, other) in b.iter().enumerate() {
            let change = corner + usize::from(letter != *other);
            corner = row[m + 1];
            row[m + 1] = change.min(corner + 1).min(row[m] + 1);
        }
    }
    row[b.len()]
}

/// The parts whose names are nearest to what was typed and not found, for
/// whoever wrote it another way: three at most, and none when nothing is.
pub(crate) fn nearest(query: &str) -> Vec<Entry> {
    let query = plain(query);
    let typed: Vec<&str> = query.split_whitespace().filter(|w| w.len() > 2).collect();
    let mut near: Vec<(usize, Entry)> = once()
        .filter_map(|kind| {
            let entry = entry(kind);
            let all = format!("{} {}", plain(&entry.name), words(kind));
            let nearness = |word: &str| {
                let long = word.chars().count();
                all.split_whitespace()
                    .filter(|other| other.len() > 2)
                    .map(|other| {
                        // What is not typed to the end is near as well.
                        let start: String = other.chars().take(long).collect();
                        apart(word, other).min(apart(word, &start) + 1) * 100 / long
                    })
                    .min()
            };
            let best = typed.iter().filter_map(|word| nearness(word)).min()?;
            (best <= 45).then_some((best, entry))
        })
        .collect();
    near.sort_by_key(|(far, _)| *far);
    near.into_iter().map(|(_, entry)| entry).take(3).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeSet;

    use protobench_project::LedColor;

    use super::*;

    fn found(query: &str) -> Vec<Kind> {
        find(query).into_iter().map(|e| e.kind).collect()
    }

    /// Where the guide of the parts is.
    pub(crate) const GUIDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/parts.md");

    /// The guide of the parts, with every part there is in its list.
    pub(crate) fn listed(text: &str) -> String {
        const BEGIN: &str = "update.sh`. -->\n";
        let titles = [
            "Basics",
            "Inputs and sensors",
            "Light and sound",
            "Movement and power",
            "Chips",
        ];
        let lines = Group::ALL.into_iter().zip(titles).map(|(own, title)| {
            let mut names: Vec<String> = Vec::new();
            for kind in ALL.iter().filter(|kind| group(**kind) == own) {
                let package = kind.package();
                let name = match &package.guide.title {
                    Some(title) => title[0].clone(),
                    None => kind.named(&package.shopping)[0].clone(),
                };
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            format!("- **{title}**: {}.", names.join("; "))
        });
        let list = lines.collect::<Vec<_>>().join("\n");
        let from = text.find(BEGIN).unwrap() + BEGIN.len();
        let to = text.find("<!-- And this is its end").unwrap();
        format!("{}\n{list}\n\n{}", &text[..from], &text[to..])
    }

    #[test]
    fn the_guide_lists_every_part() {
        let text = std::fs::read_to_string(GUIDE).unwrap();
        // `library/update.sh` writes it.
        assert_eq!(listed(&text), text);
    }

    #[test]
    fn everything_is_in_one_group_and_shown_by_its_picture() {
        let all: Vec<Entry> = all().into_iter().flat_map(|(_, all)| all).collect();
        // One that is chosen, such as an LED by its color, has a picture for
        // each thing it can be, and is there once.
        let parts: BTreeSet<_> = kinds().iter().map(|kind| &kind.package().id).collect();
        assert_eq!(all.len(), parts.len());
        assert_eq!(found("").len(), all.len());
        for entry in all {
            assert_eq!(kinds()[entry.picture], entry.kind);
        }
        assert_eq!(kinds()[Group::Power.picture()], Kind::ours("motor"));
    }

    #[test]
    fn parts_are_found_by_name_with_or_without_accents() {
        assert_eq!(found("botão")[0], Kind::ours("button"));
        assert_eq!(found("BOTAO")[0], Kind::ours("button"));
        assert_eq!(
            found("ldr"),
            [Kind::ours("light_sensor").with("light", 0.5)]
        );
        let finds = |query: &str, parts: &[&str]| {
            let found = found(query);
            for part in parts {
                assert!(found.iter().any(|kind| kind.is(part)), "{query}: {part}");
            }
        };
        // The two LEDs, the display that has one in its name, and the strip
        // of them.
        finds("led", &["led", "rgb_led", "oled", "ws2812"]);
        assert!(found("led")[0].is("led"));
        assert_eq!(found("neopixel"), [Kind::ours("ws2812")]);
        assert_eq!(found("ssd1306"), [Kind::ours("oled")]);
        assert_eq!(found("capacitor").len(), 2);
        assert_eq!(found("hc-sr04").len(), 1);
        assert_eq!(found("registrador"), [Kind::ours("shift_register")]);
        // The one that spins, the one with an arm, the two that take steps and
        // what drives the larger of them.
        finds("motor", &["motor", "servo", "stepper", "nema17", "a4988"]);
        assert_eq!(found("28byj-48"), [Kind::ours("stepper")]);
        let blue = Kind::ours("led").with_chosen("color", "blue");
        assert_eq!(found(&plain(&describe(blue)))[0], blue);
        assert_eq!(found("xyz"), []);
    }

    #[test]
    fn a_part_is_found_in_either_language_whatever_the_window_speaks() {
        for (query, kind) in [
            ("button", Kind::ours("button")),
            ("interruptor", Kind::ours("switch").with("closed", 0.0)),
            ("relay", Kind::ours("relay")),
            ("relé", Kind::ours("relay")),
            ("keypad", Kind::ours("keypad")),
            ("teclado", Kind::ours("keypad")),
            ("fita", Kind::ours("ws2812")),
            ("strip", Kind::ours("ws2812")),
            ("diodo", Kind::ours("diode")),
        ] {
            assert_eq!(found(query)[0], kind, "{query}");
        }
        for query in ["blue led", "led azul", "azul led"] {
            let blue = LedColor::Blue;
            assert!(
                found(query).contains(&Kind::ours("led").with_chosen("color", blue.word())),
                "{query}"
            );
        }
        // And by what it is for.
        assert_eq!(found("propeller"), [Kind::ours("motor")]);
        assert!(
            found("i2c").contains(&Kind::ours("lcd")) && found("i2c").contains(&Kind::ours("oled"))
        );
    }

    #[test]
    fn a_value_finds_that_resistor() {
        for (query, ohms) in [
            ("470", 470.0),
            ("4k7", 4_700.0),
            ("10 kΩ", 10e3),
            ("1M", 1e6),
        ] {
            assert_eq!(
                found(query)[0],
                Kind::ours("resistor").with("ohms", ohms),
                "{query}"
            );
        }
        assert_eq!(ohms("4,7k"), Some(4_700.0));
        for bad in ["", "k", "led", "0", "1e9", "-5", "4k7k"] {
            assert_eq!(ohms(bad), None, "{bad}");
        }
        // What else comes in that value is there too, after it.
        let in_it = kinds().into_iter().filter(|kind| {
            let guide = &kind.package().guide;
            guide
                .comes_in_ohms
                .is_some_and(|ohms| (ohms - 10e3).abs() < 1.0)
        });
        let in_it: Vec<Kind> = in_it.collect();
        assert!(in_it.len() >= 2);
        assert_eq!(found("10k").len(), 1 + in_it.len());
        assert!(in_it.iter().all(|kind| found("10k").contains(kind)));
        assert_eq!(found("4k7").len(), 1);
        // A number that is a name is looked for as one first.
        assert_eq!(found("595")[0], Kind::ours("shift_register"));
        assert_eq!(found("74hc595"), [Kind::ours("shift_register")]);
    }

    #[test]
    fn a_value_finds_that_capacitor() {
        for (query, value) in [("100n", 100e-9), ("4n7", 4.7e-9), ("22 pF", 22e-12)] {
            let farads = match found(query)[..] {
                [one] if one.is("capacitor") => one.at("farads").unwrap(),
                _ => panic!("{query} is a ceramic one"),
            };
            assert!((farads / value - 1.0).abs() < 1e-9, "{query}: {farads}");
        }
        for query in ["470uF", "470 µF", "470 μF"] {
            let farads = match found(query)[..] {
                [one] if one.is("electrolytic") => one.at("farads").unwrap(),
                _ => panic!("{query} is an electrolytic one"),
            };
            assert!((farads / 470e-6 - 1.0).abs() < 1e-9, "{query}: {farads}");
        }
        // There is one of each of a microfarad.
        assert_eq!(found("1uF").len(), 2);
        for bad in ["", "n", "100", "npn", "1n4148n", "input", "5f"] {
            assert_eq!(farads(bad), None, "{bad}");
        }
    }

    #[test]
    fn what_is_written_another_way_finds_what_is_near() {
        let near = |query: &str| -> Vec<Kind> {
            assert_eq!(found(query), [], "{query}");
            nearest(query).into_iter().map(|e| e.kind).collect()
        };
        assert_eq!(near("servvo")[0], Kind::ours("servo"));
        assert!(near("potensiometro")[0].is("potentiometer"));
        assert_eq!(near("bottom")[0], Kind::ours("button"));
        assert!(near("rezistor")[0].is("resistor"));
        assert_eq!(near("zzzzzz"), []);
    }

    #[test]
    fn what_a_part_needs_is_told_of_every_one() {
        for kind in kinds() {
            assert!(!needs(kind).is_empty(), "{kind:?}");
            assert!(short(kind).chars().count() <= 8, "{}", short(kind));
        }
    }
}
