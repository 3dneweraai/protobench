//! A line that sends nothing and keeps what it was given, for tests.

use std::{cell::RefCell, rc::Rc};

use crate::{Line, Outcome, Parcel};

#[derive(Debug)]
struct Kept {
    sent: Vec<Parcel>,
    answer: Outcome,
    waiting: Option<Outcome>,
}

/// It answers at once, that all went well unless it is told otherwise. Every
/// clone is the same one: a test keeps one end and hands over the other.
#[derive(Debug, Clone)]
pub struct Pretend(Rc<RefCell<Kept>>);

impl Default for Pretend {
    fn default() -> Self {
        Self(Rc::new(RefCell::new(Kept {
            sent: Vec::new(),
            answer: Outcome::Answered(200),
            waiting: None,
        })))
    }
}

impl Pretend {
    /// All it was given.
    pub fn sent(&self) -> Vec<Parcel> {
        self.0.borrow().sent.clone()
    }

    /// What comes of whatever it is given from now on.
    pub fn answers(&self, outcome: Outcome) {
        self.0.borrow_mut().answer = outcome;
    }
}

impl Line for Pretend {
    fn send(&mut self, parcel: Parcel) {
        let mut kept = self.0.borrow_mut();
        kept.waiting = Some(kept.answer);
        kept.sent.push(parcel);
    }

    fn take(&mut self) -> Option<Outcome> {
        self.0.borrow_mut().waiting.take()
    }
}
