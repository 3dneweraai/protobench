//! A number that is worked out from the settings of a part.

use serde::{Deserialize, Deserializer, de::Error};

/// A setting of a part and what it is at. One that is on or off is 1 or 0.
pub type Setting = (&'static str, f64);

/// A number, or how it comes from the settings, such as
/// `1e5 * pow(10, -2 * light)`.
///
/// It is worked out in the order it is written and by the same functions on
/// every computer, so that it gives the same number to the last bit. There is
/// nothing in it that goes around: it always ends.
#[derive(Debug, Clone, PartialEq)]
pub struct Formula(Term);

impl Default for Formula {
    fn default() -> Self {
        Self(Term::Number(0.0))
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Term {
    Number(f64),
    Setting(String),
    Minus(Box<Self>),
    Two(Joins, Box<(Self, Self)>),
    Call(Function, Vec<Self>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Joins {
    Plus,
    Minus,
    Times,
    Over,
    Below,
    Above,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Function {
    Sqrt,
    Log10,
    Exp,
    Pow,
    Min,
    Max,
}

/// The longest one, in bytes, and how deep its parentheses go.
const LONGEST: usize = 200;
const DEEPEST: usize = 16;

impl Formula {
    /// Reads one.
    ///
    /// # Errors
    ///
    /// Returns what in it is not understood.
    pub fn read(text: &str) -> Result<Self, String> {
        let wrong = |what: &str| format!("the formula `{text}`: {what}");
        if text.len() > LONGEST {
            return Err(format!("a formula is up to {LONGEST} letters long"));
        }
        let mut reader = Reader {
            left: text,
            deep: 0,
        };
        let term = reader.compared().map_err(|what| wrong(&what))?;
        if !reader.rest().is_empty() {
            return Err(wrong(&format!("`{}` is not understood", reader.left)));
        }
        Ok(Self(term))
    }

    /// What it comes to with these settings. One that is not among them makes
    /// it no number at all.
    pub fn with(&self, settings: &[Setting]) -> f64 {
        self.0.with(settings)
    }

    /// Whether it comes to something other than 0.
    pub fn holds(&self, settings: &[Setting]) -> bool {
        let number = self.with(settings);
        number != 0.0 && !number.is_nan()
    }
}

impl Formula {
    /// The settings it is worked out from.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        let mut names = Vec::new();
        self.0.names(&mut names);
        names.into_iter()
    }
}

impl Term {
    fn names<'a>(&'a self, all: &mut Vec<&'a str>) {
        match self {
            Self::Number(_) => {}
            Self::Setting(name) => all.push(name),
            Self::Minus(term) => term.names(all),
            Self::Two(_, both) => {
                both.0.names(all);
                both.1.names(all);
            }
            Self::Call(_, given) => given.iter().for_each(|term| term.names(all)),
        }
    }

    fn with(&self, settings: &[Setting]) -> f64 {
        match self {
            Self::Number(number) => *number,
            Self::Setting(name) => settings
                .iter()
                .find(|(known, _)| known == name)
                .map_or(f64::NAN, |(_, at)| *at),
            Self::Minus(term) => -term.with(settings),
            Self::Two(joins, both) => {
                let (one, other) = (both.0.with(settings), both.1.with(settings));
                match joins {
                    Joins::Plus => one + other,
                    Joins::Minus => one - other,
                    Joins::Times => one * other,
                    Joins::Over => one / other,
                    Joins::Below => f64::from(u8::from(one < other)),
                    Joins::Above => f64::from(u8::from(one > other)),
                }
            }
            Self::Call(function, given) => {
                let of = |n: usize| given.get(n).map_or(f64::NAN, |term| term.with(settings));
                match function {
                    Function::Sqrt => libm::sqrt(of(0)),
                    Function::Log10 => libm::log10(of(0)),
                    Function::Exp => libm::exp(of(0)),
                    Function::Pow => libm::pow(of(0), of(1)),
                    Function::Min => libm::fmin(of(0), of(1)),
                    Function::Max => libm::fmax(of(0), of(1)),
                }
            }
        }
    }
}

struct Reader<'a> {
    left: &'a str,
    deep: usize,
}

impl Reader<'_> {
    fn rest(&mut self) -> &str {
        self.left = self.left.trim_start();
        self.left
    }

    fn takes(&mut self, sign: char) -> bool {
        self.rest();
        let after = self.left.strip_prefix(sign);
        self.left = after.unwrap_or(self.left);
        after.is_some()
    }

    fn one_of(&mut self, signs: &[(char, Joins)]) -> Option<Joins> {
        signs
            .iter()
            .find(|(sign, _)| self.takes(*sign))
            .map(|(_, joins)| *joins)
    }

    fn compared(&mut self) -> Result<Term, String> {
        let one = self.added()?;
        match self.one_of(&[('<', Joins::Below), ('>', Joins::Above)]) {
            Some(joins) => Ok(Term::Two(joins, Box::new((one, self.added()?)))),
            None => Ok(one),
        }
    }

    fn added(&mut self) -> Result<Term, String> {
        let mut all = self.multiplied()?;
        while let Some(joins) = self.one_of(&[('+', Joins::Plus), ('-', Joins::Minus)]) {
            all = Term::Two(joins, Box::new((all, self.multiplied()?)));
        }
        Ok(all)
    }

    fn multiplied(&mut self) -> Result<Term, String> {
        let mut all = self.single()?;
        while let Some(joins) = self.one_of(&[('*', Joins::Times), ('/', Joins::Over)]) {
            all = Term::Two(joins, Box::new((all, self.single()?)));
        }
        Ok(all)
    }

    fn single(&mut self) -> Result<Term, String> {
        self.deep += 1;
        if self.deep > DEEPEST {
            return Err("it goes too deep".into());
        }
        let term = self.shallow();
        self.deep -= 1;
        term
    }

    fn shallow(&mut self) -> Result<Term, String> {
        if self.takes('-') {
            return Ok(Term::Minus(Box::new(self.single()?)));
        }
        if self.takes('(') {
            let term = self.compared()?;
            return self.closes().map(|()| term);
        }
        let left = self.rest();
        if left.starts_with(|c: char| c.is_ascii_digit()) {
            return self.number();
        }
        let is_name = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        let end = left.find(|c| !is_name(c)).unwrap_or(left.len());
        let name = left[..end].to_owned();
        if name.is_empty() {
            return Err("a number or the name of a setting is missing".into());
        }
        self.left = &self.left[end..];
        if !self.takes('(') {
            return Ok(Term::Setting(name));
        }
        let (function, takes) = match name.as_str() {
            "sqrt" => (Function::Sqrt, 1),
            "log10" => (Function::Log10, 1),
            "exp" => (Function::Exp, 1),
            "pow" => (Function::Pow, 2),
            "min" => (Function::Min, 2),
            "max" => (Function::Max, 2),
            _ => return Err(format!("there is no function `{name}`")),
        };
        let mut given = vec![self.compared()?];
        while self.takes(',') {
            given.push(self.compared()?);
        }
        if given.len() != takes {
            return Err(format!("`{name}` takes {takes}, not {}", given.len()));
        }
        self.closes()?;
        Ok(Term::Call(function, given))
    }

    fn closes(&mut self) -> Result<(), String> {
        if self.takes(')') {
            Ok(())
        } else {
            Err("a `)` is missing".into())
        }
    }

    fn number(&mut self) -> Result<Term, String> {
        let bytes = self.left.as_bytes();
        let digit = |n: usize| bytes.get(n).is_some_and(u8::is_ascii_digit);
        let mut end = 0;
        while digit(end) || bytes.get(end) == Some(&b'.') {
            end += 1;
        }
        // Its power of ten, such as in `1e-3`.
        if bytes.get(end) == Some(&b'e') {
            let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
            if digit(end + 1 + sign) {
                end += 1 + sign;
                while digit(end) {
                    end += 1;
                }
            }
        }
        let (number, left) = self.left.split_at(end);
        let read = number.parse::<f64>().ok().filter(|read| read.is_finite());
        self.left = left;
        read.map(Term::Number)
            .ok_or_else(|| format!("`{number}` is no number"))
    }
}

impl From<f64> for Formula {
    fn from(number: f64) -> Self {
        Self(Term::Number(number))
    }
}

impl<'de> Deserialize<'de> for Formula {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Yes(bool),
            Number(f64),
            Text(String),
        }
        match Written::deserialize(from)? {
            Written::Yes(yes) => Ok(Self(Term::Number(f64::from(u8::from(yes))))),
            Written::Number(number) => Ok(Self(Term::Number(number))),
            Written::Text(text) => Self::read(&text).map_err(D::Error::custom),
        }
    }
}

