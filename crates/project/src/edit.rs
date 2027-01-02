//! Changing a project, and what can go where.

use crate::{
    Board, COLUMNS, FORMAT, FORMAT_OF_BOARDS, FORMAT_OF_LIBRARIES, Kind, LedColor, License, Part,
    Project, Terminal, Wire, build::strip,
};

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
    /// A wire goes along with this leg, and no hole beside it is free.
    NoHole(Terminal),
    /// The board is over that hole, or stands on that pin of its own.
    UnderBoard(Terminal),
    /// It is of a library that this project has at another version, without
    /// such a part, or that is one more than a project uses.
    Library,
}

impl Terminal {
    /// The first of the points the breadboard, or the board, joins this one
    /// to: two that are joined inside have the same.
    #[must_use]
    pub fn strip(self) -> Self {
        strip(self)
    }

    /// Whether it is a pin of the board, and not a hole or a loose leg.
    pub fn is_on_board(self) -> bool {
        !matches!(self, Self::Hole { .. } | Self::Rail { .. } | Self::Loose(_))
    }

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
            source: None,
            repository: None,
            apart: false,
            board: Board::default(),
            breadboard: true,
            parts: Vec::new(),
            wires: Vec::new(),
            libraries: Vec::new(),
            generators: Vec::new(),
            notes: Vec::new(),
            rest: serde_json::Map::new(),
        }
    }

    /// The same on another board, with nothing else changed: what is where the
    /// board goes now has to go somewhere else, which [`Project::check`] says.
    #[must_use]
    pub fn on(mut self, board: Board) -> Self {
        self.board = board;
        if !board.is_usual() || self.format > FORMAT {
            self.format = self.format_now();
        }
        self.breadboard |= board.is_on_breadboard();
        self
    }

    /// Takes off the clips of generators and the arrows of notes that are where
    /// the board leaves nothing, or on a pin it has not.
    pub fn unclip(&mut self) {
        let mut ends = Vec::new();
        ends.extend(self.generators.iter().flat_map(|one| &one.to).flatten());
        ends.extend(self.notes.iter().filter_map(|note| note.to.as_ref()));
        let gone: Vec<Terminal> = ends.into_iter().copied().collect();
        let gone: Vec<Terminal> = gone
            .into_iter()
            .filter(|at| self.check_clip(*at).is_err())
            .collect();
        let is_gone = |end: &mut Terminal| gone.contains(end);
        for end in self.generators.iter_mut().flat_map(|one| &mut one.to) {
            end.take_if(is_gone);
        }
        for note in &mut self.notes {
            note.to.take_if(is_gone);
        }
    }

    /// The version of the format it is written in when it is made today.
    pub fn format_now(&self) -> u32 {
        if self.board.is_usual() {
            FORMAT
        } else {
            FORMAT_OF_BOARDS
        }
    }

    /// The text of its file.
    pub fn write(&self) -> Result<String, serde_json::Error> {
        if self.libraries.is_empty() {
            return serde_json::to_string_pretty(self);
        }
        let mut file = self.clone();
        file.format = FORMAT_OF_LIBRARIES;
        serde_json::to_string_pretty(&file)
    }

    /// Each pin of a board that stands on the breadboard that has something
    /// joined to it there, with the hole it is in. The others are left out: a
    /// pin with nothing beside it is as one with no wire.
    pub fn seats_in_use(&self) -> impl Iterator<Item = (Terminal, Terminal)> {
        let seats = self.board.seats();
        let mut used: Vec<Terminal> = Vec::new();
        if !seats.is_empty() {
            used.extend(self.wires.iter().flat_map(|wire| [wire.from, wire.to]));
            used.extend(self.parts.iter().flat_map(Part::holes));
            let ends = self.generators.iter().flat_map(|one| one.ends(self));
            used.extend(ends.map(|(_, at)| at));
        }
        let is_used = move |hole: Terminal| used.iter().any(|at| at.is_joined_to(hole));
        seats
            .iter()
            .copied()
            .filter(move |(_, hole)| is_used(*hole))
    }

    /// Everything that is joined with no wire and not by the breadboard: the
    /// legs of a part that are one piece of metal, and the pins of a board that
    /// stands on the breadboard with the holes they are in.
    pub fn joints(&self) -> impl Iterator<Item = (Terminal, Terminal)> {
        let parts = self.parts.iter().flat_map(Part::joints);
        parts.chain(self.seats_in_use())
    }

    /// Where a wire to this point goes: there, or, for a pin of a board that
    /// stands on the breadboard, the nearest free hole joined to it. `None`
    /// when no such hole is free.
    pub fn plug(&self, at: Terminal) -> Option<Terminal> {
        match self.board.seat(at) {
            Some(hole) => self.beside(hole),
            None => Some(at),
        }
    }

    /// Whether legs or ends can go in these holes. `moving` is a part whose own
    /// legs do not count. For a whole part, ask [`Project::takes`].
    pub fn allows(&self, ends: &[Terminal], moving: Option<usize>) -> Result<(), Refusal> {
        let joined = |n: usize| ends[n + 1..].iter().any(|t| t.is_joined_to(ends[n]));
        if (0..ends.len()).any(joined) {
            return Err(Refusal::AlreadyJoined);
        }
        if let Some(under) = ends.iter().find(|end| self.board.is_over(**end)) {
            return Err(Refusal::UnderBoard(*under));
        }
        let wires = self.wires.iter().flat_map(|w| [w.from, w.to]);
        let parts = self.parts.iter().enumerate();
        let parts = parts.filter(|(n, _)| Some(*n) != moving);
        let mut taken = wires.chain(parts.flat_map(|(_, p)| p.holes()));
        taken
            .find(|t| !matches!(t, Terminal::Loose(_)) && ends.contains(t))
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
        self.parts.push(Part {
            id,
            kind,
            legs,
            stand: None,
            turn: 0,
            name: None,
            locked: false,
            notes: Vec::new(),
            card: std::collections::BTreeMap::new(),
        });
        self.parts.len() - 1
    }

    /// Loose ends nobody uses yet, for the legs of a part that goes on the desk.
    pub fn loose(&self, count: usize) -> Vec<Terminal> {
        let ends = self.parts.iter().flat_map(|p| &p.legs);
        let used = ends.filter_map(|leg| match leg {
            Terminal::Loose(n) => Some(*n),
            _ => None,
        });
        let used: Vec<u16> = used.collect();
        let last = used.iter().copied().max().unwrap_or(0);
        // Past the last of them, or, where a file numbers them to the end, in
        // the gaps it leaves.
        let all = (last..=u16::MAX).skip(1).chain(1..last);
        let free = all.filter(|n| !used.contains(n));
        free.take(count).map(Terminal::Loose).collect()
    }

    /// Whether anything is plugged in the breadboard.
    pub fn uses_breadboard(&self) -> bool {
        if self.board.is_on_breadboard() {
            return true;
        }
        let wires = self.wires.iter().flat_map(|w| [w.from, w.to]);
        let legs = self.parts.iter().flat_map(|p| p.legs.iter().copied());
        wires.chain(legs).any(is_hole)
    }

    /// Takes a part away, and with it the wires that held on to its legs.
    pub fn remove_part(&mut self, part: usize) {
        let gone = self.parts.remove(part);
        if gone.is_loose() {
            let held = |t: &Terminal| gone.legs.contains(t);
            self.wires.retain(|w| !held(&w.from) && !held(&w.to));
            self.lead_generators(&gone.legs, &[]);
            for note in &mut self.notes {
                note.to = note.to.filter(|to| !held(to));
            }
        }
    }

    /// Puts the legs of a part somewhere else. Wires clipped to legs that were
    /// loose go along, into holes beside them; those with no hole to go to are
    /// taken away.
    pub fn move_part(&mut self, part: usize, legs: Vec<Terminal>) {
        let before = std::mem::replace(&mut self.parts[part].legs, legs);
        let after = self.parts[part].legs.clone();
        if before == after || !matches!(before.first(), Some(Terminal::Loose(_))) {
            return;
        }
        self.lead_generators(&before, &after);
        for end in self.notes.iter_mut().filter_map(|note| note.to.as_mut()) {
            if let Some(leg) = before.iter().position(|leg| leg == end) {
                *end = after[leg];
            }
        }
        let mut wires = std::mem::take(&mut self.wires);
        wires.sort_by_key(|w| before.contains(&w.from) || before.contains(&w.to));
        for mut wire in wires {
            let place = |end: Terminal| match before.iter().position(|leg| *leg == end) {
                Some(leg) => self.beside(after[leg]),
                None => Some(end),
            };
            let Some(from) = place(wire.from) else {
                continue;
            };
            let Some(to) = place(wire.to) else { continue };
            if !from.is_joined_to(to) {
                (wire.from, wire.to) = (from, to);
                self.wires.push(wire);
            }
        }
    }

    /// The nearest free hole that is the same point as this one.
    pub(crate) fn beside(&self, hole: Terminal) -> Option<Terminal> {
        let same: Vec<Terminal> = match hole {
            Terminal::Hole { row, column } => {
                let first = row / 5 * 5;
                let mut rows: Vec<u8> = (first..first + 5).collect();
                rows.sort_by_key(|r| r.abs_diff(row));
                let at = |row| Terminal::Hole { row, column };
                rows.into_iter().map(at).collect()
            }
            Terminal::Rail { top, plus, column } => {
                let mut columns: Vec<u8> = (1..=COLUMNS).collect();
                columns.sort_by_key(|c| c.abs_diff(column));
                let at = |column| Terminal::Rail { top, plus, column };
                columns.into_iter().map(at).collect()
            }
            _ => Vec::new(),
        };
        same.into_iter().find(|t| self.allows(&[*t], None).is_ok())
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

fn is_hole(terminal: Terminal) -> bool {
    matches!(terminal, Terminal::Hole { .. } | Terminal::Rail { .. })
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
    fn loose_ends_are_free_ones_wherever_a_file_numbers_them_to() {
        let mut project = Project::empty("Test", "test.hex");
        let ends = |all: &[u16]| all.iter().copied().map(Terminal::Loose).collect::<Vec<_>>();
        assert_eq!(project.loose(2), ends(&[1, 2]));
        project.add_part(Kind::ours("button"), ends(&[3, 4]));
        assert_eq!(project.loose(2), ends(&[5, 6]));
        project.add_part(Kind::ours("button"), ends(&[1, u16::MAX - 1]));
        assert_eq!(project.loose(3), ends(&[u16::MAX, 2, 5]));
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
        let n = project.add_part(
            Kind::ours("resistor").with("ohms", ohms),
            vec![at("b1"), at("b5")],
        );
        assert_eq!(project.parts[n].id, "R1");
        let n = project.add_part(Kind::ours("diode"), vec![at("c1"), at("c5")]);
        assert_eq!(project.parts[n].id, "D2");
    }

    #[test]
    fn what_is_written_reads_back() {
        let mut project = Project::empty("Test", "blink.hex");
        // One column a leg, each part after the last of its row: they share
        // no hole.
        let mut free = [1; 10];
        for kind in crate::kind::every() {
            let row = project.parts.len() % 10;
            let first = free[row];
            free[row] += kind.legs().len();
            let row = char::from(b'a' + u8::try_from(row).unwrap());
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
    fn a_name_and_a_lock_are_kept_and_a_file_without_them_is_as_it_was() {
        let mut project = blink();
        // A file from before there were any reads and is written the same.
        let text = project.write().unwrap();
        assert!(!text.contains("locked"));
        let told: serde_json::Value = serde_json::from_str(&text).unwrap();
        let parts = told["parts"].as_array().unwrap();
        assert!(parts.iter().all(|part| part.get("name").is_none()));
        assert!(project.parts.iter().all(|part| !part.locked));
        assert_eq!(project.parts[1].called(), project.parts[1].id);

        project.parts[1].name = Part::name_from("  Red light\n of the   roof ");
        project.parts[1].locked = true;
        assert_eq!(project.parts[1].called(), "Red light of the roof");
        let text = project.write().unwrap();
        assert!(text.contains("\"name\": \"Red light of the roof\""));
        assert!(text.contains("\"locked\": true"));
        assert_eq!(Project::read(&text).unwrap(), project);
        assert_eq!(Part::name_from(" \t \u{7} "), None);
        assert_eq!(Part::name_from("a\u{1b}b").as_deref(), Some("a b"));

        // As long as it may be, in letters and not in bytes, and no longer.
        project.parts[1].name = Some("ã".repeat(crate::NAME_LIMIT));
        assert_eq!(project.check(), Ok(()));
        for wrong in ["ã".repeat(crate::NAME_LIMIT + 1), " ".into(), "a\nb".into()] {
            project.parts[1].name = Some(wrong);
            let said = project.check().unwrap_err();
            assert!(said.contains("`name`"), "{said}");
            assert!(Project::read(&project.write().unwrap()).is_err());
        }
    }

    #[test]
    fn a_circuit_works_with_no_breadboard() {
        let mut project = Project::empty("Test", "blink.hex");
        project.breadboard = false;
        let resistor =
            project.add_part(Kind::ours("resistor").with("ohms", 220.0), project.loose(2));
        let color = LedColor::Red;
        let led = project.add_part(
            Kind::ours("led").with_chosen("color", color.word()),
            project.loose(2),
        );
        assert_eq!(project.parts[led].legs, [at("~3"), at("~4")]);
        project.add_wire(at("5V"), at("~1"));
        project.add_wire(at("~2"), at("~3"));
        project.add_wire(at("~4"), at("GND2"));
        // A loose leg takes more than one wire; a pin does not.
        assert_eq!(project.allows(&[at("~2"), at("A0")], None), Ok(()));
        let taken = Err(Refusal::Taken(at("5V")));
        assert_eq!(project.allows(&[at("~2"), at("5V")], None), taken);
        let joined = Err(Refusal::AlreadyJoined);
        assert_eq!(project.allows(&[at("GND"), at("GND3")], None), joined);
        assert!(!project.uses_breadboard());
        assert_eq!(Project::read(&project.write().unwrap()).unwrap(), project);

        let works = |project: &Project| {
            let mut built = crate::build(project, &[0xCFFF]).unwrap();
            let end = built.bench.now() + protobench_contracts::Span::from_ms(1);
            built.run_until(end).unwrap();
            built.current(led)
        };
        assert!(works(&project) > 0.01);
        let paths = crate::Paths::new(&project);
        assert_eq!(paths.pin(at("~4")), Some(Terminal::Ground));

        // Plugged in a breadboard, its wires go along.
        project.breadboard = true;
        project.move_part(led, vec![at("c5"), at("c6")]);
        assert_eq!(project.wires.len(), 3);
        assert!(project.uses_breadboard());
        assert!(works(&project) > 0.01);
        // And a loose part takes its wires with it.
        project.remove_part(resistor);
        assert_eq!(project.wires.len(), 1);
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
