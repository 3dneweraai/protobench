//! About what a shopping list costs: the table of prices as it is read, and
//! the sums. The table is on the page where the parts are bought, which reads
//! it and does the same sums in `web/shop/prices.js`; `scripts/price-cases.json`
//! holds both to the same answers. See `docs/shopping-list.md`.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::{Both, Buy};

/// Where somebody buys, and so with what money.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Region {
    /// Brazil, in reais.
    Brazil,
    /// Anywhere else, in dollars.
    World,
}

impl Region {
    /// Every one.
    pub const ALL: [Self; 2] = [Self::Brazil, Self::World];

    /// The word it goes by in the table, and where what was picked is kept.
    pub fn key(self) -> &'static str {
        match self {
            Self::Brazil => "br",
            Self::World => "world",
        }
    }

    /// The region that goes by this word.
    pub fn read(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|region| region.key() == word)
    }

    /// The sign of its money.
    pub fn money(self) -> &'static str {
        match self {
            Self::Brazil => "R$",
            Self::World => "US$",
        }
    }
}

fn is_leap(year: u64) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

/// A day of the calendar. The later one is the greater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day {
    /// Months since the year zero.
    months: u32,
    date: u32,
}

impl Day {
    /// Reads one written as `2026-12-30`.
    pub fn read(text: &str) -> Option<Self> {
        let mut pieces = text.split('-');
        let mut number = |long: usize| {
            let piece = pieces.next()?;
            let is_number = piece.len() == long && piece.bytes().all(|b| b.is_ascii_digit());
            piece.parse::<u32>().ok().filter(|_| is_number)
        };
        let (year, month, date) = (number(4)?, number(2)?, number(2)?);
        let days = match month {
            2 if is_leap(year.into()) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        let is_real = year > 0 && (1..=days).contains(&date) && pieces.next().is_none();
        is_real.then_some(Self {
            months: year * 12 + month - 1,
            date,
        })
    }

    /// The day it is so many seconds after 1970 began, by the clock of
    /// Greenwich.
    pub fn at(seconds: u64) -> Self {
        let mut days = seconds / 86_400;
        // Four hundred years of them are always as many.
        let mut year = 1970 + days / 146_097 * 400;
        days %= 146_097;
        loop {
            let is_leap = is_leap(year);
            let long = if is_leap { 366 } else { 365 };
            if days < long {
                let february = if is_leap { 29 } else { 28 };
                let mut month = 0;
                for all in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
                    if days < all {
                        break;
                    }
                    days -= all;
                    month += 1;
                }
                let small = |n: u64| u32::try_from(n).unwrap_or(u32::MAX);
                return Self {
                    months: small(year.saturating_mul(12) + month),
                    date: small(days + 1),
                };
            }
            days -= long;
            year += 1;
        }
    }

    /// Whether a price looked at on this day is still told today. One of a
    /// month that is still to come has a mistake in its date.
    pub fn is_fresh(self, months: u32, today: Self) -> bool {
        let since = Self {
            months: today.months.saturating_sub(months),
            ..today
        };
        self >= since && self.months <= today.months.saturating_add(1)
    }

    fn year(self) -> u32 {
        self.months / 12
    }

    /// The month, as `December` and `dezembro`.
    fn month(self) -> [&'static str; 2] {
        match self.months % 12 {
            0 => ["January", "janeiro"],
            1 => ["February", "fevereiro"],
            2 => ["March", "março"],
            3 => ["April", "abril"],
            4 => ["May", "maio"],
            5 => ["June", "junho"],
            6 => ["July", "julho"],
            7 => ["August", "agosto"],
            8 => ["September", "setembro"],
            9 => ["October", "outubro"],
            10 => ["November", "novembro"],
            _ => ["December", "dezembro"],
        }
    }
}

/// The lowest and the highest something costs, in cents, so that sums are
/// exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// The lowest.
    pub low: u64,
    /// The highest.
    pub high: u64,
}

impl Span {
    fn plus(self, other: Self) -> Self {
        Self {
            low: self.low.saturating_add(other.low),
            high: self.high.saturating_add(other.high),
        }
    }

