//! Moments, told as the clock on the wall of the person tells them.

use chrono::{DateTime, Datelike, Local, TimeZone, Timelike, Utc};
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
    year: i32,
    /// Both from zero, and `week` from Monday.
    month: usize,
    week: usize,
    day: u32,
    hour: u32,
    minute: u32,
    /// Days, counted from one that is always the same.
    count: i32,
}

/// What time it is, in seconds since 1970.
pub(crate) fn clock() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

/// That moment where the person is, `clock` in seconds since 1970.
pub(crate) fn here(clock: u64) -> Moment {
    at(&Local, clock)
}

fn at<Z: TimeZone>(zone: &Z, clock: u64) -> Moment {
    let seconds = i64::try_from(clock).unwrap_or(0);
    let moment = DateTime::<Utc>::from_timestamp(seconds, 0).unwrap_or_default();
    let moment = moment.with_timezone(zone);
    Moment {
        year: moment.year(),
        month: moment.month0() as usize,
        week: moment.weekday().num_days_from_monday() as usize,
        day: moment.day(),
        hour: moment.hour(),
        minute: moment.minute(),
        count: moment.num_days_from_ce(),
    }
}

/// One of a few words, in the language of the window.
fn pick(words: &[[&'static str; 2]], n: usize) -> &'static str {
    words.get(n).map_or("", |[en, pt]| tr(en, pt))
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
    use chrono::FixedOffset;

    use super::*;

    /// 2026-12-30, 17:32 in Greenwich.
    const NOW: u64 = 1_798_651_920;

    fn brasilia(clock: u64) -> Moment {
        at(&FixedOffset::west_opt(3 * 3_600).unwrap(), clock)
    }

    #[test]
    fn a_moment_is_told_by_the_clock_of_the_person() {
        let now = brasilia(NOW);
        assert_eq!(now.time(), "14:32");
        assert_eq!(at(&Utc, NOW).time(), "17:32");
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
    fn a_day_has_its_name_and_its_year_when_that_is_another() {
        let now = brasilia(NOW);
        let days = |n: u64| brasilia(NOW - n * 86_400);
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
