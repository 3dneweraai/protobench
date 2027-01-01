//! The converter from voltage to number.
//!
//! It knows cycles, and is told one and catches up: a conversion started by
//! the program, each one that follows by itself when it runs free, and the
//! one a timer's flag starts. The voltage is taken at the cycle the chip
//! samples it, a clock and a half of the converter into the conversion, so
//! whoever changes a voltage tells it first, with the voltages as they were.

use std::marker::PhantomData;

use protobench_contracts::state;

use crate::{
    chip::{Channel, Chip, Scale, kept},
    cpu::Unsupported,
};

pub(crate) const ADEN: u8 = 1 << 7;
const ADSC: u8 = 1 << 6;
const ADATE: u8 = 1 << 5;
const ADIF: u8 = 1 << 4;
const ADIE: u8 = 1 << 3;
/// To the left: the high byte alone is the number in 8 bits.
const ADLAR: u8 = 1 << 5;
/// `MUX5`, in `ADCSRB`, of a chip with more than eight inputs.
const MUX5: u8 = 1 << 3;
/// `ACME`, in `ADCSRB`: the comparator takes its negative input from here.
const ACME: u8 = 1 << 6;
/// The chip's own reference, in volts.
pub(crate) const BANDGAP: f64 = 1.1;

/// Clocks of the converter a conversion takes, and those into it at which
/// the voltage is taken, in halves: the first after it is turned on, the
/// others, and one a flag started.
const FIRST: (u64, u64) = (50, 27);
const NORMAL: (u64, u64) = (26, 3);
const TRIGGERED: (u64, u64) = (27, 4);
/// Cycles of the chip from the flag of a timer to the conversion it starts:
/// "three additional CPU clock cycles are used for synchronization logic"
/// (23.4).
const NOTICED: u64 = 3;
/// Cycles of an instruction that writes `ADCSRA`: the write is over with it.
const WRITTEN: u64 = 2;

/// The voltages the chip has to measure, and to compare.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Analog {
    /// On the inputs of the converter.
    pub(crate) volts: [f64; 16],
    /// On `AIN0` and `AIN1`.
    pub(crate) inputs: [f64; 2],
    pub(crate) supply: f64,
}
state!(value Analog { volts, inputs, supply });

impl Analog {
    pub(crate) fn new(supply: f64) -> Self {
        Self {
            volts: [0.0; 16],
            inputs: [0.0; 2],
            supply,
        }
    }
}

/// What starts a conversion by itself, with `ADATE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    /// The end of the one before.
    Free,
    /// The flag of a timer going up: the timer and the flag.
    Timer(usize, u8),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Converter<C: Chip> {
    /// `ADMUX`, `ADCSRA` without what the chip itself sets, and `ADCSRB`.
    mux: u8,
    control: u8,
    source: u8,
    /// `ADCL` and `ADCH`, as one number.
    data: u16,
    /// `ADCL` was read and `ADCH` not yet: the number stays as it is.
    locked: bool,
    /// A conversion is under way: what it measures, as [`Converter::picks`]
    /// has it, the cycle its voltage is taken in, the number that made if it
    /// has been, and the cycle it ends in.
    busy: bool,
    using: u8,
    samples: u64,
    taken: Option<u16>,
    ends: u64,
    /// The cycle `ADIF` went up in, while it is up.
    flagged: Option<u64>,
    /// The first one after it is turned on takes longer.
    warm: bool,
    /// A cycle its clock has an edge in, from which all the others are
    /// counted: that of when it was turned on, or of a flag that started it,
    /// which starts its clock over.
    since: u64,
    /// The cycle a timer's flag starts the next one in; `u64::MAX` when none
    /// is known to. And the cycle the last one ended in: a flag that went up
    /// before that was not heard.
    trigger: u64,
    free: u64,
    /// The cycle its clock stopped in, in a deep sleep.
    stopped: Option<u64>,
    chip: PhantomData<C>,
}
kept!(struct Converter {
    mux, control, source, data, locked, busy, using, samples, taken, ends,
    flagged, warm, since, trigger, free, stopped,
} many {} leaves { chip });

impl<C: Chip> Converter<C> {
    pub(crate) fn new() -> Self {
        Self {
            mux: 0,
            control: 0,
            source: 0,
            data: 0,
            locked: false,
            busy: false,
            using: 0,
            samples: 0,
            taken: None,
            ends: 0,
            flagged: None,
            warm: false,
            since: 0,
            trigger: u64::MAX,
            free: 0,
            stopped: None,
            chip: PhantomData,
        }
    }

