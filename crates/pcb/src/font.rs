//! The letters that are printed on a board, each a few lines, as a machine
//! that draws with one pen makes them. They are of this repository: the ones
//! KiCad writes with come under another license.

use crate::shape::{At, Length};

/// How high a letter is: no factory prints a smaller one for sure.
pub(crate) const HIGH: Length = 10_200;
/// How thick its lines are.
pub(crate) const THICK: Length = 1_500;
/// A letter is drawn on a grid, six squares high and four wide.
const SQUARE: Length = HIGH / 6;
/// From one letter to the next.
const NEXT: Length = 6 * SQUARE;

/// Each letter, and its lines: places on the grid, across and down, one line
/// ending where there is a space.
const LETTERS: &[(char, &str)] = &[
    ('A', "0602204246 0444"),
    ('B', "00063645433303 0030413233"),
    ('C', "4130100105163645"),
    ('D', "0006264442200000"),
    ('E', "40000646 0333"),
    ('F', "400006 0333"),
    ('G', "413010010516364543 4323"),
    ('H', "0006 4046 0343"),
    ('I', "1030 2026 1636"),
    ('J', "4045361605"),
    ('K', "0006 4003 1346"),
    ('L', "000646"),
    ('M', "0600234046"),
    ('N', "06004640"),
    ('O', "100105163645413010"),
    ('P', "06003041423303"),
    ('Q', "100105163645413010 2446"),
    ('R', "06003041423303 2346"),
    ('S', "4130100102133344453616"),
    ('T', "0040 2026"),
    ('U', "000516364540"),
    ('V', "002640"),
    ('W', "0016233640"),
    ('X', "0046 4006"),
    ('Y', "002340 2326"),
    ('Z', "00400646"),
    ('0', "100105163645413010 0541"),
    ('1', "022026 1636"),
    ('2', "011030414206 0646"),
    ('3', "011030414233 1333 3344453616 1605"),
    ('4', "36300444"),
    ('5', "4000023243453616 1605"),
    ('6', "3010010516364544330304"),
    ('7', "004016"),
    ('8', "1001021333444536160504133342413010"),
    ('9', "0516364541301001021343"),
    ('+', "2125 0343"),
    ('-', "0343"),
    ('.', "2526"),
    (',', "2516"),
    (':', "2223 2526"),
    ('/', "0640"),
    ('(', "30212536"),
    (')', "10212516"),
    ('=', "0242 0444"),
    ('<', "400346"),
    ('>', "004306"),
    ('%', "0640 0011 3546"),
    ('#', "1016 3036 0242 0444"),
    ('_', "0646"),
    ('!', "2023 2526"),
    ('?', "01103041422324 2526"),
    ('*', "2125 0244 0442"),
    ('\'', "2022"),
    ('&', "4611103031 3105 0516 1644"),
];

/// How wide words are, in one line.
pub(crate) fn width(words: &str) -> Length {
    let count = Length::try_from(words.chars().count()).unwrap_or(Length::MAX / NEXT);
    // The last one leaves no room after it, and its lines are as thick as any.
    (count * NEXT - 2 * SQUARE + THICK).max(0)
}

/// The lines of words around their middle, reading to the right.
pub(crate) fn lines(words: &str) -> Vec<(At, At)> {
    let mut all = Vec::new();
    let mut x = (THICK - width(words)) / 2;
    for letter in words.chars().map(plain) {
        for line in shape(letter).split(' ') {
            let mut places = line
                .bytes()
                .map(|digit| Length::from(digit.wrapping_sub(b'0')));
            let mut last: Option<At> = None;
            while let (Some(across), Some(down)) = (places.next(), places.next()) {
                let at = At::new(x + across * SQUARE, down * SQUARE - HIGH / 2);
                all.extend(last.map(|last| (last, at)));
                last = Some(at);
            }
        }
        x += NEXT;
    }
    all
}

fn shape(letter: char) -> &'static str {
    let found = LETTERS.iter().find(|(own, _)| *own == letter);
    found.map_or("", |(_, lines)| *lines)
}

/// The letter that is printed for one: a capital, with no accent. A space for
/// what there is no letter for.
fn plain(letter: char) -> char {
    let letter = letter.to_uppercase().next().unwrap_or(letter);
    match letter {
        'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'A',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
        'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
        'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
        'Ç' => 'C',
        'Ñ' => 'N',
        letter if shape(letter).is_empty() => ' ',
        letter => letter,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_is_inside_of_its_own_place() {
        for (letter, shape) in LETTERS {
            for line in shape.split(' ') {
                assert!(
                    line.len() >= 4 && line.len().is_multiple_of(2),
                    "{letter} {line}"
                );
                let digits = line.as_bytes().chunks(2);
                for place in digits {
                    assert!(place[0] <= b'4' && place[1] <= b'6', "{letter} {line}");
                }
            }
            assert_eq!(
                lines(&letter.to_string()),
                lines(&letter.to_lowercase().to_string())
            );
        }
        for letter in ('A'..='Z').chain('0'..='9') {
            assert!(!shape(letter).is_empty(), "{letter}");
        }
    }

    #[test]
    fn words_are_around_their_middle() {
        let all = lines("HH");
        let left = all
            .iter()
            .map(|(one, other)| one.x.min(other.x))
            .min()
            .unwrap();
        let right = all
            .iter()
            .map(|(one, other)| one.x.max(other.x))
            .max()
            .unwrap();
        assert_eq!(left, -right);
        assert_eq!(right - left + THICK, width("HH"));
        assert_eq!(lines("É"), lines("E"));
        assert_eq!(lines("灯 "), []);
    }
}
