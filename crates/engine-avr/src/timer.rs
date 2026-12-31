//! One of the chip's timers: what it counts, what it compares the count with,
//! and what that does to its flags and to its pins.
//!
//! It knows cycles and its own clock, not time. Nothing calls it per clock: it
//! is told a cycle and catches up, from one clock that does something to the
//! next.

use protobench_contracts::{Unfit, Value, state};

use crate::chip::{Chip, Many, kept};

use crate::cpu::Unsupported;

/// The count went around: `TOVn`.
pub(crate) const TOV: u8 = 1 << 0;
/// The count was what `OCRnA`, `OCRnB` or `OCRnC` holds: `OCFnA`, `OCFnB` and,
/// of a timer with a third output, `OCFnC`.
pub(crate) const OCF: [u8; 3] = [1 << 1, 1 << 2, 1 << 3];
/// The count was caught in `ICRn`: `ICFn`.
pub(crate) const ICF: u8 = 1 << 5;

/// `ICNCn`, which waits for four equal samples of the pin.
const NOISE_CANCELER: u8 = 1 << 7;
/// `ICESn`: the edge that catches the count is the rising one.
const RISING: u8 = 1 << 6;

/// Clocks that do something before every flag and pin has had its turn, with
/// room to spare.
const ROUNDS: usize = 40;

/// Cycles from an edge on `Tn` to the count it makes: the pin is
/// sampled, and the edge found, on the chip's own clock.
const SYNCHRONIZER: u64 = 3;
/// And the fewest cycles from one edge it counts to the next.
const APART: u64 = 2;

/// How the count goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Up to the end of the counter, and around.
    Normal,
    /// Up to the top, and back to zero.
    Ctc,
    /// The same, with the pins making pulses: fast PWM.
    Fast,
    /// Up to the top and down again: phase correct PWM.
    Phase,
}
state!(
    enum Shape {
        Normal,
        Ctc,
        Fast,
        Phase,
    }
);

/// Where the count turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Top {
    Fixed(u16),
    CompareA,
    Capture,
}
impl Value for Top {
    fn to_state(&self, to: &mut Vec<u8>) {
        match *self {
            Self::Fixed(top) => (0_u8, top),
            Self::CompareA => (1, 0),
            Self::Capture => (2, 0),
        }
        .to_state(to);
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        match <(u8, u16)>::from_state(from)? {
            (0, top) => Ok(Self::Fixed(top)),
            (1, _) => Ok(Self::CompareA),
            (2, _) => Ok(Self::Capture),
            _ => Err(Unfit),
        }
    }
}

/// When a number written to a compare register starts to be compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Taken {
    Now,
    AtTop,
    AtBottom,
}
state!(
    enum Taken {
        Now,
        AtTop,
        AtBottom,
    }
);

/// What `WGM` asks for, on the timer of 16 bits or on one of 8.
fn wave(wide: bool, mode: u8) -> Option<(Shape, Top, Taken)> {
    use Shape::{Ctc, Fast, Normal, Phase};
    use Taken::{AtBottom, AtTop, Now};
    use Top::{Capture, CompareA, Fixed};

    Some(match (wide, mode) {
        (false, 0) => (Normal, Fixed(0xff), Now),
        (_, 1) => (Phase, Fixed(0xff), AtTop),
        (false, 2) | (true, 4) => (Ctc, CompareA, Now),
        (false, 3) | (true, 5) => (Fast, Fixed(0xff), AtBottom),
        (false, 5) | (true, 11) => (Phase, CompareA, AtTop),
        (false, 7) | (true, 15) => (Fast, CompareA, AtBottom),
        (true, 0) => (Normal, Fixed(0xffff), Now),
        (true, 2) => (Phase, Fixed(0x01ff), AtTop),
        (true, 3) => (Phase, Fixed(0x03ff), AtTop),
        (true, 6) => (Fast, Fixed(0x01ff), AtBottom),
        (true, 7) => (Fast, Fixed(0x03ff), AtBottom),
        (true, 8) => (Phase, Capture, AtBottom),
        (true, 9) => (Phase, CompareA, AtBottom),
        (true, 10) => (Phase, Capture, AtTop),
        (true, 12) => (Ctc, Capture, Now),
        (true, 14) => (Fast, Capture, AtBottom),
        _ => return None,
    })
}

/// How the count of a timer goes, for who looks from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wave {
    /// Up to the end of the counter, and around.
    Normal,
    /// Up to the top, and back to zero.
    Ctc,
    /// The same, with the pins making pulses.
    FastPwm,
    /// Up to the top and down again.
    PhasePwm,
}

/// What a timer counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counts {
    /// Nothing: it is stopped.
    Nothing,
    /// One for every so many cycles of the chip.
    Cycles(u32),
    /// The edges on its pin: the rising ones, or the falling.
    Edges {
        /// Which.
        rising: bool,
    },
}

/// One of the outputs of a timer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutputLook {
    /// `OCRnx`, as the program wrote it.
    pub compare: u16,
    /// Whether it has taken its pin from the port.
    pub drives: bool,
    /// The pulses it makes there in a second, and how much of the time they
    /// are high, from 0 to 1. `None` when it makes none.
    pub pulses: Option<(f64, f64)>,
}

