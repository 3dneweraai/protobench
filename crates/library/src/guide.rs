//! What is told of a part to whoever builds with it, as its `guide.json` has
//! it: what it is called, what it is for, how it works, how it is wired and
//! what it goes with. The sketch that uses it is its `practice.ino`.
//!
//! What is told of a part stands by itself: nobody has to know another part to
//! follow it. How it goes with another is in [`Guide::goes_with`] alone.

use serde::{Deserialize, Deserializer};

use crate::{
    Both, Setting,
    package::{Choice, Leg, Named, Which},
};

/// The most of anything that is listed.
const MOST: usize = 24;
/// The longest a text is, in letters, and the longest a sketch is.
const LONG: usize = 1000;
const SKETCH: usize = 4000;

/// What is told of a part.
#[derive(Debug, Clone)]
pub struct Guide {
    /// What it is called, with what it is set to.
    pub name: Named,
    /// What it is called where its value is chosen later. Its name, where that
    /// has no value in it.
    pub title: Option<Both>,
    /// What it is called where there is room for one word: what tells it from
    /// the others, which for some is the value.
    pub short: Both,
    /// What is written of it on a wire that goes to it. Its name, where it has
    /// none.
    pub tag: Option<Both>,
    /// Whether the name of a leg says more there.
    pub tag_by_leg: bool,
    /// Whether it is only on the way to something more interesting: the wire
    /// is told by what is past it.
    pub is_on_the_way: bool,
    /// What is written beside its symbol, where that is not what its
    /// `symbol.json` writes.
    pub drawn: Option<Both>,
    /// More words someone may look for, in both languages.
    pub search: String,
    /// The resistance it comes in, by which it may be looked for, where that is
    /// always the same.
    pub comes_in_ohms: Option<f64>,
    /// What it is kept with in the list.
    pub shelf: Shelf,
    /// Whether it stands for what it is kept with, by its picture.
    pub stands_for_shelf: bool,
    /// What it is for, in a few words that need no other part to be
    /// understood.
    pub hint: Both,
    /// What it is and does, and then when to use it.
    pub what: Both,
    /// How it works, and what to look out for.
    pub how: Both,
    /// What can be done to it on the bench, where that is anything.
    pub here: Option<Both>,
    /// What an assistant should know of it that its name and its legs do not
    /// say.
    pub note: String,
    /// What it measures, takes and needs, in numbers: a few words each.
    pub facts: Vec<Both>,
    /// What it has to have around it to work, a line for each thing.
    pub needs: Vec<Both>,
    /// What is read over it on the bench.
    pub reading: Option<Reading>,
    /// What is read off it while it runs, a line for each.
    pub now: Vec<Now>,
    /// What happens when its sketch runs.
    pub practice: Both,
    /// That sketch.
    pub sketch: String,
    /// The example that comes with the program and has the part in it, by its
    /// English name.
    pub example: Option<String>,
    /// How it is wired, for that sketch.
    pub wiring: Wiring,
    /// The parts it goes with.
    pub goes_with: Vec<GoesWith>,
}

/// What parts are kept together by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shelf {
    /// What every circuit has.
    Basics,
    /// What the program reads.
    Inputs,
    /// Light and sound.
    Shows,
    /// What moves, and what turns on what a pin cannot.
    Power,
    /// What has a logic of its own.
    Chips,
}

/// What a sensor feels, to be read over it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    /// The words, with what a setting is at between braces.
    #[serde(deserialize_with = "one_or_two")]
    pub says: Both,
    /// Only while this one is on.
    #[serde(default)]
    pub when: Option<String>,
}

/// Something that is read off a part while it runs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Now {
    /// Whether light comes out of it.
    Lit,
    /// Whether a hand is on it.
    Pressed,
    /// At which of its two ends its yes or no is.
    Set,
    /// Whether it sounds, for one that sounds by itself.
    Sounds,
    /// The note it is given.
    Note,
    /// Where it points.
    Angle,
    /// How fast it turns.
    Speed,
    /// What is written on it, a line at a time.
    Lines,
    /// Which of its keys are held.
    Keys,
    /// Which click its knob is at, and what its contacts say.
    Clicks,
    /// The color of each of its lights.
    Pixels,
    /// How many of its dots are lit.
    Dots,
    /// Which of its lights are on, by the names of their legs.
    Segments,
    /// The date and the time it keeps, and how often it was asked.
    Time,
    /// What it keeps, and whether it fills or gives back.
    Stored,
    /// What it tells whoever asks, and how often it did.
    Answers {
        /// The shortest question it hears.
        after: String,
    },
    /// Which way its contact is.
    Pull {
        /// With nothing through its coil.
        rest: Both,
        /// With enough.
        pulled: Both,
        /// The same two, as an assistant is told.
        brief: Both,
    },
    /// What its `bits` are at.
    Outputs {
        /// The leg that lets go of them while it is high.
        let_go_by: String,
    },
    /// The current of one of its branches, in the place of that of all of it.
    Amps {
        /// Which, counted from 1.
        branch: usize,
        /// What it is.
        told: Both,
        /// The same, as an assistant is told.
        brief: String,
    },
    /// The voltage across it, beside those.
    Volts {
        /// What it is.
        told: Both,
    },
}