#[cfg(test)]
// To the last bit is what is asked of it.
#[allow(clippy::float_cmp)]
mod tests {
    use super::*;

    fn at(text: &str, settings: &[Setting]) -> f64 {
        Formula::read(text).unwrap().with(settings)
    }

    #[test]
    fn it_is_worked_out_in_the_order_it_is_written() {
        assert_eq!(at("1 + 2 * 3 - 4 / 2", &[]), 5.0);
        assert_eq!(at("10 - 3 - 2", &[]), 5.0);
        assert_eq!(at("-(1 + 2) * -2", &[]), 6.0);
        assert_eq!(at("max(1, min(5, 3)) + sqrt(16)", &[]), 7.0);
        assert_eq!(at("1e-3 + 2.5e0", &[]), 2.501);
        assert_eq!(at("ohms < 200", &[("ohms", 100.0)]), 1.0);
        assert_eq!(at("ohms < 200", &[("ohms", 200.0)]), 0.0);
    }

    #[test]
    fn it_gives_what_the_same_sum_in_rust_does_to_the_last_bit() {
        for n in 0..=100 {
            let light = f64::from(n) / 100.0;
            let given = at("1e5 * pow(10, -2 * light)", &[("light", light)]);
            assert_eq!(given, 1e5 * libm::pow(10.0, -2.0 * light));
            let celsius = f64::from(n) - 30.0;
            let given = at(
                "1e4 * exp(3950 * (1 / (celsius + 273.15) - 1 / 298.15))",
                &[("celsius", celsius)],
            );
            let sum = 1e4 * libm::exp(3950.0 * (1.0 / (celsius + 273.15) - 1.0 / 298.15));
            assert_eq!(given, sum);
        }
    }

    #[test]
    fn a_setting_it_does_not_have_makes_it_no_number() {
        let formula = Formula::read("turn * 2").unwrap();
        assert!(formula.with(&[("ohms", 1.0)]).is_nan());
        assert!(!formula.holds(&[]));
    }

    #[test]
    fn what_is_not_understood_is_told() {
        for text in [
            "",
            "1 +",
            "(1",
            "1 2",
            "system(1)",
            "pow(2)",
            "1.2.3",
            "a = 1",
            "1e999",
            "é",
        ] {
            assert!(Formula::read(text).is_err(), "{text}");
        }
        assert!(Formula::read(&"(".repeat(100)).is_err());
        assert!(Formula::read(&"-".repeat(100)).is_err());
        assert!(Formula::read(&"1+".repeat(150)).is_err());
    }
}
