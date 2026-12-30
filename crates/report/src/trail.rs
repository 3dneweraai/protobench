//! What the person did last, and what the app runs on: what a report is made
//! of besides the fault itself.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError},
    time::Duration,
};

use web_time::{Instant, SystemTime, UNIX_EPOCH};

use crate::{
    Broke, Did, Facts, Report, SAW,
    scrub::{Scrub, short},
};

/// How many of the last things a person did are kept.
const LAST: usize = 40;

/// Something the person did, by names that are written in the code.
#[derive(Debug, Clone, Copy)]
struct Note {
    what: &'static str,
    which: &'static str,
    at: Duration,
    times: u32,
}

#[derive(Debug)]
struct Seen {
    began: Instant,
    notes: VecDeque<Note>,
    facts: Facts,
    private: Vec<String>,
}

/// Keeps what goes in a report, for when there is one. It is cheap to clone,
/// and every clone is the same one: the window tells it things, and whatever
/// catches a fault makes the report.
#[derive(Debug, Clone)]
pub struct Recorder(Arc<Mutex<Seen>>);

impl Recorder {
    /// One that runs on this, and has seen nothing yet.
    pub fn new(facts: Facts) -> Self {
        Self(Arc::new(Mutex::new(Seen {
            began: Instant::now(),
            notes: VecDeque::new(),
            facts,
            private: Vec::new(),
        })))
    }

    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The same without waiting for long: what panics may be holding it.
    fn seen_soon(&self) -> Option<MutexGuard<'_, Seen>> {
        for _ in 0..100 {
            match self.0.try_lock() {
                Ok(seen) => return Some(seen),
                Err(TryLockError::Poisoned(seen)) => return Some(seen.into_inner()),
                Err(TryLockError::WouldBlock) => std::thread::yield_now(),
            }
        }
        None
    }

    /// The person did something: `placed a part`, and which one, `led`, or
    /// nothing. Both are written in the code, so neither can be something the
    /// person wrote.
    pub fn note(&self, what: &'static str, which: &'static str) {
        let mut seen = self.seen();
        let at = seen.began.elapsed();
        if let Some(last) = seen.notes.back_mut()
            && (last.what, last.which) == (what, which)
        {
            last.at = at;
            last.times = last.times.saturating_add(1);
            return;
        }
        if seen.notes.len() >= LAST {
            seen.notes.pop_front();
        }
        seen.notes.push_back(Note {
            what,
            which,
            at,
            times: 1,
        });
    }

    /// Changes what is known of what the app runs on.
    pub fn learn(&self, change: impl FnOnce(&mut Facts)) {
        change(&mut self.seen().facts);
    }

    /// Names what is the person's own, in place of what was named before: the
    /// account, the project, its parts, the folder of the person. Wherever
    /// one of these would be in a report, it is taken out.
    pub fn hide(&self, private: Vec<String>) {
        self.seen().private = private;
    }

    /// The report of something that broke now. `id` is drawn at random, to
    /// tell it from any other. It waits for nothing, so whatever panics can
    /// ask for it.
    pub fn report(&self, id: [u8; 16], broke: &Broke<'_>) -> Report {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let made = now.map_or(0.0, |since| since.as_secs_f64());
        let Some(seen) = self.seen_soon() else {
            // What is private is not known: the message stays out of it.
            return Report::new(id, made, &Facts::default(), None, broke, Vec::new());
        };
        let elapsed = seen.began.elapsed();
        let did = seen.notes.iter().map(|note| Did {
            ago: tenths(elapsed.saturating_sub(note.at)),
            what: match note.which {
                "" => note.what.to_owned(),
                which => short(&format!("{}: {which}", note.what), 120),
            },
            times: note.times,
        });
        let did = did.collect();
        let scrub = Scrub::new(&seen.private);
        Report::new(id, made, &seen.facts, Some(&scrub), broke, did)
    }

    /// Puts in a report what the person wrote of it, in place of what was
    /// there. It is theirs to say, and goes as they wrote it, but for keys and
    /// the folders of the person.
    pub fn tell(&self, report: &mut Report, saw: &str) {
        let scrub = Scrub::new(&self.seen().private);
        report.saw = short(&scrub.told(saw), SAW);
    }
}

/// Seconds, to the tenth.
fn tenths(time: Duration) -> f64 {
    (time.as_secs_f64() * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::What;

    const BROKE: Broke<'static> = Broke {
        what: What::Stopped,
        message: "it broke",
        is_written: true,
        place: None,
        trace: None,
    };

    fn did(recorder: &Recorder) -> Vec<(String, u32)> {
        let report = recorder.report([0; 16], &BROKE);
        let did = report.did.into_iter();
        did.map(|did| (did.what, did.times)).collect()
    }

    #[test]
    fn the_last_things_done_are_kept_in_order_and_the_same_one_once() {
        let recorder = Recorder::new(Facts::default());
        assert_eq!(did(&recorder), []);
        recorder.note("placed a part", "led");
        recorder.note("clicked on", "the bench");
        recorder.note("clicked on", "the bench");
        recorder.clone().note("started the run", "");
        let told = [
            ("placed a part: led".to_owned(), 1),
            ("clicked on: the bench".to_owned(), 2),
            ("started the run".to_owned(), 1),
        ];
        assert_eq!(did(&recorder), told);
    }

    #[test]
    fn no_more_than_the_last_few_dozen_are_kept() {
        let recorder = Recorder::new(Facts::default());
        for _ in 0..LAST {
            recorder.note("turned a part", "");
            recorder.note("took a part away", "");
        }
        recorder.note("opened", "the oscilloscope");
        let did = did(&recorder);
        assert_eq!(did.len(), LAST);
        assert_eq!(did.last().unwrap().0, "opened: the oscilloscope");
    }

    #[test]
    fn a_fault_while_it_is_being_told_something_is_still_reported_with_no_message() {
        let recorder = Recorder::new(Facts::default());
        recorder.note("started the run", "");
        let held = recorder.0.lock().unwrap();
        let report = recorder.report([0; 16], &BROKE);
        assert_eq!(report.did, []);
        assert_eq!(report.fault.message, "");
        drop(held);
        assert_eq!(did(&recorder).len(), 1);
    }

    #[test]
    fn a_thread_that_panicked_while_telling_it_something_stops_nothing() {
        let recorder = Recorder::new(Facts::default());
        let other = recorder.clone();
        let broke = std::thread::spawn(move || other.learn(|_| panic!("on purpose")));
        assert!(broke.join().is_err());
        recorder.note("started the run", "");
        assert_eq!(did(&recorder).len(), 1);
    }
}
