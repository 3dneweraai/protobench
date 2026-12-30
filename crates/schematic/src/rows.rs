//! Which row each thing goes in: numbers that are so far from each other at
//! least, and the smallest there are.

use std::collections::VecDeque;

/// One of the numbers.
pub(crate) type Row = usize;

/// One is after another by at least so much.
#[derive(Debug, Clone, Copy)]
struct After {
    row: Row,
    by: i32,
}

/// The rows, and what is asked of them.
#[derive(Debug, Default)]
pub(crate) struct Rows {
    at: Vec<i32>,
    /// What has to come after each.
    next: Vec<Vec<After>>,
}

impl Rows {
    /// One more, that nothing is asked of yet.
    pub(crate) fn add(&mut self) -> Row {
        self.at.push(0);
        self.next.push(Vec::new());
        self.at.len() - 1
    }

    /// Where it is, with all that was asked so far.
    pub(crate) fn at(&self, row: Row) -> i32 {
        self.at[row]
    }

    /// Asks for `second` to come after `first` by `by` at least. What cannot
    /// be, with all that was asked before, is not asked, and answers `false`.
    pub(crate) fn after(&mut self, first: Row, second: Row, by: i32) -> bool {
        self.ask(&[(first, second, by)])
    }

    /// Asks for `second` to be exactly `by` after `first`.
    pub(crate) fn exactly(&mut self, first: Row, second: Row, by: i32) -> bool {
        self.ask(&[(first, second, by), (second, first, -by)])
    }

    fn ask(&mut self, asked: &[(Row, Row, i32)]) -> bool {
        let before = self.at.clone();
        for &(first, row, by) in asked {
            self.next[first].push(After { row, by });
        }
        // No row can be further than the longest way through all of them. One
        // that is goes around in a circle, and would for ever.
        let longest = |all: &Vec<After>| all.iter().map(|after| after.by.abs()).max();
        let most: i32 = self.next.iter().filter_map(longest).sum();
        let mut moved: VecDeque<Row> = asked.iter().map(|(first, ..)| *first).collect();
        while let Some(first) = moved.pop_front() {
            for n in 0..self.next[first].len() {
                let After { row, by } = self.next[first][n];
                let least = self.at[first] + by;
                if self.at[row] >= least {
                    continue;
                }
                if least > most {
                    self.at = before;
                    for (first, ..) in asked {
                        self.next[*first].pop();
                    }
                    return false;
                }
                self.at[row] = least;
                moved.push_back(row);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_as_near_as_they_can_be() {
        let mut rows = Rows::default();
        let [a, b, c] = [(); 3].map(|()| rows.add());
        assert!(rows.after(a, b, 3));
        assert!(rows.after(b, c, 2));
        assert_eq!([a, b, c].map(|row| rows.at(row)), [0, 3, 5]);
        // One that is held at another pulls what is around it.
        let d = rows.add();
        assert!(rows.after(d, b, 7));
        assert_eq!([a, b, c, d].map(|row| rows.at(row)), [0, 7, 9, 0]);
    }

    #[test]
    fn what_cannot_be_is_refused_and_changes_nothing() {
        let mut rows = Rows::default();
        let [a, b, c] = [(); 3].map(|()| rows.add());
        assert!(rows.after(a, b, 3));
        assert!(rows.after(b, c, 2));
        assert!(!rows.exactly(a, c, 4));
        assert!(!rows.after(c, a, 0));
        assert_eq!([a, b, c].map(|row| rows.at(row)), [0, 3, 5]);
        assert!(rows.exactly(a, c, 9));
        assert_eq!([a, b, c].map(|row| rows.at(row)), [0, 3, 9]);
        assert!(!rows.after(a, b, 8));
        assert_eq!(rows.at(b), 3);
    }
}