/// A timer, for who looks from outside.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look<Outputs = [OutputLook; 2]> {
    /// Its number on the chip, from 0.
    pub number: u8,
    /// How its count goes.
    pub wave: Wave,
    /// What it counts.
    pub counts: Counts,
    /// `TCNTn`.
    pub count: u16,
    /// Where the count turns.
    pub top: u16,
    /// How many times a second the count comes back to where it was; `None`
    /// when nothing tells.
    pub rounds: Option<f64>,
    /// `OCnA` and `OCnB`; and `OCnC`, where the chip has timers with three.
    /// A timer of 8 bits never has it.
    pub outputs: Outputs,
    /// `TIMSKn`: bit 0 for the overflow, 1 to 3 for the matches, 5 for the
    /// capture.
    pub interrupts: u8,
}

/// A timer.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timer<C: Chip> {
    /// Its number on the chip.
    number: u8,
    /// It counts to 65 535, has modes of its own and catches the count when a
    /// pin moves. All but timers 0 and 2 do.
    wide: bool,
    /// `TCCRnA` and `TCCRnB`, without the bits that only strike once.
    control: [u8; 2],
    mode: u8,
    shape: Shape,
    top: Top,
    taken: Taken,
    /// The clock divided by two this many times; `None` while it is stopped,
    /// or counts what comes in on its pin.
    shift: Option<u8>,
    /// It counts the edges on `Tn`: the rising ones, or the falling.
    outside: Option<bool>,
    /// The cycles of the counts those edges still have to make, the first
    /// first, and the cycle of the last edge taken.
    due: [u64; 2],
    last: u64,
    /// Its clock was stopped, as in a deep sleep: what `shift` was, and the
    /// cycle it stopped in.
    parked: Option<(Option<u8>, u64)>,
    count: u16,
    /// On the way down, which only phase correct PWM has.
    down: bool,
    /// What the count is compared with, and what the program wrote, which a
    /// PWM mode only takes at the top or at the bottom.
    compare: C::Outputs<u16>,
    written: C::Outputs<u16>,
    /// `ICRn`.
    capture: u16,
    /// `TIFRn` and `TIMSKn`.
    pub(crate) flags: u8,
    pub(crate) mask: u8,
    /// The level it wants on `OCnA` and the others.
    pub(crate) out: C::Outputs<bool>,
    /// A write to the count hides the match of the clock after it.
    blocked: bool,
    /// The cycle it has counted up to.
    at: u64,
    /// The cycle its prescaler started from zero.
    since: u64,
}
kept!(struct Timer {
    number, wide, control, mode, shape, top, taken, shift, outside, due,
    last, parked, count, down, capture, flags, mask, blocked, at, since,
} many {
    compare, written, out,
} leaves {});

impl<C: Chip> Timer<C> {
    pub(crate) fn new(number: usize) -> Self {
        // On every chip of the family, these two are the ones of 8 bits.
        let wide = !matches!(number, 0 | 2);
        // One it has not is out of the way at the end of the count, where it
        // stops anyway.
        let compare = C::Outputs::each(|x| if wide || x < 2 { 0 } else { 0xff });
        Self {
            number: u8::try_from(number).unwrap_or(0),
            wide,
            control: [0; 2],
            mode: 0,
            shape: Shape::Normal,
            top: Top::Fixed(if wide { 0xffff } else { 0xff }),
            taken: Taken::Now,
            shift: None,
            outside: None,
            due: [u64::MAX; 2],
            last: 0,
            parked: None,
            count: 0,
            down: false,
            compare,
            written: compare,
            capture: 0,
            flags: 0,
            mask: 0,
            out: C::Outputs::each(|_| false),
            blocked: false,
            at: 0,
            since: 0,
        }
    }

    /// As after a reset at `cycle`.
    pub(crate) fn starting(number: usize, cycle: u64) -> Self {
        Self {
            at: cycle,
            since: cycle,
            ..Self::new(number)
        }
    }

    /// Whether it is of 16 bits.
    #[inline]
    pub(crate) fn is_wide(&self) -> bool {
        self.wide
    }

    /// Whether it has a prescaler of its own, and not the one the others
    /// share.
    pub(crate) fn is_apart(&self) -> bool {
        self.number == 2
    }

    /// How many outputs it has.
    #[inline]
    fn outputs(&self) -> usize {
        if self.wide { C::OUTPUTS } else { 2 }
    }

    fn max(&self) -> u16 {
        if self.wide { 0xffff } else { 0xff }
    }

    fn top(&self) -> u16 {
        match self.top {
            Top::Fixed(top) => top,
            Top::CompareA => self.compare[0],
            Top::Capture => self.capture,
        }
    }

    /// `COMnx`: what a match does to the pin.
    fn com(&self, x: usize) -> u8 {
        self.control[0] >> (6 - 2 * x) & 3
    }

    /// Whether `COMnA` of 1 flips `OCnA` in a PWM mode. Only where the top is
    /// not a fixed number, and never `OCnB`.
    fn flips(&self) -> bool {
        if self.wide {
            matches!(self.mode, 9 | 11 | 14 | 15)
        } else {
            self.mode & 4 != 0
        }
    }

    /// Whether it has taken an output from the port.
    pub(crate) fn drives(&self, x: usize) -> bool {
        match (self.com(x), self.shape) {
            (0, _) => false,
            (1, Shape::Fast | Shape::Phase) => x == 0 && self.flips(),
            _ => true,
        }
    }

    /// Whether it has taken any.
    #[inline]
    pub(crate) fn drives_any(&self) -> bool {
        (0..self.outputs()).any(|x| self.drives(x))
    }