impl Now {
    /// Whether a part that has these legs, bits and branches has it.
    fn check(&self, known: &Known) -> Result<(), String> {
        match self {
            Self::Amps { branch, .. } if !(1..=known.branches).contains(branch) => {
                Err(format!("`now`: there is no branch {branch}"))
            }
            Self::Outputs { let_go_by } => {
                if !known.has_bits {
                    return Err("`now`: `outputs` are the `bits` of its part.json".into());
                }
                Which::Name(let_go_by.clone()).among(known.legs)?;
                Ok(())
            }
            Self::Set if !known.has_ends => {
                Err("`now`: `set` is of a yes or no that a hand sets".into())
            }
            _ => Ok(()),
        }
    }
}

/// How one part goes with another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tie {
    /// It does not work without the other, or not for long.
    Needs,
    /// The other does the same job in another way.
    Instead,
    /// They make something together.
    With,
}

impl Tie {
    /// All of them, in the order they are told in.
    pub const ALL: [Self; 3] = [Self::Needs, Self::Instead, Self::With];
}

/// Another part that one goes with.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoesWith {
    /// The name of the other in a project.
    pub part: String,
    /// What it is set to there, where that is not what it comes as.
    #[serde(default, rename = "at", deserialize_with = "settings")]
    pub settings: Vec<(String, f64)>,
    /// How they go together.
    pub tie: Tie,
    /// Why, in a few words.
    #[serde(deserialize_with = "one_or_two")]
    pub why: Both,
}

/// How a part is wired to a board: the pins on one side, the legs on the
/// other, and between them the wires.
#[derive(Debug, Clone, Default)]
pub struct Wiring {
    /// The wires, from the top.
    pub rows: Vec<Row>,
    /// What there is to say of it.
    pub note: Option<Both>,
}

/// One wire.
#[derive(Debug, Clone)]
pub struct Row {
    /// Which way it goes.
    pub way: Way,
    /// Where it comes from on the board. None from the collector of a
    /// transistor, and from another part.
    pub pin: Option<Pin>,
    /// What it comes from, where that is another part.
    pub other: Option<Both>,
    /// What it goes through.
    pub through: Vec<Bit>,
    /// The legs it goes to, by their names, or by their places from 1 where
    /// they have none. None when it only goes to what joins it to the row by
    /// it.
    pub legs: Vec<String>,
    /// What joins it to the next one.
    pub to_next: Option<Bit>,
}

/// Which way a wire goes from the board to the part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// From a pin to a leg.
    #[default]
    Straight,
    /// From the collector of a transistor to a leg.
    Collector,
    /// From a pin to the base of that transistor.
    Base,
    /// From its emitter back to the board.
    Emitter,
}

/// Where a wire comes from on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pin {
    /// The 5 V.
    Five,
    /// The 3.3 V, for what 5 V would burn.
    Three,
    /// The ground.
    Ground,
    /// A digital pin.
    Digital(u8),
    /// One that gives a part of the time, written `~9`.
    Pwm(u8),
    /// An analog pin.
    Analog(u8),
    /// The data of I²C.
    Sda,
    /// The clock of I²C.
    Scl,
}

impl Pin {
    fn read(name: &str) -> Result<Self, String> {
        let number = |text: &str, most: u8| {
            let number = text.parse::<u8>().ok();
            number.filter(|n| *n <= most && text.len() <= 2)
        };
        let pin = match name {
            "5V" => Some(Self::Five),
            "3V3" => Some(Self::Three),
            "GND" => Some(Self::Ground),
            "SDA" => Some(Self::Sda),
            "SCL" => Some(Self::Scl),
            _ => match (name.strip_prefix('~'), name.strip_prefix('A')) {
                (Some(pwm), _) => number(pwm, 13).map(Self::Pwm),
                (_, Some(analog)) => number(analog, 5).map(Self::Analog),
                _ => number(name, 13).map(Self::Digital),
            },
        };
        pin.ok_or_else(|| format!("no pin of the board is `{name}`"))
    }
}