    fn times(self, count: u64) -> Self {
        Self {
            low: self.low.saturating_mul(count),
            high: self.high.saturating_mul(count),
        }
    }

    /// Twice the middle of it.
    fn middle(self) -> u64 {
        self.low.saturating_add(self.high)
    }

    /// As it is said, in whole money and never narrower than it is.
    pub fn words(self, region: Region) -> Both {
        let (least, most) = (self.low / 100, self.high.div_ceil(100));
        let money = |n: u64, dot: char| {
            let digits = n.to_string();
            let mut text = format!("{}\u{a0}", region.money());
            for (n, digit) in digits.chars().enumerate() {
                if n > 0 && (digits.len() - n).is_multiple_of(3) {
                    text.push(dot);
                }
                text.push(digit);
            }
            text
        };
        if least == 0 {
            [
                format!("up to {}", money(most, ',')),
                format!("até {}", money(most, '.')),
            ]
        } else if least == most {
            [
                format!("about {}", money(most, ',')),
                format!("cerca de {}", money(most, '.')),
            ]
        } else {
            [
                format!("about {} to {}", money(least, ','), money(most, ',')),
                format!("cerca de {} a {}", money(least, '.'), money(most, '.')),
            ]
        }
    }
}

/// What one thing costs, or a pack of it.
#[derive(Debug, Clone, PartialEq)]
struct Price {
    pack: u32,
    seen: Day,
    spans: [Option<Span>; 2],
}

/// Many things sold together.
#[derive(Debug, Clone, PartialEq)]
struct Kit {
    id: String,
    name: Both,
    has: HashMap<String, u32>,
    seen: Day,
    spans: [Option<Span>; 2],
}

/// The table of prices, with only what is right in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Prices {
    months: u32,
    goods: HashMap<String, Price>,
    kits: Vec<Kit>,
}

/// What so many of one thing cost. Whole packs are bought, for no shop opens
/// one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cost {
    /// How many packs.
    pub packs: u64,
    /// How many come in each: 1 when it is sold by itself.
    pub pack: u32,
    /// For all of them.
    pub price: Span,
    /// When it was looked at.
    pub seen: Day,
}

impl Cost {
    /// How many packs, and of how many, when it comes in packs: words that
    /// stay on one line.
    pub fn packs_words(&self) -> Option<Both> {
        let (packs, pack) = (self.packs, self.pack);
        (pack > 1).then(|| match packs {
            1 => [
                format!("pack\u{a0}of\u{a0}{pack}"),
                format!("pacote\u{a0}com\u{a0}{pack}"),
            ],
            _ => [
                format!("{packs}\u{a0}packs\u{a0}of\u{a0}{pack}"),
                format!("{packs}\u{a0}pacotes\u{a0}com\u{a0}{pack}"),
            ],
        })
    }
}

/// A kit that makes a list cheaper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// What the table calls it.
    pub id: String,
    /// What a person calls it.
    pub name: Both,
    /// How many lines of the list are in it.
    pub inside: usize,
    /// What it costs.
    pub price: Span,
    /// With the rest of the list, bought by itself.
    pub total: Span,
}

/// What the whole of a list costs, more or less.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Estimate {
    /// Of what has a price.
    pub total: Span,
    /// The lines that have none, by index.
    pub unknown: Vec<usize>,
    /// When the oldest and the newest of the prices were looked at.
    pub seen: [Day; 2],
    /// The cheaper way, when there is one.
    pub kit: Option<Offer>,
}

impl Estimate {
    /// When the prices were looked at, from the oldest to the newest.
    pub fn seen_words(&self) -> Both {
        looked(self.seen)
    }
}