    /// How it is at `cycle`, for who looks from outside, on a clock of
    /// `hertz`.
    pub(crate) fn look(&self, cycle: u64, hertz: u64) -> Look<C::Outputs<OutputLook>> {
        let now = self.ahead(cycle);
        let counts = match (now.shift, now.outside) {
            (Some(shift), _) => Counts::Cycles(1 << shift),
            (None, Some(rising)) => Counts::Edges { rising },
            (None, None) => Counts::Nothing,
        };
        // Whole numbers far below what an f64 holds exactly.
        #[allow(clippy::cast_precision_loss)]
        let rounds = now
            .shift
            .map(|shift| hertz as f64 / (now.round() << shift) as f64);
        Look {
            number: now.number,
            wave: match now.shape {
                Shape::Normal => Wave::Normal,
                Shape::Ctc => Wave::Ctc,
                Shape::Fast => Wave::FastPwm,
                Shape::Phase => Wave::PhasePwm,
            },
            counts,
            count: now.count,
            top: now.top(),
            rounds,
            outputs: C::Outputs::each(|x| OutputLook {
                compare: now.compare(x),
                drives: now.drives(x),
                pulses: rounds.and_then(|rounds| now.pulses(x, rounds)),
            }),
            interrupts: now.mask,
        }
    }

    /// The pulses it makes on an output, of a count that comes around
    /// `rounds` times a second: how many a second, and how much of the time
    /// they are high.
    fn pulses(&self, x: usize, rounds: f64) -> Option<(f64, f64)> {
        let (top, at) = (self.top(), self.compare[x]);
        if !self.drives(x) || at > top && matches!(self.shape, Shape::Normal | Shape::Ctc) {
            return None;
        }
        // A match that flips the pin takes two rounds to make a pulse.
        if self.com(x) == 1 {
            return Some((rounds / 2.0, 0.5));
        }
        let high = match self.shape {
            // The first match puts the pin where it then stays.
            Shape::Normal | Shape::Ctc => return None,
            Shape::Fast => (f64::from(at) + 1.0) / (f64::from(top) + 1.0),
            Shape::Phase => f64::from(at) / f64::from(top.max(1)),
        }
        .min(1.0);
        Some((rounds, if self.com(x) == 3 { 1.0 - high } else { high }))
    }

    pub(crate) fn control(&self, which: usize) -> u8 {
        self.control[which]
    }

    /// Writes `TCCRnA` or `TCCRnB`. The bits that only strike once are not
    /// kept: those are for [`Timer::force`].
    pub(crate) fn set_control(&mut self, which: usize, value: u8) -> Result<(), Unsupported> {
        let n = self.number;
        let mut control = self.control;
        control[which] = value;
        let high = control[1] >> 3 & if self.wide { 3 } else { 1 };
        let mode = high << 2 | control[0] & 3;
        let mut outside = None;
        // What the clock is divided by, as a power of two.
        let divided: &[u8] = if n == 2 {
            &[0, 3, 5, 6, 7, 8, 10]
        } else {
            &[0, 3, 6, 8, 10]
        };
        let select = control[1] & 7;
        let shift = usize::from(select).checked_sub(1);
        let shift = shift.and_then(|one| divided.get(one)).copied();
        if select != 0 && shift.is_none() {
            // The edges on Tn: the falling ones, or the rising.
            outside = Some(select == 7);
        }
        if self.wide && control[1] & NOISE_CANCELER != 0 {
            return Err(format!("the noise canceler of timer {n}"));
        }
        let wave = match wave(self.wide, mode) {
            Some(wave) => wave,
            None if shift.is_some() || outside.is_some() => {
                return Err(format!("timer {n} in mode {mode}, which the chip has not"));
            }
            // Stopped, it does nothing whatever the mode: a program may be on
            // its way to another.
            None => (Shape::Normal, Top::Fixed(self.max()), Taken::Now),
        };
        self.control = control;
        (self.mode, self.shift) = (mode, shift);
        if outside.is_none() {
            self.due = [u64::MAX; 2];
        }
        self.outside = outside;
        (self.shape, self.top, self.taken) = wave;
        if self.taken == Taken::Now {
            self.compare = self.written;
        }
        if self.shape != Shape::Phase {
            self.down = false;
        }
        Ok(())
    }

    pub(crate) fn count(&self) -> u16 {
        self.count
    }

    pub(crate) fn set_count(&mut self, count: u16) {
        self.count = count;
        self.blocked = true;
    }

    /// `OCRnx` as the program reads it: what it wrote.
    pub(crate) fn compare(&self, x: usize) -> u16 {
        self.written[x]
    }

    pub(crate) fn set_compare(&mut self, x: usize, value: u16) {
        self.written[x] = value;
        if self.taken == Taken::Now {
            self.compare[x] = value;
        }
    }

    pub(crate) fn capture(&self) -> u16 {
        self.capture
    }

    /// Writes `ICRn`, which only takes it in the modes where it is the top.
    pub(crate) fn set_capture(&mut self, value: u16) {
        if self.top == Top::Capture {
            self.capture = value;
        }
    }

    /// `FOCnx`: does to the pin what a match would, with no flag. Only outside
    /// PWM.
    pub(crate) fn force(&mut self, x: usize) {
        if matches!(self.shape, Shape::Normal | Shape::Ctc) {
            self.matched(x);
        }
    }

    /// The count an edge on `ICPn` at `cycle` catches, when this is the edge
    /// chosen and `ICRn` is not busy being the top.
    pub(crate) fn caught(&self, rising: bool, cycle: u64) -> Option<u16> {
        let chosen = (self.control[1] & RISING != 0) == rising;
        (self.wide && chosen && self.top != Top::Capture).then(|| self.ahead(cycle).count)
    }

