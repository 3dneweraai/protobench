//! The guide of each part: what it is, how it works, its numbers, a sketch
//! that uses it, and the parts it goes with.
//!
//! What is told of a part is in its folder of the library, and stands by
//! itself: nobody has to know another part to follow it. How it goes with
//! another is told apart, and the list, the card and the search all read it
//! from there.

use protobench_project::{Kind, guide::Tie};

use crate::{EXAMPLES, Example, text::tr};

/// The same words in English and in Portuguese.
pub(crate) type Words = [&'static str; 2];

/// Those of a part, as its folder has them.
pub(crate) fn words_of([english, portuguese]: &'static [String; 2]) -> Words {
    [english, portuguese]
}

/// The ones of the language the window speaks.
pub(crate) fn say(words: Words) -> &'static str {
    tr(words[0], words[1])
}

/// What it is and does, and then when to use it: two sentences that stand by
/// themselves, for whoever has never seen one.
pub(crate) fn what(kind: Kind) -> Words {
    words_of(&kind.package().guide.what)
}

/// How it works, what it takes and what to look out for.
pub(crate) fn how(kind: Kind) -> Words {
    words_of(&kind.package().guide.how)
}

/// What can be done to it on the bench, for one that is there.
fn on_the_bench(kind: Kind) -> Option<Words> {
    kind.package().guide.here.as_ref().map(words_of)
}

/// What it is, and what can be done to it on the bench.
pub(crate) fn here(kind: Kind) -> String {
    let what = say(what(kind));
    match on_the_bench(kind) {
        Some(tip) => format!("{what} {}", say(tip)),
        None => what.to_owned(),
    }
}

/// All there is to tell of a part that is on the bench.
pub(crate) fn about(kind: Kind) -> String {
    format!("{}\n\n{}", here(kind), say(how(kind)))
}

/// What it measures, takes and needs, in numbers: a few words each.
pub(crate) fn facts(kind: Kind) -> Vec<Words> {
    kind.package().guide.facts.iter().map(words_of).collect()
}

/// A sketch that makes a part do what it is for.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Practice {
    /// What happens when it runs.
    pub(crate) does: Words,
    /// The whole sketch, for the wiring that `wiring` draws.
    pub(crate) code: &'static str,
    /// The example that has the part in it, by its English name.
    example: Option<&'static str>,
}

impl Practice {
    /// The example that comes with Protobench and has the part in it.
    pub(crate) fn example(&self) -> Option<&'static Example> {
        let all: &'static [Example] = &EXAMPLES;
        all.iter()
            .find(|example| Some(example.name[0]) == self.example)
    }
}

/// The sketch of each part. All of them only use what the simulator has:
/// a test compiles them.
pub(crate) fn practice(kind: Kind) -> Practice {
    let guide = &kind.package().guide;
    Practice {
        does: words_of(&guide.practice),
        code: &guide.sketch,
        example: guide.example.as_deref(),
    }
}

/// What the parts of a card that go with it this way are under.
pub(crate) fn title(tie: Tie) -> &'static str {
    match tie {
        Tie::Needs => tr("It needs", "Precisa de"),
        Tie::Instead => tr("Does a similar job", "Faz um trabalho parecido"),
        Tie::With => tr("Goes well with", "Combina com"),
    }
}

/// A part that goes with another.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Related {
    pub(crate) kind: Kind,
    pub(crate) tie: Tie,
    /// Why, in a few words.
    pub(crate) why: Words,
}

/// Whether two are the same part, whatever each is set to.
pub(crate) fn alike(one: Kind, other: Kind) -> bool {
    std::ptr::eq(one.package(), other.package())
}

/// The parts a kind goes with: what it needs first, then what does its job
/// another way, then what it makes something with. One that is not there is
/// passed over.
pub(crate) fn related(kind: Kind) -> Vec<Related> {
    let all = kind.package().guide.goes_with.iter();
    let mut all: Vec<Related> = all
        .filter_map(|one| {
            let other = Kind::new(&one.part)?;
            let settings = one.settings.iter();
            Some(Related {
                kind: settings.fold(other, |kind, (name, to)| kind.with(name, *to)),
                tie: one.tie,
                why: words_of(&one.why),
            })
        })
        .collect();
    all.sort_by_key(|related| related.tie);
    all
}

#[cfg(test)]
mod tests {
    use protobench_project::Project;

    use super::*;
    use crate::{firmware::Written, library};

    /// The first sentence of a text.
    fn first(text: &str) -> &str {
        text.split_once(". ").map_or(text, |(first, _)| first)
    }

