//! A leg that is brought somewhere by what is around it: the output of an
//! amplifier, of a comparator, of a regulator, of a sensor that answers in
//! volts. And what is inside a part and reaches no leg of it.

use serde::Deserialize;

use crate::{Branch, Formula, package::Which};

/// The most points a part has inside.
pub(crate) const INSIDE: usize = 16;

/// Where a leg is brought.
///
/// Its aim is `gain * (volts + plus - minus)` above `from`, as far as its supply
/// lets it get; what it gives is how far it is from there, over `ohms`.
#[derive(Debug, Clone, PartialEq)]
pub struct Steered {
    /// The leg.
    pub leg: usize,
    /// What its aim is told from.
    pub from: usize,
    /// The input that brings it up, and the one that brings it down.
    pub of: Option<[usize; 2]>,
    /// What is added to what is between those, in volts.
    pub volts: Formula,
    /// How many times that it aims at.
    pub gain: f64,
    /// Where that gain is down to one, in hertz: without end for what is there
    /// at once.
    pub hertz: f64,
    /// The fastest it goes, in volts a second.
    pub slew: f64,
    /// What it has in line with it, inside.
    pub ohms: f64,
}

/// How far a leg that is steered gets, on one side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    /// How near it gets to what feeds that side, in volts.
    pub drop: f64,
    /// The most it gives or takes there, in amperes.
    pub amperes: f64,
}

/// What is inside a part and nobody sees from outside. Its points are counted
/// after the legs.
#[derive(Debug, Clone, Default)]
pub struct Inside {
    /// What each point is called in its folder.
    pub points: Vec<String>,
    /// What is between them, and between them and the legs.
    pub branches: Vec<Branch>,
    /// Where each of those goes, from and to.
    pub ends: Vec<(usize, usize)>,
}

/// The same as it is written.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Written {
    /// Which end of the branch it is, where neither of them, or both, push.
    leg: Option<Which>,
    from: Which,
    of: Option<[Which; 2]>,
    #[serde(default)]
    volts: Formula,
    gain: Option<f64>,
    hertz: Option<f64>,
    slew: Option<f64>,
    ohms: f64,
}

/// A leg, or a point inside, and whether it pushes by itself.
pub(crate) struct Places<'a> {
    pub(crate) find: &'a dyn Fn(&Which) -> Result<usize, String>,
    pub(crate) pushes: &'a dyn Fn(usize) -> bool,
}

impl Written {
    /// Where it is brought, for a branch with these `ends`.
    pub(crate) fn read(&self, ends: (usize, usize), places: &Places) -> Result<Steered, String> {
        let find = places.find;
        let leg = match &self.leg {
            Some(leg) => find(leg)?,
            None => match [ends.0, ends.1].map(places.pushes) {
                [true, false] => ends.0,
                [false, true] => ends.1,
                _ => return Err("`steered` says which `leg` it brings".into()),
            },
        };
        if leg != ends.0 && leg != ends.1 {
            return Err("the `leg` that is `steered` is one of the two it is between".into());
        }
        let of = match &self.of {
            Some([plus, minus]) => Some([find(plus)?, find(minus)?]),
            None if self.gain.is_some() => return Err("a `gain` is `of` two legs".into()),
            None => None,
        };
        let endless = f64::INFINITY;
        let steered = Steered {
            leg,
            from: find(&self.from)?,
            of,
            volts: self.volts.clone(),
            gain: self.gain.unwrap_or(1.0),
            hertz: self.hertz.unwrap_or(endless),
            slew: self.slew.unwrap_or(endless),
            ohms: self.ohms,
        };
        let is_in = |is: Option<f64>, least: f64, most: f64| {
            is.is_none_or(|is| (least..=most).contains(&is))
        };
        for (is_so, wrong) in [
            (is_in(self.gain, 1e-3, 1e7), "`gain` is from 0.001 to 1e7"),
            (is_in(self.hertz, 1e-3, 1e9), "`hertz` is from 0.001 to 1e9"),
            (is_in(self.slew, 1e-3, 1e10), "`slew` is from 0.001 to 1e10"),
            (
                is_in(Some(self.ohms), 1e-3, 1e6),
                "`ohms` is from 0.001 to 1e6",
            ),
            (
                self.slew.is_none() || self.hertz.is_some(),
                "`slew` goes with `hertz`",
            ),
        ] {
            if !is_so {
                return Err(format!("`steered`: {wrong}"));
            }
        }
        Ok(steered)
    }
}