    /// Takes a count caught on the way.
    pub(crate) fn catch(&mut self, count: u16) {
        self.capture = count;
        self.flags |= ICF;
    }

    /// Starts the prescaler from zero at the cycle it is at.
    pub(crate) fn restart_prescaler(&mut self) {
        self.since = self.at;
    }

    /// Clocks from where it is up to `cycle`. The prescaler runs whether the
    /// timer counts or not, so the first clock comes when the prescaler says,
    /// not a whole period after the timer starts. The edges of a pin that
    /// were due by then are counted, and taken off.
    fn clocks(&mut self, cycle: u64) -> u64 {
        let Some(shift) = self.shift else {
            let mut clocks = 0;
            while self.due[0] <= cycle {
                self.due = [self.due[1], u64::MAX];
                clocks += 1;
            }
            return clocks;
        };
        ((cycle - self.since) >> shift) - ((self.at - self.since) >> shift)
    }

    /// `Tn` went up or down at `cycle`. Answers whether that is an
    /// edge it counts.
    pub(crate) fn pin(&mut self, rising: bool, cycle: u64) -> bool {
        if self.outside != Some(rising) || self.parked.is_some() {
            return false;
        }
        self.run_to(cycle);
        // Faster than the chip can sample it, an edge is lost.
        let [first, second] = self.due;
        if second != u64::MAX || (self.last != 0 && cycle < self.last + APART) {
            return false;
        }
        let due = cycle + SYNCHRONIZER;
        self.due = if first == u64::MAX {
            [due, u64::MAX]
        } else {
            [first, due]
        };
        self.last = cycle;
        true
    }

    /// Its clock stops at `cycle`, as in a deep sleep: the count stays, and
    /// what comes in on its pin is not counted.
    pub(crate) fn stop(&mut self, cycle: u64) {
        self.run_to(cycle);
        if self.parked.is_none() {
            self.parked = Some((self.shift.take(), cycle));
            self.due = [u64::MAX; 2];
        }
    }

    /// And runs again at `cycle`, its prescaler from where it was.
    pub(crate) fn resume(&mut self, cycle: u64) {
        if let Some((shift, from)) = self.parked.take() {
            self.run_to(cycle);
            self.since += self.at - from;
            self.shift = shift;
        }
    }

    /// The cycle of its `n`th clock from where it is.
    fn cycle_of(&self, n: u64, shift: u8) -> u64 {
        ((((self.at - self.since) >> shift) + n) << shift) + self.since
    }

    /// Counts up to `cycle`. It never goes back.
    pub(crate) fn run_to(&mut self, cycle: u64) {
        if cycle <= self.at {
            return;
        }
        let clocks = self.clocks(cycle);
        self.at = cycle;
        if clocks > 0 {
            self.run(clocks);
        }
    }

    /// As it will be at `cycle`.
    pub(crate) fn ahead(&self, cycle: u64) -> Self {
        let mut ahead = *self;
        ahead.run_to(cycle);
        ahead
    }

    /// Its count and its flags as they will be at `cycle`. It is most often
    /// there already.
    pub(crate) fn count_at(&self, cycle: u64) -> u16 {
        if cycle <= self.at {
            self.count
        } else {
            self.ahead(cycle).count
        }
    }

    pub(crate) fn flags_at(&self, cycle: u64) -> u8 {
        if cycle <= self.at {
            self.flags
        } else {
            self.ahead(cycle).flags
        }
    }

    /// Clocks it takes to come back to the same count.
    fn round(&self) -> u64 {
        let top = u64::from(self.top());
        match self.shape {
            Shape::Normal => u64::from(self.max()) + 1,
            Shape::Ctc | Shape::Fast => top + 1,
            Shape::Phase => (2 * top).max(1),
        }
    }

    fn run(&mut self, mut clocks: u64) {
        // Far ahead, it only repeats itself: two rounds tell what the rest do.
        loop {
            let round = self.round();
            if clocks <= 3 * round {
                break;
            }
            self.walk(round);
            let before = *self;
            self.walk(round);
            clocks -= 2 * round;
            let place = |timer: &Self| (timer.count, timer.down);
            if place(self) == place(&before) && self.compare.all() == before.compare.all() {
                let rounds = clocks / round;
                for x in 0..self.outputs() {
                    // A pin that matches flip, and a round left flipped, is
                    // flipped by every one. Any other is where it will stay.
                    let flipped = self.com(x) == 1 && self.out[x] != before.out[x];
                    self.out[x] ^= flipped && rounds % 2 == 1;
                }
                clocks -= rounds * round;
            }
        }
        self.walk(clocks);
    }

    /// Clock by clock, but in one step over those that only count.
    fn walk(&mut self, mut clocks: u64) {
        while clocks > 0 {
            let quiet = self.quiet().min(clocks);
            if quiet == 0 {
                self.clock();
                clocks -= 1;
                continue;
            }
            // Never more than the counter holds.
            let by = u16::try_from(quiet).unwrap_or(u16::MAX);
            self.count = if self.down {
                self.count - by
            } else {
                self.count + by
            };
            self.blocked = false;
            clocks -= quiet;
        }
    }

