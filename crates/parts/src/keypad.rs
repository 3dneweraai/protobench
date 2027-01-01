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

/// Which keys of a part that has many are held down, by their places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Keys(u64);

impl Value for Keys {
    fn to_state(&self, to: &mut Vec<u8>) {
        self.0.to_state(to);
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        u64::from_state(from).map(Self)
    }
}

impl Keys {
    /// How many there can be.
    const MOST: usize = 64;
    /// How many a membrane has, and how many of them in a row.
    const COUNT: usize = 16;
    const ACROSS: usize = 4;
    /// What a key held down is between its row and its column: the carbon
    /// of a membrane, far more than a button's metal.
    pub const CONTACT: Ohm = Ohm(100.0);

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
        if key < Self::MOST {
            self.0 = self.0 & !(1 << key) | u64::from(is_down) << key;
        }
        self.0 != before
    }

    /// Whether a key is held.
    pub fn is_held(self, key: usize) -> bool {
        key < Self::MOST && self.0 >> key & 1 == 1
    }

    /// The keys that are held, in the order they are printed.
    pub fn held(self) -> impl Iterator<Item = usize> {
        (0..Self::MOST).filter(move |key| self.is_held(*key))
    }

    /// The keys of a membrane a program reads as held: every one whose row
    /// reaches its column, by itself or through others that are held.
    #[must_use]
    pub fn read(self) -> Self {
        // Which wires each wire reaches, itself included.
        let mut reach: [u8; 8] = std::array::from_fn(|wire| 1 << wire);
        // Eight wires are joined in seven steps at most.
        for _ in 0..7 {
            for key in self.held().filter(|key| *key < Self::COUNT) {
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

    const NAMES: &str = "123A456B789C*0#D";

    fn named(name: char) -> usize {
        NAMES.find(name).unwrap()
    }

    fn holding(names: &str) -> Keys {
        let mut keys = Keys::default();
        for name in names.chars() {
            assert!(keys.press(named(name), true), "{name}");
        }
        keys
    }

    fn names(keys: Keys) -> String {
        keys.held().map(|key| &NAMES[key..=key]).collect()
    }

    #[test]
    fn a_key_joins_its_row_to_its_column_and_the_rows_come_first() {
        // Legs 0 to 3 are the rows, and 4 to 7 the columns.
        assert_eq!(Keys::wires(named('1')), (0, 4));
        assert_eq!(Keys::wires(named('A')), (0, 7));
        assert_eq!(Keys::wires(named('8')), (2, 5));
        assert_eq!(Keys::wires(named('*')), (3, 4));
        assert_eq!(Keys::wires(named('D')), (3, 7));
    }

    #[test]
    fn keys_are_held_and_let_go_one_by_one() {
        let mut keys = holding("5#");
        assert_eq!(names(keys), "5#");
        // Held twice is held once.
        assert!(!keys.press(named('5'), true));
        assert!(keys.press(named('5'), false));
        assert_eq!(names(keys), "#");
        // And there are no more than it has room for.
        assert!(keys.press(63, true) && keys.is_held(63));
        assert!(!keys.press(64, true) && !keys.is_held(64));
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
