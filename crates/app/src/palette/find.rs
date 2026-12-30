//! How near what was typed is to what something is called: the letters in
//! their order, with no accents, in either language, and by other words for
//! it.

use crate::gallery;

/// Words of a sentence that name nothing: they do not have to be found when
/// the others are.
const LIGHT: [&str; 24] = [
    "a", "an", "the", "to", "of", "in", "on", "open", "show", "how", "o", "os", "as", "de", "do",
    "da", "em", "no", "na", "um", "uma", "abrir", "mostrar", "como",
];

/// Whether a word names nothing by itself.
pub(super) fn is_light(word: &str) -> bool {
    LIGHT.contains(&word)
}

/// As near as something may be: this is it, letter by letter.
pub(super) const WHOLE: i32 = 100;
/// From here on it is what was meant, and what is only faintly like it is
/// left out.
const SURE: i32 = 55;
/// Under this it is only faintly like it.
const FAINT: i32 = 35;

/// A text as it is compared: small letters with no accents, each with the
/// place of the one it came from.
#[derive(Debug, Clone, Default)]
struct Plain {
    letters: Vec<char>,
    from: Vec<usize>,
}

impl Plain {
    fn of(text: &str) -> Self {
        let mut plain = Self::default();
        for (n, letter) in text.chars().enumerate() {
            for small in letter.to_lowercase() {
                // An accent that came by itself, after its letter.
                if ('\u{300}'..='\u{36F}').contains(&small) {
                    continue;
                }
                plain.letters.push(match gallery::bare(small) {
                    '²' => '2',
                    '×' => 'x',
                    other => other,
                });
                plain.from.push(n);
            }
        }
        plain
    }

    /// Whether a word starts at that letter.
    fn starts(&self, at: usize) -> bool {
        let is_one = |n: usize| self.letters.get(n).is_some_and(|c| c.is_alphanumeric());
        is_one(at) && (at == 0 || !is_one(at - 1))
    }

    /// Where these letters are, one after the other: where a word starts
    /// when they are there, and anywhere else when they are not.
    fn place(&self, word: &[char]) -> Option<(usize, bool)> {
        let all = self.letters.windows(word.len().max(1)).enumerate();
        let mut inside = None;
        for (at, letters) in all {
            if letters == word {
                if self.starts(at) {
                    return Some((at, true));
                }
                inside = inside.or(Some(at));
            }
        }
        inside.map(|at| (at, false))
    }

    /// The letters of a word in their order with others between them, from
    /// the start of some word of this: how well they sit, and where.
    fn scattered(&self, word: &[char]) -> Option<(i32, Vec<usize>)> {
        if word.len() < 2 {
            return None;
        }
        // For each letter of this, the best way to have the word up to here
        // end on it.
        let mut rows: Vec<Vec<Option<(i32, usize)>>> = Vec::with_capacity(word.len());
        for (n, letter) in word.iter().enumerate() {
            let before = n.checked_sub(1).and_then(|n| rows.get(n));
            let row = self.letters.iter().enumerate().map(|(at, other)| {
                if letter != other {
                    return None;
                }
                let start = if self.starts(at) { 3 } else { 0 };
                let Some(before) = before else {
                    return (start > 0).then_some((start, at));
                };
                let ways = before.iter().enumerate().take(at);
                let ways = ways.filter_map(|(last, way)| {
                    let (score, _) = (*way)?;
                    let gap = at - last - 1;
                    let gap = if gap == 0 {
                        3
                    } else {
                        -i32::try_from(gap.min(3)).unwrap_or(3)
                    };
                    Some((score + start + gap, last))
                });
                ways.max_by_key(|(score, last)| (*score, *last))
            });
            let row = row.collect();
            rows.push(row);
        }
        let ends = rows.last()?.iter().enumerate();
        let ends = ends.filter_map(|(at, way)| way.map(|(score, _)| (score, at)));
        let (score, mut at) = ends.max_by_key(|(score, at)| (*score, usize::MAX - at))?;
        if score < 0 {
            return None;
        }
        let mut places = vec![at];
        for row in rows.iter().skip(1).rev() {
            let (_, last) = (*row.get(at)?)?;
            places.push(last);
            at = last;
        }
        places.reverse();
        Some((score, places))
    }
}

/// What something is found by.
#[derive(Debug, Clone, Copy)]
pub(super) struct Called<'a> {
    /// What it is called where it shows.
    pub(super) name: &'a str,
    /// And in the other language.
    pub(super) other: &'a str,
    /// Other words for it, in both.
    pub(super) more: &'a str,
    /// What it is for, in a few words.
    pub(super) hint: &'a str,
    /// And at length.
    pub(super) about: &'a str,
}

