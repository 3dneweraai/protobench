//! The legs of a push button that a project does not name.
//!
//! A real one, of 6 or of 12 mm, has two contacts of two legs each. The two
//! legs of a contact are on opposite sides of it, across the gap of the
//! breadboard from each other, and are always joined: they are one strip of
//! metal. What a press joins is the one contact and the other, two columns
//! apart (Omron B3F, E-Switch TL3300).
//!
//! A project names one leg of each contact, corner to corner. The other two are
//! where the part puts them, so a file does not say it, and cannot say it wrong.
//! A button with both legs in one column is one with two legs, as all of them
//! were before: it is read, and works, as it always did.

use protobench_library::RealLegs;

use crate::{Kind, Part, Project, Refusal, Terminal};

/// How many columns are from one contact to the other: 5 mm.
const APART: u8 = 2;
/// The rows beside the gap, `e` and `f`.
const BESIDE_THE_GAP: [u8; 2] = [4, 5];

impl Kind {
    /// Whether a real one has four legs, two on each side of the gap, and only
    /// two of them have a name.
    pub fn has_four_legs(self) -> bool {
        self.package().stands.real_legs == Some(RealLegs::FourAcross)
    }

    /// The holes its legs with no name go in, when those that have one are in
    /// `legs`: the first is of the same metal as leg 0, and the second as leg
    /// 1. `None` for a part with no such legs.
    pub fn twins(self, legs: &[Terminal]) -> Option<[Terminal; 2]> {
        if !self.has_four_legs() {
            return None;
        }
        let [one, other] = legs else {
            return None;
        };
        let (Terminal::Hole { row: a, column: c }, Terminal::Hole { row: b, column: d }) =
            (*one, *other)
        else {
            return None;
        };
        let is_across = [a.min(b), a.max(b)] == BESIDE_THE_GAP;
        (is_across && c.abs_diff(d) == APART).then_some([
            Terminal::Hole { row: b, column: c },
            Terminal::Hole { row: a, column: d },
        ])
    }

    /// Every hole it is in with its legs there: `legs`, and then its
    /// [`twins`](Self::twins).
    pub fn holes(self, legs: &[Terminal]) -> Vec<Terminal> {
        let twins = self.twins(legs).into_iter().flatten();
        legs.iter().copied().chain(twins).collect()
    }
}

impl Part {
    /// Every hole it is in, those of legs with no name after the others.
    pub fn holes(&self) -> Vec<Terminal> {
        self.kind.holes(&self.legs)
    }

    /// The same, each with the leg it is: one with no name is as good as the
    /// one of the same metal.
    pub fn feet(&self) -> impl Iterator<Item = (usize, Terminal)> {
        let named = self.legs.len();
        let holes = self.holes().into_iter().enumerate();
        holes.map(move |(n, hole)| (n % named, hole))
    }

    /// The legs of it that are always joined: each with a name, and the one
    /// with none that is the same metal.
    pub fn joints(&self) -> impl Iterator<Item = (Terminal, Terminal)> {
        let twins = self.kind.twins(&self.legs).into_iter().flatten();
        self.legs.iter().copied().zip(twins)
    }
}

impl Project {
    /// Whether a part can have its legs there: as [`Project::allows`], with
    /// the holes of the legs that have no name.
    pub fn takes(
        &self,
        kind: Kind,
        legs: &[Terminal],
        moving: Option<usize>,
    ) -> Result<(), Refusal> {
        self.allows(&kind.holes(legs), moving)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::every;

    fn at(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    #[test]
    fn the_other_two_legs_are_at_the_other_two_corners() {
        let twins = |legs: [&str; 2]| Kind::ours("button").twins(&legs.map(at));
        assert_eq!(twins(["e10", "f12"]), Some(["f10", "e12"].map(at)));
        assert_eq!(twins(["f12", "e10"]), Some(["e12", "f10"].map(at)));
        assert_eq!(twins(["e12", "f10"]), Some(["f12", "e10"].map(at)));
        // Two legs: in one column, in one row, elsewhere, or on the desk.
        for legs in [
            ["e10", "f10"],
            ["e10", "e12"],
            ["e10", "f11"],
            ["e10", "f13"],
            ["d10", "f12"],
            ["a5", "a8"],
            ["~1", "~2"],
            ["D2", "D4"],
        ] {
            assert_eq!(twins(legs), None, "{legs:?}");
        }
    }

    #[test]
    fn no_other_part_has_any() {
        for kind in every()
            .into_iter()
            .filter(|kind| *kind != Kind::ours("button"))
        {
            assert_eq!(kind.twins(&["e10", "f12"].map(at)), None, "{kind:?}");
        }
    }
}