    #[test]
    fn every_part_is_told_in_both_languages() {
        for kind in library::kinds() {
            for text in what(kind) {
                assert!(text.ends_with('.') && text.contains(". "), "{text}");
                let long = text.chars().count();
                assert!((60..=230).contains(&long), "{long}: {text}");
            }
            for text in how(kind) {
                assert!(text.ends_with('.'), "{text}");
                let long = text.chars().count();
                assert!((60..=460).contains(&long), "{long}: {text}");
            }
            let facts = facts(kind);
            assert!((3..=6).contains(&facts.len()), "{kind:?}");
            for fact in facts.into_iter().flatten() {
                assert!((2..=30).contains(&fact.chars().count()), "{fact}");
            }
            let [english, portuguese] = what(kind);
            assert!(english != portuguese && about(kind).contains("\n\n"));
        }
    }

    #[test]
    fn no_part_is_told_by_the_name_of_another() {
        // What the parts are called, in both languages.
        let names = [
            "dht11",
            "dht22",
            "hc-sr04",
            "hc-sr501",
            "ws2812",
            "ssd1306",
            "74hc595",
            "potentiometer",
            "potenciômetro",
            "capacitor",
            "diode",
            "diodo",
            "transistor",
            "button",
            "botão",
            "switch",
            "chave",
            "encoder",
            "keypad",
            "teclado",
            "buzzer",
            "servo",
            "relay",
            "relé",
            "motor",
            "lcd",
            "oled",
            "led",
            "resistor",
        ];
        let titles = |kind: Kind| {
            let guide = &kind.package().guide;
            let both = guide.title.clone();
            let both = both.unwrap_or_else(|| kind.named(&guide.name));
            both.map(|title| title.to_lowercase())
        };
        // One that is a kind of another, such as a Zener diode, has its name
        // in its own, and is told by it.
        let is_a = |kind: Kind, word: &str| {
            let has = |title: &String| title.split(' ').any(|of| of == word);
            let is_it = |other: &Kind| {
                let is_named = titles(*other).iter().any(|title| title == word);
                !alike(*other, kind) && (is_named || other.is(word))
            };
            titles(kind).iter().any(has) && library::kinds().iter().any(is_it)
        };
        for kind in library::kinds() {
            for text in what(kind) {
                let text = first(text).to_lowercase();
                let split = |c: char| !c.is_alphanumeric() && c != '-';
                for word in text.split(split) {
                    let is_another = names.contains(&word) && !is_a(kind, word);
                    assert!(!is_another, "{word}: {text}");
                }
            }
        }
    }

    #[test]
    fn every_part_goes_with_another_and_each_says_why() {
        for kind in library::kinds() {
            let all = related(kind);
            assert!(!all.is_empty(), "{kind:?}");
            assert!(all.is_sorted_by_key(|related| related.tie), "{kind:?}");
            for (n, one) in all.iter().enumerate() {
                assert!(!alike(one.kind, kind), "{kind:?} goes with itself");
                let again = all[..n].iter().any(|other| alike(other.kind, one.kind));
                assert!(!again, "{kind:?} has {:?} twice", one.kind);
                for why in one.why {
                    let long = why.chars().count();
                    assert!((4..=46).contains(&long), "{long}: {why}");
                }
                // The part it leads to is one of the list.
                let listed = library::kinds();
                assert!(listed.iter().any(|other| alike(*other, one.kind)));
            }
        }
        // What one needs, the other goes with.
        let of = |kind, other| {
            let all = related(kind);
            all.into_iter().find(|related| alike(related.kind, other))
        };
        let [led, resistor, dht11, dht22] =
            ["led", "resistor", "dht11", "dht22"].map(|id| Kind::new(id).unwrap());
        assert_eq!(of(led, resistor).unwrap().tie, Tie::Needs);
        assert_eq!(of(resistor, led).unwrap().tie, Tie::With);
        assert_eq!(of(dht11, dht22).unwrap().tie, Tie::Instead);
        assert_eq!(of(dht22, dht11).unwrap().tie, Tie::Instead);
    }

    #[test]
    fn every_part_has_a_short_sketch_and_the_example_it_names_has_the_part() {
        for kind in library::kinds() {
            let practice = practice(kind);
            assert_eq!(Written::of(practice.code), Written::Sketch, "{kind:?}");
            for line in practice.code.lines() {
                assert!(line.chars().count() <= 46, "{line}");
            }
            let says = |line: &&str| !matches!(line.trim(), "" | "}" | "void loop() {}");
            let lines = practice.code.lines().filter(says).count();
            assert!(lines <= 11, "{kind:?}: {lines}");
            let Some(example) = practice.example() else {
                assert_eq!(practice.example, None, "{kind:?}");
                continue;
            };
            let project = Project::read(example.project).unwrap();
            let has = project.parts.iter().any(|part| alike(part.kind, kind));
            assert!(has, "{} has no {kind:?}", example.name[0]);
        }
    }

    #[test]
    #[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
    fn every_sketch_of_the_guide_compiles_and_nothing_is_said_of_it() {
        for kind in library::kinds() {
            let (_, said) =
                crate::firmware::compile(protobench_project::Board::default(), practice(kind).code)
                    .unwrap_or_else(|error| panic!("{kind:?}: {error}"));
            assert_eq!(said, "", "{kind:?}");
        }
    }
}