    /// Clocks before the next one that does more than count.
    fn quiet(&self) -> u64 {
        let (count, top, max) = (self.count, self.top(), self.max());
        // Getting to the top or to the bottom also does something, on the
        // clock before, when it goes up and down.
        let (before_top, after_bottom, bottom) = if self.shape == Shape::Phase {
            (top.wrapping_sub(1), 1, 0)
        } else {
            (max, max, max)
        };
        let mut least = None;
        let mut mark = |mark: u16| {
            let far = if self.down {
                count.checked_sub(mark)
            } else {
                mark.checked_sub(count)
            };
            least = match (least, far) {
                (Some(least), Some(far)) => Some(u16::min(least, far)),
                (least, far) => least.or(far),
            };
        };
        self.compare.all().iter().copied().for_each(&mut mark);
        for one in [top, max, before_top, after_bottom, bottom] {
            mark(one);
        }
        least.map_or(0, u64::from)
    }

    /// One clock, with everything it may do.
    fn clock(&mut self) {
        let (was, top, max) = (self.count, self.top(), self.max());
        let blocked = std::mem::take(&mut self.blocked);
        if self.shape == Shape::Phase {
            // At the top it is already on the way down, and at the bottom on
            // the way up: that is what makes a compare value of either a
            // steady level.
            if was == top {
                self.down = true;
            }
            if was == 0 {
                self.down = false;
            }
        }
        // A match shows on the clock after the count was equal.
        for (x, flag) in OCF.into_iter().enumerate().take(self.outputs()) {
            if was == self.compare[x] && !blocked {
                self.flags |= flag;
                self.matched(x);
            }
        }
        if self.top == Top::Capture && was == top {
            self.flags |= ICF;
        }
        match self.shape {
            Shape::Normal | Shape::Ctc => {
                if was == max {
                    self.flags |= TOV;
                }
                self.count = if was == top || was == max { 0 } else { was + 1 };
            }
            Shape::Fast => {
                if was == top {
                    self.flags |= TOV;
                }
                if was == top || was == max {
                    self.count = 0;
                    self.at_bottom();
                    self.compare = self.written;
                } else {
                    self.count = was + 1;
                }
            }
            Shape::Phase => {
                self.count = if self.down {
                    was - 1
                } else if was == max {
                    0
                } else {
                    was + 1
                };
                // On the way down, or around from the end when the top is
                // under the count.
                if self.count == 0 {
                    self.flags |= TOV;
                    if self.taken == Taken::AtBottom {
                        self.compare = self.written;
                    }
                } else if !self.down && self.count == top {
                    // It turns here even if what it takes now moves the top.
                    self.down = true;
                    if self.taken == Taken::AtTop {
                        self.compare = self.written;
                    }
                }
            }
        }
    }

    /// What a match does to its pin.
    fn matched(&mut self, x: usize) {
        match self.com(x) {
            0 => {}
            1 => self.out[x] ^= self.drives(x),
            // Phase correct: one way on the way up, the other on the way down.
            com if self.shape == Shape::Phase => self.out[x] = self.down == (com == 2),
            com => self.out[x] = com == 3,
        }
    }

    /// What fast PWM does to the pins when the count is back at zero.
    fn at_bottom(&mut self) {
        for x in 0..self.outputs() {
            match self.com(x) {
                2 => self.out[x] = true,
                3 => self.out[x] = false,
                _ => {}
            }
        }
    }

    /// The cycle of its next clock that does more than count.
    fn next_mark(&self) -> Option<u64> {
        let Some(shift) = self.shift else {
            // On its pin, every edge may be the one.
            return (self.due[0] != u64::MAX).then_some(self.due[0]);
        };
        Some(self.cycle_of(self.quiet() + 1, shift))
    }

    /// From which cycle it asks for an interrupt, left as it is.
    pub(crate) fn asks(&self) -> Option<u64> {
        self.first(self.mask != 0, |ahead| ahead.flags & ahead.mask != 0)
    }

    /// The cycle `flag` next goes up in, left as it is; `None` if it is up
    /// already, or never will.
    pub(crate) fn rises(&self, flag: u8) -> Option<u64> {
        self.first(self.flags & flag == 0, |ahead| ahead.flags & flag != 0)
    }

    /// Whether `flag` is up at `cycle`.
    pub(crate) fn is_up(&self, flag: u8, cycle: u64) -> bool {
        self.ahead(cycle).flags & flag != 0
    }

    /// The cycle it next moves a pin it has taken, left as it is.
    pub(crate) fn moves(&self) -> Option<u64> {
        let out = self.out;
        self.first(self.drives_any(), |ahead| ahead.out.all() != out.all())
    }

    /// The first cycle at which `is` holds, if it `may` at all.
    fn first(&self, may: bool, is: impl Fn(&Self) -> bool) -> Option<u64> {
        if !may {
            return None;
        }
        let mut ahead = *self;
        for _ in 0..ROUNDS {
            if is(&ahead) {
                return Some(ahead.at);
            }
            let cycle = ahead.next_mark()?;
            ahead.run_to(cycle);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chip::M328p;

    type Timer = super::Timer<M328p>;

    /// A small xorshift, so a failure repeats from its seed.
    struct Random(u64);

    impl Random {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 20) % n
        }

        fn byte(&mut self) -> u8 {
            self.below(256).to_le_bytes()[0]
        }

        /// A number that fits `timer`, often one where things happen.
        fn count(&mut self, timer: &Timer) -> u16 {
            let near = [
                0,
                1,
                2,
                timer.top(),
                timer.top().wrapping_sub(1),
                timer.max(),
            ];
            let any = u16::try_from(self.below(u64::from(timer.max()) + 1)).unwrap();
            match self.below(4) {
                0 => near[usize::try_from(self.below(6)).unwrap()] & timer.max(),
                1 => any & 0x0f,
                _ => any,
            }
        }
    }

