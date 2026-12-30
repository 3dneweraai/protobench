//! Sending what was agreed, without anyone waiting for it, and giving up
//! without a word when it does not go.

use crate::{Address, Agreed};

/// How many reports a session sends at most: something that breaks over and
/// over is told of enough by then.
const MOST: usize = 8;

/// What is posted, and where to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parcel {
    /// Where it goes.
    pub url: String,
    /// What it is. A browser is to send it as `text/plain`, which Sentry
    /// takes and no server has to be asked about first.
    pub body: Vec<u8>,
}

/// What came of a parcel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It arrived, and this is the status that was answered.
    Answered(u16),
    /// It did not arrive.
    Offline,
}

/// What carries a parcel: a thread on a desktop, `fetch` in a browser. It
/// makes nobody wait.
pub trait Line {
    /// Sends one. It is only given another after the outcome of this one.
    fn send(&mut self, parcel: Parcel);
    /// What came of it, once, when that is known.
    fn take(&mut self) -> Option<Outcome>;
}

/// What sends reports, when there is an address to send them to.
#[allow(missing_debug_implementations)] // Nor has a line one.
pub struct Post {
    address: Option<Address>,
    line: Box<dyn Line>,
    is_busy: bool,
    sent: usize,
}

impl Post {
    /// One that sends to what this build was given, if it was given any.
    pub fn new(address: Option<&str>, line: Box<dyn Line>) -> Self {
        Self {
            address: address.and_then(Address::read),
            line,
            is_busy: false,
            sent: 0,
        }
    }

    /// Whether there is anywhere to send a report to.
    pub fn has_address(&self) -> bool {
        self.address.is_some()
    }

    /// Whether it would send a report now. With no address it never does; it
    /// sends one at a time, and only so many.
    pub fn is_open(&self) -> bool {
        self.address.is_some() && !self.is_busy && self.sent < MOST
    }

    /// Sends a report the person agreed to. Answers whether it is on its way.
    pub fn send(&mut self, agreed: &Agreed) -> bool {
        let Some(address) = self.address.as_ref().filter(|_| self.is_open()) else {
            return false;
        };
        let parcel = address.parcel(agreed);
        self.is_busy = true;
        self.sent += 1;
        self.line.send(parcel);
        true
    }

    /// Whether the one that was on its way was taken, once, when that is
    /// known. After Sentry says it had enough, nothing else is sent.
    pub fn take(&mut self) -> Option<bool> {
        let outcome = self.line.take()?;
        self.is_busy = false;
        if outcome == Outcome::Answered(429) {
            self.sent = MOST;
        }
        Some(matches!(outcome, Outcome::Answered(200..=299)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Broke, Facts, Recorder, What, fake::Pretend};

    const ADDRESS: &str = "https://0a1b@sentry.example.com/77";

    fn agreed() -> Agreed {
        let broke = Broke {
            what: What::Stopped,
            message: "it broke",
            is_written: true,
            place: None,
            trace: None,
        };
        let report = Recorder::new(Facts::default()).report([5; 16], &broke);
        report.agreed(Vec::new())
    }

    #[test]
    fn with_no_address_nothing_is_ever_sent() {
        for none in [None, Some(""), Some("not an address")] {
            let line = Pretend::default();
            let mut post = Post::new(none, Box::new(line.clone()));
            assert!(!post.is_open());
            assert!(!post.send(&agreed()));
            assert_eq!(post.take(), None);
            assert_eq!(line.sent(), []);
        }
    }

    #[test]
    fn one_goes_at_a_time_to_where_the_address_says() {
        let line = Pretend::default();
        let mut post = Post::new(Some(ADDRESS), Box::new(line.clone()));
        let one = agreed();
        assert!(post.send(&one));
        assert!(!post.is_open() && !post.send(&one));
        assert_eq!(post.take(), Some(true));
        assert_eq!(post.take(), None);
        assert!(post.send(&agreed()));
        let sent = line.sent();
        assert_eq!(sent.len(), 2);
        let there = "https://sentry.example.com/api/77/envelope/?";
        assert!(sent[0].url.starts_with(there), "{}", sent[0].url);
        assert_eq!(sent[0].body, one.envelope());
    }

    #[test]
    fn with_no_network_it_gives_up_and_can_be_asked_again() {
        let line = Pretend::default();
        let mut post = Post::new(Some(ADDRESS), Box::new(line.clone()));
        line.answers(Outcome::Offline);
        assert!(post.send(&agreed()));
        assert_eq!(post.take(), Some(false));
        assert!(post.is_open());
    }

    #[test]
    fn it_stops_when_sentry_had_enough_and_after_so_many() {
        let line = Pretend::default();
        let mut post = Post::new(Some(ADDRESS), Box::new(line.clone()));
        line.answers(Outcome::Answered(429));
        assert!(post.send(&agreed()));
        assert_eq!(post.take(), Some(false));
        assert!(!post.is_open() && !post.send(&agreed()));

        let line = Pretend::default();
        let mut post = Post::new(Some(ADDRESS), Box::new(line.clone()));
        for _ in 0..MOST + 5 {
            post.send(&agreed());
            post.take();
        }
        assert_eq!(line.sent().len(), MOST);
    }
}
