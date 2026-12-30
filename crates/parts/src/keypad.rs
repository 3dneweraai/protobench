//! A membrane keypad of four rows of four keys, the kind that comes in a kit.
//!
//! It has no chip in it. Eight wires come out, one for each row and one for
//! each column, and a key held down joins its row to its column and nothing
//! else. A program finds a key by pulling one row low at a time and looking
//! at which column follows.
//!
//! With three keys held at the corners of a rectangle the fourth corner
//! reads as held too: its row reaches its column the long way around,
//! through the other three. Nothing in the keypad stops that.

use protobench_contracts::{Ohm, Unfit, Value};

/// Which keys of a keypad are held down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Keys(u16);

impl Value for Keys {
    fn to_state(&self, to: &mut Vec<u8>) {
        self.0.to_state(to);
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        u16::from_state(from).map(Self)
    }
}

impl Keys {
    /// How many keys there are.
    pub const COUNT: usize = 16;
    /// How many of them in a row.
    pub const ACROSS: usize = 4;
    /// What is printed on each, row after row from the top.
    pub const NAMES: [char; Self::COUNT] = [
        '1', '2', '3', 'A', '4', '5', '6', 'B', '7', '8', '9', 'C', '*', '0', '#', 'D',
    ];
    /// What a key held down is between its row and its column: the carbon
    /// of a membrane, far more than a button's metal.
    pub const CONTACT: Ohm = Ohm(100.0);

    /// The key with this printed on it. A letter goes in either case.
    pub fn named(name: char) -> Option<usize> {
        let name = name.to_ascii_uppercase();
        Self::NAMES.iter().position(|key| *key == name)
    }

    /// The wires a key joins: its row and its column, as the keypad's legs,
    /// which are the four rows from the top and then the four columns from
    /// the left.
    pub const fn wires(key: usize) -> (usize, usize) {
        (key / Self::ACROSS, Self::ACROSS + key % Self::ACROSS)
    }

    /// Holds a key down, or lets go of it. Says whether that changed
    /// anything.
    pub fn press(&mut self, key: usize, is_down: bool) -> bool {
        let before = self.0;
        if key < Self::COUNT {
            self.0 = self.0 & !(1 << key) | u16::from(is_down) << key;
        }
        self.0 != before
    }

    /// Whether a key is held.
    pub fn is_held(self, key: usize) -> bool {
        key < Self::COUNT && self.0 >> key & 1 == 1
    }

    /// The keys that are held, in the order they are printed.
    pub fn held(self) -> impl Iterator<Item = usize> {
        (0..Self::COUNT).filter(move |key| self.is_held(*key))
    }

    /// The keys a program reads as held: every one whose row reaches its
    /// column, by itself or through others that are held.
    #[must_use]
    pub fn read(self) -> Self {
        // Which wires each wire reaches, itself included.
        let mut reach: [u8; 8] = std::array::from_fn(|wire| 1 << wire);
        // Eight wires are joined in seven steps at most.
        for _ in 0..7 {
            for key in self.held() {
                let (row, column) = Self::wires(key);
                let both = reach[row] | reach[column];
                (reach[row], reach[column]) = (both, both);
            }
        }
        let reads = |key: &usize| {
            let (row, column) = Self::wires(*key);
            reach[row] >> column & 1 == 1
        };
        let all = (0..Self::COUNT).filter(reads);
        Self(all.fold(0, |all, key| all | 1 << key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holding(names: &str) -> Keys {
        let mut keys = Keys::default();
        for name in names.chars() {
            assert!(keys.press(Keys::named(name).unwrap(), true), "{name}");
        }
        keys
    }

    fn names(keys: Keys) -> String {
        keys.held().map(|key| Keys::NAMES[key]).collect()
    }

    #[test]
    fn its_keys_are_printed_as_a_phone_has_them_with_letters_down_the_right() {
        let rows: Vec<String> = Keys::NAMES
            .chunks(Keys::ACROSS)
            .map(|row| row.iter().collect())
            .collect();
        assert_eq!(rows, ["123A", "456B", "789C", "*0#D"]);
        assert_eq!(Keys::named('5'), Some(5));
        assert_eq!(Keys::named('d'), Keys::named('D'));
        assert_eq!(Keys::named('x'), None);
    }

    #[test]
    fn a_key_joins_its_row_to_its_column_and_the_rows_come_first() {
        // Legs 0 to 3 are the rows, and 4 to 7 the columns.
        assert_eq!(Keys::wires(Keys::named('1').unwrap()), (0, 4));
        assert_eq!(Keys::wires(Keys::named('A').unwrap()), (0, 7));
        assert_eq!(Keys::wires(Keys::named('8').unwrap()), (2, 5));
        assert_eq!(Keys::wires(Keys::named('*').unwrap()), (3, 4));
        assert_eq!(Keys::wires(Keys::named('D').unwrap()), (3, 7));
    }

    #[test]
    fn keys_are_held_and_let_go_one_by_one() {
        let mut keys = holding("5#");
        assert_eq!(names(keys), "5#");
        // Held twice is held once.
        assert!(!keys.press(Keys::named('5').unwrap(), true));
        assert!(keys.press(Keys::named('5').unwrap(), false));
        assert_eq!(names(keys), "#");
        // And there is no seventeenth.
        assert!(!keys.press(16, true));
        assert!(!keys.is_held(16));
    }

    #[test]
    fn one_or_two_keys_read_as_they_are() {
        for held in ["", "7", "12", "1D", "28", "A*"] {
            assert_eq!(names(holding(held).read()), held);
        }
    }

    #[test]
    fn three_at_the_corners_of_a_rectangle_read_as_four() {
        // 1 and 2 share a row, and 1 and 4 a column: 5 is the fourth corner.
        assert_eq!(names(holding("124").read()), "1245");
        assert_eq!(names(holding("3#D").read()), "3A#D");
        // Three in a row, or three that share nothing, add no other.
        assert_eq!(names(holding("123").read()), "123");
        assert_eq!(names(holding("16C").read()), "16C");
        // A chain of them reaches further still.
        assert_eq!(names(holding("1256").read()), "123456");
    }
}