impl Reach {
    pub(crate) fn read(drop: Option<f64>, amperes: Option<f64>) -> Result<Self, String> {
        let amperes = amperes.ok_or("it does not say how many `amperes` it gives or takes")?;
        let drop = drop.unwrap_or(0.0);
        if !(0.0..=100.0).contains(&drop) || !(0.0..=100.0).contains(&amperes) {
            return Err("`drop` and `amperes` are from 0 to 100".into());
        }
        Ok(Self { drop, amperes })
    }
}

#[cfg(test)]
mod tests {
    use crate::{Element, Files, Package};

    const PART: &str = include_str!("../tests/amplifiers/parts/amplifier/part.json");

    fn with(changed: &str, to: &str) -> Result<Package, String> {
        assert_eq!(PART.matches(changed).count(), 1, "{changed}");
        Package::read(&Files {
            part: &PART.replace(changed, to),
            guide: include_str!("../tests/amplifiers/parts/amplifier/guide.json"),
            practice: include_str!("../tests/amplifiers/parts/amplifier/practice.ino"),
            symbol: include_str!("../tests/amplifiers/parts/amplifier/symbol.json"),
            drawing: include_str!("../tests/amplifiers/parts/amplifier/drawing.json"),
            code: None,
        })
    }

    #[test]
    fn what_a_leg_gives_and_what_it_takes_are_steered_together() {
        let amplifier = with("\"gain\": 100000.0", "\"gain\": 1000").unwrap();
        let [_, gives, takes] = &amplifier.branches[..] else {
            panic!("it has three branches")
        };
        let Element::Steered(steered, reach) = &gives.is else {
            panic!("{gives:?}")
        };
        assert_eq!(
            (steered.leg, steered.from, steered.of),
            (0, 3, Some([2, 1]))
        );
        assert_eq!((steered.gain, reach.amperes), (1e3, 0.04));
        assert!(matches!(takes.is, Element::Shares(reach) if (reach.amperes - 0.02).abs() < 1e-12));
    }

    #[test]
    fn one_that_makes_no_sense_is_told_to_whoever_wrote_it() {
        for (changed, to, wrong) in [
            (
                "\"gain\": 100000.0",
                "\"gain\": 0",
                "branch 2: `steered`: `gain`",
            ),
            ("\"hertz\": 1000000.0,", "", "`slew` goes with `hertz`"),
            ("\"ohms\": 50", "\"ohms\": 0", "`ohms`"),
            ("\"drop\": 1.5", "\"drop\": -1", "`drop`"),
            (
                "\"from\": \"GND\"",
                "\"from\": \"V\"",
                "no leg is called `V`",
            ),
            (
                "\"from\": \"GND\"",
                "\"from\": \"GND\", \"leg\": \"GND\"",
                "one of the two",
            ),
            ("\"amperes\": 0.04,", "", "how many `amperes`"),
            (
                "\"from\": \"GND\"",
                "\"from\": \"GND\", \"volts\": \"warmth\"",
                "`warmth` is not a setting",
            ),
            (
                "\"format\": 1,",
                "\"format\": 1, \"inside\": {\"points\": [\"OUT\"]},",
                "`OUT`",
            ),
            (
                "\"format\": 1,",
                "\"format\": 1, \"inside\": {\"points\": [\"a\"], \"branches\": [\
                 {\"between\": [\"a\", \"OUT\"], \"how\": \"light\"}]},",
                "`inside`: what a hand",
            ),
        ] {
            let said = with(changed, to).unwrap_err();
            assert!(said.contains(wrong), "{to}: {said}");
        }
        let steered = with("\"steered\": {", "\"steered\": {\"leg\": \"VCC\", ").unwrap_err();
        assert!(steered.contains("comes after what it gives"), "{steered}");
    }
}
