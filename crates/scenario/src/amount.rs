//! Times and amounts as a person writes them: `500 ms`, `about 2 Hz`,
//! `below 20 mA`.

use protobench_project::{Pick, fill, nominal, quantity};

/// The longest a step takes, in milliseconds: an hour.
const LONGEST: f64 = 3_600_000.0;

/// What an amount is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unit {
    Amperes,
    Volts,
    Hertz,
    Percent,
    Degrees,
    Dots,
}

impl Unit {
    /// How many of it what is written after a number stands for.
    fn scale(self, written: &str) -> Option<f64> {
        let scale = match (self, written) {
            (Self::Amperes, "A")
            | (Self::Volts, "V" | "")
            | (Self::Hertz, "Hz" | "hz" | "")
            | (Self::Percent, "%" | "")
            | (Self::Degrees, "°" | "deg" | "degrees" | "")
            | (Self::Dots, "dots" | "") => 1.0,
            (Self::Amperes, "mA") | (Self::Volts, "mV") => 1e-3,
            // The two letters that are both a mu, and the one on a keyboard.
            (Self::Amperes, "\u{b5}A" | "\u{3bc}A" | "uA") => 1e-6,
            (Self::Hertz, "kHz") => 1e3,
            _ => return None,
        };
        Some(scale)
    }

    /// One, as an example of how it is written.
    fn example(self) -> &'static str {
        match self {
            Self::Amperes => "20 mA",
            Self::Volts => "2.5 V",
            Self::Hertz => "2 Hz",
            Self::Percent => "50%",
            Self::Degrees => "90°",
            Self::Dots => "100",
        }
    }

    /// How far from what is written is still that, when nothing is said of it.
    fn slack(self, value: f64) -> f64 {
        match self {
            // None at all is what a meter shows of a millionth.
            Self::Amperes => (value.abs() * 0.1).max(1e-6),
            Self::Hertz | Self::Dots => value.abs() * 0.1,
            Self::Volts => (value.abs() * 0.05).max(0.1),
            Self::Percent => 5.0,
            Self::Degrees => 3.0,
        }
    }

    /// An amount that was measured, in words.
    pub(crate) fn tell(self, value: f64) -> String {
        match self {
            Self::Amperes => quantity(value, "A"),
            Self::Volts => quantity(value, "V"),
            // Nobody says a light blinks at 500 mHz.
            Self::Hertz if value.abs() < 1.0 => format!("{value:.2} Hz"),
            Self::Hertz => quantity(value, "Hz"),
            Self::Percent => format!("{value:.1}%"),
            Self::Degrees => format!("{value:.1}°"),
            Self::Dots => format!("{value:.0}"),
        }
    }

    /// An amount that was asked for, with no zeros that say nothing.
    fn name(self, value: f64) -> String {
        match self {
            Self::Amperes => nominal(value, "A"),
            Self::Volts => nominal(value, "V"),
            Self::Hertz if value.abs() < 1.0 => format!("{value} Hz"),
            Self::Hertz => nominal(value, "Hz"),
            Self::Percent => format!("{value}%"),
            Self::Degrees => format!("{value}°"),
            Self::Dots => format!("{value:.0}"),
        }
    }
}

/// How much something must be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Near {
    /// This, give or take that.
    About(f64, f64),
    Above(f64),
    AtLeast(f64),
    Below(f64),
    AtMost(f64),
    Between(f64, f64),
}

impl Near {
    pub(crate) fn holds(self, value: f64) -> bool {
        match self {
            // A hair more, for what no number of a computer is exactly.
            Self::About(goal, slack) => (value - goal).abs() <= slack + 1e-12,
            Self::Above(least) => value > least,
            Self::AtLeast(least) => value >= least,
            Self::Below(most) => value < most,
            Self::AtMost(most) => value <= most,
            Self::Between(least, most) => (least..=most).contains(&value),
        }
    }

