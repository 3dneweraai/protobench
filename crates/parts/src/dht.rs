//! The sensors of temperature and humidity that talk on one wire: the DHT11
//! and the DHT22.
//!
//! The wire is pulled up by a resistor. Whoever asks holds it low for a
//! while and lets it go; the sensor then holds it low and lets it go 41
//! times, and how long it leaves it high each time is a bit.

use std::collections::VecDeque;
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use protobench_contracts::{
    Descriptor, Drive, Engine, EngineError, Input, Ohm, Output, PinId, Span, State, Stop, Time,
    Unfit, Value, Volt, snapshots, state,
};

use crate::{
    Dial,
    modules::{describe, hear},
};

/// Which of the two it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// The blue one: whole degrees from 0 to 50, whole percents from 20 to 90.
    Dht11,
    /// The white one, also sold as AM2302: tenths, from -40 to 80 degrees and
    /// from 0 to 100 percent.
    Dht22,
}

impl Sort {
    /// How long the wire has to be held low for it to answer: 18 ms, and
    /// 0.8 ms, the least each datasheet gives.
    pub const fn asked(self) -> Span {
        match self {
            Self::Dht11 => Span::from_ms(18),
            Self::Dht22 => Span::from_us(800),
        }
    }

    /// How often it measures. Asked sooner, it says the same again.
    pub const fn every(self) -> Span {
        match self {
            Self::Dht11 => Span::from_ms(1_000),
            Self::Dht22 => Span::from_ms(2_000),
        }
    }

    /// The least and the most it measures, in degrees Celsius.
    pub const fn degrees(self) -> (f64, f64) {
        match self {
            Self::Dht11 => (0.0, 50.0),
            Self::Dht22 => (-40.0, 80.0),
        }
    }

    /// The least and the most it measures, in percent of humidity.
    pub const fn percents(self) -> (f64, f64) {
        match self {
            Self::Dht11 => (20.0, 90.0),
            Self::Dht22 => (0.0, 100.0),
        }
    }

    /// What it tells of the air it is in, in degrees and in percent: as
    /// coarse as it measures, and no further than it goes.
    pub fn tells(self, celsius: f64, percent: f64) -> (f64, f64) {
        let (coldest, warmest) = self.degrees();
        let (driest, dampest) = self.percents();
        let fine = match self {
            Self::Dht11 => 1.0,
            Self::Dht22 => 10.0,
        };
        let coarse = |value: f64| (value * fine).round() / fine;
        (
            coarse(celsius.clamp(coldest, warmest)),
            coarse(percent.clamp(driest, dampest)),
        )
    }

    /// The five bytes it answers with: humidity, temperature, and the sum of
    /// the four. What is past what it measures is told as the end of it.
    pub fn bytes(self, celsius: f64, percent: f64) -> [u8; 5] {
        let (celsius, percent) = self.tells(celsius, percent);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let four = match self {
            // Whole numbers, each with a byte of tenths that stays at zero.
            Self::Dht11 => [percent.round() as u8, 0, celsius.round() as u8, 0],
            // Tenths, in two bytes each; below zero the top bit is set.
            Self::Dht22 => {
                let damp = (percent * 10.0).round() as u16;
                let warm = (celsius.abs() * 10.0).round() as u16;
                let warm = warm | u16::from(celsius < 0.0 && warm > 0) << 15;
                let [damp, warm] = [damp.to_be_bytes(), warm.to_be_bytes()];
                [damp[0], damp[1], warm[0], warm[1]]
            }
        };
        let sum = four.iter().fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
        [four[0], four[1], four[2], four[3], sum]
    }
}

/// What went on on the wire of a sensor, for whoever tells of it.
#[derive(Debug, Clone, Default)]
pub struct Asked(Arc<[AtomicU32; 3]>);

impl Asked {
    /// How many times it answered.
    pub fn answered(&self) -> u32 {
        self.0[0].load(Ordering::Relaxed)
    }

    /// How many times the wire was held low for less than it takes as a
    /// question.
    pub fn too_short(&self) -> u32 {
        self.0[1].load(Ordering::Relaxed)
    }

