//! A recording of a run that goes back in time, and on again.

use protobench_contracts::Time;

use super::Capture;
use crate::line::{Edge, Level, Line, Reader};

/// Changes less than this apart, in picoseconds, are the same one. When a slow
/// slope goes by a level is found between two instants at which its voltage is
/// known, and a run that is done again from the middle knows it at others.
const SAME: u64 = 1_000_000;

impl Capture {
    /// The run goes on from another instant, before or after the one it was at.
    /// The lines are shown up to there, and nothing after: it did not happen
    /// yet.
    ///
    /// What was recorded after it is set aside, and shown again when the run
    /// goes forward to an instant it knows without doing again what is in
    /// between. When what was done again was not the same, it is let go of.
    /// Nothing is made up: on an instant of which nothing is known the
    /// recording begins again.
    ///
    /// It compares the two to tell. Who knows that it is the same run goes
    /// [`Capture::along_to`] it instead.
    pub fn go_to(&mut self, at: Time) {
        self.turn_to(at.as_ps(), true);
    }

    /// The same, in a run that is known to do again what it did: what is known
    /// of later is what comes, until [`Capture::forget_later`].
    pub fn along_to(&mut self, at: Time) {
        self.turn_to(at.as_ps(), false);
    }

    /// The run goes another way from here on: what was known of later will not
    /// come.
    pub fn forget_later(&mut self) {
        self.later.clear();
    }

    /// Lets go of all of it, and begins again at an instant.
    pub fn begin_at(&mut self, at: Time) {
        let at = at.as_ps();
        self.turns += 1;
        self.later.clear();
        self.lines.fill(nothing(at));
        self.readers.fill(Reader::at(Level::default()));
    }

    fn turn_to(&mut self, at: u64, compares: bool) {
        self.turns += 1;
        let Some((from, until)) = range(&self.lines) else {
            return;
        };
        let mut later = std::mem::take(&mut self.later);
        if let Some((again, end)) = range(&later) {
            if again <= until {
                let is_same = || is_same(&self.lines, &later, again.max(from), until);
                if end > until && (!compares || is_same()) {
                    join(&mut self.lines, &mut later);
                }
                later.clear();
            } else if again <= at {
                // Between the two is a time nobody saw.
                self.lines = std::mem::take(&mut later);
            }
        }

        let (from, until) = range(&self.lines).unwrap_or((at, at));
        let rest: Vec<Line> = if (from..=until).contains(&at) {
            self.lines.iter_mut().map(|line| cut(line, at)).collect()
        } else {
            let count = self.lines.len();
            std::mem::replace(&mut self.lines, vec![nothing(at); count])
        };
        if later.is_empty() && at < until {
            later = rest;
        }
        self.later = later;
        for (reader, line) in self.readers.iter_mut().zip(&self.lines) {
            *reader = Reader::at(line.level(at));
        }
    }

    /// How many times the run went to another instant. What was read off the
    /// lines before is to be read again.
    pub fn turns(&self) -> u64 {
        self.turns
    }
}

/// A line of which nothing is known yet.
fn nothing(at: u64) -> Line {
    Line {
        from: at,
        until: at,
        ..Line::default()
    }
}

/// From when to when lines are known, if there are any.
fn range(lines: &[Line]) -> Option<(u64, u64)> {
    lines.first().map(|line| (line.from, line.until))
}

/// Whether two recordings of the same lines are of the same run, between two
/// instants.
fn is_same(lines: &[Line], others: &[Line], from: u64, to: u64) -> bool {
    lines.iter().zip(others).all(|(line, other)| {
        let after = from.saturating_add(1);
        let (one, two) = (line.between(after, to), other.between(after, to));
        let mut both = one.iter().zip(two);
        one.len() == two.len()
            && line.level(to) == other.level(to)
            && both.all(|(a, b)| a.to == b.to && a.at.abs_diff(b.at) <= SAME)
    })
}

