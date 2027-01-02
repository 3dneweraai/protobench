//! What makes a project a circuit that can be put on a table: the same is
//! asked of a file that is opened, of what an assistant builds and of what is
//! put on the bench.

use protobench_library::Range;
use protobench_parts::Disk;

use crate::{Kind, NAME_LIMIT, Part, Project, Terminal};

impl Kind {
    /// Whether each setting is one the part can have, and what it takes when
    /// one is not.
    pub fn check(self) -> Result<(), String> {
        self.held(|range| !range.only_told)
    }

    /// The same, as strict as an assistant is held to it.
    pub fn check_strictly(self) -> Result<(), String> {
        self.held(|_| true)
    }

    fn held(self, is_asked: impl Fn(&Range) -> bool) -> Result<(), String> {
        let ranges = self.package().settings.iter().zip(self.settings());
        for (range, (_, value)) in ranges.filter(|(range, _)| is_asked(range)) {
            range.check(value)?;
        }
        Ok(())
    }
}

impl Part {
    /// Whether the name it was given is one: a line of text that is not too
    /// long to be shown.
    fn check_name(&self) -> Result<(), String> {
        let Some(name) = &self.name else {
            return Ok(());
        };
        let id = &self.id;
        let long = name.chars().count();
        if long > NAME_LIMIT {
            return Err(format!(
                "{id}: `name` is {NAME_LIMIT} letters at most, and this one has {long}"
            ));
        }
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            return Err(format!(
                "{id}: `name` is one line of text, not {name:?}: leave it out for none"
            ));
        }
        Ok(())
    }

    /// Whether the files of its card are ones a card takes, and it has a slot
    /// for one.
    fn check_card(&self) -> Result<(), String> {
        let id = &self.id;
        if self.card.is_empty() {
            return Ok(());
        }
        let code = self.kind.package().code.as_ref();
        if !code.is_some_and(|code| code.slot) {
            return Err(format!("{id} has no slot for a memory card"));
        }
        // One at a time, to name the one that is wrong.
        let card = Disk::new([]).map_err(|wrong| format!("{id}: {wrong}"))?;
        for (path, bytes) in self.files() {
            let put = card.put(path, bytes);
            put.map_err(|wrong| format!("{id}: {path:?} on its `card`: {wrong}"))?;
        }
        Ok(())
    }
}

impl Project {
    /// Says what could not be on a table, naming the part or the wire: a value
    /// no part has, a leg too many, a wire from a hole to itself.
    ///
    /// Two things in one hole are let through: they are joined as well as two
    /// in one strip, and files have them. [`Project::allows`] is what keeps a
    /// hole for one thing while a project is made.
    pub fn check(&self) -> Result<(), String> {
        if self.board.is_on_breadboard() && !self.breadboard {
            let board = &self.board.package().name[0];
            return Err(format!(
                "the {board} stands on the breadboard, and `breadboard` says there is none"
            ));
        }
        let mut ids: Vec<&str> = Vec::new();
        for part in &self.parts {
            let id = part.id.as_str();
            if id.is_empty() || id.contains('.') {
                return Err(format!(
                    "every part needs an `id` of its own, a text with no dot such as \"R1\": one \
                     has {id:?}"
                ));
            }
            ids.push(id);
            let (has, needs) = (part.legs.len(), part.kind.legs().len());
            if has != needs {
                return Err(format!("{id} has {needs} legs, and {has} are placed"));
            }
            part.kind.check().map_err(|e| format!("{id}: {e}"))?;
            part.check_name()?;
            part.check_card()?;
            for leg in part.holes() {
                self.check_place(leg).map_err(|e| format!("{id}: {e}"))?;
            }
            for (n, leg) in part.legs.iter().enumerate() {
                if let Some(other) = part.legs[..n].iter().find(|l| l.is_joined_to(*leg)) {
                    return Err(format!(
                        "{id} has two legs, in {other} and {leg}, that are joined already"
                    ));
                }
            }
        }
        ids.sort_unstable();
        if let Some([id, _]) = ids.array_windows().find(|[a, b]| a == b) {
            return Err(format!(
                "every part needs an `id` of its own: two are called {id:?}"
            ));
        }
        for wire in &self.wires {
            let (from, to) = (wire.from, wire.to);
            let name = format!("the wire from {from} to {to}");
            if from == to {
                return Err(format!("{name} goes nowhere: its ends are the same"));
            }
            if from.is_joined_to(to) {
                return Err(format!("{name} joins what is joined already"));
            }
            for end in [from, to] {
                self.check_place(end).map_err(|e| format!("{name}: {e}"))?;
            }
            let legs = || self.parts.iter().flat_map(|part| &part.legs);
            let is_nowhere = |end: &&Terminal| {
                matches!(end, Terminal::Loose(_)) && !legs().any(|leg| leg == *end)
            };
            if let Some(end) = [from, to].iter().find(is_nowhere) {
                return Err(format!(
                    "{name} goes nowhere: no part has a leg called {end}"
                ));
            }
        }
        self.check_generators()?;
        self.check_notes()
    }

    /// The same for what is only held to a point, as the clip of a generator is:
    /// a pin that stands in a hole can be reached from above.
    pub(crate) fn check_clip(&self, at: Terminal) -> Result<(), String> {
        if self.board.seat(at).is_some() {
            return Ok(());
        }
        self.check_place(at)
    }

    /// Whether the board leaves something go there, and where it goes if not.
    pub(crate) fn check_place(&self, at: Terminal) -> Result<(), String> {
        let board = &self.board.package().name[0];
        if at.is_on_board() && !self.board.has(at) {
            return Err(format!("the {board} has no pin {at}"));
        }
        if !self.board.is_over(at) {
            return Ok(());
        }
        Err(match (self.board.seat(at), self.board.pin_by(at)) {
            (Some(hole), _) => match self.beside(hole) {
                Some(free) => format!(
                    "{at} of the {board} is in a hole of the breadboard: what goes to it goes in \
                     one joined to it, such as {free}"
                ),
                None => format!(
                    "{at} of the {board} is in a hole of the breadboard, and every one joined to \
                     it has something: join to one of those things, by a hole of its own"
                ),
            },
            (None, Some(pin)) => match self.beside(at) {
                Some(free) => format!(
                    "the {board} is over {at}: {free} is joined to the same pin of it, {pin}"
                ),
                None => format!("the {board} is over {at}, which is joined to its pin {pin}"),
            },
            (None, None) => format!(
                "the {board} is over {at}, or that hole is joined to a pin of it that does \
                 nothing on the bench"
            ),
        })
    }
}
