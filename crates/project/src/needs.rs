//! What each part is there to do, and what it needs around it to do that: the
//! table that [`why`](crate::why()) follows, one need after the other, to find
//! the first that is not met. Each part says it in its folder of the library.
//!
//! The legs are counted as [`Kind::legs`] lists them.

pub use protobench_library::{Deed, Need, Talk};

use crate::Kind;

impl Kind {
    /// What it can be expected to do, the usual first, and what it needs for
    /// each, in the order in which one leads to the next.
    pub fn deeds(self) -> &'static [(Deed, Vec<Need>)] {
        &self.package().deeds
    }

    /// What it needs to do that. `None` for what it does not do.
    pub fn needs(self, deed: Deed) -> Option<&'static [Need]> {
        let mut all = self.deeds().iter();
        all.find(|(known, _)| *known == deed)
            .map(|(_, needs)| needs.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_says_what_it_needs_of_legs_it_has() {
        for kind in crate::kind::every() {
            let (legs, ways) = (kind.legs().len(), kind.branches().len());
            assert!(!kind.deeds().is_empty(), "{kind:?}");
            for (n, (deed, needs)) in kind.deeds().iter().enumerate() {
                // Each is told once, and begins by its legs.
                let before = &kind.deeds()[..n];
                assert!(before.iter().all(|(other, _)| other != deed), "{kind:?}");
                assert_eq!(needs[0], Need::Joined, "{kind:?}");
                assert!(needs.len() > 1, "{kind:?}");
                assert_eq!(kind.needs(*deed), Some(&needs[..]));
                for need in needs {
                    let is_there = match *need {
                        Need::Pin(leg)
                        | Need::Pulled(leg)
                        | Need::Driven(leg)
                        | Need::Told(leg, _)
                        | Need::Answers(leg)
                        | Need::Read(leg)
                        | Need::Tied { leg, .. }
                        | Need::Divides(Some(leg)) => leg < legs,
                        Need::Either(some) => some.iter().all(|leg| *leg < legs),
                        Need::Bus(data, clock) => {
                            kind.legs()[data] == "SDA" && kind.legs()[clock] == "SCL"
                        }
                        Need::Current { ways: some, .. } => some >= 1 && some <= ways,
                        _ => true,
                    };
                    assert!(is_there, "{kind:?}: {need:?}");
                }
            }
        }
    }

    #[test]
    fn what_shines_can_blink_and_a_part_is_not_asked_what_it_cannot() {
        for kind in crate::kind::every() {
            if kind.lights() > 0 {
                assert!(kind.needs(Deed::Blinks).is_some(), "{kind:?}");
            }
        }
        assert_eq!(Kind::ours("motor").needs(Deed::Lights), None);
    }

    #[test]
    fn each_deed_has_a_name_of_its_own_and_a_part_that_does_it() {
        for (n, deed) in Deed::ALL.into_iter().enumerate() {
            assert!(Deed::ALL[..n].iter().all(|other| other.tag() != deed.tag()));
            let does = |kind: Kind| kind.needs(deed).is_some();
            assert!(crate::kind::every().into_iter().any(does), "{deed:?}");
        }
    }
}
