//! Several parts and the wires among them, taken out of a project to go in
//! this one again, or in another.
//!
//! A copy travels as text, on the clipboard: what comes back may have been
//! written by anyone, and is checked as a file is.

use std::collections::HashSet;

use protobench_library::Pin;
use serde::{Deserialize, Serialize};

use crate::{
    FORMAT, NAME_LIMIT, Part, Project, Refusal, Terminal, Wire,
    libraries::{self, HasParts},
    note::FAR,
    together::{lead, lead_from},
};

/// How long the text of a copy is at most, in bytes, and how many parts and
/// wires are in it: far more than anyone selects, and nothing that takes long.
const LONGEST: usize = 1 << 20;
const MOST: usize = 256;
const MOST_WIRES: usize = 2_048;

/// Parts with their values, names and sides, and the wires among them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Copied {
    /// What tells this text from any other: the format of the project it was
    /// taken from.
    protobench_parts: u32,
    /// The libraries its parts are of, besides ours.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    libraries: Vec<Pin>,
    parts: Vec<Part>,
    #[serde(default)]
    wires: Vec<Wire>,
}

/// A project with a copy put in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pasted {
    /// With all of it there, even where it cannot stay, for it to be shown.
    pub project: Project,
    /// Which parts are the ones that came.
    pub parts: Vec<usize>,
    /// Which wires came with them.
    pub wires: Vec<usize>,
    /// Why they cannot stay there, if they cannot.
    pub refused: Option<Refusal>,
}

impl HasParts for Copied {
    fn parts(&mut self) -> &mut Vec<Part> {
        &mut self.parts
    }
}

impl Copied {
    /// The parts, in the order they were in, each where it was.
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The text that goes on the clipboard.
    pub fn write(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// The copy a text is, if it is one that can be put on a bench.
    pub fn read(text: &str) -> Option<Self> {
        if text.len() > LONGEST || !text.trim_start().starts_with('{') {
            return None;
        }
        let file = serde_json::from_str(text).ok()?;
        let mut copied: Self = libraries::read(file).ok()?;
        if copied.protobench_parts > FORMAT || !(1..=MOST).contains(&copied.parts.len()) {
            return None;
        }
        if copied.wires.len() > MOST_WIRES {
            return None;
        }
        for part in &mut copied.parts {
            part.locked = false;
            part.turn %= 4;
            part.tidy_notes();
        }
        let is_near = |at: &f64| at.abs() <= FAR;
        let mut stands = copied.parts.iter().filter_map(|part| part.stand);
        if !stands.all(|stand| stand.iter().all(is_near)) {
            return None;
        }
        let mut alone = Project::empty("", "");
        alone.libraries.clone_from(&copied.libraries);
        alone.parts.clone_from(&copied.parts);
        alone.wires.clone_from(&copied.wires);
        alone.check().ok()?;
        // A wire to nowhere among them would have no place to go.
        let all: Vec<usize> = (0..alone.parts.len()).collect();
        (alone.wires_among(&all).len() == alone.wires.len()).then_some(copied)
    }
}

/// What a copy of something called `name` is called where all these names
/// are: the same if nothing there is, or with the first number that is free.
fn name_of_copy(name: &str, there: &HashSet<String>) -> String {
    if !there.contains(name) {
        return name.to_owned();
    }
    let numbered = name.rsplit_once(' ').and_then(|(base, number)| {
        let is_short = number.len() < 7 && !base.is_empty();
        let number = number.parse::<usize>().ok().filter(|_| is_short)?;
        Some((base, number))
    });
    let (base, last) = numbered.unwrap_or((name, 1));
    let with = |number: usize| {
        let number = format!(" {number}");
        let room = NAME_LIMIT.saturating_sub(number.len());
        let base: String = base.chars().take(room).collect();
        format!("{}{number}", base.trim_end())
    };
    // Among one more than there are names, one is free.
    let mut names = (last + 1..).take(there.len() + 1).map(with);
    let free = names.find(|name| !there.contains(name));
    free.unwrap_or_else(|| name.to_owned())
}

impl Project {
    /// These parts, with the wires among them. `stand` tells where one that
    /// found a place on the desk by itself is. `None` with no part.
    pub fn copied(
        &self,
        parts: &[usize],
        stand: impl Fn(usize) -> Option<[f64; 2]>,
    ) -> Option<Copied> {
        let mut parts = parts.to_vec();
        parts.sort_unstable();
        parts.dedup();
        let wires = self.wires_among(&parts);
        let wires = wires.iter().filter_map(|n| self.wires.get(*n)).cloned();
        let taken = parts.iter().filter_map(|n| {
            let part = self.parts.get(*n)?.clone();
            Some(Part {
                stand: part.stand.or_else(|| stand(*n)),
                locked: false,
                ..part
            })
        });
        let parts: Vec<Part> = taken.collect();
        let is_of = |pin: &&Pin| {
            let mut ids = parts.iter().map(|part| &part.kind.package().id);
            ids.any(|id| id.split_once(':').is_some_and(|(from, _)| from == pin.from))
        };
        let copied = Copied {
            protobench_parts: FORMAT,
            libraries: self.libraries.iter().filter(is_of).cloned().collect(),
            parts,
            wires: wires.collect(),
        };
        (!copied.parts.is_empty()).then_some(copied)
    }

