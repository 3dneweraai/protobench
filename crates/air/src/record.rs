//! What is kept of what went by, for whoever looks at it later.

use std::collections::VecDeque;

/// How many of each kind of thing are kept in a record: past them, the oldest
/// is let go.
pub const RECORDS: usize = 1000;

/// Writes one more in a record.
pub(crate) fn record<T>(all: &mut VecDeque<T>, one: T) {
    if all.len() == RECORDS {
        all.pop_front();
    }
    all.push_back(one);
}