    /// A timer of 8 bits, counting every cycle from cycle 0.
    fn timer(a: u8, b: u8, compare: [u16; 2]) -> Timer {
        let mut timer = Timer::new(0);
        timer.set_control(0, a).unwrap();
        timer.set_control(1, b | 1).unwrap();
        for (x, value) in compare.into_iter().enumerate() {
            timer.set_compare(x, value);
        }
        timer
    }

    /// The level on a pin after each of the next `clocks`.
    fn levels(timer: &mut Timer, x: usize, clocks: u64) -> Vec<bool> {
        (0..clocks)
            .map(|_| {
                timer.clock();
                timer.out[x]
            })
            .collect()
    }

    fn high(levels: &[bool]) -> usize {
        levels.iter().filter(|level| **level).count()
    }

    #[test]
    fn the_count_goes_around_after_256_clocks() {
        let mut timer = timer(0, 0, [0, 0]);
        timer.run_to(255);
        assert_eq!((timer.count(), timer.flags & TOV), (255, 0));
        timer.run_to(256);
        assert_eq!((timer.count(), timer.flags & TOV), (0, TOV));
    }

    #[test]
    fn the_prescaler_does_not_wait_for_the_timer() {
        // Started at cycle 100 on the clock over 64: the prescaler has been
        // running since 0, so the first clock is at 128, not at 164.
        let mut timer = Timer::new(0);
        timer.run_to(100);
        timer.set_control(1, 3).unwrap();
        assert_eq!(timer.ahead(127).count(), 0);
        assert_eq!(timer.ahead(128).count(), 1);
        assert_eq!(timer.ahead(128 + 64 * 9).count(), 10);
        // Started over, it counts from there.
        timer.restart_prescaler();
        assert_eq!(timer.ahead(163).count(), 0);
        assert_eq!(timer.ahead(164).count(), 1);
    }

    #[test]
    fn fast_pwm_is_high_for_one_more_than_it_compares_with() {
        // The datasheet's (OCR + 1) / 256.
        for compare in [0, 1, 63, 127, 200, 254, 255] {
            let mut timer = timer(0x83, 0, [compare, 0]);
            levels(&mut timer, 0, 256);
            let round = levels(&mut timer, 0, 256);
            assert_eq!(high(&round), usize::from(compare) + 1, "{compare}");
            // In one pulse.
            let rises = (0..256).filter(|n| round[*n] && !round[(n + 255) % 256]);
            assert!(rises.count() <= 1, "{compare}");
        }
        // And inverted, the rest of the round.
        let mut timer = timer(0xc3, 0, [63, 0]);
        levels(&mut timer, 0, 256);
        assert_eq!(high(&levels(&mut timer, 0, 256)), 192);
    }

    #[test]
    fn phase_correct_pwm_is_high_for_twice_what_it_compares_with() {
        // The datasheet's OCR / 255, over a round of 510 clocks.
        for compare in [0, 1, 100, 127, 254, 255] {
            let mut timer = timer(0x21, 0, [0, compare]);
            levels(&mut timer, 1, 510);
            let round = levels(&mut timer, 1, 510);
            assert_eq!(high(&round), 2 * usize::from(compare), "{compare}");
        }
        // The high part is centered on the bottom, whatever its width: that is
        // what the mode is for.
        for compare in [10, 200] {
            let mut timer = timer(0x21, 0, [0, compare]);
            levels(&mut timer, 1, 255);
            // From the top down to the bottom, and up again.
            let round = levels(&mut timer, 1, 510);
            let first = round.iter().position(|level| *level).unwrap();
            let last = round.iter().rposition(|level| *level).unwrap();
            assert_eq!(first, 509 - last, "{compare}");
        }
    }

    #[test]
    fn ctc_flips_its_pin_every_time_it_gets_to_the_top() {
        // 16 MHz over 2 × (1 + 99): the datasheet's formula for the frequency.
        let mut timer = timer(0x42, 0, [99, 200]);
        let levels = levels(&mut timer, 0, 1_000);
        let flips: Vec<_> = (1..1_000).filter(|n| levels[*n] != levels[n - 1]).collect();
        assert_eq!(flips, [99, 199, 299, 399, 499, 599, 699, 799, 899, 999]);
        assert_eq!(timer.flags, OCF[0]);
    }

    #[test]
    fn pwm_takes_a_new_compare_value_only_at_the_bottom() {
        let mut timer = timer(0x83, 0, [100, 0]);
        timer.run_to(256 + 10);
        timer.set_compare(0, 20);
        assert_eq!(timer.compare(0), 20);
        // This round still comes down after 101 clocks.
        timer.run_to(256 + 100);
        assert!(timer.out[0]);
        timer.run_to(256 + 101);
        assert!(!timer.out[0]);
        // The next one after 21.
        timer.run_to(512 + 20);
        assert!(timer.out[0]);
        timer.run_to(512 + 21);
        assert!(!timer.out[0]);
    }

    #[test]
    fn a_write_to_the_count_hides_the_match_after_it() {
        let mut timer = timer(0x02, 0, [50, 200]);
        timer.set_count(50);
        timer.run_to(1);
        assert_eq!((timer.count(), timer.flags), (0, 0));
        // The next time around it shows, on the clock after the count is 50.
        timer.run_to(51);
        assert_eq!((timer.count(), timer.flags), (50, 0));
        timer.run_to(52);
        assert_eq!((timer.count(), timer.flags), (0, OCF[0]));
    }

