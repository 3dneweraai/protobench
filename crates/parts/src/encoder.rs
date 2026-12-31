//! A rotary encoder with detents, an EC11 as the KY-040 module carries: a
//! knob that turns forever and clicks into place 20 times a turn.
//!
//! Inside, two contacts, A and B, close to a common leg one after the other.
//! Between two clicks each closes and opens once, a quarter of the way apart:
//! turned clockwise A goes first, and the other way B does. That is all a
//! program has to tell which way it went. At rest in a click both are open.

use protobench_contracts::{Span, state};

/// The knob of an encoder: where it is, and where a hand is taking it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Knob {
    /// Where it is, in quarters of a click, clockwise.
    quarters: i64,
    /// The click a hand is taking it to.
    told: i64,
    /// How long since it last moved a quarter, in picoseconds.
    waited: u64,
}
state!(value Knob { quarters, told, waited });

impl Knob {
    /// Clicks in a whole turn.
    pub const CLICKS: i32 = 20;
    /// How long a brisk hand takes for a quarter of a click: 16 ms a click,
    /// half a turn in 160 ms.
    pub const QUARTER: Span = Span::from_ms(4);

    /// A knob at rest in a click.
    pub fn new(click: i32) -> Self {
        Self {
            quarters: i64::from(click) * 4,
            told: i64::from(click),
            waited: 0,
        }
    }

    /// A hand starts taking it to a click, from wherever it is.
    pub fn turn_to(&mut self, click: i32) {
        self.told = i64::from(click);
    }

    /// Whether a hand is still turning it.
    pub fn is_turning(&self) -> bool {
        self.quarters != self.told * 4
    }

    /// Time passes. Says whether a contact changed.
    pub fn pass(&mut self, span: Span) -> bool {
        if !self.is_turning() {
            self.waited = 0;
            return false;
        }
        self.waited += span.as_ps();
        let quarter = Self::QUARTER.as_ps();
        let mut moved = false;
        while self.waited >= quarter && self.is_turning() {
            self.waited -= quarter;
            self.quarters += (self.told * 4 - self.quarters).signum();
            moved = true;
        }
        if !self.is_turning() {
            // What is left over is not for the next turn.
            self.waited = 0;
        }
        moved
    }

    /// Whether A and B are closed to the common leg now.
    pub fn contacts(&self) -> [bool; 2] {
        match self.quarters.rem_euclid(4) {
            0 => [false, false],
            1 => [true, false],
            2 => [true, true],
            _ => [false, true],
        }
    }

    /// The click it is in, or the last it left.
    pub fn click(&self) -> i64 {
        self.quarters.div_euclid(4)
    }

    /// How far it is turned, in degrees, clockwise.
    pub fn degrees(&self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let quarters = self.quarters as f64;
        quarters * 360.0 / f64::from(Self::CLICKS * 4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the contacts do, quarter by quarter, until the knob rests.
    fn turned(knob: &mut Knob) -> Vec<[bool; 2]> {
        let mut seen = Vec::new();
        while knob.is_turning() {
            assert!(knob.pass(Knob::QUARTER));
            seen.push(knob.contacts());
        }
        seen
    }

    const OPEN: [bool; 2] = [false, false];
    const A: [bool; 2] = [true, false];
    const BOTH: [bool; 2] = [true, true];
    const B: [bool; 2] = [false, true];

    #[test]
    fn at_rest_in_a_click_both_contacts_are_open() {
        for click in [-41, -1, 0, 1, 7, 20] {
            let mut knob = Knob::new(click);
            assert_eq!(knob.contacts(), OPEN, "{click}");
            assert!(!knob.is_turning());
            assert!(!knob.pass(Span::from_ms(100)));
            assert_eq!(knob.contacts(), OPEN, "{click}");
        }
    }

    #[test]
    fn clockwise_a_closes_first_and_the_other_way_b_does() {
        let mut knob = Knob::new(0);
        knob.turn_to(2);
        assert_eq!(turned(&mut knob), [A, BOTH, B, OPEN, A, BOTH, B, OPEN]);
        assert_eq!(knob.click(), 2);
        knob.turn_to(1);
        assert_eq!(turned(&mut knob), [B, BOTH, A, OPEN]);
        knob.turn_to(-1);
        assert_eq!(turned(&mut knob), [B, BOTH, A, OPEN, B, BOTH, A, OPEN]);
        assert_eq!(knob.click(), -1);
    }

    #[test]
    fn only_one_contact_changes_at_a_time() {
        let mut knob = Knob::new(3);
        knob.turn_to(-4);
        let mut last = knob.contacts();
        for now in turned(&mut knob) {
            let changed = (0..2).filter(|n| now[*n] != last[*n]).count();
            assert_eq!(changed, 1, "{last:?} to {now:?}");
            last = now;
        }
    }

    #[test]
    fn a_click_takes_four_quarters_of_four_milliseconds() {
        let mut knob = Knob::new(0);
        knob.turn_to(1);
        // Nothing for 3 ms, and at the fourth A closes.
        assert!(!knob.pass(Span::from_ms(3)));
        assert_eq!(knob.contacts(), OPEN);
        assert!(knob.pass(Span::from_ms(1)));
        assert_eq!(knob.contacts(), A);
        // However time is cut, a click is over 16 ms after it began.
        for _ in 0..11 {
            knob.pass(Span::from_ms(1));
        }
        assert_eq!((knob.contacts(), knob.is_turning()), (B, true));
        assert!(knob.pass(Span::from_ms(1)));
        assert_eq!((knob.contacts(), knob.is_turning()), (OPEN, false));
    }

    #[test]
    fn a_hand_that_changes_its_mind_turns_back_from_where_it_is() {
        let mut knob = Knob::new(0);
        knob.turn_to(5);
        assert!(knob.pass(Span::from_ms(8)));
        assert_eq!(knob.contacts(), BOTH);
        // Half a click in, and back: B never closed alone, so it went
        // nowhere.
        knob.turn_to(0);
        assert_eq!(turned(&mut knob), [A, OPEN]);
        assert_eq!(knob.click(), 0);
    }

    #[test]
    fn a_whole_turn_is_twenty_clicks() {
        let mut knob = Knob::new(0);
        knob.turn_to(Knob::CLICKS);
        assert_eq!(turned(&mut knob).len(), 80);
        assert!((knob.degrees() - 360.0).abs() < 1e-9);
        assert!((Knob::new(-5).degrees() + 90.0).abs() < 1e-9);
    }

    #[test]
    fn a_long_stretch_of_time_moves_it_all_the_way_and_no_further() {
        let mut knob = Knob::new(0);
        knob.turn_to(3);
        assert!(knob.pass(Span::from_ms(1_000)));
        assert_eq!((knob.click(), knob.contacts()), (3, OPEN));
        // What was left over is not kept for the next turn.
        knob.turn_to(4);
        assert!(!knob.pass(Span::from_ms(3)));
    }
}
