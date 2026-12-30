//! Moments, told as the clock on the wall of the person tells them.

use web_time::{SystemTime, UNIX_EPOCH};

use crate::text::{Language, language, tr};

const DAYS: [[&str; 2]; 7] = [
    ["Monday", "Segunda-feira"],
    ["Tuesday", "Terça-feira"],
    ["Wednesday", "Quarta-feira"],
    ["Thursday", "Quinta-feira"],
    ["Friday", "Sexta-feira"],
    ["Saturday", "Sábado"],
    ["Sunday", "Domingo"],
];
const MONTHS: [[&str; 2]; 12] = [
    ["January", "janeiro"],
    ["February", "fevereiro"],
    ["March", "março"],
    ["April", "abril"],
    ["May", "maio"],
    ["June", "junho"],
    ["July", "julho"],
    ["August", "agosto"],
    ["September", "setembro"],
    ["October", "outubro"],
    ["November", "novembro"],
    ["December", "dezembro"],
];

/// A moment, where somebody is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Moment {
    year: i64,
    /// Both from zero, and `week` from Monday.
    month: i64,
    week: i64,
    day: i64,
    hour: i64,
    minute: i64,
    /// Days since the first of January of 1970.
    count: i64,
}

/// What time it is, in seconds since 1970.
pub(crate) fn clock() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

/// That moment where the person is, `clock` in seconds since 1970.
pub(crate) fn here(clock: u64) -> Moment {
    let clock = i64::try_from(clock).unwrap_or(0);
    at(ahead(clock), clock)
}

/// How many seconds the clock of the person is ahead of the one of Greenwich
/// at that moment, which depends on the time of the year.
#[cfg(not(target_arch = "wasm32"))]
fn ahead(clock: i64) -> i64 {
    use std::sync::LazyLock;

    use jiff::{Timestamp, tz::TimeZone};

    static ZONE: LazyLock<TimeZone> = LazyLock::new(TimeZone::system);
    Timestamp::from_second(clock).map_or(0, |at| i64::from(ZONE.to_offset(at).seconds()))
}

/// The same, as the browser knows it.
#[cfg(target_arch = "wasm32")]
fn ahead(clock: i64) -> i64 {
    // A date holds far more seconds than a clock will ever count.
    #[allow(clippy::cast_precision_loss)]
    let at = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(clock as f64 * 1e3));
    // In minutes, and how much it is behind. It is no number for a date that
    // is not one, which is 0 here.
    #[allow(clippy::cast_possible_truncation)]
    let behind = at.get_timezone_offset() as i64;
    -behind * 60
}

/// That moment on a clock that many seconds ahead of the one of Greenwich.
fn at(ahead: i64, clock: i64) -> Moment {
    let clock = clock.saturating_add(ahead);
    let (count, second) = (clock.div_euclid(86_400), clock.rem_euclid(86_400));
    let (year, month, day) = date(count);
    Moment {
        year,
        month,
        // The first of January of 1970 was a Thursday.
        week: count.saturating_add(3).rem_euclid(7),
        day,
        hour: second / 3_600,
        minute: second / 60 % 60,
        count,
    }
}

/// The year, the month from zero and the day of the month, that many days
/// after the first of January of 1970.
fn date(count: i64) -> (i64, i64, i64) {
    // Counted from a first of March, a leap day is the last of its year, and
    // the months of 31 and 30 days take turns in the same way each time.
    // 400 years have always as many days.
    let count = count.saturating_add(719_468);
    let (ages, day) = (count.div_euclid(146_097), count.rem_euclid(146_097));
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let is_next = month >= 10;
    let month = if is_next { month - 10 } else { month + 2 };
    (ages * 400 + year + i64::from(is_next), month, day)
}