    /// Cycles in a clock of the converter. A division by one is by two.
    fn divided(&self) -> u64 {
        1 << (self.control & 0x07).max(1)
    }

    /// How it is set up and what it measured, for who looks from outside.
    pub(crate) fn shown(&self) -> crate::ConverterLook {
        crate::ConverterLook {
            on: self.is_on(),
            busy: self.busy,
            input: match C::channel(self.picks() & 0x3f) {
                Channel::Pin(n) => n,
                _ => self.picks() & 0x3f,
            },
            reference: self.mux >> 6,
            divider: self.divided(),
            value: self.data,
        }
    }

    /// What it is set to measure: `MUX`, `MUX5` the highest of its bits, and
    /// `REFS` above them.
    fn picks(&self) -> u8 {
        self.mux & 0x1f | (self.source & MUX5) << 2 | self.mux & 0xc0
    }

    /// The input with a pin it is set to measure, if it is one.
    pub(crate) fn input(&self) -> Option<u8> {
        match C::channel(self.picks() & 0x3f) {
            Channel::Pin(n) => Some(n),
            _ => None,
        }
    }

    pub(crate) fn is_on(&self) -> bool {
        self.control & ADEN != 0
    }

    /// `ADIF`.
    pub(crate) fn is_flagged(&self) -> bool {
        self.flagged.is_some()
    }

    /// The input of the comparator it gives, while it is off: `ACME`.
    pub(crate) fn lends(&self) -> Option<usize> {
        let input = self.mux & 0x07 | self.source & MUX5;
        (self.source & ACME != 0 && !self.is_on()).then_some(input.into())
    }

    /// What starts it by itself, if something does.
    pub(crate) fn source(&self) -> Option<Source> {
        use crate::timer::{OCF, TOV};
        if self.control & (ADEN | ADATE) != ADEN | ADATE {
            return None;
        }
        Some(match self.source & 0x07 {
            3 => Source::Timer(0, OCF[0]),
            4 => Source::Timer(0, TOV),
            5 => Source::Timer(1, OCF[1]),
            6 => Source::Timer(1, TOV),
            _ => Source::Free,
        })
    }

    /// Stops at what `ADMUX` and `ADCSRB` ask for that is not simulated, once
    /// a conversion may begin with them.
    fn check(&self) -> Result<(), Unsupported> {
        if self.control & ADATE != 0 {
            match self.source & 0x07 {
                1 => return Err("the converter started by the analog comparator".into()),
                2 => return Err("the converter started by INT0".into()),
                7 => return Err("the converter started by a capture of timer 1".into()),
                _ => {}
            }
        }
        let picks = self.picks();
        if C::SCALES[usize::from(picks >> 6)] == Scale::Nothing {
            return Err("the converter measuring against a reference the chip has not".into());
        }
        match C::channel(picks & 0x3f) {
            Channel::Pin(_) | Channel::Bandgap | Channel::Ground => Ok(()),
            Channel::Thermometer => Err("the converter reading the temperature of the chip".into()),
            Channel::Difference => Err("the converter reading the difference of two inputs".into()),
            Channel::Nothing => Err("the converter reading an input the chip has not".into()),
        }
    }

    /// The number a voltage makes, on the input and against the reference
    /// picked.
    fn measure(picks: u8, analog: &Analog) -> u16 {
        let volts = match C::channel(picks & 0x3f) {
            Channel::Pin(n) => analog.volts[usize::from(n)],
            Channel::Bandgap => BANDGAP,
            _ => 0.0,
        };
        let reference = match C::SCALES[usize::from(picks >> 6)] {
            Scale::Supply => analog.supply,
            Scale::Own(volts) => volts,
            // AREF, which has nothing on it: there is nothing to measure
            // against, and all that is above ground reads as the most.
            Scale::Outside | Scale::Nothing => 0.0,
        };
        if reference <= 0.0 {
            return if volts > 0.0 { 1_023 } else { 0 };
        }
        // Ten bits, and clamped to them.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let number = (volts / reference * 1_024.0).clamp(0.0, 1_023.0) as u16;
        number
    }