    /// Puts a copy in the project, the legs of each of its parts where `legs`
    /// says. What lies on the desk has loose legs of its own whatever it
    /// says. Each part has an `id` of its own, the first one free, and the
    /// wires among them come along.
    #[must_use]
    pub fn paste(&self, copied: &Copied, legs: &[Vec<Terminal>]) -> Pasted {
        let mut project = self.clone();
        let used = self.parts.iter().flat_map(|part| &part.legs);
        let used: HashSet<Terminal> = used.copied().collect();
        let loose = (1..=u16::MAX).map(Terminal::Loose);
        let mut loose = loose.filter(|end| !used.contains(end));
        let names = self.parts.iter().filter_map(|part| part.name.clone());
        let mut names: HashSet<String> = names.collect();
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let mut refused = project.name_too(&copied.libraries).err();
        let first = project.parts.len();
        for (n, part) in copied.parts.iter().enumerate() {
            let there: Vec<Terminal> = if part.is_loose() {
                loose.by_ref().take(part.legs.len()).collect()
            } else {
                legs.get(n).cloned().unwrap_or_default()
            };
            let has_all = there.len() == part.legs.len();
            let there = if has_all { there } else { part.legs.clone() };
            let kind = project.as_here(part.kind, &copied.libraries);
            refused = refused.or(kind.err());
            let kind = kind.unwrap_or(part.kind);
            let room = project.takes(kind, &there, None);
            refused = refused.or(room.err());
            lead_from(kind, &part.legs, &there, &mut before, &mut after);
            let index = project.add_part(kind, there);
            let name = part.name.as_deref();
            let name = name.map(|name| name_of_copy(name, &names));
            names.extend(name.clone());
            if let Some(added) = project.parts.get_mut(index) {
                (added.stand, added.turn, added.name) = (part.stand, part.turn, name);
                added.notes.clone_from(&part.notes);
            }
        }
        let wires = copied.wires.iter().cloned().enumerate().collect();
        let (wires, no) = lead(&mut project, wires, &before, &after);
        let last = project.wires.len();
        Pasted {
            parts: (first..project.parts.len()).collect(),
            wires: (last - wires.len()..last).collect(),
            project,
            refused: refused.or(no),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, LedColor};

    fn at(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    fn legs(parts: &[&[&str]]) -> Vec<Vec<Terminal>> {
        let parts = parts.iter();
        parts
            .map(|part| part.iter().map(|name| at(name)).collect())
            .collect()
    }

    /// A resistor and an LED called something, with a wire between them, and
    /// one to a pin.
    fn two() -> Project {
        let mut project = Project::empty("Two", "blink.hex");
        let ends = legs(&[&["c1", "c5"], &["c8", "c9"]]);
        project.add_part(Kind::ours("resistor").with("ohms", 330.0), ends[0].clone());
        let color = LedColor::Blue;
        let led = project.add_part(
            Kind::ours("led").with_chosen("color", color.word()),
            ends[1].clone(),
        );
        project.parts[led].name = Some("Porch light".to_owned());
        project.parts[led].locked = true;
        project.add_wire(at("D8"), at("a1"));
        project.add_wire(at("a5"), at("b8"));
        project
    }

    fn nowhere(_: usize) -> Option<[f64; 2]> {
        None
    }

    #[test]
    fn a_copy_has_the_values_the_names_and_the_wires_among_them() {
        let project = two();
        let copied = project.copied(&[1, 0, 1], nowhere).unwrap();
        assert_eq!(copied.parts().len(), 2);
        // It goes as text and comes back the same.
        assert_eq!(
            Copied::read(&copied.write().unwrap()).as_ref(),
            Some(&copied)
        );
        let there = legs(&[&["d11", "d15"], &["d18", "d19"]]);
        let pasted = project.paste(&copied, &there);
        assert_eq!(pasted.refused, None);
        assert_eq!((pasted.parts, pasted.wires), (vec![2, 3], vec![2]));
        let parts = &pasted.project.parts;
        assert_eq!([&*parts[2].id, &*parts[3].id], ["R2", "D2"]);
        assert_eq!(parts[2].kind, project.parts[0].kind);
        assert_eq!(parts[3].kind, project.parts[1].kind);
        assert_eq!(parts[3].name.as_deref(), Some("Porch light 2"));
        // One that was locked is not locked where it goes.
        assert!(!parts[3].locked && parts[1].locked);
        let wire = &pasted.project.wires[2];
        assert_eq!((wire.from, wire.to), (at("b15"), at("c18")));
        assert_eq!(wire.color, project.wires[1].color);
        assert_eq!(pasted.project.check(), Ok(()));
        // What was there is as it was.
        assert_eq!(pasted.project.parts[..2], project.parts[..]);
        assert_eq!(pasted.project.wires[..2], project.wires[..]);

        // In another project it keeps its name, and has the first `id`.
        let other = Project::empty("Other", "blink.hex");
        let pasted = other.paste(&copied, &there).project;
        assert_eq!(pasted.parts[1].id, "D1");
        assert_eq!(pasted.parts[1].called(), "Porch light");
        assert_eq!(project.copied(&[], nowhere), None);
        assert_eq!(project.copied(&[9], nowhere), None);
    }

    #[test]
    fn a_part_of_a_library_goes_with_the_name_of_its_library() {
        let pin = |version: u8| Pin {
            from: "ada/lamps".to_owned(),
            version: Some(format!("v{version}.0.0")),
            commit: version.to_string().repeat(40),
            sha256: version.to_string().repeat(64),
        };
        let written = serde_json::json!({
            "format": FORMAT, "name": "Lamps", "license": "MIT", "firmware": "a.hex",
            "libraries": [pin(1)],
            "parts": [
                {"id": "R1", "kind": "resistor", "ohms": 220.0, "legs": ["a1", "a5"]},
                {"id": "U1", "kind": "ada/lamps:lantern", "legs": ["~1", "~2"]},
            ],
            "wires": [],
        });
        // The library is nowhere here: what stands for its part goes along.
        let project = Project::read(&written.to_string()).unwrap();
        let copied = project.copied(&[0, 1], nowhere).unwrap();
        let read = Copied::read(&copied.write().unwrap());
        assert_eq!(read.as_ref(), Some(&copied));
        let there = legs(&[&["a1", "a5"], &["~1", "~2"]]);
        let other = Project::empty("Other", "blink.hex");
        let pasted = other.paste(&copied, &there);
        assert_eq!(pasted.refused, None);
        assert_eq!(pasted.project.libraries, [pin(1)]);
        let again = Project::read(&pasted.project.write().unwrap()).unwrap();
        assert_eq!(again, pasted.project);
        // With no part of it, nothing is said of it.
        let alone = project.copied(&[0], nowhere).unwrap();
        assert!(!alone.write().unwrap().contains("libraries"));
        assert_eq!(other.paste(&alone, &there).project.libraries, []);
        // Where the library is at another version, that one stays, and a part
        // it is not known to have does not go in.
        let mut later = other.clone();
        later.libraries.push(pin(2));
        let pasted = later.paste(&copied, &there);
        assert_eq!(pasted.refused, Some(Refusal::Library));
        assert_eq!(pasted.project.libraries, [pin(2)]);
        // And there is a most of them.
        let mut full = other;
        full.libraries = (0..protobench_library::MOST_LIBRARIES)
            .map(|n| Pin {
                from: format!("ada/other{n}"),
                ..pin(1)
            })
            .collect();
        let refused = full.paste(&copied, &there).refused;
        assert_eq!(refused, Some(Refusal::Library));
    }

    #[test]
    fn a_copy_does_not_go_where_something_is() {
        let project = two();
        let copied = project.copied(&[0, 1], nowhere).unwrap();
        let there = legs(&[&["c4", "c8"], &["c11", "c12"]]);
        let pasted = project.paste(&copied, &there);
        assert_eq!(pasted.refused, Some(Refusal::Taken(at("c8"))));
        // It is there all the same, to be shown.
        assert_eq!(pasted.project.parts.len(), 4);
        // Nor on itself.
        let there = legs(&[&["d1", "d5"], &["d5", "d6"]]);
        let refused = project.paste(&copied, &there).refused;
        assert_eq!(refused, Some(Refusal::Taken(at("d5"))));
        // With no place told, it is where it was, which is taken.
        assert!(project.paste(&copied, &[]).refused.is_some());
    }

    #[test]
    fn what_lies_on_the_desk_has_legs_of_its_own() {
        let mut project = Project::empty("Loose", "blink.hex");
        let color = LedColor::Red;
        project.add_part(
            Kind::ours("led").with_chosen("color", color.word()),
            project.loose(2),
        );
        project.add_part(Kind::ours("buzzer"), project.loose(2));
        project.add_wire(at("~2"), at("~3"));
        project.add_wire(at("GND"), at("~4"));
        let stand = |n: usize| (n == 1).then_some([90.0, 70.0]);
        let copied = project.copied(&[0, 1], stand).unwrap();
        assert_eq!(copied.parts()[1].stand, Some([90.0, 70.0]));
        let pasted = project.paste(&copied, &[]);
        assert_eq!(pasted.refused, None);
        let wanted = legs(&[&["~5", "~6"], &["~7", "~8"]]);
        assert_eq!(pasted.project.parts[2].legs, wanted[0]);
        assert_eq!(pasted.project.parts[3].legs, wanted[1]);
        let wire = &pasted.project.wires[2];
        assert_eq!((wire.from, wire.to), (at("~6"), at("~7")));
        assert_eq!(pasted.project.check(), Ok(()));
        // Where a file used the last one there is, those before it are free.
        project.parts[1].legs[1] = Terminal::Loose(u16::MAX);
        project.wires.pop();
        let pasted = project.paste(&copied, &[]);
        assert_eq!(pasted.project.check(), Ok(()));
    }

    #[test]
    fn a_text_that_is_not_a_copy_is_none() {
        let good = two().copied(&[0, 1], nowhere).unwrap();
        let text = good.write().unwrap();
        let but = |from: &str, to: &str| {
            assert!(text.contains(from), "{from} in {text}");
            text.replacen(from, to, 1)
        };
        let part = serde_json::to_string(&good.parts[0]).unwrap();
        let many = format!("[{}]", vec![part; MOST + 1].join(","));
        let many = format!("{{\"protobench_parts\":1,\"parts\":{many}}}");
        let deep = "[".repeat(100_000);
        let wrong = [
            String::new(),
            "void setup() {}".to_owned(),
            "{\"parts\":[]}".to_owned(),
            two().write().unwrap(),
            but(
                &format!("\"protobench_parts\":{FORMAT}"),
                "\"protobench_parts\":99",
            ),
            // A value no part has, a leg too few, a hole that is not there.
            but("330.0", "-1.0"),
            but("[\"c1\",\"c5\"]", "[\"c1\"]"),
            but("\"c5\"", "\"c99\""),
            // Two called the same, and a name that is not one.
            but("\"D1\"", "\"R1\""),
            but("Porch light", "Porch\\nlight"),
            // A wire to a hole where none of them is, or to the board.
            but("\"b8\"", "\"b20\""),
            but("\"b8\"", "\"D9\""),
            but("\"legs\"", "\"stand\":[1e300,0.0],\"legs\""),
            many,
            format!("{{\"protobench_parts\":1,\"parts\":{deep}"),
            format!("{{{}", " ".repeat(LONGEST)),
        ];
        for text in wrong {
            let start: String = text.chars().take(120).collect();
            assert_eq!(Copied::read(&text), None, "{start}");
        }
        // Turned any number of times is turned by what is left of it.
        let turned = but("\"legs\"", "\"quarters\":255,\"legs\"");
        assert_eq!(Copied::read(&turned).unwrap().parts()[0].turn, 3);
    }

    #[test]
    fn a_copy_of_a_name_has_the_next_number() {
        let there = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        let all = there(&["Lamp", "Lamp 2", "Red 9", "7", &"W".repeat(NAME_LIMIT)]);
        let name = |name: &str| name_of_copy(name, &all);
        assert_eq!(name("Lamp"), "Lamp 3");
        assert_eq!(name("Lamp 2"), "Lamp 3");
        assert_eq!(name("Red 9"), "Red 10");
        assert_eq!(name("7"), "7 2");
        assert_eq!(name("Bell"), "Bell");
        let long = name(&"W".repeat(NAME_LIMIT));
        assert_eq!(long.chars().count(), NAME_LIMIT);
        assert!(long.ends_with("W 2"), "{long}");
        let huge = format!("X {}", usize::MAX);
        let there = there(&[&huge]);
        assert_eq!(name_of_copy(&huge, &there), format!("{huge} 2"));
    }
}
