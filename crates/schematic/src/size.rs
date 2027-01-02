//! How much room words take, and how values are written.

use crate::Point;

/// How high the letters of a name and of a value are, and those of a pin.
pub(crate) const LABEL: f64 = 1.2;
pub(crate) const PIN: f64 = 1.0;
/// From one line of a label to the next.
pub(crate) const LINE: f64 = 1.45;
/// Letters in a line of a name, at most.
const MOST: usize = 16;

/// About how wide a text is in a font such as Inter, which is not here to be
/// asked: a drawing is the same in a browser, on a desktop and in a file.
pub fn width(text: &str, size: f64) -> f64 {
    let wide = |letter: char| match letter {
        'i' | 'j' | 'l' | 'I' | '.' | ',' | '\'' | ':' | ' ' | '\u{a0}' => 0.29,
        't' | 'f' | 'r' | '-' | '(' | ')' => 0.39,
        '1' => 0.45,
        'M' | 'W' | 'm' | 'w' | '…' | '×' => 0.9,
        letter if letter.is_ascii() && !letter.is_uppercase() && !letter.is_numeric() => 0.58,
        letter if letter.is_ascii() => 0.67,
        // Accents are as wide as what they are on, and what is drawn in a
        // square is not.
        letter if u32::from(letter) < 0x2000 => 0.68,
        _ => 1.0,
    };
    text.chars().map(wide).sum::<f64>() * size
}

/// A name in as many lines as it takes, broken between words where it can be.
pub(crate) fn wrap(name: &str) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut start = |word: &str, room: bool| match lines.last_mut() {
        Some(line) if line.is_empty() => line.push_str(word),
        Some(line) if room && line.chars().count() + 1 + word.chars().count() <= MOST => {
            line.push(' ');
            line.push_str(word);
        }
        _ => lines.push(word.to_owned()),
    };
    for word in name.split_whitespace() {
        let letters: Vec<char> = word.chars().collect();
        for (n, piece) in letters.chunks(MOST).enumerate() {
            let piece: String = piece.iter().collect();
            start(&piece, n == 0);
        }
    }
    lines
}

/// A resistance as people write it.
pub(crate) fn ohms(ohms: f64) -> String {
    let (value, unit) = match ohms {
        r if r < 999.5 => (r, "Ω"),
        r if r < 999.5e3 => (r / 1e3, "kΩ"),
        r => (r / 1e6, "MΩ"),
    };
    format!("{} {unit}", plain(value))
}

/// A capacitance as people write it.
pub(crate) fn farads(farads: f64) -> String {
    let (value, unit) = match farads {
        c if c < 0.999e-9 => (c * 1e12, "pF"),
        c if c < 0.999e-6 => (c * 1e9, "nF"),
        c => (c * 1e6, "µF"),
    };
    format!("{} {unit}", plain(value))
}

/// An inductance as people write it.
pub(crate) fn henries(henries: f64) -> String {
    let (value, unit) = match henries {
        h if h < 0.999e-3 => (h * 1e6, "µH"),
        h if h < 0.999 => (h * 1e3, "mH"),
        h => (h, "H"),
    };
    format!("{} {unit}", plain(value))
}

/// A number with two decimals at most, and none that say nothing.
fn plain(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// As many as there are, on the grid.
pub(crate) fn count(many: usize) -> i32 {
    i32::try_from(many).unwrap_or(i32::MAX)
}

/// The first line of the grid that is not before this.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn up(value: f64) -> i32 {
    value.ceil() as i32
}

/// The last line of the grid that is not after this.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn down(value: f64) -> i32 {
    value.floor() as i32
}

/// Somewhere on the grid.
pub(crate) type Spot = (i32, i32);

/// Where it is on the drawing.
pub(crate) fn point((x, y): Spot) -> Point {
    Point::new(f64::from(x), f64::from(y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_written_as_people_do() {
        for (value, text) in [(220.0, "220 Ω"), (4_700.0, "4.7 kΩ"), (1e6, "1 MΩ")] {
            assert_eq!(ohms(value), text);
        }
        for (value, text) in [(22e-12, "22 pF"), (100e-9, "100 nF"), (470e-6, "470 µF")] {
            assert_eq!(farads(value), text);
        }
    }

    #[test]
    fn a_long_name_is_broken_and_loses_nothing() {
        assert_eq!(wrap("R1"), ["R1"]);
        assert_eq!(wrap("Red light of the roof"), ["Red light of the", "roof"]);
        let long = "abcdefghijklmnopqrstuvwxyz and more";
        let lines = wrap(long);
        assert_eq!(lines, ["abcdefghijklmnop", "qrstuvwxyz and", "more"]);
        assert!(width("WWW", 1.0) > width("iii", 1.0) * 2.0);
    }
}