/// What a wire goes through, or what joins two of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bit {
    /// A resistor, and its value.
    Resistor(String),
    /// A light, the current going to the board.
    Led,
    /// A motor with its diode around it.
    Load,
    /// A motor alone.
    Motor,
    /// A diode, the band up.
    Diode,
    /// Nothing: a wire.
    Wire,
}

impl Bit {
    fn read(name: &str) -> Result<Self, String> {
        Ok(match name {
            "led" => Self::Led,
            "load" => Self::Load,
            "motor" => Self::Motor,
            "diode" => Self::Diode,
            "wire" => Self::Wire,
            _ if name.ends_with('Ω') && name.chars().count() <= 8 => {
                Self::Resistor(name.to_owned())
            }
            _ => return Err(format!("nothing in line with a wire is `{name}`")),
        })
    }
}

/// A text, or the English and the Portuguese of it.
#[derive(Deserialize)]
#[serde(untagged)]
enum Told {
    Same(String),
    Two(Both),
}

impl From<Told> for Both {
    fn from(told: Told) -> Self {
        match told {
            Told::Same(text) => [text.clone(), text],
            Told::Two(both) => both,
        }
    }
}

fn one_or_two<'de, D: Deserializer<'de>>(from: D) -> Result<Both, D::Error> {
    Told::deserialize(from).map(Both::from)
}

fn maybe<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Both>, D::Error> {
    one_or_two(from).map(Some)
}

fn lines<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Both>, D::Error> {
    let lines = Vec::<Told>::deserialize(from)?;
    Ok(lines.into_iter().map(Both::from).collect())
}

fn settings<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<(String, f64)>, D::Error> {
    let settings = std::collections::BTreeMap::<String, f64>::deserialize(from)?;
    Ok(settings.into_iter().collect())
}

/// The file as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    name: Named,
    #[serde(default, deserialize_with = "maybe")]
    title: Option<Both>,
    #[serde(deserialize_with = "one_or_two")]
    short: Both,
    #[serde(default, deserialize_with = "maybe")]
    tag: Option<Both>,
    #[serde(default)]
    tag_by_leg: bool,
    #[serde(default)]
    on_the_way: bool,
    drawn: Option<Both>,
    search: String,
    comes_in_ohms: Option<f64>,
    shelf: Shelf,
    #[serde(default)]
    stands_for_shelf: bool,
    hint: Both,
    what: Both,
    how: Both,
    here: Option<Both>,
    note: String,
    #[serde(deserialize_with = "lines")]
    facts: Vec<Both>,
    #[serde(deserialize_with = "lines")]
    needs: Vec<Both>,
    reading: Option<Reading>,
    #[serde(default)]
    now: Vec<Now>,
    practice: Both,
    example: Option<String>,
    wiring: WrittenWiring,
    #[serde(default)]
    goes_with: Vec<GoesWith>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenWiring {
    rows: Vec<WrittenRow>,
    note: Option<Both>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenRow {
    #[serde(default)]
    way: Way,
    pin: Option<String>,
    #[serde(default, deserialize_with = "maybe")]
    other: Option<Both>,
    #[serde(default)]
    through: Vec<String>,
    #[serde(default)]
    legs: Vec<Which>,
    to_next: Option<String>,
}

impl WrittenRow {
    fn read(self, legs: &[Leg]) -> Result<Row, String> {
        let sources = [
            self.pin.is_some(),
            self.way == Way::Collector,
            self.other.is_some(),
        ];
        if sources.into_iter().filter(|is| *is).count() != 1 {
            return Err(
                "a wire comes from a `pin`, from a `collector`, or from an `other` part".into(),
            );
        }
        // Its name is written along the wire, where the rest would be.
        let is_plain = self.through.is_empty() && self.to_next.is_none();
        if self.other.is_some() && !(is_plain && self.way == Way::Straight) {
            return Err("a wire from an `other` part goes straight to its legs".into());
        }
        let named = |leg: Which| {
            // Any of those that share a name does: they are one inside.
            if let Which::Name(name) = &leg
                && !name.is_empty()
                && legs.iter().any(|leg| leg.name == *name)
            {
                return Ok(name.clone());
            }
            let n = leg.among(legs)?;
            Ok(match legs[n].name.as_str() {
                "" => (n + 1).to_string(),
                name => name.to_owned(),
            })
        };
        Ok(Row {
            way: self.way,
            pin: self.pin.as_deref().map(Pin::read).transpose()?,
            other: self.other,
            through: read_all(&self.through)?,
            legs: self
                .legs
                .into_iter()
                .map(named)
                .collect::<Result<_, String>>()?,
            to_next: self.to_next.as_deref().map(Bit::read).transpose()?,
        })
    }
}

fn read_all(bits: &[String]) -> Result<Vec<Bit>, String> {
    bits.iter().map(|bit| Bit::read(bit)).collect()
}

/// What a guide may speak of.
pub(crate) struct Known<'a> {
    pub(crate) legs: &'a [Leg],
    /// How many branches it has.
    pub(crate) branches: usize,
    pub(crate) has_bits: bool,
    /// Whether a hand sets a yes or no of it.
    pub(crate) has_ends: bool,
    pub(crate) choices: &'a [Choice],
    /// Whether a setting has this name.
    pub(crate) is_setting: &'a dyn Fn(&str) -> bool,
}

