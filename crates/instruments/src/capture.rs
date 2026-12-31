//! Several lines recorded together.

mod past;

use protobench_contracts::Time;
use protobench_core::Moment;

use crate::line::{Edge, Line, Reader};

/// How many changes are kept at most, of all the lines together: 32 megabytes.
/// Past that the oldest go, from every line up to the same instant. What is set
/// aside when a run goes back takes as much again at most.
pub const MOST_EDGES: usize = 1 << 21;

/// Lines recorded together, on one clock.
#[derive(Debug, Clone)]
pub struct Capture {
    names: Vec<String>,
    lines: Vec<Line>,
    readers: Vec<Reader>,
    /// What the lines did after now, as far as it is known: the run went back.
    later: Vec<Line>,
    turns: u64,
    most: usize,
    has_lost: bool,
}

impl Capture {
    /// Begins to record lines, called by these names, from an instant on.
    pub fn new(names: Vec<String>, from: Time) -> Self {
        let from = from.as_ps();
        let line = Line {
            from,
            until: from,
            ..Line::default()
        };
        Self {
            lines: vec![line; names.len()],
            readers: vec![Reader::default(); names.len()],
            names,
            later: Vec::new(),
            turns: 0,
            most: MOST_EDGES,
            has_lost: false,
        }
    }

    /// Takes in what a probe on each of the lines saw up to `until`, in the
    /// order of the lines.
    pub fn take(&mut self, seen: &[Vec<Moment>], until: Time) {
        let readers = self.readers.iter_mut().zip(seen);
        for (line, (reader, seen)) in self.lines.iter_mut().zip(readers) {
            for moment in seen {
                reader.take(moment, |edge| put(line, edge));
            }
        }
        for line in &mut self.lines {
            line.until = line.until.max(until.as_ps());
        }
        self.keep_to_the_limit();
    }

    /// One more line from now on. Of before nothing is known.
    pub fn add(&mut self, name: String) {
        for lines in [&mut self.lines, &mut self.later] {
            if let Some((from, until)) = lines.first().map(|line| (line.from, line.until)) {
                lines.push(Line {
                    from,
                    until,
                    ..Line::default()
                });
            }
        }
        self.readers.push(Reader::default());
        self.names.push(name);
    }

    /// Lets go of a line, and of what it did.
    pub fn remove(&mut self, line: usize) {
        if line < self.lines.len() {
            self.lines.remove(line);
            self.readers.remove(line);
            self.names.remove(line);
        }
        if line < self.later.len() {
            self.later.remove(line);
        }
    }

    /// What it is called, in the order of the lines.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The lines.
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    /// From when to when they are known.
    pub fn range(&self) -> (u64, u64) {
        let first = self.lines.first();
        first.map_or((0, 0), |line| (line.from, line.until))
    }

    /// Whether so much went by that its beginning is gone.
    pub fn has_lost(&self) -> bool {
        self.has_lost
    }

    /// Lets go of what was before an instant, which nobody will ask for.
    pub fn forget(&mut self, before: u64) {
        for line in &mut self.lines {
            line.forget(before);
        }
    }

    /// The change nearest to an instant on any of the lines, up to `reach`
    /// away: where a cursor that is let go of there snaps to.
    pub fn snap(&self, at: u64, reach: u64) -> Option<u64> {
        let nearest = self.lines.iter().filter_map(|line| line.nearest(at));
        let near = nearest.filter(|to| to.abs_diff(at) <= reach);
        near.min_by_key(|to| to.abs_diff(at))
    }

    fn keep_to_the_limit(&mut self) {
        let count = |lines: &[Line]| lines.iter().map(|line| line.edges.len()).sum::<usize>();
        if count(&self.lines) <= self.most {
            return;
        }
        self.has_lost = true;
        // A quarter at a time: moving the rest down for each one that comes
        // would cost more than all else.
        while count(&self.lines) > self.most / 4 * 3 {
            let busiest = self.lines.iter().max_by_key(|line| line.edges.len());
            let cut = busiest.and_then(|line| line.edges.get(line.edges.len() / 4));
            let Some(at) = cut.map(|edge| edge.at) else {
                return;
            };
            self.forget(at);
        }
    }
}