/// Adds to lines what others know after them.
fn join(lines: &mut [Line], later: &mut [Line]) {
    for (line, other) in lines.iter_mut().zip(later) {
        let (until, is) = (line.until, line.level(line.until));
        let mut known = other.edges.partition_point(|edge| edge.at <= until);
        let was = other.level(until);
        if was != is {
            // One of the two found a change a hair before this, and the other
            // a hair after: it is there once.
            let next = other.edges.get(known);
            if next.is_some_and(|edge| edge.to == is && edge.at - until <= SAME) {
                known += 1;
            } else {
                line.edges.push(Edge { at: until, to: was });
            }
        }
        line.edges.extend(other.edges.drain(known..));
        line.until = other.until;
    }
}

/// Ends a line at an instant, and answers what came after.
fn cut(line: &mut Line, at: u64) -> Line {
    let rest = Line {
        from: at,
        until: line.until,
        first: line.level(at),
        edges: line
            .edges
            .split_off(line.edges.partition_point(|edge| edge.at <= at)),
    };
    line.until = at;
    rest
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Volt;
    use protobench_core::Moment;

    use super::*;

    const US: u64 = 1_000_000;

    /// What a probe sees from one instant to another, in microseconds, of a line
    /// that turns every ten: how it is at the first, and each change.
    fn seen(from: u64, to: u64) -> Vec<Moment> {
        let volts = |at: u64| Some(Volt(if at / 10 % 2 == 1 { 5.0 } else { 0.0 }));
        let moment = |at: u64, before| Moment {
            at: Time::from_ps(at * US),
            before,
            after: volts(at),
        };
        let turns = (from + 1..=to).filter(|at| at.is_multiple_of(10));
        let turns = turns.map(|at| moment(at, volts(at - 1)));
        [moment(from, volts(from))]
            .into_iter()
            .chain(turns)
            .collect()
    }

    fn still(at: u64, volts: f64) -> Vec<Moment> {
        vec![Moment {
            at: Time::from_ps(at * US),
            before: Some(Volt(volts)),
            after: Some(Volt(volts)),
        }]
    }

    fn us(at: u64) -> Time {
        Time::from_ps(at * US)
    }

    fn begun(from: u64, to: u64) -> Capture {
        let mut capture = Capture::new(vec!["D2".to_owned()], us(from));
        capture.take(&[seen(from, to)], us(to));
        capture
    }

    /// The recording is what one that went straight there would be.
    fn is_as_of(capture: &Capture, from: u64, to: u64) {
        assert_eq!(capture.lines(), begun(from, to).lines(), "{from} to {to}");
    }

    #[test]
    fn what_was_after_is_not_shown_and_comes_back_with_its_time() {
        let mut capture = begun(0, 205);
        capture.go_to(us(52));
        is_as_of(&capture, 0, 52);
        assert_eq!(capture.turns(), 1);
        // On again at once, over what was not done again.
        capture.go_to(us(148));
        is_as_of(&capture, 0, 148);
        // Back once more, on for a while, and from there to the end.
        capture.go_to(us(31));
        capture.take(&[seen(31, 77)], us(77));
        is_as_of(&capture, 0, 77);
        capture.go_to(us(205));
        is_as_of(&capture, 0, 205);
        capture.take(&[seen(205, 260)], us(260));
        is_as_of(&capture, 0, 260);
    }

    #[test]
    fn at_the_very_instant_of_a_change_it_is_counted_once() {
        let mut capture = begun(0, 100);
        capture.go_to(us(50));
        capture.take(&[seen(50, 100)], us(100));
        is_as_of(&capture, 0, 100);
        capture.go_to(us(50));
        capture.go_to(us(100));
        is_as_of(&capture, 0, 100);
    }

    #[test]
    fn another_run_from_there_drops_what_was_after() {
        let mut capture = begun(0, 200);
        capture.go_to(us(52));
        // This time a hand holds it high.
        capture.take(&[still(52, 5.0)], us(90));
        let edges = capture.lines()[0].edges().len();
        assert_eq!((capture.lines()[0].level(75 * US), edges), (Level::High, 5));
        // Of 120 nothing is known in this run, so it begins there.
        capture.go_to(us(120));
        assert_eq!(capture.range(), (120 * US, 120 * US));
        assert_eq!(capture.lines()[0].edges(), []);
        capture.take(&[seen(120, 180)], us(180));
        is_as_of(&capture, 120, 180);
    }

    #[test]
    fn before_it_began_there_is_nothing_and_it_is_not_lost() {
        let mut capture = begun(100, 200);
        capture.go_to(us(20));
        assert_eq!(capture.range(), (20 * US, 20 * US));
        capture.take(&[seen(20, 40)], us(40));
        // Over the hole between 40 and 100 no line is drawn.
        let mut over = capture.clone();
        over.go_to(us(165));
        is_as_of(&over, 100, 165);
        // Without a hole it is all one.
        capture.take(&[seen(40, 130)[1..].to_vec()], us(130));
        capture.go_to(us(200));
        is_as_of(&capture, 20, 200);
    }

    #[test]
    fn past_all_that_is_known_it_begins_again() {
        let mut capture = begun(0, 50);
        capture.go_to(us(80));
        assert_eq!(capture.range(), (80 * US, 80 * US));
        capture.take(&[seen(80, 95)], us(95));
        is_as_of(&capture, 80, 95);
        // One with no lines has nothing to go back to.
        let mut none = Capture::new(Vec::new(), us(0));
        none.go_to(us(5));
        assert_eq!(none.range(), (0, 0));
    }

    #[test]
    fn a_slope_that_is_found_a_hair_away_is_the_same_one() {
        let line = |at: u64| {
            let edges = vec![Edge {
                at,
                to: Level::High,
            }];
            vec![Line::new(0, 100 * US, Level::Low, edges)]
        };
        let is_like = |at| is_same(&line(50 * US), &line(at), 0, 100 * US);
        assert!(is_like(50 * US + 900_000));
        assert!(!is_like(52 * US));
    }

    #[test]
    fn who_knows_it_is_the_same_run_has_a_change_near_the_cut_once() {
        // The same rise, found a little before 50 the first time and a little
        // after the second, or the other way around.
        let low = still(0, 0.0).remove(0);
        let rise = |ps: u64| Moment {
            at: Time::from_ps(ps),
            ..still(50, 5.0).remove(0)
        };
        let near = 400_000;
        for (first, second) in [
            (50 * US - near, 50 * US + near),
            (50 * US + near, 50 * US - near),
        ] {
            let mut capture = Capture::new(vec!["A0".to_owned()], us(0));
            capture.take(&[vec![low.clone(), rise(first)]], us(100));
            capture.along_to(us(20));
            let mut again = vec![still(20, 0.0).remove(0)];
            again.extend((second <= 50 * US).then(|| rise(second)));
            capture.take(&[again], us(50));
            capture.along_to(us(100));
            let line = &capture.lines()[0];
            assert_eq!(capture.range(), (0, 100 * US));
            assert_eq!(line.edges().len(), 1, "{first} and {second}: {line:?}");
            assert_eq!(line.level(100 * US), Level::High);
        }
    }

    #[test]
    fn what_will_not_come_is_forgotten_even_when_it_looks_the_same() {
        let mut capture = begun(0, 200);
        capture.along_to(us(52));
        capture.forget_later();
        // The same so far, in a run that is another.
        capture.take(&[seen(52, 90)], us(90));
        capture.along_to(us(120));
        assert_eq!(capture.range(), (120 * US, 120 * US));
    }

    #[test]
    fn a_voltage_between_the_two_levels_reads_as_it_did() {
        let mut capture = Capture::new(vec!["A0".to_owned()], us(0));
        let moment = |at, volts| still(at, volts).remove(0);
        let slides = vec![moment(0, 0.0), moment(10, 5.0), moment(20, 2.0)];
        capture.take(&[slides], us(20));
        capture.go_to(us(20));
        capture.take(&[still(20, 2.0)], us(30));
        assert_eq!(capture.lines()[0].level(30 * US), Level::High);
        assert_eq!(capture.lines()[0].edges().len(), 1);
    }
}