    #[test]
    fn a_forced_match_moves_the_pin_and_raises_no_flag() {
        let mut timer = timer(0x40, 0, [50, 0]);
        timer.force(0);
        assert_eq!((timer.out[0], timer.flags), (true, 0));
        // In PWM it does nothing.
        timer.set_control(0, 0x83).unwrap();
        timer.force(0);
        assert!(timer.out[0]);
    }

    #[test]
    fn timer_1_counts_to_what_icr1_says() {
        // Mode 14, as a servo library sets it: a round of 40 000 clocks.
        let mut timer = Timer::new(1);
        timer.set_control(0, 0x82).unwrap();
        timer.set_control(1, 0x19).unwrap();
        timer.set_capture(39_999);
        timer.set_compare(0, 2_999);
        timer.run_to(40_000);
        assert_eq!(
            (timer.count(), timer.flags),
            (0, TOV | ICF | OCF[0] | OCF[1])
        );
        let round = levels(&mut timer, 0, 40_000);
        assert_eq!(high(&round), 3_000);
    }

    #[test]
    fn it_catches_its_count_on_the_edge_chosen() {
        let mut timer = Timer::new(1);
        timer.set_control(1, 0x41).unwrap();
        assert_eq!(timer.caught(true, 1_234), Some(1_234));
        assert_eq!(timer.caught(false, 1_234), None);
        timer.catch(1_234);
        assert_eq!((timer.capture(), timer.flags), (1_234, ICF));
        // While ICR1 is the top, an edge leaves it alone.
        timer.set_control(1, 0x59).unwrap();
        assert_eq!(timer.caught(true, 2_000), None);
        assert_eq!(Timer::new(0).caught(false, 5), None);
    }

    #[test]
    fn modes_the_chip_has_not_stop_the_run() {
        let mut timer = Timer::new(0);
        timer.set_control(1, 0x08).unwrap();
        let error = timer.set_control(1, 0x09).unwrap_err();
        assert_eq!(error, "timer 0 in mode 4, which the chip has not");
        // On its pin it has the same modes, and no others.
        let error = timer.set_control(1, 0x0f).unwrap_err();
        assert_eq!(error, "timer 0 in mode 4, which the chip has not");
        assert!(Timer::new(2).set_control(1, 0x07).is_ok());
        let error = Timer::new(1).set_control(1, 0x81).unwrap_err();
        assert_eq!(error, "the noise canceler of timer 1");
    }

    /// A pulse on its pin: up at `cycle`, down a few cycles later.
    fn pulse(timer: &mut Timer, cycle: u64) -> (bool, bool) {
        (timer.pin(true, cycle), timer.pin(false, cycle + 4))
    }

    #[test]
    fn it_counts_the_edges_of_its_pin_three_cycles_after_each() {
        // The rising ones, then the falling.
        for (select, rising) in [(0x07, true), (0x06, false)] {
            let mut timer = Timer::new(0);
            timer.set_control(1, select).unwrap();
            assert_eq!(pulse(&mut timer, 100), (rising, !rising));
            let edge = if rising { 100 } else { 104 };
            assert_eq!(timer.ahead(edge + 2).count(), 0, "{select}");
            assert_eq!(timer.ahead(edge + 3).count(), 1, "{select}");
            // Left alone, it stays where it is.
            assert_eq!(timer.ahead(1_000_000).count(), 1);
            for n in 0..10 {
                pulse(&mut timer, 1_000 + 10 * n);
            }
            assert_eq!(timer.ahead(2_000).count(), 11);
        }
        // Timer 2 has no pin: the same bits are two more of its prescaler.
        let mut timer = Timer::new(2);
        timer.set_control(1, 0x06).unwrap();
        assert!(!timer.pin(true, 10) && !timer.pin(false, 20));
        assert_eq!(timer.ahead(256).count(), 1);
    }

    #[test]
    fn edges_closer_than_the_chip_can_sample_are_lost() {
        let mut timer = Timer::new(1);
        timer.set_control(1, 0x07).unwrap();
        // One every two cycles is counted, one a cycle after another is not.
        assert!(timer.pin(true, 100));
        assert!(!timer.pin(true, 101));
        assert!(timer.pin(true, 102));
        assert!(timer.pin(true, 104));
        assert_eq!(timer.ahead(106).count(), 2);
        assert_eq!(timer.ahead(107).count(), 3);
    }

    #[test]
    fn counting_its_pin_it_says_when_it_will_ask_and_when_it_will_move() {
        // It goes around at 4, and flips OC0A as it does.
        let mut timer = Timer::new(0);
        timer.set_control(0, 0x42).unwrap();
        timer.set_control(1, 0x07).unwrap();
        timer.set_compare(0, 3);
        timer.set_compare(1, 200);
        timer.mask = OCF[0];
        for n in 0..3 {
            pulse(&mut timer, 100 + 10 * n);
            assert_eq!((timer.asks(), timer.moves()), (None, None));
        }
        timer.run_to(130);
        // Three edges took it to 3, and the fourth takes it around.
        assert_eq!((timer.count(), timer.rises(OCF[0])), (3, None));
        pulse(&mut timer, 130);
        assert_eq!(timer.asks(), Some(133));
        assert_eq!(timer.moves(), Some(133));
        assert_eq!(timer.rises(OCF[0]), Some(133));
        assert_eq!(timer.rises(TOV), None);
        timer.run_to(200);
        assert_eq!(
            (timer.count(), timer.flags, timer.out[0]),
            (0, OCF[0], true)
        );
        assert_eq!(timer.rises(OCF[0]), None);
        assert!(timer.is_up(OCF[0], 200) && !timer.is_up(TOV, 200));
    }