    /// The first edge of its clock from `cycle` on. A conversion that is not
    /// started by a flag waits for one (23.4).
    fn edge(&self, cycle: u64) -> u64 {
        let divided = self.divided();
        self.since + cycle.saturating_sub(self.since).div_ceil(divided) * divided
    }

    /// The flag of a timer went up at `cycle`, and starts a conversion.
    fn trip(&mut self, cycle: u64) {
        self.since = cycle + NOTICED;
        self.begin(self.since, TRIGGERED);
    }

    /// A conversion begins at `cycle`: `times` are its length and when it
    /// takes the voltage, in half clocks.
    fn begin(&mut self, cycle: u64, times: (u64, u64)) {
        let (length, sample) = if self.warm { times } else { FIRST };
        let half = self.divided() / 2;
        self.busy = true;
        self.using = self.picks();
        self.samples = cycle + sample * half;
        self.ends = cycle + length * half;
        (self.taken, self.warm, self.trigger) = (None, true, u64::MAX);
    }

    /// Catches up to `cycle`, with the voltages as they were until then.
    pub(crate) fn run_to(&mut self, cycle: u64, analog: &Analog) {
        if self.stopped.is_some() {
            return;
        }
        loop {
            if !self.busy {
                if self.trigger > cycle {
                    return;
                }
                let at = self.trigger;
                self.trip(at);
            }
            if self.taken.is_none() && self.samples <= cycle {
                self.taken = Some(Self::measure(self.using, analog));
            }
            if self.ends > cycle {
                return;
            }
            let number = self.taken.take();
            let number = number.unwrap_or_else(|| Self::measure(self.using, analog));
            if !self.locked {
                self.data = number;
            }
            if self.flagged.is_none() {
                self.flagged = Some(self.ends);
            }
            (self.busy, self.free) = (false, self.ends);
            if self.source() == Some(Source::Free) {
                // The next begins as this one ends. Many of them back, with
                // the voltages what they are, each made the same number.
                let round = NORMAL.0 * self.divided() / 2;
                let skipped = (cycle - self.ends) / round;
                let from = self.ends + skipped.saturating_sub(1) * round;
                self.begin(from, NORMAL);
            }
        }
    }

    /// As it will be at `cycle`, if the voltages stay as they are.
    pub(crate) fn ahead(&self, cycle: u64, analog: &Analog) -> Self {
        let mut ahead = *self;
        ahead.run_to(cycle, analog);
        ahead
    }

    /// One of its registers, counted from `ADCL`, as it is now.
    pub(crate) fn look(&self, which: u16) -> u8 {
        let number = if self.mux & ADLAR == 0 {
            self.data
        } else {
            self.data << 6
        };
        let [low, high] = number.to_le_bytes();
        match which {
            0 => low,
            1 => high,
            2 => {
                let busy = if self.busy { ADSC } else { 0 };
                let flag = if self.flagged.is_some() { ADIF } else { 0 };
                self.control | busy | flag
            }
            3 => self.source,
            _ => self.mux,
        }
    }

    /// Reading the low byte keeps the number as it is until the high one is
    /// read, so the two are halves of the same.
    pub(crate) fn read(&mut self, which: u16) {
        match which {
            0 => self.locked = true,
            1 => self.locked = false,
            _ => {}
        }
    }

    /// Writes `ADCSRA`, `ADCSRB` or `ADMUX`, counted from the first, having
    /// caught up to then, by an instruction that began at `from`. The clock of
    /// the converter runs from there when this turns it on.
    pub(crate) fn write(&mut self, which: u16, value: u8, from: u64) -> Result<(), Unsupported> {
        match which {
            1 => self.source = value & C::ADCSRB,
            2 => self.mux = value & C::MUX,
            _ => {
                if value & ADIF != 0 {
                    self.flagged = None;
                }
                let was_on = self.is_on();
                self.control = value & (ADEN | ADATE | ADIE | 0x07);
                if value & ADEN == 0 {
                    // Off, what was under way is lost.
                    (self.busy, self.warm, self.taken) = (false, false, None);
                    self.trigger = u64::MAX;
                    return Ok(());
                }
                if !was_on {
                    self.since = from;
                }
                if value & ADSC != 0 && !self.busy {
                    self.check()?;
                    let at = if was_on {
                        self.edge(from + WRITTEN)
                    } else {
                        from
                    };
                    self.begin(at, NORMAL);
                }
            }
        }
        if self.is_on() && (self.busy || self.control & ADATE != 0) {
            self.check()?;
        }
        Ok(())
    }

