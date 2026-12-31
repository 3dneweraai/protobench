//! A text to look for in a line, with room for what changes: `T = <20 to 25>`.

/// What a line must have in it. `*` stands for anything, `<number>` for any
/// number and `<20 to 25>` for one between those two; `<*>` is an asterisk.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pattern {
    /// As it was written.
    pub(crate) text: String,
    pieces: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Exactly(String),
    Anything,
    Number(Option<(f64, f64)>),
}

/// What is between `<` and `>`, when it stands for a number.
fn number(inside: &str) -> Option<Piece> {
    let inside = inside.trim();
    if inside == "number" {
        return Some(Piece::Number(None));
    }
    let (least, most) = inside.split_once(" to ")?;
    let least: f64 = least.trim().parse().ok()?;
    let most: f64 = most.trim().parse().ok()?;
    Some(Piece::Number(Some((least.min(most), least.max(most)))))
}

impl Pattern {
    pub(crate) fn read(text: &str) -> Self {
        let mut pieces = Vec::new();
        let mut plain = String::new();
        let mut rest = text;
        while let Some(at) = rest.find(['*', '<']) {
            plain.push_str(&rest[..at]);
            let from = &rest[at + 1..];
            if rest[at..].starts_with('*') {
                flush(&mut plain, &mut pieces);
                pieces.push(Piece::Anything);
                rest = from;
                continue;
            }
            if let Some(after) = from.strip_prefix("*>") {
                plain.push('*');
                rest = after;
                continue;
            }
            let inside = from.split_once('>');
            let found = inside.and_then(|(inside, after)| Some((number(inside)?, after)));
            if let Some((piece, after)) = found {
                flush(&mut plain, &mut pieces);
                pieces.push(piece);
                rest = after;
            } else {
                // Only a sign.
                plain.push('<');
                rest = from;
            }
        }
        plain.push_str(rest);
        flush(&mut plain, &mut pieces);
        Self {
            text: text.to_owned(),
            pieces,
        }
    }

    /// Whether a line has it, anywhere. It goes by every place the pieces so
    /// far may end at, all at once: no line makes it try over and over.
    pub(crate) fn is_in(&self, line: &str) -> bool {
        let ends = |from: usize| {
            let letters = line[from..].char_indices();
            letters.map(move |(n, _)| from + n).chain([line.len()])
        };
        let mut at: Vec<usize> = ends(0).collect();
        for piece in &self.pieces {
            at = match piece {
                Piece::Exactly(text) => {
                    let has = |from: &usize| line[*from..].starts_with(text.as_str());
                    at.into_iter().filter(has).map(|n| n + text.len()).collect()
                }
                Piece::Anything => {
                    let first = at.iter().min().copied();
                    first.into_iter().flat_map(ends).collect()
                }
                Piece::Number(range) => {
                    let mut all: Vec<usize> = at
                        .into_iter()
                        .filter_map(|from| past_number(line, from, *range))
                        .collect();
                    all.dedup();
                    all
                }
            };
            if at.is_empty() {
                return false;
            }
        }
        true
    }
}

fn flush(plain: &mut String, pieces: &mut Vec<Piece>) {
    if !plain.is_empty() {
        pieces.push(Piece::Exactly(std::mem::take(plain)));
    }
}

/// Where the number that begins at `from` ends, when one does and it is in
/// `range`. All of it: `5` is no number of `25`, nor of `2.5`, nor of `-5`.
fn past_number(line: &str, from: usize, range: Option<(f64, f64)>) -> Option<usize> {
    let (before, rest) = line.split_at(from);
    let mut last = before.chars().rev();
    match last.next() {
        Some(letter) if letter.is_ascii_digit() || letter == '.' => return None,
        Some('-') if !last.next().is_some_and(|letter| letter.is_ascii_digit()) => return None,
        _ => {}
    }
    let signed = rest.strip_prefix(['-', '+']).unwrap_or(rest);
    let digits = |text: &str| {
        let end = text.find(|letter: char| !letter.is_ascii_digit());
        end.unwrap_or(text.len())
    };
    let whole = digits(signed);
    if whole == 0 {
        return None;
    }
    let mut end = rest.len() - signed.len() + whole;
    if let Some(part) = signed[whole..].strip_prefix('.') {
        let part = digits(part);
        if part > 0 {
            end += 1 + part;
        }
    }
    let value: f64 = rest[..end].parse().ok()?;
    let is_in = range.is_none_or(|(least, most)| (least..=most).contains(&value));
    is_in.then_some(from + end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_what_is_looked_for() {
        for (pattern, line, has) in [
            ("ready", "Board ready.", true),
            ("ready", "Board Ready.", false),
            ("The light is * now", "The light is very much on now", true),
            ("on*off", "off, then on", false),
            ("on*off", "on, off, on", true),
            ("T = <20 to 25> C", "T = 24.5 C", true),
            ("T = <20 to 25> C", "T = 25.5 C", false),
            ("T = <number> C", "T = -3 C", true),
            ("T = <number> C", "T = ? C", false),
            ("<0 to 9>", "it is 25", false),
            ("<0 to 9>", "it is 2.5", true),
            ("<4 to 6>", "it is -5", false),
            ("<-6 to -4>", "it is -5", true),
            ("<b>", "a <b> c", true),
            ("5 <*> 3", "5 * 3 = 15", true),
            ("5 <*> 3", "5 x 3 = 15", false),
            ("<number>°C", "23.4°C", true),
            ("é*ã", "é um limão", true),
            ("", "anything", true),
        ] {
            assert_eq!(Pattern::read(pattern).is_in(line), has, "{pattern}: {line}");
        }
    }

    #[test]
    fn no_line_makes_it_take_long() {
        let pattern = Pattern::read(&"a*".repeat(200));
        assert!(!pattern.is_in(&"a".repeat(150)));
        assert!(pattern.is_in(&"a".repeat(1_000)));
    }
}
