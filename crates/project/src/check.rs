//! What makes a project a circuit that can be put on a table: the same is
//! asked of a file that is opened, of what an assistant builds and of what is
//! put on the bench.

use protobench_library::Range;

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
}

impl Project {
    /// Says what could not be on a table, naming the part or the wire: a value
    /// no part has, a leg too many, a wire from a hole to itself.
    ///
    /// Two things in one hole are let through: they are joined as well as two
    /// in one strip, and files have them. [`Project::allows`] is what keeps a
    /// hole for one thing while a project is made.
    pub fn check(&self) -> Result<(), String> {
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
}
