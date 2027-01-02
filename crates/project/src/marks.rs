//! What is read on digits of seven bars.

use protobench_library::Digit;

/// The bars that make each mark, A in the lowest bit. Where there is more than
/// one way to draw it, all of them, the most usual first.
const MARKS: [(char, &[u8]); 18] = [
    ('0', &[0x3f]),
    ('1', &[0x06, 0x30]),
    ('2', &[0x5b]),
    ('3', &[0x4f]),
    ('4', &[0x66]),
    ('5', &[0x6d]),
    ('6', &[0x7d, 0x7c]),
    ('7', &[0x07, 0x27]),
    ('8', &[0x7f]),
    ('9', &[0x6f, 0x67]),
    ('A', &[0x77, 0x5f]),
    ('B', &[0x7c]),
    ('C', &[0x39, 0x58]),
    ('D', &[0x5e]),
    ('E', &[0x79]),
    ('F', &[0x71]),
    ('-', &[0x40]),
    (' ', &[0x00]),
];

/// The other letters that seven bars can draw, for a word on several digits.
const LETTERS: [(char, u8); 14] = [
    ('G', 0x3d),
    ('H', 0x76),
    ('H', 0x74),
    ('J', 0x1e),
    ('L', 0x38),
    ('N', 0x54),
    ('O', 0x5c),
    ('P', 0x73),
    ('R', 0x50),
    ('T', 0x78),
    ('U', 0x3e),
    ('U', 0x1c),
    ('Y', 0x6e),
    ('°', 0x63),
];

/// Whether these bars, with the point in the highest bit, are that mark, which
/// is empty where nothing is lit.
pub fn is_mark(bars: u8, text: &str) -> bool {
    let (mark, point) = text
        .strip_suffix('.')
        .map_or((text, 0), |mark| (mark, 0x80));
    let mark = mark.chars().next().unwrap_or(' ');
    let found = MARKS.iter().find(|(known, _)| *known == mark);
    bars & 0x80 == point && found.is_some_and(|(_, ways)| ways.contains(&(bars & 0x7f)))
}

/// What a digit shows, for a person: the mark, or the names of its bars.
pub fn mark(bars: u8) -> String {
    let shown = bars & 0x7f;
    let point = if bars & 0x80 == 0 { "" } else { "." };
    let found = MARKS.iter().find(|(_, ways)| ways.contains(&shown));
    if let Some((mark, _)) = found {
        return format!("{mark}{point}");
    }
    let lit = "ABCDEFG".chars().enumerate();
    let lit = lit.filter(|(n, _)| shown >> n & 1 == 1);
    lit.map(|(_, name)| name).collect::<String>() + point
}

/// What is read on all of these digits together, by which of their lights are
/// lit. What is no mark is a `?`.
pub fn text(digits: &[Digit], is_lit: impl Fn(usize) -> bool) -> String {
    let mut text = String::new();
    for digit in digits {
        match digit {
            Digit::Colon(light) => text.extend(is_lit(*light).then_some(':')),
            Digit::Bars(lights) => {
                let bar =
                    |(n, light): (usize, &Option<usize>)| u8::from(light.is_some_and(&is_lit)) << n;
                let bars: u8 = lights.iter().enumerate().map(bar).sum();
                text.push(letter(bars & 0x7f));
                text.extend((bars & 0x80 != 0).then_some('.'));
            }
        }
    }
    text
}

fn letter(bars: u8) -> char {
    let usual = MARKS.iter().find(|(_, ways)| ways[0] == bars);
    let letter = || LETTERS.iter().find(|(_, way)| *way == bars);
    let other = || MARKS.iter().find(|(_, ways)| ways.contains(&bars));
    usual
        .map(|(mark, _)| *mark)
        .or_else(|| letter().map(|(mark, _)| *mark))
        .or_else(|| other().map(|(mark, _)| *mark))
        .unwrap_or('?')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_digit_is_known_by_any_way_of_drawing_it() {
        for (bars, text, is) in [
            (0x4f, "3", true),
            (0x7c, "6", true),
            (0x7d, "6", true),
            (0xcf, "3.", true),
            (0xcf, "3", false),
            (0x4f, "3.", false),
            (0x00, "", true),
            (0x80, ".", true),
            (0x40, "-", true),
            (0x40, "8", false),
        ] {
            assert_eq!(is_mark(bars, text), is, "{bars:x} {text:?}");
        }
        assert_eq!(mark(0xcf), "3.");
        assert_eq!(mark(0x01), "A");
    }

    #[test]
    fn several_digits_are_read_as_one_text() {
        // Four digits of eight lights in a row, with a colon after the second.
        let bars = |digit: usize| Digit::Bars(std::array::from_fn(|n| Some(digit * 8 + n)));
        let digits = [bars(0), bars(1), Digit::Colon(32), bars(2), bars(3)];
        let read = |shown: [u8; 4], colon: bool| {
            text(&digits, |light| match light {
                32 => colon,
                _ => shown[light / 8] >> (light % 8) & 1 == 1,
            })
        };
        assert_eq!(read([0x06, 0x5b, 0x4f, 0x66], true), "12:34");
        assert_eq!(read([0x00, 0x40, 0xed, 0x3f], false), " -5.0");
        assert_eq!(read([0x76, 0x79, 0x38, 0x73], false), "HELP");
        assert_eq!(read([0x67, 0x7c, 0x01, 0x00], false), "9B? ");
        // One with no point has nothing to light there.
        let plain = Digit::Bars(std::array::from_fn(|n| (n < 7).then_some(n)));
        assert_eq!(text(&[plain], |_| true), "8");
    }
}
