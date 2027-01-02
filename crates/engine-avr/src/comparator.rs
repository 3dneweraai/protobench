//! The analog comparator: whether the voltage on `AIN0`, or the 1.1 V of the
//! chip, is above the one on `AIN1`, or on an input of the converter.
//!
//! It knows cycles, and is told when a voltage or its setup changed. What it
//! then finds shows in `ACO` two cycles later, the time its synchronizer
//! takes, and a change that does not last that long is never seen.

use protobench_contracts::state;

use crate::{
    adc::{Analog, BANDGAP},
    cpu::Unsupported,
};

/// `ACSR`: off, the 1.1 V in place of `AIN0`, the output, the flag, its
/// interrupt, the output to the capture of timer 1, and which change of the
/// output raises the flag.
const ACD: u8 = 1 << 7;
const ACBG: u8 = 1 << 6;
const ACO: u8 = 1 << 5;
const ACI: u8 = 1 << 4;
const ACIE: u8 = 1 << 3;
const ACIC: u8 = 1 << 2;
const ACIS: u8 = 0x03;

/// Cycles from a change at its inputs to `ACO`.
const DELAY: u64 = 2;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Comparator {
    /// `ACSR` without what the chip itself sets.
    control: u8,
    /// `ACO`, and what its inputs say, which `ACO` takes at `due`;
    /// `u64::MAX` when the two are the same.
    out: bool,
    raw: bool,
    due: u64,
    /// `ACI`, and the cycle it went up in.
    flagged: bool,
    since: u64,
}
state!(value Comparator { control, out, raw, due, flagged, since });

impl Comparator {
    pub(crate) fn new() -> Self {
        Self {
            control: 0,
            out: false,
            raw: false,
            due: u64::MAX,
            flagged: false,
            since: 0,
        }
    }

    /// Whether a change of the output to `level` raises the flag.
    fn strikes(&self, level: bool) -> bool {
        match self.control & ACIS {
            0 => true,
            2 => !level,
            _ => level,
        }
    }

    /// Whether its output is what catches the count of timer 1.
    pub(crate) fn captures(&self) -> bool {
        self.control & (ACD | ACIC) == ACIC
    }

    /// Catches up to `cycle`. It never goes back.
    pub(crate) fn run_to(&mut self, cycle: u64) {
        if self.due > cycle {
            return;
        }
        if self.out != self.raw && self.strikes(self.raw) && !self.flagged {
            (self.flagged, self.since) = (true, self.due);
        }
        (self.out, self.due) = (self.raw, u64::MAX);
    }

    /// The voltages, or what it compares, changed at `cycle`. `lent` is the
    /// input the converter gives it in place of `AIN1`. Answers which way
    /// what it finds changed, if it did.
    pub(crate) fn feel(
        &mut self,
        cycle: u64,
        analog: &Analog,
        lent: Option<usize>,
    ) -> Option<bool> {
        // Off, it finds nothing new.
        if self.control & ACD != 0 {
            return None;
        }
        self.run_to(cycle);
        let positive = if self.control & ACBG == 0 {
            analog.inputs[0]
        } else {
            BANDGAP
        };
        let negative = lent.map_or(analog.inputs[1], |n| analog.volts[n]);
        let raw = positive > negative;
        if raw == self.raw {
            return None;
        }
        self.raw = raw;
        self.due = if raw == self.out {
            u64::MAX
        } else {
            cycle + DELAY
        };
        Some(raw)
    }

    /// The cycle its flag next goes up in, as things are, if it is down.
    pub(crate) fn rises(&self) -> Option<u64> {
        let strikes = !self.flagged && self.out != self.raw && self.strikes(self.raw);
        strikes.then_some(self.due)
    }

    /// Whether its flag is up at the cycle `when`.
    pub(crate) fn is_up(&self, when: u64) -> bool {
        self.read(when) & ACI != 0
    }

    /// `ACSR` at the cycle `when`.
    pub(crate) fn read(&self, when: u64) -> u8 {
        let mut ahead = *self;
        ahead.run_to(when);
        let out = if ahead.out { ACO } else { 0 };
        let flag = if ahead.flagged { ACI } else { 0 };
        ahead.control | out | flag
    }

    /// Writes `ACSR` at the cycle `when`. Whoever writes it tells it next to
    /// [`Comparator::feel`]: what it compares may be another thing now.
    pub(crate) fn write(&mut self, value: u8, when: u64) -> Result<(), Unsupported> {
        if value & ACIS == 1 {
            return Err("the analog comparator told of a change the chip has not (ACIS 1)".into());
        }
        self.run_to(when);
        if value & ACI != 0 {
            self.flagged = false;
        }
        self.control = value & (ACD | ACBG | ACIE | ACIC | ACIS);
        Ok(())
    }