    /// How many times it was asked before it woke.
    pub fn too_soon(&self) -> u32 {
        self.0[2].load(Ordering::Relaxed)
    }

    /// It answered once more.
    pub(crate) fn answers(&self) {
        self.count(0);
    }

    fn count(&self, which: usize) {
        self.0[which].fetch_add(1, Ordering::Relaxed);
    }
}

/// Kept and put back in place: whoever holds one goes on seeing this.
impl State for Asked {
    fn save(&self, to: &mut Vec<u8>) {
        for count in &*self.0 {
            count.load(Ordering::Relaxed).to_state(to);
        }
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        for count in &*self.0 {
            count.store(u32::from_state(from)?, Ordering::Relaxed);
        }
        Ok(())
    }
}

/// A DHT11 or a DHT22. Its wire needs a resistor to the supply, 10 kΩ or
/// less: it only ever pulls it down.
#[derive(Debug)]
pub struct Dht {
    descriptor: Descriptor,
    sort: Sort,
    /// What it is in, in degrees Celsius and in percent of humidity.
    celsius: Dial,
    percent: Dial,
    volts: [f64; 4],
    /// Since when it is fed.
    fed: Option<Time>,
    /// Since when somebody else holds the wire low.
    fell: Option<Time>,
    /// When it last measured, and what it then answers.
    measured: Option<(Time, [u8; 5])>,
    /// What is left of an answer: when it pulls the wire low, or lets it go.
    plan: VecDeque<(Time, bool)>,
    pulls: bool,
    asked: Asked,
    shown: Drive,
    now: Time,
}
state!(struct Dht {
    celsius, percent, volts, fed, fell, measured, plan, pulls, asked, shown,
    now,
} leaves { descriptor, sort });

impl Dht {
    /// Supply, 3.3 to 5.5 V.
    pub const VCC: PinId = PinId(0);
    /// The wire it talks on.
    pub const DATA: PinId = PinId(1);
    /// A leg joined to nothing inside.
    pub const NC: PinId = PinId(2);
    /// Ground.
    pub const GND: PinId = PinId(3);

    /// After power comes it is not to be asked for a second: it does not
    /// answer.
    pub const WAKES: Span = Span::from_ms(1_000);
    /// From the wire let go to its answer.
    pub const ANSWERS: Span = Span::from_us(30);
    /// It holds the wire low, then leaves it high, this long, before the bits.
    pub const READY: Span = Span::from_us(80);
    /// The wire is low this long before each bit, and after the last.
    pub const BEFORE: Span = Span::from_us(50);
    /// Then high for this long, for a zero and for a one.
    pub const ZERO: Span = Span::from_us(27);
    /// See [`Self::ZERO`].
    pub const ONE: Span = Span::from_us(70);

    /// A sensor of a sort, and what it is in.
    pub fn new(sort: Sort, celsius: Dial, percent: Dial) -> Self {
        Self::telling(sort, celsius, percent, Asked::default())
    }

    /// The same, and what goes on on its wire is told to whoever has `asked`.
    pub fn telling(sort: Sort, celsius: Dial, percent: Dial, asked: Asked) -> Self {
        let name = match sort {
            Sort::Dht11 => "dht11",
            Sort::Dht22 => "dht22",
        };
        Self {
            descriptor: describe(name, &["VCC", "DATA", "NC", "GND"]),
            sort,
            celsius,
            percent,
            volts: [0.0; 4],
            fed: None,
            fell: None,
            measured: None,
            plan: VecDeque::new(),
            pulls: false,
            asked,
            shown: Drive::HighZ,
            now: Time::ZERO,
        }
    }

    /// What goes on on its wire, to be read while it runs.
    pub fn asked(&self) -> Asked {
        self.asked.clone()
    }

    fn supply(&self) -> f64 {
        self.volts[0] - self.volts[3]
    }

    fn is_low(&self) -> bool {
        self.volts[1] - self.volts[3] < self.supply() / 2.0
    }

    fn wanted(&self) -> Drive {
        if self.fed.is_none() || !self.pulls {
            return Drive::HighZ;
        }
        Drive::Source {
            voltage: Volt(self.volts[3]),
            resistance: Ohm(100.0),
        }
    }

