//! What a part is called, and what it is set to in words.

use protobench_library::{Named, Package, Range, Unit, date, guide, ours};

use crate::{Kind, amount::capacitance, nominal, shopping::Both};

impl Kind {
    /// Every part there is, as it comes out of the box, in the order they are
    /// listed in. One that is chosen, such as an LED by its color, is there
    /// once for each thing it can be.
    pub fn all_new() -> Vec<Self> {
        ours().iter().flat_map(Self::each_of).collect()
    }

    /// A part as it comes out of the box, once for each of what it is chosen
    /// by, such as the colors of an LED.
    pub(crate) fn each_of(package: &'static Package) -> impl Iterator<Item = Self> {
        let one = Self::of(package);
        let choice = package.choices.first();
        let each = choice.into_iter().flat_map(move |choice| {
            let all = choice.of.iter();
            all.map(move |is| one.with_chosen(&choice.name, &is.is))
        });
        each.chain(choice.is_none().then_some(one))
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
            Some(Unit::Henry) => nominal(at, "H"),
            Some(Unit::Share) => format!("{:.digits$}%", at * 100.0),
            Some(Unit::Volt) => nominal(at, "V"),
            Some(Unit::Ampere) => nominal(at, "A"),
            Some(Unit::Celsius) => format!("{at:.digits$} °C"),
            Some(Unit::Centimeters) => format!("{at:.digits$} cm"),
            Some(Unit::Percent) => format!("{at:.digits$}%"),
            Some(Unit::Clicks) => format!("{at:+.0}"),
            Some(Unit::Date) => date::told(at),
            Some(Unit::YesOrNo) | None => format!("{at:.digits$}"),
        })
    }

    /// The value it is picked with, such as its resistance.
    pub(crate) fn measured(self) -> Option<String> {
        let mut settings = self.package().settings.iter();
        // The amperes of a fuse are what it is asked for by, and those of a
        // driver are how its screw is turned.
        let names = self.package().shopping.name.as_ref();
        let is_asked = |range: &Range| {
            let value = format!("{{{}}}", range.name);
            names.is_some_and(|[name, _]| name.contains(&value))
        };
        let measured = settings.find(|range| {
            range.is_measured() || range.unit == Some(Unit::Ampere) && is_asked(range)
        })?;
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
        assert_eq!(
            name(Kind::ours("resistor").with("ohms", 4_700.0))[0],
            "Resistor 4.7 kΩ"
        );
        assert_eq!(
            name(Kind::ours("capacitor").with("farads", 100e-9))[1],
            "Capacitor cerâmico 100 nF"
        );
        let color = crate::LedColor::Blue;
        assert_eq!(
            name(Kind::ours("led").with_chosen("color", color.word())),
            ["Blue LED", "LED azul"]
        );
        assert!(
            !Kind::ours("led")
                .with_chosen("color", color.word())
                .is_the_usual()
        );
        let warm = Kind::ours("dht22")
            .with("celsius", -3.25)
            .with("humidity", 70.0);
        assert_eq!(warm.written("celsius").unwrap(), "-3.2 °C");
        assert_eq!(
            Kind::ours("encoder")
                .with("position", 3.0)
                .written("position")
                .unwrap(),
            "+3"
        );
    }
}
