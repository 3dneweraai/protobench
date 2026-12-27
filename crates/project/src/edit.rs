//! Changing a project, and what a breadboard allows.

use crate::{FORMAT, Kind, LedColor, License, Part, Project, Terminal, Wire, build::strip};

/// Colors for wires, in the order they are handed out. Red and black are for
/// power, so they are not among them.
pub const WIRE_COLORS: [&str; 7] = [
    "#e0a526", "#3f7fd9", "#3aa861", "#b45bd0", "#e8752f", "#2fb3b8", "#e36aa0",
];

/// Why something cannot go where it was put.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Something is already in that hole.
    Taken(Terminal),
    /// Both ends are on holes the breadboard already joins.
    AlreadyJoined,
}

impl Terminal {
    /// Whether the breadboard, or being the same pin, already joins the two.
    pub fn is_joined_to(self, other: Self) -> bool {
        strip(self) == strip(other)
    }
}

impl Project {
    /// A bench with nothing on it.
    pub fn empty(name: &str, firmware: &str) -> Self {
        Self {
            format: FORMAT,
            name: name.to_owned(),
            license: License::CernOhlP,
            author: None,
            firmware: firmware.to_owned(),
            parts: Vec::new(),
            wires: Vec::new(),
        }
    }

    /// The text of its file.
    pub fn write(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Whether legs or ends can go in these holes. `moving` is a part whose own
    /// legs do not count.
    pub fn allows(&self, ends: &[Terminal], moving: Option<usize>) -> Result<(), Refusal> {
        let joined = |n: usize| ends[n + 1..].iter().any(|t| t.is_joined_to(ends[n]));
        if (0..ends.len()).any(joined) {
            return Err(Refusal::AlreadyJoined);
        }
        let wires = self.wires.iter().flat_map(|w| [w.from, w.to]);
        let parts = self.parts.iter().enumerate();
        let parts = parts.filter(|(n, _)| Some(*n) != moving);
        let mut taken = wires.chain(parts.flat_map(|(_, p)| p.legs.iter().copied()));
        taken
            .find(|t| ends.contains(t))
            .map_or(Ok(()), |t| Err(Refusal::Taken(t)))
    }

    /// Adds a part and answers its index. Its name is the first one free.
    pub fn add_part(&mut self, kind: Kind, legs: Vec<Terminal>) -> usize {
        let letter = kind.letter();
        let free = |id: &String| self.parts.iter().all(|p| p.id != *id);
        // Among one name more than there are parts, one is free.
        let id = (1..=self.parts.len() + 1)
            .map(|n| format!("{letter}{n}"))
            .find(free)
            .unwrap_or_else(|| letter.to_owned());
        self.parts.push(Part { id, kind, legs });
        self.parts.len() - 1
    }

    /// Adds a wire, in the color least used so far, and answers its index.
    pub fn add_wire(&mut self, from: Terminal, to: Terminal) -> usize {
        let used = |color: &&str| self.wires.iter().filter(|w| w.color == **color).count();
        let color = WIRE_COLORS.iter().copied().min_by_key(|c| used(c));
        self.wires.push(Wire {
            from,
            to,
            color: color.unwrap_or(WIRE_COLORS[0]).to_owned(),
        });
        self.wires.len() - 1
    }
}

impl LedColor {
    /// Every color.
    pub const ALL: [Self; 5] = [
        Self::Red,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::White,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    fn blink() -> Project {
        Project::read(include_str!("../../../examples/blink/blink.json")).unwrap()
    }

    #[test]
    fn a_hole_takes_one_thing() {
        let project = blink();
        let legs = [at("c8"), at("c4")];
        assert_eq!(project.allows(&legs, None), Err(Refusal::Taken(at("c8"))));
        // Its own holes are free for a part being moved.
        assert_eq!(project.allows(&legs, Some(0)), Ok(()));
        assert_eq!(project.allows(&[at("b1"), at("b5")], None), Ok(()));
        let joined = Err(Refusal::AlreadyJoined);
        assert_eq!(project.allows(&[at("a1"), at("e1")], None), joined);
        assert_eq!(project.allows(&[at("T+1"), at("T+9")], None), joined);
        assert_eq!(project.allows(&[at("e1"), at("f1")], None), Ok(()));
    }

    #[test]
    fn new_parts_take_the_first_free_name() {
        let mut project = blink();
        project.parts.remove(0);
        let ohms = 1_000.0;
        let n = project.add_part(Kind::Resistor { ohms }, vec![at("b1"), at("b5")]);
        assert_eq!(project.parts[n].id, "R1");
        let n = project.add_part(Kind::Diode, vec![at("c1"), at("c5")]);
        assert_eq!(project.parts[n].id, "D2");
    }

    #[test]
    fn what_is_written_reads_back() {
        let mut project = Project::empty("Test", "blink.hex");
        for kind in crate::kind::every() {
            // One column a leg, and a row a part: they share no hole.
            let row = char::from(b'a' + u8::try_from(project.parts.len() % 10).unwrap());
            let first = 1 + project.parts.len() / 10 * 12;
            let legs = (0..kind.legs().len()).map(|n| at(&format!("{row}{}", first + n)));
            project.add_part(kind, legs.collect());
        }
        project.add_wire(at("5V"), at("T+1"));
        assert_eq!(Project::read(&project.write().unwrap()).unwrap(), project);
        // And every kind makes a bench, even with nothing else joined to it.
        let mut built = crate::build(&project, &[0xCFFF]).unwrap();
        let end = built.bench.now() + protobench_contracts::Span::from_ms(1);
        built.run_until(end).unwrap();
    }

    #[test]
    fn wires_get_colors_that_differ() {
        let mut project = Project::empty("Test", "blink.hex");
        for column in 1..=7 {
            project.add_wire(at(&format!("a{column}")), at(&format!("f{column}")));
        }
        let mut colors: Vec<_> = project.wires.iter().map(|w| &w.color).collect();
        colors.sort_unstable();
        colors.dedup();
        assert_eq!(colors.len(), 7);
    }
}