fn looked([first, last]: [Day; 2]) -> Both {
    let full = |day: Day| {
        let ([english, portuguese], year) = (day.month(), day.year());
        [
            format!("{english} {year}"),
            format!("{portuguese} de {year}"),
        ]
    };
    let [english, portuguese] = full(last);
    if first.months == last.months {
        return [
            format!("Prices looked at in {english}"),
            format!("Preços vistos em {portuguese}"),
        ];
    }
    let [older, antigo] = if first.year() == last.year() {
        first.month().map(str::to_owned)
    } else {
        full(first)
    };
    [
        format!("Prices looked at between {older} and {english}"),
        format!("Preços vistos entre {antigo} e {portuguese}"),
    ]
}

/// A whole number from 1 to so many, however JSON writes it.
fn whole(value: &Value, most: u32) -> Option<u32> {
    let number = value.as_f64()?;
    let is_right = number.fract() == 0.0 && (1.0..=f64::from(most)).contains(&number);
    // It is only used when it is a small whole number.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = number as u32;
    is_right.then_some(whole)
}

/// A price of the table: `[8, 15.5]`.
fn span(value: &Value) -> Option<Span> {
    let [low, high] = value.as_array()?.as_slice() else {
        return None;
    };
    let cents = |value: &Value| {
        let number = value.as_f64()?;
        // It is no less than nothing, and small.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let cents = (number * 100.0).round() as u64;
        (0.0..=100_000.0).contains(&number).then_some(cents)
    };
    let (low, high) = (cents(low)?, cents(high)?);
    (low <= high && high > 0).then_some(Span { low, high })
}

fn spans(told: &Map<String, Value>) -> [Option<Span>; 2] {
    Region::ALL.map(|region| told.get(region.key()).and_then(span))
}

impl Prices {
    /// Reads a table. What is wrong in it is left out; one that is no table,
    /// or that does not say for how many months a price is good, is `None`.
    pub fn read(text: &str) -> Option<Self> {
        Self::of(&serde_json::from_str(text).ok()?)
    }

    fn of(table: &Value) -> Option<Self> {
        let table = table.as_object()?;
        let months = whole(table.get("months")?, 60)?;
        // One that has a day of its own goes by it, even a wrong one.
        let seen = |told: &Map<String, Value>| {
            let day = told.get("seen").or_else(|| table.get("seen"))?;
            Day::read(day.as_str()?)
        };
        let inside = |name: &str| {
            let all = table.get(name).and_then(Value::as_object);
            let all = all.into_iter().flatten();
            all.filter_map(|(id, told)| Some((id, told.as_object()?)))
        };
        let goods = inside("prices").filter_map(|(id, told)| {
            let pack = told.get("pack").map_or(Some(1), |pack| whole(pack, 10_000));
            let price = Price {
                pack: pack?,
                seen: seen(told)?,
                spans: spans(told),
            };
            Some((id.clone(), price))
        });
        let kits = inside("kits").filter_map(|(id, told)| {
            let is_plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
            let is_named = (1..=40).contains(&id.len()) && id.bytes().all(is_plain);
            let [english, portuguese] = told.get("name")?.as_array()?.as_slice() else {
                return None;
            };
            let named = |name: &Value| {
                let name = name.as_str()?.trim();
                (!name.is_empty()).then(|| name.chars().take(60).collect::<String>())
            };
            let has = told.get("has")?.as_object()?.iter();
            let has = has.filter_map(|(good, count)| Some((good.clone(), whole(count, 100_000)?)));
            let kit = Kit {
                id: id.clone(),
                name: [named(english)?, named(portuguese)?],
                has: has.collect(),
                seen: seen(told)?,
                spans: spans(told),
            };
            (is_named && !kit.has.is_empty()).then_some(kit)
        });
        let mut kits: Vec<Kit> = kits.collect();
        kits.sort_by(|one, other| one.id.cmp(&other.id));
        Some(Self {
            months,
            goods: goods.collect(),
            kits,
        })
    }

    /// What a line of a list costs, when its price is known and not too old.
    /// The price of a value goes before the one of its kind.
    pub fn cost(&self, buy: &Buy, region: Region, today: Day) -> Option<Cost> {
        self.cost_of(&Line::from(buy), region, today)
    }