/// One of a few words, in the language of the window.
fn pick(words: &[[&'static str; 2]], n: i64) -> &'static str {
    let word = usize::try_from(n).ok().and_then(|n| words.get(n));
    word.map_or("", |[en, pt]| tr(en, pt))
}

impl Moment {
    /// The hour, such as `14:32`.
    pub(crate) fn time(self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// The day, such as `2026-12-30`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn day_in_figures(self) -> String {
        format!("{}-{:02}-{:02}", self.year, self.month + 1, self.day)
    }

    /// Whether the two are on one day.
    pub(crate) fn is_same_day(self, other: Self) -> bool {
        self.count == other.count
    }

    /// The day of the month, with the year when it is not this one.
    fn date(self, now: Self) -> String {
        let month = pick(&MONTHS, self.month);
        let day = match language() {
            Language::English => format!("{} {month}", self.day),
            Language::Portuguese => format!("{} de {month}", self.day),
        };
        if self.year == now.year {
            return day;
        }
        match language() {
            Language::English => format!("{day} {}", self.year),
            Language::Portuguese => format!("{day} de {}", self.year),
        }
    }

    /// The day, to stand over what happened on it.
    pub(crate) fn day(self, now: Self) -> String {
        match now.count - self.count {
            0 => tr("Today", "Hoje").to_owned(),
            1 => tr("Yesterday", "Ontem").to_owned(),
            _ => format!("{}, {}", pick(&DAYS, self.week), self.date(now)),
        }
    }

    /// The version of that moment, in words that go on from `the version of`.
    pub(crate) fn told(self, now: Self) -> String {
        let time = self.time();
        if self.is_same_day(now) {
            return match language() {
                Language::English => time,
                Language::Portuguese => format!("das {time}"),
            };
        }
        match language() {
            Language::English => format!("{}, {time}", self.date(now)),
            Language::Portuguese => format!("de {}, {time}", self.date(now)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-30, 17:32 in Greenwich.
    const NOW: i64 = 1_798_651_920;

    fn brasilia(clock: i64) -> Moment {
        at(-3 * 3_600, clock)
    }

    #[test]
    fn a_moment_is_told_by_the_clock_of_the_person() {
        let now = brasilia(NOW);
        assert_eq!(now.time(), "14:32");
        assert_eq!(at(0, NOW).time(), "17:32");
        assert_eq!(now.day(now), tr("Today", "Hoje"));
        // Late in the evening it is tomorrow in Greenwich, and not here.
        let late = brasilia(NOW + 9 * 3_600);
        assert_eq!(late.time(), "23:32");
        assert!(late.is_same_day(now));
        let after = brasilia(NOW + 10 * 3_600);
        assert!(!after.is_same_day(now));
        assert_eq!(now.day(after), tr("Yesterday", "Ontem"));
    }

    #[test]
    fn the_calendar_has_its_leap_years() {
        for (count, day) in [
            (0, (1970, 0, 1)),
            (-1, (1969, 11, 31)),
            (58, (1970, 1, 28)),
            (59, (1970, 2, 1)),
            // 2000 has a 29th of February, and 2100 has none.
            (11_016, (2000, 1, 29)),
            (11_017, (2000, 2, 1)),
            (47_540, (2100, 1, 28)),
            (47_541, (2100, 2, 1)),
        ] {
            assert_eq!(date(count), day, "{count}");
        }
        // Each day is the one after the one before, for four hundred years.
        let mut last = date(0);
        for count in 1..146_097 {
            let next = date(count);
            let (year, month, day) = last;
            let is_next = next == (year, month, day + 1)
                || next == (year, month + 1, 1) && day >= 28
                || next == (year + 1, 0, 1) && (month, day) == (11, 31);
            assert!(is_next, "{next:?} after {last:?}");
            last = next;
        }
        // Whatever a file says a moment was, it is one.
        for clock in [u64::MAX, u64::MAX >> 1, 1 << 53] {
            let _ = here(clock);
        }
        // And nobody is more than a day from Greenwich.
        assert!(ahead(NOW).abs() <= 86_400);
    }

    #[test]
    fn a_day_has_its_name_and_its_year_when_that_is_another() {
        let now = brasilia(NOW);
        let days = |n: i64| brasilia(NOW - n * 86_400);
        assert_eq!(
            days(2).day(now),
            tr("Monday, 28 December", "Segunda-feira, 28 de dezembro")
        );
        assert_eq!(
            days(365).day(now),
            tr(
                "Tuesday, 30 December 2025",
                "Terça-feira, 30 de dezembro de 2025"
            )
        );
        assert_eq!(now.told(now), tr("14:32", "das 14:32"));
        assert_eq!(
            days(2).told(now),
            tr("28 December, 14:32", "de 28 de dezembro, 14:32")
        );
    }
}