    #[test]
    fn a_stopped_clock_keeps_the_count_and_the_prescaler() {
        // On the clock over 64, three cycles before its next count.
        let mut timer = Timer::new(0);
        timer.set_control(1, 0x03).unwrap();
        timer.stop(64 * 5 - 3);
        assert_eq!(timer.ahead(1_000_000).count(), 4);
        assert_eq!((timer.asks(), timer.moves()), (None, None));
        timer.resume(1_000_000);
        assert_eq!(timer.ahead(1_000_002).count(), 4);
        assert_eq!(timer.ahead(1_000_003).count(), 5);
        assert_eq!(timer.ahead(1_000_003 + 64).count(), 6);
        // Stopped, the edges of its pin are not counted.
        let mut timer = Timer::new(1);
        timer.set_control(1, 0x07).unwrap();
        pulse(&mut timer, 10);
        timer.stop(100);
        assert_eq!(pulse(&mut timer, 200), (false, false));
        timer.resume(300);
        pulse(&mut timer, 400);
        assert_eq!(timer.ahead(500).count(), 2);
    }

    #[test]
    fn it_tells_the_cycle_a_flag_next_goes_up() {
        let mut timer = Timer::new(0);
        timer.set_control(1, 0x01).unwrap();
        timer.set_compare(0, 99);
        assert_eq!(timer.rises(OCF[0]), Some(100));
        assert_eq!(timer.rises(TOV), Some(256));
        timer.run_to(150);
        // Up, it does not go up again until it is taken down.
        assert_eq!(timer.rises(OCF[0]), None);
        timer.flags = 0;
        assert_eq!(timer.rises(OCF[0]), Some(356));
        assert_eq!(Timer::new(1).rises(TOV), None);
    }

    /// Any timer, in any mode it has.
    fn any(random: &mut Random) -> Timer {
        loop {
            let mut timer = Timer::new(usize::try_from(random.below(3)).unwrap());
            let b = random.byte() & 0x18 | 1;
            if timer.set_control(0, random.byte() & 0xf3).is_err()
                || timer.set_control(1, b).is_err()
            {
                continue;
            }
            timer.capture = random.count(&timer);
            for x in 0..2 {
                let value = random.count(&timer);
                timer.set_compare(x, value);
                timer.compare[x] = random.count(&timer);
            }
            timer.count = random.count(&timer);
            timer.down = timer.shape == Shape::Phase && random.below(2) == 1;
            timer.mask = random.byte() & (TOV | OCF[0] | OCF[1] | ICF);
            return timer;
        }
    }

    fn state(timer: &Timer) -> impl PartialEq + std::fmt::Debug {
        (
            (timer.count, timer.down, timer.blocked),
            (timer.compare, timer.written, timer.capture),
            (timer.flags, timer.out),
        )
    }

    #[test]
    fn catching_up_is_the_same_as_counting_every_clock() {
        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        for case in 0..3_000 {
            let mut lazy = any(&mut random);
            let mut eager = lazy;
            for jump in 0..6 {
                // Mostly short, sometimes many rounds of the longest there is.
                let clocks = match random.below(12) {
                    0 => random.below(600_000),
                    1..=3 => random.below(5_000),
                    _ => random.below(40),
                };
                let from = lazy;
                lazy.run(clocks);
                for _ in 0..clocks {
                    eager.clock();
                }
                assert_eq!(
                    format!("{:?}", state(&lazy)),
                    format!("{:?}", state(&eager)),
                    "case {case}, jump {jump} of {clocks}, from {from:?}"
                );
                // What a program might do on the way.
                match random.below(4) {
                    0 => (lazy.flags, eager.flags) = (0, 0),
                    1 => {
                        let count = random.count(&lazy);
                        lazy.set_count(count);
                        eager.set_count(count);
                    }
                    2 => {
                        let value = random.count(&lazy);
                        lazy.set_compare(1, value);
                        eager.set_compare(1, value);
                    }
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn it_says_when_it_will_ask_and_when_it_will_move_a_pin() {
        let mut random = Random(0x2545_f491_4f6c_dd1d);
        for case in 0..400 {
            let timer = any(&mut random);
            // The clock over 8, so that a clock is not a cycle.
            let mut timer = Timer {
                shift: Some(3),
                flags: 0,
                ..timer
            };
            timer.run_to(random.below(50));
            // Further than this, the test does not look.
            let far = timer.at + 8 * 70_000;
            let found = |is: &dyn Fn(&Timer) -> bool| {
                let mut ahead = timer;
                (timer.at..far).find(|cycle| {
                    ahead.run_to(*cycle);
                    is(&ahead)
                })
            };
            let asks = found(&|ahead| ahead.flags & ahead.mask != 0);
            let near = |cycle: &u64| *cycle < far;
            assert_eq!(timer.asks().filter(near), asks, "case {case}: {timer:?}");
            let moves =
                found(&|ahead| (0..2).any(|x| ahead.drives(x) && ahead.out[x] != timer.out[x]));
            assert_eq!(timer.moves().filter(near), moves, "case {case}: {timer:?}");
        }
    }
}