    /// What the whole of a list costs: `None` when nothing in it has a price.
    ///
    /// A kit is offered when it has more than half of the lines, in all that
    /// each asks for, and with the rest bought by itself it comes out at least
    /// a tenth cheaper: prices this loose say nothing of less.
    pub fn estimate(&self, list: &[Buy], region: Region, today: Day) -> Option<Estimate> {
        let lines: Vec<Line> = list.iter().map(Line::from).collect();
        self.estimate_of(&lines, region, today)
    }

    /// What a list costs in one line of English, in either region, for a page
    /// that is read anywhere: with the codes of the moneys, for a `$` means
    /// something else where README files are read.
    pub fn in_short(&self, list: &[Buy], today: Day) -> Option<String> {
        let mut said = Vec::new();
        let mut seen: Option<[Day; 2]> = None;
        for (region, code, whose) in [
            (Region::World, "USD", ""),
            (Region::Brazil, "BRL", " in Brazil"),
        ] {
            let Some(told) = self.estimate(list, region, today) else {
                continue;
            };
            let [words, _] = told.total.words(region);
            let words = words.replace(region.money(), code).replace('\u{a0}', " ");
            let without = match told.unknown.len() {
                0 => String::new(),
                some => format!(" (without {some} of the {} things)", list.len()),
            };
            said.push(format!("{words}{whose}{without}"));
            let [first, last] = told.seen;
            seen = Some(seen.map_or(told.seen, |[a, b]| [a.min(first), b.max(last)]));
        }
        let [looked, _] = looked(seen?);
        Some(format!(
            "{}, without delivery. {looked}.",
            said.join(", or ")
        ))
    }

    fn cost_of(&self, line: &Line, region: Region, today: Day) -> Option<Cost> {
        [&line.id, &line.kind].into_iter().find_map(|key| {
            let found = self.goods.get(key)?;
            let span = found.spans[region as usize]?;
            let packs = line.count.div_ceil(u64::from(found.pack));
            found.seen.is_fresh(self.months, today).then(|| Cost {
                packs,
                pack: found.pack,
                price: span.times(packs),
                seen: found.seen,
            })
        })
    }

    fn estimate_of(&self, list: &[Line], region: Region, today: Day) -> Option<Estimate> {
        let cost = |line| self.cost_of(line, region, today);
        let costs: Vec<Option<Cost>> = list.iter().map(cost).collect();
        let known = || costs.iter().flatten();
        let total = known().map(|cost| cost.price).reduce(Span::plus)?;
        let mut kit: Option<(Offer, Day)> = None;
        for one in &self.kits {
            let Some(price) = one.spans[region as usize] else {
                continue;
            };
            let is_in = |line: &Line| {
                let has = one.has.get(&line.id).copied().unwrap_or(0);
                u64::from(has) >= line.count
            };
            let inside = list.iter().filter(|line| is_in(line)).count();
            let is_most = inside >= 2 && inside * 2 > list.len();
            if !is_most || !one.seen.is_fresh(self.months, today) {
                continue;
            }
            let rest = list.iter().zip(&costs).filter(|(line, _)| !is_in(line));
            let rest = rest.filter_map(|(_, cost)| Some((*cost)?.price));
            let whole = rest.fold(price, Span::plus);
            let is_cheaper = whole.middle().saturating_mul(10) <= total.middle().saturating_mul(9);
            let best = kit.as_ref().map(|(best, _)| best.total.middle());
            if is_cheaper && best.is_none_or(|best| whole.middle() < best) {
                let offer = Offer {
                    id: one.id.clone(),
                    name: one.name.clone(),
                    inside,
                    price,
                    total: whole,
                };
                kit = Some((offer, one.seen));
            }
        }
        let days = known().map(|cost| cost.seen);
        let days = days.chain(kit.as_ref().map(|(_, seen)| *seen));
        let (first, last) = days.fold((None, None), |(first, last), day| {
            let first = first.map_or(day, |first: Day| first.min(day));
            let last = last.map_or(day, |last: Day| last.max(day));
            (Some(first), Some(last))
        });
        let unknown = costs.iter().enumerate();
        let unknown = unknown.filter_map(|(n, cost)| cost.is_none().then_some(n));
        Some(Estimate {
            total,
            unknown: unknown.collect(),
            seen: [first?, last?],
            kit: kit.map(|(offer, _)| offer),
        })
    }
}

