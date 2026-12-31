//! What makes a project a circuit that can be put on a table: the same is
//! asked of a file that is opened, of what an assistant builds and of what is
//! put on the bench.

use crate::{Kind, NAME_LIMIT, Part, Project, Terminal};

impl Kind {
    /// Whether each setting is one the part can have, and what it takes when
    /// one is not.
    pub fn check(self) -> Result<(), String> {
        let above = |key: &str, value: f64| {
            if value.is_finite() && value > 0.0 {
                Ok(())
            } else {
                Err(format!("`{key}` is above 0, not {value}"))
            }
        };
        let from = |key: &str, value: f64, low: f64, high: f64| {
            if (low..=high).contains(&value) {
                Ok(())
            } else {
                Err(format!("`{key}` is from {low} to {high}, not {value}"))
            }
        };
        match self {
            Self::Resistor { ohms } => above("ohms", ohms),
            Self::Potentiometer { ohms, turn } => {
                above("ohms", ohms).and(from("turn", turn, 0.0, 1.0))
            }
            Self::Capacitor { farads } | Self::Electrolytic { farads } => above("farads", farads),
            Self::LightSensor { light } => from("light", light, 0.0, 1.0),
            Self::TemperatureSensor { celsius } => from("celsius", celsius, -55.0, 150.0),
            // Fifty turns either way: more than a hand does, and a run is short.
            Self::Encoder { position } => from("position", f64::from(position), -1_000.0, 1_000.0),
            Self::Dht11 { celsius, humidity } => {
                from("celsius", celsius, 0.0, 50.0).and(from("humidity", humidity, 20.0, 90.0))
            }
            Self::Dht22 { celsius, humidity } => {
                from("celsius", celsius, -40.0, 80.0).and(from("humidity", humidity, 0.0, 100.0))
            }
            _ => Ok(()),
        }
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
