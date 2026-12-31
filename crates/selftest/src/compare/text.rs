//! What two boards say over the cable, line against line.

use std::time::Duration;

/// How far ahead a line is looked for, when one of the two said more.
const AHEAD: usize = 3;
/// More than anybody writes in a line, in bytes.
const LONGEST: usize = 512;

/// A line, and when its first byte came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Since the board started.
    pub at: Duration,
    /// Without its end.
    pub text: String,
}

/// Takes in what a board says, and breaks it in lines.
#[derive(Debug, Clone, Default)]
pub struct Lines {
    all: Vec<Line>,
    part: Vec<u8>,
    since: Duration,
    /// Bytes that are no text, and all of them.
    odd: usize,
    count: usize,
}

impl Lines {
    /// Takes in what came at a moment.
    pub fn hear(&mut self, at: Duration, bytes: &[u8]) {
        for byte in bytes {
            self.count += 1;
            if !matches!(byte, b'\n' | b'\r' | b'\t' | 0x1b | b' '..=b'~') {
                self.odd += 1;
            }
            if self.part.is_empty() {
                self.since = at;
            }
            if *byte != b'\n' {
                self.part.push(*byte);
            }
            if *byte == b'\n' || self.part.len() >= LONGEST {
                let part = std::mem::take(&mut self.part);
                let text = String::from_utf8_lossy(&part).trim_end().to_owned();
                self.all.push(Line {
                    at: self.since,
                    text,
                });
            }
        }
    }

    /// The lines that are over.
    pub fn all(&self) -> &[Line] {
        &self.all
    }

    /// Whether it said anything at all.
    pub fn is_quiet(&self) -> bool {
        self.count == 0
    }

    /// Whether most of it is no text, as when two ends do not agree on the
    /// speed.
    pub fn is_garbled(&self) -> bool {
        self.odd * 4 > self.count
    }
}

/// How two lines are alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Like {
    /// To the letter, or with numbers as near as two boards ever are.
    Same,
    /// The same words with other numbers.
    Numbers,
    /// Not at all, or only one board said it.
    Unlike,
}

/// Two lines side by side, by their index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    /// That of the real board, if it said one here.
    pub real: Option<usize>,
    /// That of the simulated one.
    pub simulated: Option<usize>,
    /// How they are alike.
    pub like: Like,
}

/// Puts the lines of two boards side by side. A line that only one of them
/// said is alone, and those after it meet again.
pub fn pairs(real: &[Line], simulated: &[Line]) -> Vec<Pair> {
    let mut all = Vec::new();
    let (mut i, mut j) = (0, 0);
    let like = |i: usize, j: usize| match (real.get(i), simulated.get(j)) {
        (Some(a), Some(b)) => alike(&a.text, &b.text),
        _ => Like::Unlike,
    };
    let alone = |real, simulated| Pair {
        real,
        simulated,
        like: Like::Unlike,
    };
    while i < real.len() && j < simulated.len() {
        let here = like(i, j);
        if here == Like::Unlike {
            let ahead = (1..=AHEAD).find_map(|n| {
                let more = like(i + n, j) != Like::Unlike;
                let less = like(i, j + n) != Like::Unlike;
                (more || less).then_some((n, more))
            });
            if let Some((n, more)) = ahead {
                if more {
                    all.extend((i..i + n).map(|i| alone(Some(i), None)));
                    i += n;
                } else {
                    all.extend((j..j + n).map(|j| alone(None, Some(j))));
                    j += n;
                }
                continue;
            }
        }
        all.push(Pair {
            real: Some(i),
            simulated: Some(j),
            like: here,
        });
        i += 1;
        j += 1;
    }
    // One is always a little ahead: what is left over is no difference.
    all
}

/// The first pair that is not the same.
pub fn first_apart(pairs: &[Pair]) -> Option<usize> {
    pairs.iter().position(|pair| pair.like != Like::Same)
}

fn alike(real: &str, simulated: &str) -> Like {
    if real == simulated {
        return Like::Same;
    }
    let (words, numbers) = apart(real);
    let (other_words, others) = apart(simulated);
    if numbers.is_empty() || words != other_words || numbers.len() != others.len() {
        return Like::Unlike;
    }
    let mut both = numbers.iter().zip(&others);
    if both.all(|(a, b)| (a.value - b.value).abs() <= (b.value.abs() * 0.01).max(2.0 * b.last)) {
        Like::Same
    } else {
        Like::Numbers
    }
}

/// The numbers of two lines, those of the real board first.
pub(super) fn numbers(real: &str, simulated: &str) -> Vec<(f64, f64)> {
    let (real, simulated) = (apart(real).1, apart(simulated).1);
    let both = real.iter().zip(&simulated);
    both.map(|(a, b)| (a.value, b.value)).collect()
}

/// A number in a line.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Number {
    value: f64,
    /// What one more in its last digit is.
    last: f64,
}

/// What a line has but for its numbers, with a mark where each was, and the
/// numbers.
fn apart(line: &str) -> (String, Vec<Number>) {
    let (mut words, mut numbers) = (String::new(), Vec::new());
    let mut rest = line;
    while let Some(letter) = rest.chars().next() {
        let is_sign = letter == '-' && !words.ends_with(char::is_alphanumeric);
        let digits = rest.get(usize::from(is_sign)..).unwrap_or_default();
        let whole = digits.bytes().take_while(u8::is_ascii_digit).count();
        // A digit in a name, such as `A0`, is part of the name.
        if whole == 0 || (!is_sign && words.ends_with(char::is_alphabetic)) {
            let run = if whole == 0 { letter.len_utf8() } else { whole };
            let (taken, left) = rest.split_at(run);
            words.push_str(taken);
            rest = left;
            continue;
        }
        let after = digits.get(whole..).unwrap_or_default();
        let decimals = after.strip_prefix('.').map_or(0, |after| {
            after.bytes().take_while(u8::is_ascii_digit).count()
        });
        let point = if decimals > 0 { decimals + 1 } else { 0 };
        let (number, left) = rest.split_at(usize::from(is_sign) + whole + point);
        let places = i32::try_from(decimals).unwrap_or(i32::MAX);
        if let Ok(value) = number.parse() {
            numbers.push(Number {
                value,
                last: 10_f64.powi(-places),
            });
        }
        words.push('\u{0}');
        rest = left;
    }
    (words, numbers)
}
