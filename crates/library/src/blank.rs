//! What stands for a part whose library is not at hand: a plain block with as
//! many legs as the project gives it.

use serde_json::{Value, json};

use crate::{Files, Package};

/// How the legs of a part are in a project, for whoever knows no more of it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Placed {
    /// Beside the breadboard, or with its legs loose: so many.
    Apart(usize),
    /// In the breadboard: the columns of the legs in front of the gap and of
    /// those behind it, counting from the leftmost, with those in front first.
    Across(Vec<u8>, Vec<u8>),
}

impl Placed {
    fn count(&self) -> usize {
        match self {
            Self::Apart(count) => *count,
            Self::Across(front, back) => front.len() + back.len(),
        }
    }

    /// How far it goes to the right, in holes.
    fn widest(&self) -> u8 {
        match self {
            Self::Apart(count) => u8::try_from(count.saturating_sub(1)).unwrap_or(u8::MAX),
            Self::Across(front, back) => front.iter().chain(back).copied().max().unwrap_or(0),
        }
    }
}

impl Package {
    /// A block for the part `id`, which is not known: its legs are numbered,
    /// nothing joins them, and it says of itself only what is missing. A bench
    /// with one does not run.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be one: a part has up to 40 legs.
    pub fn blank(id: &str, placed: &Placed) -> Result<Self, String> {
        let count = placed.count();
        let legs: Vec<Value> = (1..=count)
            .map(|n| json!({"name": n.to_string()}))
            .collect();
        let (apart, holes) = match placed {
            // It stands beside the breadboard: with more legs than go side by
            // side, half of them are behind.
            Placed::Apart(count) if *count > 20 => {
                let front: Vec<usize> = (0..count.div_ceil(2)).collect();
                let back: Vec<usize> = (0..count / 2).collect();
                (true, json!({"across": [front, back]}))
            }
            Placed::Apart(_) => (true, json!("row")),
            Placed::Across(front, back) => (false, json!({"across": [front, back]})),
        };
        // Its own name, with no word of who it is from: what is printed on it
        // has the room of a few letters.
        let short = id.rsplit(':').next().unwrap_or(id);
        let part = json!({
            // The name it has in the project goes in at the end, for it is
            // not one that a part has in its own folder.
            "format": 1, "id": "missing", "letter": "U",
            "shopping": {"name": [short, short]},
            "legs": legs, "branches": [], "deeds": [],
            "stands": {"apart": apart, "holes": holes, "placed": if apart {5} else {3}},
        });
        let names: Vec<String> = (1..=count).map(|n| n.to_string()).collect();
        // In KiCad it is as many pins in a row, which is all that is known.
        let kicad = json!({
            "library": "Connector_Generic",
            "name": format!("Conn_01x{count:02}"),
            "footprint": format!("Connector_PinHeader_2.54mm:PinHeader_1x{count:02}_P2.54mm_Vertical"),
        });
        let symbol = json!({"value": short, "reads": names, "kicad": [kicad]});
        // Legs are 2.54 mm apart, and it goes a millimeter past the last.
        let half = f64::from(placed.widest()) * 1.27 + 1.5;
        let mut drawing = json!({
            "body": {"half": [half, 3], "tall": [0, 6]},
            "paints": {"plain": {"color": "8d9299", "rough": 0.8}},
            "shapes": [
                {"pins": 0.6},
                {"block": {"at": [0, 3.2, 0], "half": [half, 2.8, 3], "paint": "plain", "bevel": 0.3}},
            ],
            "above": {"case": {"fill": "8d9299", "ink": "ffffff", "name": "?", "grown": 0.4}},
        });
        if apart {
            drawing["cable"] = json!({
                "colors": vec!["8d9299"; count],
                "reach": 20, "room": [half, 6, 20],
            });
        }
        let missing = [
            "Its library is not here, so nothing is known of it.",
            "A biblioteca dela não está aqui, então não se sabe nada dela.",
        ];
        let guide = json!({
            "name": {"name": [short, short]},
            "short": short,
            "search": "",
            "shelf": "chips",
            "hint": missing, "what": missing, "how": missing,
            "note": "its library is missing: nothing is known of it, and the bench does not run",
            "facts": [], "needs": [],
            "practice": missing,
            "wiring": {"rows": []},
        });
        let [part, symbol, drawing, guide] = [part, symbol, drawing, guide].map(|v| v.to_string());
        let mut blank = Self::read_even_blank(&Files {
            part: &part,
            symbol: &symbol,
            drawing: &drawing,
            guide: &guide,
            practice: "void setup() {}\nvoid loop() {}\n",
            code: None,
        })?;
        id.clone_into(&mut blank.id);
        blank.is_missing = true;
        Ok(blank)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anything_a_project_can_have_is_a_block() {
        for count in [1, 2, 3, 16, 40] {
            let blank = Package::blank("ada/lamps:lamp", &Placed::Apart(count)).unwrap();
            assert_eq!((blank.legs.len(), blank.branches.len()), (count, 0));
            assert!(blank.is_missing && blank.stands.apart);
            assert_eq!(blank.id, "ada/lamps:lamp");
        }
        let chip = Placed::Across(vec![0, 1, 2, 3], vec![3, 2, 1, 0]);
        let blank = Package::blank("a/b:c", &chip).unwrap();
        assert_eq!((blank.legs.len(), blank.stands.apart), (8, false));
        assert!(Package::blank("a/b:c", &Placed::Apart(41)).is_err());
    }
}
