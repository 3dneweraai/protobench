//! A date with a time, as a number: whole seconds since the year 2000 began.
//!
//! It has no zone, as a clock on a shelf has none, and it never comes from the
//! clock of the computer: a run is the same every time.

use serde::{Deserialize, Deserializer, de::Error};

/// How a date goes in a file, for who wrote another thing.
pub const DATE: &str = "2027-01-01T08:30:00";

const DAY: i64 = 86_400;

/// How many days a month of a year has.
fn days(month: i64, year: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// How many days went by from the first of 2000 to the first of a year.
fn until(year: i64) -> i64 {
    let before = year - 1;
    // Since the first of the year 1, and 730 119 of them were before 2000.
    before * 365 + before / 4 - before / 100 + before / 400 - 730_119
}

/// Reads a date as a file has it, and no other way: `2027-01-01T08:30:00`.
/// `None` for what is not one, or is a day there is not.
pub fn read(text: &str) -> Option<f64> {
    let form = |byte: u8| if byte.is_ascii_digit() { b'0' } else { byte };
    if !text.bytes().map(form).eq(*b"0000-00-00T00:00:00") {
        return None;
    }
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let [year, month, day] = [number(0, 4)?, number(5, 7)?, number(8, 10)?];
    let [hour, minute, second] = [number(11, 13)?, number(14, 16)?, number(17, 19)?];
    let is_real = year > 0
        && (1..=12).contains(&month)
        && (1..=days(month, year)).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60;
    let passed = until(year) + (1..month).map(|month| days(month, year)).sum::<i64>() + day - 1;
    // Under ten digits.
    #[allow(clippy::cast_precision_loss)]
    is_real.then_some((passed * DAY + hour * 3_600 + minute * 60 + second) as f64)
}

/// Reads a date as a person types it: with a space in the middle too, and with
/// no seconds.
pub fn typed(text: &str) -> Option<f64> {
    let words: Vec<&str> = text
        .split([' ', 'T'])
        .filter(|one| !one.is_empty())
        .collect();
    let [date, time] = words[..] else {
        return None;
    };
    read(&format!("{date}T{time}")).or_else(|| read(&format!("{date}T{time}:00")))
}

/// Its parts: the year, the month, the day, the hour, the minute and the
/// second.
fn parts(at: f64) -> [i64; 6] {
    // No clock goes as far as would not fit.
    #[allow(clippy::cast_possible_truncation)]
    let at = at as i64;
    let (mut left, second) = (at.div_euclid(DAY), at.rem_euclid(DAY));
    let mut year = 2000 + left.div_euclid(366);
    while until(year + 1) <= left {
        year += 1;
    }
    while until(year) > left {
        year -= 1;
    }
    left -= until(year);
    let mut month = 1;
    while left >= days(month, year) {
        left -= days(month, year);
        month += 1;
    }
    [
        year,
        month,
        left + 1,
        second / 3_600,
        second / 60 % 60,
        second % 60,
    ]
}

/// A date as a file has it.
pub fn written(at: f64) -> String {
    let [year, month, day, hour, minute, second] = parts(at);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
}

/// A date as a person reads it: `2027-01-01 08:30:00`.
pub fn told(at: f64) -> String {
    written(at).replace('T', " ")
}

/// A number of a package, which may be written as the date it is.
#[derive(Deserialize)]
#[serde(untagged)]
enum Amount {
    Number(f64),
    Date(String),
}

impl Amount {
    fn number<E: Error>(self) -> Result<f64, E> {
        match self {
            Self::Number(number) => Ok(number),
            Self::Date(text) => read(&text)
                .ok_or_else(|| E::custom(format!("`{text}` is no number, and no date as {DATE}"))),
        }
    }
}

pub(crate) fn amount<'de, D: Deserializer<'de>>(from: D) -> Result<f64, D::Error> {
    Amount::deserialize(from)?.number()
}

pub(crate) fn maybe<'de, D: Deserializer<'de>>(from: D) -> Result<Option<f64>, D::Error> {
    let amount = Option::<Amount>::deserialize(from)?;
    amount.map(Amount::number).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::float_cmp)] // They are whole numbers.
    fn a_date_is_its_seconds_since_2000_and_back() {
        for (text, at) in [
            ("2000-01-01T00:00:00", 0.0),
            ("2000-02-29T00:00:00", 59.0 * 86_400.0),
            ("2001-01-01T00:00:01", 366.0 * 86_400.0 + 1.0),
            // As `date -u +%s` has it, less the 946684800 of 2000.
            ("2027-01-01T08:30:00", 852_107_400.0),
            ("2099-12-31T23:59:59", 3_155_759_999.0),
            ("1999-12-31T23:59:59", -1.0),
        ] {
            assert_eq!(read(text), Some(at), "{text}");
            assert_eq!(written(at), text);
        }
        // Every day of a hundred years, one after the other.
        let mut last = String::new();
        for day in 0..36_525 {
            let at = f64::from(day) * 86_400.0;
            let text = written(at);
            assert!(text > last, "{text} after {last}");
            assert_eq!(read(&text), Some(at));
            last = text;
        }
    }

    #[test]
    fn what_is_no_date_is_refused() {
        for text in [
            "",
            "2027-01-01",
            "2027-01-01 08:30:00",
            "2027-1-1T08:30:00",
            "2027-02-29T08:30:00",
            "2027-13-01T08:30:00",
            "2027-00-01T08:30:00",
            "2027-01-00T08:30:00",
            "2027-01-01T24:00:00",
            "2027-01-01T08:60:00",
            "2027-01-01T08:30:60",
            "2027-01-01T08:30:00Z",
            "+027-01-01T08:30:00",
            "á027-01-01T08:30:0",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
        // A person is understood with less.
        let wanted = read(DATE);
        for text in [DATE, " 2027-01-01  08:30 ", "2027-01-01 08:30:00"] {
            assert_eq!(typed(text), wanted, "{text}");
        }
        assert_eq!(typed("08:30"), None);
    }
}