    /// From which cycle it asks for an interrupt, as things are; `u64::MAX`
    /// if it does not.
    pub(crate) fn asks(&self) -> u64 {
        if self.control & ACIE == 0 {
            u64::MAX
        } else if self.flagged {
            self.since
        } else {
            self.rises().unwrap_or(u64::MAX)
        }
    }

    /// Its interrupt was served, which takes the flag down.
    pub(crate) fn served(&mut self) {
        self.flagged = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analog(positive: f64, negative: f64) -> Analog {
        Analog {
            inputs: [positive, negative],
            ..Analog::new(5.0)
        }
    }

    #[test]
    fn the_output_follows_the_inputs_two_cycles_later() {
        let mut comparator = Comparator::new();
        assert_eq!(comparator.feel(100, &analog(2.0, 1.0), None), Some(true));
        assert_eq!(comparator.read(101), 0);
        assert_eq!(comparator.read(102), ACO | ACI);
        // The same again changes nothing.
        assert_eq!(comparator.feel(200, &analog(3.0, 1.0), None), None);
        assert_eq!(comparator.feel(300, &analog(3.0, 3.0), None), Some(false));
        assert_eq!(comparator.read(301), ACO | ACI);
        assert_eq!(comparator.read(302), ACI);
    }

    #[test]
    fn a_change_shorter_than_two_cycles_is_not_seen() {
        let mut comparator = Comparator::new();
        comparator.write(ACIE, 0).unwrap();
        comparator.feel(100, &analog(2.0, 1.0), None);
        assert_eq!(comparator.asks(), 102);
        comparator.feel(101, &analog(0.5, 1.0), None);
        assert_eq!(comparator.asks(), u64::MAX);
        assert_eq!(comparator.read(1_000), ACIE);
    }

    #[test]
    fn the_flag_goes_up_on_the_change_that_was_asked_for() {
        // Any change, a fall, a rise: how many of a rise and a fall strike.
        for (mode, rise, fall) in [(0, true, true), (2, false, true), (3, true, false)] {
            let mut comparator = Comparator::new();
            comparator.write(ACIE | mode, 0).unwrap();
            comparator.feel(100, &analog(2.0, 1.0), None);
            assert_eq!(comparator.asks() == 102, rise, "{mode}");
            assert_eq!(comparator.read(102) & ACI != 0, rise, "{mode}");
            comparator.write(ACIE | ACI | mode, 150).unwrap();
            comparator.feel(200, &analog(0.0, 1.0), None);
            assert_eq!(comparator.asks() == 202, fall, "{mode}");
            comparator.run_to(202);
            assert_eq!(comparator.read(202) & ACI != 0, fall, "{mode}");
            // Served, the flag is down.
            comparator.served();
            assert_eq!(comparator.asks(), u64::MAX);
        }
        let error = Comparator::new().write(1, 0).unwrap_err();
        assert_eq!(
            error,
            "the analog comparator told of a change the chip has not (ACIS 1)"
        );
    }

    #[test]
    fn the_bandgap_and_an_input_of_the_converter_take_the_place_of_its_pins() {
        let mut analog = analog(0.0, 1.0);
        analog.volts[3] = 1.2;
        let mut comparator = Comparator::new();
        assert_eq!(comparator.feel(10, &analog, None), None);
        // 1.1 V against the 1.0 V on AIN1.
        comparator.write(ACBG, 20).unwrap();
        assert_eq!(comparator.feel(20, &analog, None), Some(true));
        // And against the 1.2 V on ADC3.
        assert_eq!(comparator.feel(30, &analog, Some(3)), Some(false));
        assert_eq!(comparator.read(40) & ACO, 0);
    }

    #[test]
    fn turned_off_it_keeps_what_it_last_found() {
        let mut comparator = Comparator::new();
        comparator.feel(10, &analog(2.0, 1.0), None);
        comparator.write(ACD | ACIC, 20).unwrap();
        assert!(!comparator.captures());
        assert_eq!(comparator.feel(30, &analog(0.0, 1.0), None), None);
        assert_eq!(comparator.read(100), ACD | ACIC | ACO | ACI);
        comparator.write(ACIC, 200).unwrap();
        assert!(comparator.captures());
        assert_eq!(comparator.feel(200, &analog(0.0, 1.0), None), Some(false));
    }
}