    /// Asked at `at`: measures, unless it just did, and plans its answer.
    fn answer(&mut self, at: Time) {
        let fresh = self
            .measured
            .filter(|(when, _)| at - *when < self.sort.every());
        let measured = fresh.unwrap_or_else(|| {
            let bytes = self.sort.bytes(self.celsius.get(), self.percent.get());
            (at, bytes)
        });
        self.measured = Some(measured);
        let (_, bytes) = measured;
        let mut at = at + Self::ANSWERS;
        let mut low_then_high = |low: Span, high: Span| {
            self.plan.push_back((at, true));
            self.plan.push_back((at + low, false));
            at = at + low + high;
        };
        low_then_high(Self::READY, Self::READY);
        for byte in bytes {
            for bit in (0..8).rev() {
                let is_one = byte >> bit & 1 == 1;
                low_then_high(Self::BEFORE, if is_one { Self::ONE } else { Self::ZERO });
            }
        }
        // The last time it lets go, the wire is free again.
        low_then_high(Self::BEFORE, Span::from_ps(0));
    }
}

impl Engine for Dht {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        if self.wanted() != self.shown {
            return Some(self.now);
        }
        self.plan.front().map(|(at, _)| *at)
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        while let Some(at) = self.next_event().filter(|at| *at <= deadline) {
            self.now = at;
            if let Some((_, low)) = self.plan.pop_front_if(|(when, _)| *when <= at) {
                self.pulls = low;
                if self.plan.is_empty() && self.is_low() {
                    // Its own hold, until it hears the wire go up; or somebody
                    // else's, who is asking again.
                    self.fell = Some(at);
                }
            }
            let drive = self.wanted();
            if drive != self.shown {
                self.shown = drive;
                out.push(Output::Drive {
                    pin: Self::DATA,
                    drive,
                });
                return Ok(Stop::Output);
            }
        }
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.now = at;
        hear(&mut self.volts, input)?;
        if self.supply() <= 3.0 {
            // With nothing to feed it, it forgets all and holds nothing.
            self.fed = None;
            self.fell = None;
            self.measured = None;
            self.plan.clear();
            self.pulls = false;
            return Ok(());
        }
        let fed = *self.fed.get_or_insert(at);
        if self.pulls || !self.plan.is_empty() {
            // While it talks it does not listen.
            return Ok(());
        }
        match (self.is_low(), self.fell) {
            (true, None) => self.fell = Some(at),
            (false, Some(fell)) => {
                self.fell = None;
                let held = at - fell;
                if held < self.sort.asked() {
                    // Its own hold, as it ends, is no question at all.
                    if held > Span::from_us(1) {
                        self.asked.count(1);
                    }
                } else if at - fed < Self::WAKES {
                    self.asked.count(2);
                } else {
                    self.asked.count(0);
                    self.answer(at);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn reset(&mut self) {
        let asked = self.asked.clone();
        *self = Self::new(self.sort, self.celsius.clone(), self.percent.clone());
        self.asked = asked;
    }

    snapshots!();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn us(us: u64) -> Time {
        Time::ZERO + Span::from_us(us)
    }

    fn pin(dht: &mut Dht, pin: PinId, at: Time, volts: f64) {
        let voltage = Some(Volt(volts));
        dht.apply(at, Input::Pin { pin, voltage }).unwrap();
    }

    /// A sensor fed from the start, with its wire pulled up.
    fn fed(sort: Sort, celsius: f64, percent: f64) -> (Dht, Dial, Dial) {
        let (warm, damp) = (Dial::new(celsius), Dial::new(percent));
        let mut dht = Dht::new(sort, warm.clone(), damp.clone());
        pin(&mut dht, Dht::GND, us(0), 0.0);
        pin(&mut dht, Dht::VCC, us(0), 5.0);
        pin(&mut dht, Dht::DATA, us(0), 5.0);
        (dht, warm, damp)
    }

    /// Holds the wire low from `from` for `held`, and tells when the sensor
    /// pulled the wire low and let it go after that, until `until`. The wire
    /// follows the sensor, as it does with a resistor that pulls it up.
    fn ask(dht: &mut Dht, from: Time, held: Span, until: Time) -> Vec<(Time, bool)> {
        pin(dht, Dht::DATA, from, 0.0);
        pin(dht, Dht::DATA, from + held, 5.0);
        let mut moves = Vec::new();
        let mut out = Vec::new();
        while dht.advance(until, &mut out).unwrap() == Stop::Output {
            let Some(Output::Drive { pin: which, drive }) = out.pop() else {
                panic!("an output");
            };
            assert_eq!(which, Dht::DATA);
            let low = match drive {
                Drive::HighZ => false,
                Drive::Source {
                    voltage,
                    resistance,
                } => {
                    assert!(voltage.0 == 0.0 && resistance.0 <= 200.0, "{drive:?}");
                    true
                }
            };
            let at = dht.now();
            moves.push((at, low));
            pin(dht, Dht::DATA, at, if low { 0.0 } else { 5.0 });
        }
        moves
    }

    /// The bytes of an answer, read as whoever asks reads them: a bit is a
    /// one when the wire stays high for more than 50 µs.
    fn read(moves: &[(Time, bool)]) -> Vec<u8> {
        // From the fourth on: it lets go, and pulls again when the bit is over.
        let (pairs, _) = moves.get(3..).unwrap_or_default().as_chunks::<2>();
        let highs = pairs.iter().map(|[up, down]| down.0 - up.0);
        let bits = highs
            .take(40)
            .map(|high| u8::from(high > Span::from_us(50)));
        let bits: Vec<u8> = bits.collect();
        let (bytes, _) = bits.as_chunks::<8>();
        let byte = |bits: &[u8; 8]| bits.iter().fold(0, |b, bit| b << 1 | bit);
        bytes.iter().map(byte).collect()
    }

    #[test]
    fn the_bytes_are_those_of_the_datasheets() {
        // The example of the DHT22's: 65.2 % and 35.1 °C, with 0xEE as the sum.
        let bytes = Sort::Dht22.bytes(35.1, 65.2);
        assert_eq!(bytes, [0x02, 0x8c, 0x01, 0x5f, 0xee]);
        // Below zero the top bit says so: -10.1 °C.
        assert_eq!(Sort::Dht22.bytes(-10.1, 40.0)[2..4], [0x80, 0x65]);
        assert_eq!(Sort::Dht22.bytes(-0.04, 40.0)[2..4], [0x00, 0x00]);
        // The DHT11 tells whole numbers, each in a byte, and tenths of zero.
        assert_eq!(Sort::Dht11.bytes(24.4, 39.6), [40, 0, 24, 0, 64]);
    }

    #[test]
    fn past_what_it_measures_it_tells_the_end_of_it() {
        assert_eq!(Sort::Dht11.bytes(-5.0, 5.0), [20, 0, 0, 0, 20]);
        assert_eq!(Sort::Dht11.bytes(80.0, 100.0), [90, 0, 50, 0, 140]);
        let coldest = Sort::Dht22.bytes(-60.0, 120.0);
        assert_eq!(coldest[..4], [0x03, 0xe8, 0x81, 0x90]);
    }

    #[test]
    fn an_answer_has_the_times_of_the_datasheet() {
        let (mut dht, ..) = fed(Sort::Dht11, 24.0, 40.0);
        let from = us(1_500_000);
        let moves = ask(&mut dht, from, Span::from_ms(18), from + Span::from_ms(30));
        // Low twice for itself and for each of 40 bits, and let go as often.
        assert_eq!(moves.len(), 2 * (1 + 40 + 1));
        let let_go = from + Span::from_ms(18);
        let after = |n: usize| (moves[n].0 - let_go, moves[n].1);
        assert_eq!(after(0), (Span::from_us(30), true));
        assert_eq!(after(1), (Span::from_us(110), false));
        assert_eq!(after(2), (Span::from_us(190), true));
        // The first bit of 40 is a zero: 50 µs low, 27 µs high.
        assert_eq!(after(3), (Span::from_us(240), false));
        assert_eq!(after(4), (Span::from_us(267), true));
        // The third is a one, as 40 is 0b0010_1000: 70 µs high.
        assert_eq!(moves[8].0 - moves[7].0, Span::from_us(70));
        assert_eq!(moves[7].0 - moves[6].0, Span::from_us(50));
        // After the last bit it holds for 50 µs more, and the wire is free.
        let last = moves.len() - 1;
        assert_eq!(moves[last].0 - moves[last - 1].0, Span::from_us(50));
        assert!(!moves[last].1);
        assert_eq!(read(&moves), [40, 0, 24, 0, 64]);
        assert_eq!(dht.next_event(), None);
    }

    #[test]
    fn it_answers_only_one_who_holds_the_wire_long_enough() {
        for (sort, short, long) in [
            (Sort::Dht11, Span::from_us(17_900), Span::from_ms(18)),
            (Sort::Dht22, Span::from_us(700), Span::from_us(800)),
        ] {
            let (mut dht, ..) = fed(sort, 21.5, 55.5);
            let asked = dht.asked();
            let from = us(1_500_000);
            let end = from + Span::from_ms(40);
            assert_eq!(ask(&mut dht, from, short, end), [], "{sort:?}");
            assert_eq!((asked.answered(), asked.too_short()), (0, 1));
            let moves = ask(&mut dht, end, long, end + Span::from_ms(40));
            assert_eq!(read(&moves).len(), 5, "{sort:?}");
            // Its own holds were not taken for questions.
            assert_eq!((asked.answered(), asked.too_short()), (1, 1));
        }
    }

    #[test]
    fn it_does_not_answer_in_its_first_second() {
        let (mut dht, ..) = fed(Sort::Dht22, 21.5, 55.5);
        let held = Span::from_ms(1);
        let early = us(900_000);
        assert_eq!(ask(&mut dht, early, held, early + Span::from_ms(20)), []);
        assert_eq!(dht.asked().too_soon(), 1);
        let moves = ask(&mut dht, us(1_000_000), held, us(1_020_000));
        assert_eq!(read(&moves), Sort::Dht22.bytes(21.5, 55.5));
    }

    #[test]
    fn asked_sooner_than_it_measures_it_says_the_same_again() {
        let (mut dht, warm, _) = fed(Sort::Dht22, 20.0, 50.0);
        let held = Span::from_ms(1);
        let mut asked = |at: u64| {
            let at = us(at);
            read(&ask(&mut dht, at, held, at + Span::from_ms(20)))
        };
        assert_eq!(asked(1_000_000), Sort::Dht22.bytes(20.0, 50.0));
        warm.set(30.0);
        assert_eq!(asked(2_500_000), Sort::Dht22.bytes(20.0, 50.0));
        assert_eq!(asked(3_100_000), Sort::Dht22.bytes(30.0, 50.0));
    }

    #[test]
    fn with_power_gone_it_lets_go_of_the_wire_and_forgets() {
        let (mut dht, ..) = fed(Sort::Dht11, 24.0, 40.0);
        let from = us(1_500_000);
        // Stopped in the middle of its answer, while it holds the wire.
        let moves = ask(
            &mut dht,
            from,
            Span::from_ms(18),
            from + Span::from_us(18_050),
        );
        assert_eq!(moves.last().map(|m| m.1), Some(true));
        pin(&mut dht, Dht::VCC, from + Span::from_us(18_060), 0.0);
        let mut out = Vec::new();
        let end = from + Span::from_ms(30);
        assert_eq!(dht.advance(end, &mut out).unwrap(), Stop::Output);
        let drive = Drive::HighZ;
        assert_eq!(
            out,
            [Output::Drive {
                pin: Dht::DATA,
                drive
            }]
        );
        assert_eq!(dht.advance(end, &mut out).unwrap(), Stop::Deadline);
        // Fed again, it is as new: it has its second to wake.
        pin(&mut dht, Dht::VCC, end, 5.0);
        pin(&mut dht, Dht::DATA, end, 5.0);
        let soon = end + Span::from_ms(500);
        assert_eq!(
            ask(&mut dht, soon, Span::from_ms(18), soon + Span::from_ms(30)),
            []
        );
    }
}
