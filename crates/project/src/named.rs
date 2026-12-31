//! What a part is called, and what it is set to in words.

use protobench_library::{Named, Package, Unit, guide, ours};
use serde_json::{Map, Value};

use crate::{Kind, amount::capacitance, nominal, shopping::Both};

/// The part of a package as it comes out of the box, with its choice at the
/// `nth` of what that can be.
fn new(package: &Package, nth: usize) -> Option<Kind> {
    let mut told = Map::new();
    told.insert("kind".to_owned(), package.id.clone().into());
    for range in &package.settings {
        let at = match range.unit {
            Some(Unit::YesOrNo) => Value::from(range.new != 0.0),
            // Whole clicks.
            #[allow(clippy::cast_possible_truncation)]
            Some(Unit::Clicks) => Value::from(range.new as i64),
            _ => Value::from(range.new),
        };
        told.insert(range.name.clone(), at);
    }
    for choice in &package.choices {
        told.insert(choice.name.clone(), choice.of.get(nth)?.is.clone().into());
    }
    serde_json::from_value(told.into()).ok()
}

impl Kind {
    /// Every part there is, as it comes out of the box, in the order they are
    /// listed in. One that is chosen, such as an LED by its color, is there
    /// once for each thing it can be.
    pub fn all_new() -> Vec<Self> {
        let each = |package: &'static Package| {
            let many = package.choices.first().map_or(1, |choice| choice.of.len());
            (0..many).filter_map(move |nth| new(package, nth))
        };
        ours().iter().flat_map(each).collect()
    }

    /// The part with this name in a project, as it comes out of the box.
    pub fn new(id: &str) -> Option<Self> {
        let package = ours().iter().find(|package| package.id == id)?;
        new(package, 0)
    }

    /// Whether it is what comes out of the box in what is chosen of it, such
    /// as the color of an LED.
    pub fn is_the_usual(self) -> bool {
        let mut choices = self.package().choices.iter();
        choices.all(|choice| {
            let usual = choice.of.first().map(|one| one.is.as_str());
            self.chosen(&choice.name) == usual
        })
    }

    /// What one of its settings is at, as people write it.
    pub fn written(self, name: &str) -> Option<String> {
        let mut settings = self.package().settings.iter().zip(self.settings());
        let (range, (_, at)) = settings.find(|(range, _)| range.name == name)?;
        let digits = usize::from(range.decimals);
        Some(match range.unit {
            Some(Unit::Ohm) => nominal(at, "Ω"),
            Some(Unit::Farad) => capacitance(at),
            Some(Unit::Share) => format!("{:.digits$}%", at * 100.0),
            Some(Unit::Celsius) => format!("{at:.digits$} °C"),
            Some(Unit::Centimeters) => format!("{at:.digits$} cm"),
            Some(Unit::Percent) => format!("{at:.digits$}%"),
            Some(Unit::Clicks) => format!("{at:+.0}"),
            Some(Unit::YesOrNo) | None => format!("{at:.digits$}"),
        })
    }

    /// The value it is picked with, such as its resistance.
    pub(crate) fn measured(self) -> Option<String> {
        let mut settings = self.package().settings.iter();
        let measured = settings.find(|range| range.is_measured())?;
        self.written(&measured.name)
    }

    /// A text of its package with what it is set to in the place of what is
    /// between braces.
    pub fn filled(self, text: &str) -> String {
        guide::filled(text, &self.settings(), |name, _| {
            self.written(name).unwrap_or_default()
        })
    }

    /// What it is called, of the names its package has for it.
    pub fn named(self, named: &Named) -> Both {
        let chosen = || {
            let choice = self.package().choices.first()?;
            named.names.get(self.chosen(&choice.name)?)
        };
        let name = named.name.as_ref().or_else(chosen);
        name.map_or_else(Both::default, |name| {
            name.each_ref().map(|name| self.filled(name))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_comes_out_of_the_box_and_an_led_in_each_color() {
        let all = Kind::all_new();
        let choices = ours().iter().flat_map(|package| &package.choices);
        let more: usize = choices.map(|choice| choice.of.len() - 1).sum();
        assert_eq!(all.len(), ours().len() + more);
        for package in ours() {
            let kind = Kind::new(&package.id).unwrap();
            assert_eq!(kind.package().id, package.id);
            assert!(kind.is_the_usual());
            for (range, (_, at)) in package.settings.iter().zip(kind.settings()) {
                assert!((at - range.new).abs() < 1e-12, "{kind:?}");
                assert_eq!(range.check(at), Ok(()), "{kind:?}");
            }
        }
        assert_eq!(Kind::new("lamp"), None);
    }

    #[test]
    fn a_name_has_the_value_in_it() {
        let name = |kind: Kind| kind.named(&kind.package().guide.name);
        assert_eq!(name(Kind::Resistor { ohms: 4_700.0 })[0], "Resistor 4.7 kΩ");
        assert_eq!(
            name(Kind::Capacitor { farads: 100e-9 })[1],
            "Capacitor cerâmico 100 nF"
        );
        let color = crate::LedColor::Blue;
        assert_eq!(name(Kind::Led { color }), ["Blue LED", "LED azul"]);
        assert!(!Kind::Led { color }.is_the_usual());
        let warm = Kind::Dht22 {
            celsius: -3.25,
            humidity: 70.0,
        };
        assert_eq!(warm.written("celsius").unwrap(), "-3.2 °C");
        assert_eq!(
            Kind::Encoder { position: 3 }.written("position").unwrap(),
            "+3"
        );
    }
}