    /// The flag of a timer starts a conversion at `cycle`, if it is on, set
    /// to be started that way, and has none under way.
    pub(crate) fn start(&mut self, cycle: u64) {
        if !self.busy && matches!(self.source(), Some(Source::Timer(..))) {
            self.trip(cycle);
        }
    }

    /// The flag that starts it will go up at `cycle`, as things are. One
    /// that went up while a conversion was under way was not heard.
    pub(crate) fn expect(&mut self, cycle: u64) {
        let from = if self.busy { self.ends } else { self.free };
        self.trigger = if cycle >= from { cycle } else { u64::MAX };
    }

    /// Going to sleep to measure in quiet starts a conversion.
    pub(crate) fn quiet(&mut self, cycle: u64) {
        if self.is_on() && !self.busy && self.check().is_ok() {
            self.begin(self.edge(cycle), NORMAL);
        }
    }

    /// From which cycle it asks for an interrupt, as things are; `u64::MAX`
    /// if it does not.
    pub(crate) fn asks(&self) -> u64 {
        if self.control & ADIE == 0 || self.stopped.is_some() && self.flagged.is_none() {
            u64::MAX
        } else if let Some(since) = self.flagged {
            since
        } else if self.busy {
            self.ends
        } else if self.trigger != u64::MAX {
            let (length, _) = if self.warm { TRIGGERED } else { FIRST };
            self.trigger + NOTICED + length * self.divided() / 2
        } else {
            u64::MAX
        }
    }

    /// Its interrupt was served, which takes the flag down.
    pub(crate) fn served(&mut self) {
        self.flagged = None;
    }

    /// Its clock stops at `cycle`, as in a deep sleep.
    pub(crate) fn stop(&mut self, cycle: u64) {
        self.stopped = Some(cycle);
        self.trigger = u64::MAX;
    }