    pub(crate) fn words(self, unit: Unit, pick: Pick) -> String {
        let name = |value| unit.name(value);
        match self {
            Self::About(goal, slack) => {
                let (low, high) = (unit.tell(goal - slack), unit.tell(goal + slack));
                let text = pick("{goal} ({low} to {high})", "{goal} (de {low} a {high})");
                fill(
                    text,
                    &[("goal", &name(goal)), ("low", &low), ("high", &high)],
                )
            }
            Self::Above(least) => fill(
                pick("above {least}", "acima de {least}"),
                &[("least", &name(least))],
            ),
            Self::AtLeast(least) => fill(
                pick("at least {least}", "pelo menos {least}"),
                &[("least", &name(least))],
            ),
            Self::Below(most) => fill(
                pick("below {most}", "abaixo de {most}"),
                &[("most", &name(most))],
            ),
            Self::AtMost(most) => fill(
                pick("at most {most}", "no máximo {most}"),
                &[("most", &name(most))],
            ),
            Self::Between(least, most) => fill(
                pick("between {least} and {most}", "entre {least} e {most}"),
                &[("least", &name(least)), ("most", &name(most))],
            ),
        }
    }
}

/// A number, and what is written after it.
fn split(text: &str) -> (&str, &str) {
    let is_number = |letter: char| letter.is_ascii_digit() || matches!(letter, '.' | '-' | '+');
    let text = text.trim();
    let end = text.find(|letter| !is_number(letter));
    let (number, rest) = text.split_at(end.unwrap_or(text.len()));
    (number, rest.trim())
}

/// The number of a text and what is after it, or what is wrong with it.
fn number(text: &str, pick: Pick) -> Result<(f64, &str), String> {
    let (number, rest) = split(text);
    if rest.starts_with(',') {
        let said = pick(
            "`{text}`: decimals come after a point, as in 2.5",
            "`{text}`: os decimais vêm depois de um ponto, como em 2.5",
        );
        return Err(fill(said, &[("text", text.trim())]));
    }
    let value = number.parse().ok().filter(|value: &f64| value.is_finite());
    let value = value.ok_or_else(|| {
        let said = pick("`{text}` is not a number", "`{text}` não é um número");
        fill(said, &[("text", text.trim())])
    })?;
    Ok((value, rest))
}

fn amount(text: &str, unit: Unit, pick: Pick) -> Result<f64, String> {
    let (value, rest) = number(text, pick)?;
    let scale = unit.scale(rest).ok_or_else(|| {
        let said = pick(
            "`{text}` is written with its unit, as in {example}",
            "`{text}` se escreve com a unidade, como em {example}",
        );
        fill(said, &[("text", text.trim()), ("example", unit.example())])
    })?;
    Ok(value * scale)
}

/// Two amounts, of which the first may leave its unit to the second.
fn both(first: &str, second: &str, unit: Unit, pick: Pick) -> Result<(f64, f64), String> {
    let (_, own) = split(first);
    let (_, shared) = split(second);
    let first = if own.is_empty() {
        format!("{} {shared}", first.trim())
    } else {
        first.to_owned()
    };
    Ok((amount(&first, unit, pick)?, amount(second, unit, pick)?))
}