/// A line of a list, by the names the table goes by.
struct Line {
    /// The kind and the value: `resistor:220 Ω`, or the kind alone.
    id: String,
    kind: String,
    count: u64,
}

impl From<&Buy> for Line {
    fn from(buy: &Buy) -> Self {
        let kind = buy.good.key();
        let id = match buy.good.value() {
            Some(value) => format!("{kind}:{value}"),
            None => kind.clone(),
        };
        Self {
            id,
            kind,
            count: buy.count as u64,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::Project;

    /// The sums the page is held to as well.
    fn all() -> Value {
        serde_json::from_str(include_str!("../../../scripts/price-cases.json")).unwrap()
    }

    fn list(told: &Value) -> Vec<Line> {
        let line = |told: &Value| {
            let id = told[0].as_str().unwrap();
            Line {
                id: id.to_owned(),
                kind: id.split(':').next().unwrap().to_owned(),
                count: told[1].as_u64().unwrap(),
            }
        };
        told.as_array().unwrap().iter().map(line).collect()
    }

    fn pair(span: Span) -> Value {
        json!([span.low, span.high])
    }

    /// In the cases, a space that keeps money together is as any other.
    fn spaced(words: Both) -> Value {
        json!(words.map(|text| text.replace('\u{a0}', " ")))
    }

    fn day(text: &Value) -> Day {
        Day::read(text.as_str().unwrap()).unwrap()
    }

    fn region(name: &Value) -> Region {
        Region::read(name.as_str().unwrap()).unwrap()
    }

    #[test]
    fn it_does_the_sums_the_page_does() {
        let all = all();
        for case in all["cases"].as_array().unwrap() {
            let what = &case["what"];
            let table = Prices::of(&all["tables"][case["table"].as_str().unwrap()]).unwrap();
            let (region, today) = (region(&case["region"]), day(&case["today"]));
            let lines = list(&case["list"]);
            let costs = lines.iter().map(|line| {
                let cost = table.cost_of(line, region, today);
                cost.map(|c| json!([c.packs, c.pack, c.price.low, c.price.high]))
            });
            let costs: Vec<Option<Value>> = costs.collect();
            assert_eq!(json!(costs), case["lines"], "{what}");
            let Some(told) = table.estimate_of(&lines, region, today) else {
                assert!(case["total"].is_null(), "{what}");
                continue;
            };
            assert_eq!(pair(told.total), case["total"], "{what}");
            let unknown: Vec<&str> = told.unknown.iter().map(|n| &*lines[*n].id).collect();
            assert_eq!(json!(unknown), case["unknown"], "{what}");
            let seen = case["seen"].as_array().unwrap();
            assert_eq!(told.seen.to_vec(), [day(&seen[0]), day(&seen[1])], "{what}");
            let kit = told.kit.as_ref().map_or(Value::Null, |kit| {
                json!({ "id": kit.id, "inside": kit.inside, "price": pair(kit.price),
                        "total": pair(kit.total) })
            });
            assert_eq!(kit, case["kit"], "{what}");
            if let Some(said) = case.get("said") {
                assert_eq!(spaced(told.total.words(region)), *said, "{what}");
            }
            if let Some(looked) = case.get("looked") {
                assert_eq!(json!(told.seen_words()), *looked, "{what}");
            }
        }
    }

    #[test]
    fn it_says_money_and_days_as_the_page_does() {
        let all = all();
        for case in all["ranges"].as_array().unwrap() {
            let cents = |n: usize| case[0][n].as_u64().unwrap();
            let (low, high) = (cents(0), cents(1));
            let said = Span { low, high }.words(region(&case[1]));
            assert_eq!(spaced(said), case[2]);
        }
        for case in all["dates"].as_array().unwrap() {
            let seen = [day(&case[0][0]), day(&case[0][1])];
            assert_eq!(json!(looked(seen)), case[1]);
        }
        for case in all["fresh"].as_array().unwrap() {
            let months = u32::try_from(case[1].as_u64().unwrap()).unwrap();
            let seen = Day::read(case[0].as_str().unwrap());
            let is_fresh = seen.is_some_and(|seen| seen.is_fresh(months, day(&case[2])));
            assert_eq!(json!(is_fresh), case[3], "{case}");
        }
        for table in all["useless"].as_array().unwrap() {
            assert_eq!(Prices::of(table), None, "{table}");
        }
        assert_eq!(Prices::read("{"), None);
    }

    #[test]
    fn the_day_is_read_off_the_clock() {
        for (seconds, day) in [
            (0, "1970-01-01"),
            (951_782_399, "2000-02-28"),
            (951_782_400, "2000-02-29"),
            (951_868_800, "2000-03-01"),
            (1_798_588_800, "2026-12-30"),
            (1_798_761_599, "2026-12-31"),
            (1_798_761_600, "2027-01-01"),
            (4_107_542_400, "2100-03-01"),
        ] {
            assert_eq!(Some(Day::at(seconds)), Day::read(day), "{seconds}");
        }
        // Whatever a clock says, it is some day.
        let _ = Day::at(u64::MAX);
    }

    #[test]
    fn a_project_costs_what_its_list_does() {
        let project = include_str!("../../../examples/blink/blink.json");
        let project = Project::read(project).unwrap();
        let list = project.shopping();
        let table = r#"{ "months": 6, "seen": "2026-12-30", "prices": {
            "uno": { "br": [60, 110] }, "breadboard": { "br": [12, 25] },
            "resistor:220 Ω": { "pack": 100, "br": [8, 15] },
            "led": { "pack": 10, "br": [4, 8] }, "button": { "pack": 10, "br": [3, 6] },
            "jumper": { "pack": 40, "br": [10, 20] } } }"#;
        let table = Prices::read(table).unwrap();
        let today = Day::read("2026-12-30").unwrap();
        let told = table.estimate(&list, Region::Brazil, today).unwrap();
        let costs = list.iter();
        let costs = costs.filter_map(|buy| table.cost(buy, Region::Brazil, today));
        let sum = costs.map(|cost| cost.price).reduce(Span::plus);
        assert_eq!(Some(told.total), sum);
        assert_eq!(told.unknown, Vec::<usize>::new(), "{list:?}");
        assert_eq!(table.estimate(&list, Region::World, today), None);
        let said = "about BRL 97 to BRL 184 in Brazil, without delivery. \
                    Prices looked at in December 2026.";
        assert_eq!(table.in_short(&list, today).unwrap(), said);
        let later = Day::read("2027-07-01").unwrap();
        assert_eq!(table.in_short(&list, later), None);
        // In both, where one of them has no price for all of it.
        let both = r#"{ "months": 6, "seen": "2026-12-30", "prices": {
            "uno": { "br": [60, 110], "world": [12, 28], "seen": "2026-10-01" },
            "led": { "br": [1, 1] } } }"#;
        let said = "about USD 12 to USD 28 (without 5 of the 6 things), \
                    or about BRL 61 to BRL 111 in Brazil (without 4 of the 6 things), \
                    without delivery. Prices looked at between October and December 2026.";
        let both = Prices::read(both).unwrap();
        assert_eq!(both.in_short(&list, today).unwrap(), said);
        let resistor = list
            .iter()
            .find(|buy| buy.good.key() == "resistor")
            .unwrap();
        let cost = table.cost(resistor, Region::Brazil, today).unwrap();
        let one = ["pack\u{a0}of\u{a0}100", "pacote\u{a0}com\u{a0}100"];
        assert_eq!(cost.packs_words().unwrap(), one);
        let two = Cost { packs: 2, ..cost }.packs_words().unwrap();
        assert_eq!(spaced(two), json!(["2 packs of 100", "2 pacotes com 100"]));
        let board = table.cost(&list[0], Region::Brazil, today).unwrap();
        assert_eq!(board.packs_words(), None);
    }
}