    /// And runs again at `cycle`: what was under way goes on from where it
    /// was.
    pub(crate) fn resume(&mut self, cycle: u64) {
        if let Some(from) = self.stopped.take() {
            let gap = cycle.saturating_sub(from);
            self.samples += gap;
            self.ends += gap;
            self.since += gap;
            self.free = self.free.max(cycle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chip::M328p;

    type Converter = super::Converter<M328p>;

    const ADCSRA: u16 = 0;
    const ADCSRB: u16 = 1;
    const ADMUX: u16 = 2;

    fn analog(volts: f64) -> Analog {
        Analog {
            volts: [volts; 16],
            ..Analog::new(5.0)
        }
    }

    /// On, against the supply, on the clock over `1 << divide`.
    fn converter(control: u8) -> Converter {
        let mut adc = Converter::new();
        adc.write(ADMUX, 0x40, 0).unwrap();
        adc.write(ADCSRA, control, 0).unwrap();
        adc
    }

    fn number(adc: &Converter) -> u16 {
        u16::from_le_bytes([adc.look(0), adc.look(1)])
    }

    #[test]
    fn the_first_conversion_takes_25_clocks_and_the_others_13() {
        // On the clock over 4.
        let mut adc = converter(ADEN | ADSC | 2);
        let analog = analog(2.5);
        adc.run_to(99, &analog);
        assert_eq!(adc.look(2), ADEN | ADSC | 2);
        adc.run_to(100, &analog);
        assert_eq!(adc.look(2), ADEN | ADIF | 2);
        assert_eq!(number(&adc), 512);
        adc.write(ADCSRA, ADEN | ADSC | ADIF | 2, 1_000).unwrap();
        // Written by 1 002, and the next edge of its clock is at 1 004.
        adc.run_to(1_055, &analog);
        assert_eq!(adc.look(2), ADEN | ADSC | 2);
        adc.run_to(1_056, &analog);
        assert_eq!(adc.look(2), ADEN | ADIF | 2);
        // Turned off and on again, the next is a first one.
        adc.write(ADCSRA, 2, 2_000).unwrap();
        adc.write(ADCSRA, ADEN | ADSC | 2, 2_000).unwrap();
        assert_eq!(adc.ahead(2_099, &analog).look(2) & ADSC, ADSC);
        assert_eq!(adc.ahead(2_100, &analog).look(2) & ADSC, 0);
    }

    #[test]
    fn the_voltage_is_taken_a_clock_and_a_half_into_the_conversion() {
        // On the clock over 16: 24 cycles in, once it is warm, from the
        // edge at 1 008.
        let mut adc = converter(ADEN | ADSC | 4);
        adc.run_to(1_000, &analog(0.0));
        adc.write(ADCSRA, ADEN | ADSC | 4, 1_000).unwrap();
        // The voltage from 1 031 on is the one it takes at 1 032.
        adc.run_to(1_031, &analog(1.0));
        adc.run_to(2_000, &analog(4.0));
        assert_eq!(number(&adc), 819);
        adc.write(ADCSRA, ADEN | ADSC | 4, 3_000).unwrap();
        adc.run_to(3_032, &analog(1.0));
        adc.run_to(4_000, &analog(4.0));
        assert_eq!(number(&adc), 204);
    }

    #[test]
    fn running_free_each_conversion_follows_the_one_before() {
        // On the clock over 2: 50 cycles for the first, 26 for each other.
        let mut adc = converter(ADEN | ADSC | ADATE | ADIE | 1);
        let analog = analog(1.0);
        assert_eq!(adc.asks(), 50);
        adc.run_to(50, &analog);
        assert_eq!(adc.look(2), ADEN | ADSC | ADATE | ADIF | ADIE | 1);
        assert_eq!(adc.asks(), 50);
        adc.served();
        assert_eq!(adc.asks(), 76);
        // Left to itself for long, it is where it would be cycle by cycle.
        let mut slow = adc;
        for cycle in 51..=10_000 {
            slow.run_to(cycle, &analog);
        }
        adc.run_to(10_000, &analog);
        assert_eq!(format!("{adc:?}"), format!("{slow:?}"));
        assert_eq!(adc.asks(), 76);
        adc.served();
        assert_eq!(adc.asks(), 50 + 26 * 383);
        // With ADATE down, the one under way is the last.
        adc.write(ADCSRA, ADEN | ADIF | 1, 10_000).unwrap();
        adc.run_to(20_000, &analog);
        assert_eq!(adc.look(2), ADEN | ADIF | 1);
    }

    #[test]
    fn the_low_byte_holds_the_number_until_the_high_one_is_read() {
        let mut adc = converter(ADEN | ADSC | ADATE | 1);
        adc.run_to(60, &analog(1.0));
        assert_eq!(number(&adc), 204);
        adc.read(0);
        adc.run_to(200, &analog(3.0));
        assert_eq!(number(&adc), 204);
        adc.read(1);
        adc.run_to(300, &analog(3.0));
        assert_eq!(number(&adc), 614);
    }

    #[test]
    fn each_reference_gives_its_own_number() {
        let analog = Analog {
            volts: [
                1.0, 0.55, 0.0, 5.0, 2.0, 1.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            ],
            ..Analog::new(5.0)
        };
        let read = |mux: u8| {
            let mut adc = Converter::new();
            adc.write(ADMUX, mux, 0).unwrap();
            adc.write(ADCSRA, ADEN | ADSC | 1, 0).unwrap();
            adc.run_to(50, &analog);
            number(&adc)
        };
        // Against the supply.
        assert_eq!([read(0x40), read(0x41), read(0x43)], [204, 112, 1_023]);
        // Against the 1.1 V of the chip: half of it, and all above it.
        assert_eq!([read(0xc1), read(0xc0), read(0xc5)], [512, 930, 1_023]);
        // The 1.1 V itself and ground, against the supply.
        assert_eq!([read(0x4e), read(0x4f)], [225, 0]);
        // Against AREF, with nothing on it: no voltage to measure against.
        assert_eq!(
            [read(0x00), read(0x02), read(0x0e), read(0x0f)],
            [1_023, 0, 1_023, 0]
        );
        // To the left, the high byte is the number in eight bits.
        let mut adc = Converter::new();
        adc.write(ADMUX, 0x60, 0).unwrap();
        adc.write(ADCSRA, ADEN | ADSC | 1, 0).unwrap();
        adc.run_to(50, &analog);
        assert_eq!((adc.look(1), adc.look(0)), (51, 0));
    }

    #[test]
    fn what_it_cannot_measure_stops_the_run() {
        for (mux, what) in [
            (
                0x80,
                "the converter measuring against a reference the chip has not",
            ),
            (0x48, "the converter reading the temperature of the chip"),
            (0x4a, "the converter reading an input the chip has not"),
        ] {
            let mut adc = Converter::new();
            adc.write(ADMUX, mux, 0).unwrap();
            // Off, it measures nothing.
            adc.write(ADCSRA, ADEN, 0).unwrap();
            assert_eq!(adc.write(ADCSRA, ADEN | ADSC, 0).unwrap_err(), what);
        }
        for (source, what) in [
            (1, "the converter started by the analog comparator"),
            (2, "the converter started by INT0"),
            (7, "the converter started by a capture of timer 1"),
        ] {
            let mut adc = Converter::new();
            adc.write(ADCSRB, source, 0).unwrap();
            assert_eq!(adc.write(ADCSRA, ADEN | ADATE, 0).unwrap_err(), what);
        }
    }

    #[test]
    fn a_flag_starts_a_conversion_of_thirteen_clocks_and_a_half() {
        // Timer 0 going around, on the clock over 2, already warm.
        let mut adc = converter(ADEN | ADSC | 1);
        let analog = analog(2.0);
        adc.run_to(100, &analog);
        adc.write(ADCSRB, 4, 100).unwrap();
        adc.write(ADCSRA, ADEN | ADATE | ADIE | ADIF | 1, 100)
            .unwrap();
        assert_eq!(adc.source(), Some(Source::Timer(0, crate::timer::TOV)));
        assert_eq!(adc.asks(), u64::MAX);
        adc.expect(256);
        assert_eq!(adc.asks(), 256 + 3 + 27);
        adc.run_to(255, &analog);
        assert_eq!(adc.look(2) & ADSC, 0);
        adc.run_to(256, &analog);
        assert_eq!(adc.look(2) & ADSC, ADSC);
        // A flag that goes up while it converts is not heard.
        adc.expect(270);
        adc.run_to(300, &analog);
        assert_eq!(adc.look(2) & (ADSC | ADIF), ADIF);
        assert_eq!(adc.asks(), 286);
        // Nor is one from before the last ended.
        adc.served();
        adc.expect(285);
        assert_eq!(adc.asks(), u64::MAX);
        adc.expect(286);
        assert_eq!(adc.asks(), 286 + 3 + 27);
    }

    #[test]
    fn a_conversion_waits_for_an_edge_of_the_clock_that_runs_since_it_was_on() {
        // On the clock over 128, turned on at 1 000 with nothing started.
        let mut adc = Converter::new();
        adc.write(ADMUX, 0x40, 0).unwrap();
        adc.write(ADCSRA, ADEN | 7, 1_000).unwrap();
        let begins = |adc: &Converter, from: u64| {
            let mut adc = *adc;
            adc.write(ADCSRA, ADEN | ADSC | 7, from).unwrap();
            adc.ends - 25 * 128
        };
        // The writes are over two cycles after they begin.
        assert_eq!(begins(&adc, 1_126), 1_128);
        assert_eq!(begins(&adc, 1_127), 1_256);
        assert_eq!(begins(&adc, 5_000), 1_000 + 32 * 128);
        // A flag starts the clock over.
        adc.write(ADCSRB, 4, 2_000).unwrap();
        adc.write(ADCSRA, ADEN | ADATE | 7, 2_000).unwrap();
        adc.expect(3_333);
        let analog = analog(1.0);
        adc.run_to(3_333 + 3 + 25 * 128, &analog);
        assert_eq!(adc.look(2) & (ADSC | ADIF), ADIF);
        adc.write(ADCSRA, ADEN | ADSC | 7, 10_000).unwrap();
        assert_eq!((adc.ends - 13 * 128 - 3_336) % 128, 0);
    }

    #[test]
    fn a_stopped_clock_holds_a_conversion_where_it_was() {
        let mut adc = converter(ADEN | ADSC | 1);
        let analog = analog(2.0);
        adc.run_to(20, &analog);
        adc.stop(20);
        adc.run_to(5_000, &analog);
        assert_eq!(adc.look(2) & ADSC, ADSC);
        adc.resume(5_000);
        adc.run_to(5_029, &analog);
        assert_eq!(adc.look(2) & ADSC, ADSC);
        adc.run_to(5_030, &analog);
        assert_eq!(adc.look(2) & (ADSC | ADIF), ADIF);
    }
}