impl Guide {
    /// Reads a `guide.json` and the `practice.ino` beside it.
    pub(crate) fn read(text: &str, sketch: &str, known: &Known) -> Result<Self, String> {
        let written: Written = serde_json::from_str(text).map_err(|wrong| wrong.to_string())?;
        written
            .name
            .check("name", known.choices, known.is_setting)?;
        let filled = [&written.short]
            .into_iter()
            .chain(written.reading.as_ref().map(|reading| &reading.says));
        for text in filled.flatten() {
            check_filled(text, known.is_setting)?;
        }
        if let Some(when) = written.reading.as_ref().and_then(|r| r.when.as_ref())
            && !(known.is_setting)(when)
        {
            return Err(format!("no setting is `{when}`"));
        }
        written.now.iter().try_for_each(|now| now.check(known))?;
        for (what, many) in [
            ("now", written.now.len()),
            ("facts", written.facts.len()),
            ("needs", written.needs.len()),
            ("goes_with", written.goes_with.len()),
            ("wires", written.wiring.rows.len()),
        ] {
            if many > MOST {
                return Err(format!("it has {many} `{what}`, over {MOST}"));
            }
        }
        let texts = [
            &written.what,
            &written.how,
            &written.hint,
            &written.practice,
        ];
        let is_long = |text: &String| text.chars().count() > LONG;
        if texts.into_iter().flatten().any(is_long)
            || [&written.search, &written.note].into_iter().any(is_long)
        {
            return Err(format!("a text is up to {LONG} letters"));
        }
        if sketch.trim().is_empty() || sketch.len() > SKETCH {
            return Err(format!(
                "practice.ino has a sketch of up to {SKETCH} letters"
            ));
        }
        let rows = written.wiring.rows.into_iter();
        let rows = rows.map(|row| row.read(known.legs));
        let wiring = Wiring {
            rows: rows
                .collect::<Result<_, String>>()
                .map_err(|wrong| format!("`wiring`: {wrong}"))?,
            note: written.wiring.note,
        };
        if wiring.rows.last().is_some_and(|row| row.to_next.is_some()) {
            return Err("`wiring`: the last wire has no other to be joined to".into());
        }
        Ok(Self {
            name: written.name,
            title: written.title,
            short: written.short,
            tag: written.tag,
            tag_by_leg: written.tag_by_leg,
            is_on_the_way: written.on_the_way,
            drawn: written.drawn,
            search: written.search,
            comes_in_ohms: written.comes_in_ohms,
            shelf: written.shelf,
            stands_for_shelf: written.stands_for_shelf,
            hint: written.hint,
            what: written.what,
            how: written.how,
            here: written.here,
            note: written.note,
            facts: written.facts,
            needs: written.needs,
            reading: written.reading,
            now: written.now,
            practice: written.practice,
            sketch: sketch.to_owned(),
            example: written.example,
            wiring,
            goes_with: written.goes_with,
        })
    }
}

/// Whether what is between braces in a text are names of settings.
pub(crate) fn check_filled(text: &str, is_known: &dyn Fn(&str) -> bool) -> Result<(), String> {
    for piece in text.split('{').skip(1) {
        let name = piece.split_once('}').map(|(name, _)| name);
        if !name.is_some_and(is_known) {
            return Err(format!("`{{{piece}` in `{text}` is not a setting"));
        }
    }
    Ok(())
}