/// Writes a change down. What a line is at when it begins to be known is no
/// change, and of two at one instant the last is what it became.
fn put(line: &mut Line, edge: Edge) {
    if edge.at <= line.from {
        line.first = edge.to;
        return;
    }
    let Some(last) = line.edges.last_mut().filter(|last| last.at == edge.at) else {
        line.edges.push(edge);
        return;
    };
    last.to = edge.to;
    let before = line.edges.len().checked_sub(2);
    let before = before.map_or(line.first, |n| line.edges[n].to);
    if before == edge.to {
        line.edges.pop();
    }
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Volt;

    use super::*;
    use crate::Level;

    fn moment(at: u64, before: f64, after: f64) -> Moment {
        Moment {
            at: Time::from_ps(at),
            before: Some(Volt(before)),
            after: Some(Volt(after)),
        }
    }

    /// Goes up and down every `step`, from the start.
    fn clock(from: u64, count: u64, step: u64) -> Vec<Moment> {
        let turn = |n: u64| {
            let (before, after) = if n % 2 == 0 { (0.0, 5.0) } else { (5.0, 0.0) };
            moment(from + n * step, before, after)
        };
        (1..=count).map(turn).collect()
    }

    fn two() -> Capture {
        Capture::new(vec!["D13".to_owned(), "D11".to_owned()], Time::ZERO)
    }

    #[test]
    fn what_it_is_at_when_it_begins_is_no_change() {
        let mut capture = two();
        let seen = [vec![moment(0, 5.0, 5.0), moment(40, 5.0, 0.0)], Vec::new()];
        capture.take(&seen, Time::from_ps(100));
        let [one, other] = capture.lines() else {
            panic!("two lines")
        };
        assert_eq!((one.first(), one.edges().len()), (Level::High, 1));
        assert_eq!((other.first(), other.edges().len()), (Level::Open, 0));
        assert_eq!(capture.range(), (0, 100));
    }

    #[test]
    fn a_line_joins_and_leaves_also_what_is_set_aside() {
        let mut capture = two();
        capture.take(&[clock(0, 8, 10), Vec::new()], Time::from_ps(100));
        capture.go_to(Time::from_ps(55));
        capture.add("A0".to_owned());
        capture.remove(1);
        assert_eq!(capture.names(), ["D13", "A0"]);
        capture.go_to(Time::from_ps(100));
        let [clock, new] = capture.lines() else {
            panic!("two lines")
        };
        assert_eq!((clock.edges().len(), clock.until()), (8, 100));
        assert_eq!((new.level(80), new.until()), (Level::Open, 100));
    }

    #[test]
    fn it_is_the_same_however_it_is_cut() {
        let all = clock(0, 40, 7);
        let mut whole = two();
        whole.take(&[all.clone(), all.clone()], Time::from_ps(400));
        let mut cut = two();
        for part in all.chunks(3) {
            let until = part[part.len() - 1].at;
            cut.take(&[part.to_vec(), part.to_vec()], until);
        }
        cut.take(&[Vec::new(), Vec::new()], Time::from_ps(400));
        assert_eq!(whole.lines(), cut.lines());
        assert_eq!(whole.lines()[0].edges().len(), 40);
    }

    #[test]
    fn what_came_back_at_the_same_instant_did_not_change() {
        let mut capture = two();
        let seen = [vec![moment(0, 0.0, 0.0), moment(9, 0.0, 5.0)], Vec::new()];
        capture.take(&seen, Time::from_ps(9));
        // A finger on a button, at the very instant the last run ended.
        let seen = [vec![moment(9, 5.0, 0.0)], Vec::new()];
        capture.take(&seen, Time::from_ps(20));
        assert_eq!(capture.lines()[0].edges(), []);
        assert_eq!(capture.lines()[0].level(15), Level::Low);
    }

    #[test]
    fn it_takes_no_more_room_however_long_it_runs() {
        let mut capture = two();
        capture.most = 1_000;
        let mut from = 0;
        for _ in 0..50 {
            let slow = clock(from, 2, 500);
            let fast = clock(from, 100, 10);
            from += 1_000;
            capture.take(&[fast, slow], Time::from_ps(from));
        }
        let (since, until) = capture.range();
        assert!(capture.has_lost() && since > 0);
        assert_eq!(until, 50_000);
        let count: usize = capture.lines().iter().map(|l| l.edges().len()).sum();
        assert!((500..=1_000).contains(&count), "{count}");
        // Every line is known from the same instant.
        assert!(capture.lines().iter().all(|line| line.from() == since));
        assert_eq!(capture.lines()[0].level(until - 5), Level::Low);
        assert_eq!(capture.lines()[0].level(until), Level::High);
    }

    #[test]
    fn a_cursor_snaps_to_the_nearest_change_of_any_line() {
        let mut capture = two();
        capture.take(&[clock(0, 2, 100), clock(0, 2, 130)], Time::from_ps(500));
        assert_eq!(capture.snap(112, 20), Some(100));
        assert_eq!(capture.snap(120, 20), Some(130));
        assert_eq!(capture.snap(350, 20), None);
    }
}