/// Reads how much something must be.
pub(crate) fn near(text: &str, unit: Unit, pick: Pick) -> Result<Near, String> {
    let text = text.trim();
    let after = |words: &[&str]| words.iter().find_map(|word| text.strip_prefix(word));
    if let Some(least) = after(&["at least ", ">="]) {
        return amount(least, unit, pick).map(Near::AtLeast);
    }
    if let Some(most) = after(&["at most ", "<="]) {
        return amount(most, unit, pick).map(Near::AtMost);
    }
    if let Some(least) = after(&["above ", "over ", "more than ", ">"]) {
        return amount(least, unit, pick).map(Near::Above);
    }
    if let Some(most) = after(&["below ", "under ", "less than ", "<"]) {
        return amount(most, unit, pick).map(Near::Below);
    }
    let range = after(&["between "]).and_then(|text| text.split_once(" and "));
    if let Some((least, most)) = range.or_else(|| text.split_once(" to ")) {
        let (least, most) = both(least, most, unit, pick)?;
        return Ok(Near::Between(least.min(most), least.max(most)));
    }
    let text = after(&["about ", "at "]).unwrap_or(text);
    let slack = ["±", "+/-", "+-"]
        .iter()
        .find_map(|sign| text.split_once(sign));
    let Some((goal, slack)) = slack else {
        let goal = amount(text, unit, pick)?;
        return Ok(Near::About(goal, unit.slack(goal)));
    };
    if let Some(share) = slack.trim().strip_suffix('%')
        && unit != Unit::Percent
    {
        let goal = amount(goal, unit, pick)?;
        let (share, _) = number(share, pick)?;
        return Ok(Near::About(goal, (goal * share / 100.0).abs()));
    }
    // `20 ± 2 mA` and `20 mA ± 2`.
    let (_, own) = split(goal);
    let (_, shared) = split(slack);
    let slack = if shared.is_empty() {
        format!("{} {own}", slack.trim())
    } else {
        slack.to_owned()
    };
    let (goal, slack) = both(goal, &slack, unit, pick)?;
    Ok(Near::About(goal, slack.abs()))
}

/// Reads a while, in milliseconds.
pub(crate) fn while_of(text: &str, pick: Pick) -> Result<u64, String> {
    let (value, unit) = number(text, pick)?;
    let scale = match unit {
        "ms" => 1.0,
        "s" | "second" | "seconds" => 1e3,
        "min" | "minute" | "minutes" => 60e3,
        _ => {
            let said = pick(
                "`{text}` is a time with its unit, as in 500 ms or 2 s",
                "`{text}` é um tempo com a unidade, como em 500 ms ou 2 s",
            );
            return Err(fill(said, &[("text", text.trim())]));
        }
    };
    let ms = value * scale;
    if !(1.0 - 1e-6..=LONGEST).contains(&ms) || (ms - ms.round()).abs() > 1e-6 {
        let said = pick(
            "`{text}`: a scenario goes a millisecond at a time, and a step takes from 1 ms to an \
             hour",
            "`{text}`: um cenário anda de milissegundo em milissegundo, e um passo leva de 1 ms a \
             uma hora",
        );
        return Err(fill(said, &[("text", text.trim())]));
    }
    // Within the hour, above.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let ms = ms.round() as u64;
    Ok(ms)
}

/// Reads a share of a whole, as `80%` or as `0.8`.
pub(crate) fn share(text: &str, pick: Pick) -> Result<f64, String> {
    let (value, unit) = number(text, pick)?;
    match unit {
        "%" => Ok(value / 100.0),
        "" => Ok(value),
        _ => {
            let said = pick(
                "`{text}` is a share, as 80% or 0.8",
                "`{text}` é uma parte do todo, como 80% ou 0.8",
            );
            Err(fill(said, &[("text", text.trim())]))
        }
    }
}

/// Reads a number that may have one of these units after it.
pub(crate) fn plain(text: &str, units: &[&str], pick: Pick) -> Result<f64, String> {
    let (value, unit) = number(text, pick)?;
    if unit.is_empty() || units.contains(&unit) {
        return Ok(value);
    }
    let said = pick("`{text}` is not a number", "`{text}` não é um número");
    Err(fill(said, &[("text", text.trim())]))
}