/// A text with what each setting is at in the place of its name between
/// braces, as `told` writes it.
pub fn filled(text: &str, settings: &[Setting], told: impl Fn(&str, f64) -> String) -> String {
    settings.iter().fold(text.to_owned(), |text, (name, at)| {
        let place = format!("{{{name}}}");
        if text.contains(&place) {
            text.replace(&place, &told(name, *at))
        } else {
            text
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{
        "name": {"name": ["Lamp {ohms}", "Lâmpada {ohms}"]},
        "short": "Lamp", "search": "lamp luz", "shelf": "shows",
        "hint": ["Lights up", "Acende"], "what": ["A lamp.", "Uma lâmpada."],
        "how": ["It lights.", "Ela acende."], "note": "lit by 5 V",
        "facts": ["5 V", ["One light", "Uma luz"]], "needs": ["5 V"],
        "reading": {"says": "{ohms}"},
        "practice": ["It blinks.", "Ela pisca."],
        "wiring": {"rows": [
            {"pin": "~9", "through": ["220 Ω", "led"], "legs": ["+"], "to_next": "wire"},
            {"pin": "GND", "legs": [2]}
        ]},
        "goes_with": [{"part": "resistor", "at": {"ohms": 100}, "tie": "needs", "why": "In line"}]
    }"#;

    fn read(text: &str) -> Result<Guide, String> {
        let legs = [
            Leg {
                name: "+".into(),
                ..Leg::default()
            },
            Leg::default(),
        ];
        let known = Known {
            legs: &legs,
            choices: &[],
            branches: 1,
            has_bits: false,
            has_ends: false,
            is_setting: &|name| name == "ohms",
        };
        Guide::read(text, "void setup() {}", &known)
    }

    #[test]
    fn a_guide_is_read_and_a_text_alone_is_the_same_in_both_languages() {
        let guide = read(GOOD).unwrap();
        assert_eq!(guide.short, ["Lamp", "Lamp"]);
        assert_eq!(guide.facts[1], ["One light", "Uma luz"]);
        assert_eq!(guide.wiring.rows[0].pin, Some(Pin::Pwm(9)));
        assert_eq!(guide.wiring.rows[1].legs, ["2"]);
        assert_eq!(guide.goes_with[0].settings, [("ohms".to_owned(), 100.0)]);
        let told = filled(&guide.short[0], &[("ohms", 5.0)], |_, _| String::new());
        assert_eq!(told, "Lamp");
        let told = filled("a {ohms} b", &[("ohms", 5.0)], |_, at| format!("{at} Ω"));
        assert_eq!(told, "a 5 Ω b");
    }

    #[test]
    fn a_wire_comes_from_what_gives_3_3_volts_by_its_name() {
        let pin = |name: &str| {
            let guide = read(&GOOD.replace("\"GND\"", &format!("\"{name}\"")))?;
            Ok::<_, String>(guide.wiring.rows[1].pin)
        };
        assert_eq!(pin("3V3"), Ok(Some(Pin::Three)));
        for other in ["3.3V", "3V"] {
            assert!(pin(other).unwrap_err().contains(other));
        }
    }

    #[test]
    fn what_is_wrong_with_a_guide_is_told() {
        for (was, is, told) in [
            ("{ohms}\", \"L", "{omhs}\", \"L", "omhs"),
            ("\"says\": \"{ohms}\"", "\"says\": \"{celsius}\"", "celsius"),
            ("~9", "~19", "~19"),
            ("\"GND\"", "\"A7\"", "A7"),
            ("220 Ω", "220", "220"),
            ("[2]", "[3]", "no leg 3"),
            ("\"shows\"", "\"toys\"", "toys"),
            ("\"tie\": \"needs\"", "\"tie\": \"likes\"", "likes"),
            ("\"pin\": \"GND\", ", "", "comes from a `pin`"),
            (
                "\"pin\": \"GND\", ",
                "\"pin\": \"GND\", \"other\": \"1A\", ",
                "comes from a `pin`",
            ),
            (
                "\"pin\": \"GND\", ",
                "\"other\": \"1A\", \"through\": [\"led\"], ",
                "goes straight",
            ),
            (
                "\"legs\": [2]",
                "\"legs\": [2], \"to_next\": \"wire\"",
                "last wire",
            ),
        ] {
            assert!(GOOD.contains(was), "{was}");
            let wrong = read(&GOOD.replacen(was, is, 1)).unwrap_err();
            assert!(wrong.contains(told), "{told}: {wrong}");
        }
    }
}