/// How near something is to what was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Near {
    pub(super) score: i32,
    /// Which letters of its name are the ones that were typed.
    pub(super) marks: Vec<usize>,
}

/// What was typed, ready to be looked for.
#[derive(Debug)]
pub(super) struct Wanted {
    whole: Vec<char>,
    words: Vec<Vec<char>>,
}

impl Wanted {
    pub(super) fn of(query: &str) -> Self {
        let plain: String = Plain::of(query).letters.into_iter().collect();
        let words: Vec<Vec<char>> = plain
            .split_whitespace()
            .map(|word| word.chars().collect())
            .collect();
        Self {
            whole: words.join(&' '),
            words,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Each word by itself, and all the others without it: none when it is
    /// the only one.
    pub(super) fn apart(&self) -> Vec<(String, Self)> {
        if self.words.len() < 2 {
            return Vec::new();
        }
        let each = self.words.iter().enumerate().map(|(n, word)| {
            let others = self.words.iter().enumerate().filter(|(m, _)| *m != n);
            let words: Vec<Vec<char>> = others.map(|(_, word)| word.clone()).collect();
            let others = Self {
                whole: words.join(&' '),
                words,
            };
            (word.iter().collect(), others)
        });
        each.collect()
    }

    /// How near something is, when it is at all: every word is found
    /// somewhere, but for those that name nothing.
    pub(super) fn near(&self, called: Called<'_>) -> Option<Near> {
        let name = Plain::of(called.name);
        let other = Plain::of(called.other);
        for (text, less) in [(&name, 0), (&other, 3)] {
            if self.whole.is_empty() || !text.letters.starts_with(&self.whole) {
                continue;
            }
            let short = text.letters.len() > self.whole.len();
            let score = WHOLE - less - if short { 8 } else { 0 };
            let places = 0..self.whole.len();
            let marks = if less == 0 { places } else { 0..0 };
            return Some(Near {
                score,
                marks: letters(&name, marks),
            });
        }
        let more = Plain::of(called.more);
        let hint = Plain::of(called.hint);
        let about = Plain::of(called.about);
        let (mut sum, mut count) = (0, 0);
        let mut marks = Vec::new();
        for word in &self.words {
            let Some((score, places)) = one(word, [&name, &other, &more, &hint, &about]) else {
                let text: String = word.iter().collect();
                if is_light(&text) {
                    continue;
                }
                return None;
            };
            sum += score;
            count += 1;
            marks.extend(letters(&name, places));
        }
        marks.sort_unstable();
        marks.dedup();
        (count > 0).then(|| Near {
            score: sum / count,
            marks,
        })
    }
}

/// The letters of the text a plain one came from.
fn letters(plain: &Plain, places: impl IntoIterator<Item = usize>) -> Vec<usize> {
    let places = places.into_iter();
    places.filter_map(|n| plain.from.get(n).copied()).collect()
}

/// How near one word is, and which letters of the name are it.
fn one(word: &[char], texts: [&Plain; 5]) -> Option<(i32, Vec<usize>)> {
    let [name, other, more, hint, about] = texts;
    let long = word.len();
    let mut best: Option<(i32, Vec<usize>)> = None;
    let mut take = |score: i32, places: Vec<usize>| {
        if best.as_ref().is_none_or(|(before, _)| score > *before) {
            best = Some((score, places));
        }
    };
    for (text, less) in [(name, 0), (other, 4)] {
        let is_shown = less == 0;
        if let Some((at, starts)) = text.place(word) {
            let is_whole = !text
                .letters
                .get(at + long)
                .is_some_and(|c| c.is_alphanumeric());
            let score = match (at, starts) {
                (0, true) => Some(90),
                (_, true) if is_whole => Some(84),
                (_, true) => Some(80),
                _ if long > 2 => Some(50),
                _ => None,
            };
            if let Some(score) = score {
                let places = if is_shown { at..at + long } else { 0..0 };
                take(score - less, places.collect());
            }
        }
        if let Some((sits, places)) = text.scattered(word) {
            let places = if is_shown { places } else { Vec::new() };
            take(15 + sits.min(20) - less, places);
        }
    }
    let of_more = more.letters.split(|c| c.is_whitespace());
    for known in of_more {
        if known == word {
            take(70, Vec::new());
        } else if long > 1 && known.starts_with(word) {
            take(62, Vec::new());
        } else if long > 3 && known.windows(long).any(|part| part == word) {
            take(42, Vec::new());
        }
    }
    for (text, least, score) in [(hint, 3, 40), (about, 4, 25)] {
        if long >= least && text.place(word).is_some_and(|(_, starts)| starts) {
            take(score, Vec::new());
        }
    }
    best
}

/// Leaves out what is only faintly like what was typed, when something else
/// is surely it. `score` tells how near each one is.
pub(super) fn sift<T>(found: &mut Vec<T>, score: impl Fn(&T) -> i32) {
    let best = found.iter().map(&score).max().unwrap_or(0);
    if best >= SURE {
        found.retain(|one| score(one) >= FAINT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn called<'a>(name: &'a str, other: &'a str, more: &'a str) -> Called<'a> {
        Called {
            name,
            other,
            more,
            hint: "",
            about: "",
        }
    }

    fn near(query: &str, called: Called<'_>) -> Option<Near> {
        Wanted::of(query).near(called)
    }

    /// The letters that are marked, as a text.
    fn marked(query: &str, name: &str) -> String {
        let near = near(query, called(name, "", "")).unwrap();
        let letters: Vec<char> = name.chars().collect();
        near.marks.iter().map(|n| letters[*n]).collect()
    }

    #[test]
    fn accents_and_capitals_make_no_difference() {
        let scope = called("Osciloscópio", "Oscilloscope", "");
        for query in [
            "osciloscópio",
            "OSCILOSCOPIO",
            "Osciloscopio",
            "  osciloscópio ",
        ] {
            assert_eq!(near(query, scope).unwrap().score, WHOLE, "{query}");
        }
        // An accent that a keyboard sends apart from its letter.
        assert_eq!(near("oscilosco\u{301}pio", scope).unwrap().score, WHOLE);
        assert_eq!(marked("botao", "Botão"), "Botão");
        assert_eq!(marked("i2c", "I²C"), "I²C");
        assert_eq!(marked("2x", "Speed 2×"), "2×");
    }

    #[test]
    fn a_name_is_found_in_the_language_that_is_not_spoken() {
        let scope = called("Osciloscópio", "Oscilloscope", "");
        let found = near("oscilloscope", scope).unwrap();
        assert!(found.score > 90 && found.score < WHOLE, "{found:?}");
        // No letter of the name that shows is the one that was typed.
        assert!(found.marks.is_empty(), "{found:?}");
        assert!(near("scope", called("Rodar", "Run", "")).is_none());
    }

    #[test]
    fn letters_in_their_order_are_enough_and_out_of_it_they_are_not() {
        assert_eq!(marked("srmon", "Serial monitor"), "Srmon");
        assert_eq!(marked("mntr", "Serial monitor"), "mntr");
        assert_eq!(marked("sm", "Serial monitor"), "Sm");
        assert!(near("rtnm", called("Serial monitor", "", "")).is_none());
        // From the start of a word, or nearly all is like nearly all.
        assert!(near("rl", called("Serial", "", "")).is_none());
        assert!(near("s", called("Pause", "", "")).is_none());
    }

    #[test]
    fn the_nearer_a_name_is_the_more_it_counts() {
        let score = |query: &str, of: Called<'_>| near(query, of).map_or(0, |near| near.score);
        let mut last = WHOLE + 1;
        for (query, of) in [
            ("run", called("Run", "", "")),
            ("run", called("Run again", "", "")),
            ("run", called("To run", "", "")),
            ("run", called("To runners", "", "")),
            ("run", called("Go", "", "start run")),
            ("run", called("Go", "", "runner")),
            ("run", called("Overrun", "", "")),
            ("run", called("Rough union", "", "")),
        ] {
            let now = score(query, of);
            assert!(now > 0 && now < last, "{of:?}: {now} is not under {last}");
            last = now;
        }
    }

    #[test]
    fn every_word_is_to_be_found_but_those_that_name_nothing() {
        let monitor = called("Serial monitor", "Monitor serial", "console");
        assert_eq!(near("monitor serial", monitor).unwrap().score, 97);
        assert!(near("open the serial console", monitor).is_some());
        assert!(near("serial banana", monitor).is_none());
        // Alone, such a word finds nothing by itself.
        assert!(near("the", monitor).is_none());
        assert!(near("", monitor).is_none());
        assert!(Wanted::of("  ").is_empty());
    }

    #[test]
    fn what_is_only_faintly_like_it_goes_when_something_surely_is_it() {
        let mut found = vec![90, 40, 30];
        sift(&mut found, |score| *score);
        assert_eq!(found, [90, 40]);
        let mut found = vec![40, 30];
        sift(&mut found, |score| *score);
        assert_eq!(found, [40, 30]);
        sift(&mut Vec::<i32>::new(), |score| *score);
    }

    #[test]
    fn no_text_breaks_it() {
        for query in [
            "ß",
            "İ",
            "…",
            "/",
            "🙂",
            "a\u{301}\u{301}",
            "\u{301}",
            "x".repeat(80).as_str(),
        ] {
            for name in ["", "ß", "İstanbul", "🙂 smile", "\u{301}"] {
                let _ = near(query, called(name, name, name));
            }
        }
    }
}