/// Milliseconds as a person writes them.
pub(crate) fn lasting(ms: u64) -> String {
    if ms >= 1_000 && ms.is_multiple_of(100) {
        #[allow(clippy::cast_precision_loss)]
        let seconds = ms as f64 / 1e3;
        return format!("{seconds} s");
    }
    format!("{ms} ms")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLISH: Pick = |english, _| english;

    #[test]
    fn an_amount_is_read_as_people_write_it() {
        for (text, unit, holds, fails) in [
            ("2 Hz", Unit::Hertz, 2.1, 2.3),
            ("about 2 Hz", Unit::Hertz, 1.85, 1.7),
            ("above 3 V", Unit::Volts, 3.1, 3.0),
            ("> 3", Unit::Volts, 3.1, 2.9),
            ("at least 100%", Unit::Percent, 100.0, 99.0),
            ("at most 0", Unit::Dots, 0.0, 1.0),
            ("below 20 mA", Unit::Amperes, 0.019, 0.021),
            ("20mA ± 1", Unit::Amperes, 0.0205, 0.022),
            ("20 ± 1 mA", Unit::Amperes, 0.0205, 0.022),
            ("20 mA +- 50%", Unit::Amperes, 0.029, 0.031),
            ("between 80 and 100", Unit::Degrees, 80.0, 79.9),
            ("2 to 3 V", Unit::Volts, 2.5, 3.1),
            ("10 to 20 mA", Unit::Amperes, 0.015, 0.021),
            ("90°", Unit::Degrees, 92.0, 94.0),
            ("50%", Unit::Percent, 53.0, 56.0),
            ("50 ± 1%", Unit::Percent, 50.5, 52.0),
            ("-1 V", Unit::Volts, -1.05, 1.0),
        ] {
            let near = near(text, unit, ENGLISH).unwrap();
            assert!(near.holds(holds), "{text}: {near:?}");
            assert!(!near.holds(fails), "{text}: {near:?}");
        }
    }

    #[test]
    fn what_is_no_amount_is_told_with_how_one_is_written() {
        let refused = |text, unit| near(text, unit, ENGLISH).unwrap_err();
        // Twenty amperes is never what was meant.
        assert!(refused("below 20", Unit::Amperes).contains("as in 20 mA"));
        assert!(refused("2,5 V", Unit::Volts).contains("2.5"));
        assert!(refused("fast", Unit::Hertz).contains("not a number"));
        assert!(refused("2 s", Unit::Hertz).contains("2 Hz"));
        assert!(refused("", Unit::Volts).contains("not a number"));
    }

    #[test]
    fn what_is_expected_is_told_with_how_far_it_may_be() {
        let told = |text, unit| near(text, unit, ENGLISH).unwrap().words(unit, ENGLISH);
        assert_eq!(told("2 Hz", Unit::Hertz), "2 Hz (1.80 Hz to 2.20 Hz)");
        assert_eq!(told("0.5 Hz", Unit::Hertz), "0.5 Hz (0.45 Hz to 0.55 Hz)");
        assert_eq!(told("below 20 mA", Unit::Amperes), "below 20 mA");
        assert_eq!(told("at least 3 V", Unit::Volts), "at least 3 V");
        assert_eq!(told("2 to 3 V", Unit::Volts), "between 2 V and 3 V");
        assert_eq!(told("90", Unit::Degrees), "90° (87.0° to 93.0°)");
    }

    #[test]
    fn a_while_has_its_unit_and_is_whole() {
        let read = |text| while_of(text, ENGLISH);
        assert_eq!(read("500 ms"), Ok(500));
        assert_eq!(read("1.25s"), Ok(1_250));
        assert_eq!(read("2 min"), Ok(120_000));
        for wrong in ["500", "0 ms", "0.5 ms", "2 h", "-1 s", "2 hours", "90 min"] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
        assert_eq!(lasting(1_500), "1.5 s");
        assert_eq!(lasting(1_250), "1250 ms");
        assert_eq!(read(&lasting(1_250)), Ok(1_250));
    }

    #[test]
    fn a_share_is_a_percentage_or_a_fraction() {
        assert_eq!(share("80%", ENGLISH), Ok(0.8));
        assert_eq!(share("0.8", ENGLISH), Ok(0.8));
        assert!(share("8 V", ENGLISH).is_err());
        assert_eq!(plain("30 °C", &["°C"], ENGLISH), Ok(30.0));
        assert!(plain("30 F", &["°C"], ENGLISH).is_err());
    }
}
