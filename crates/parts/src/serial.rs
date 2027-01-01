//! The other end of a board's serial port: the chip between it and the USB
//! cable, and the line to whoever sits at the computer.

use std::{
    collections::VecDeque,
    fmt,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
};

use protobench_contracts::{
    Descriptor, Drive, Engine, EngineError, Fidelity, Input, Ohm, Output, PinId, PinInfo, Span,
    State, Stop, Time, Unfit, Value, Volt, snapshots, state,
};

/// How a chip makes the frames of its serial port, and how fast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Framing {
    /// How long a bit lasts.
    pub bit: Span,
    /// Data bits in a frame, 5 to 9.
    pub bits: u8,
    /// Whether the parity bit makes the ones of a frame odd; `None` with no
    /// parity bit.
    pub odd: Option<bool>,
    /// Stop bits, 1 or 2.
    pub stops: u8,
    /// Whether the chip has its transmitter on.
    pub sends: bool,
    /// Whether it has its receiver on.
    pub listens: bool,
}
state!(value Framing { bit, bits, odd, stops, sends, listens });

impl Framing {
    /// Bits a second.
    pub fn baud(&self) -> f64 {
        1.0 / self.bit.as_secs_f64()
    }

    fn makes_sense(&self) -> bool {
        self.bit.as_ps() > 0 && (5..=9).contains(&self.bits) && (1..=2).contains(&self.stops)
    }

    /// Bits from the start of a frame to its first stop bit.
    fn before_stop(&self) -> u8 {
        1 + self.bits + u8::from(self.odd.is_some())
    }

    /// The parity bit that goes with `data`, if there is one.
    fn parity(&self, data: u16) -> Option<bool> {
        let ones = data.count_ones() % 2 == 1;
        self.odd.map(|odd| ones != odd)
    }

    /// The levels of a frame with `byte`, the first in the low bit, and how
    /// many they are.
    fn levels(&self, byte: u8) -> (u16, u8) {
        let data = u16::from(byte) & ((1 << self.bits) - 1);
        // The start bit is the zero below the data.
        let (mut levels, mut count) = (data << 1, 1 + self.bits);
        if let Some(parity) = self.parity(data) {
            levels |= u16::from(parity) << count;
            count += 1;
        }
        levels |= ((1 << self.stops) - 1) << count;
        (levels, count + self.stops)
    }
}

/// What is kept of what the chip said, when nobody takes it.
const KEPT: usize = 1 << 16;

struct Shared {
    framing: Box<dyn Fn() -> Framing + Send + Sync>,
    /// Bytes on their way to the chip, and the instant each was typed at.
    typed: Mutex<VecDeque<(Time, u8)>>,
    /// How many they are: this is looked at far more often than they are.
    waiting: AtomicUsize,
    /// What the chip said and nobody took yet.
    said: Mutex<Vec<u8>>,
    broken: AtomicU64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Whoever held it wrote whole bytes or none.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A serial line to a chip on the bench, held from outside it: what the chip
/// says comes out here, and what is typed here goes to the chip.
///
/// Cloned, it is the same line.
#[derive(Clone)]
pub struct Line(Arc<Shared>);

impl fmt::Debug for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Line")
            .field("framing", &self.framing())
            .field("waiting", &self.waiting())
            .finish_non_exhaustive()
    }
}

impl Line {
    /// A line to a chip that tells how it makes its frames when `framing` is
    /// asked. The line follows: it needs no baud rate set.
    pub fn new(framing: impl Fn() -> Framing + Send + Sync + 'static) -> Self {
        Self(Arc::new(Shared {
            framing: Box::new(framing),
            typed: Mutex::default(),
            waiting: AtomicUsize::new(0),
            said: Mutex::default(),
            broken: AtomicU64::new(0),
        }))
    }

    /// How the chip makes its frames now.
    pub fn framing(&self) -> Framing {
        (self.0.framing)()
    }

    /// Sends bytes to the chip, one after the other, from the instant `at`
    /// on: the bench's now, or later.
    pub fn send(&self, at: Time, bytes: &[u8]) {
        let mut typed = lock(&self.0.typed);
        typed.extend(bytes.iter().map(|byte| (at, *byte)));
        self.0.waiting.store(typed.len(), Ordering::Relaxed);
    }

    /// Bytes sent that are not on the wire yet.
    pub fn waiting(&self) -> usize {
        self.0.waiting.load(Ordering::Relaxed)
    }

    /// Takes what the chip said since the last time.
    pub fn take(&self) -> Vec<u8> {
        std::mem::take(&mut *lock(&self.0.said))
    }

    /// Frames that came with a stop bit that was low or a parity bit that
    /// was wrong, and were dropped.
    pub fn broken(&self) -> u64 {
        self.0.broken.load(Ordering::Relaxed)
    }

    /// Takes what was typed up to an instant: for who has no wire between the
    /// chip and the cable, and gives it the bytes.
    pub fn typed(&self, until: Time) -> Vec<u8> {
        let mut bytes = Vec::new();
        while self.next().is_some_and(|at| at <= until) {
            bytes.extend(self.pop());
        }
        bytes
    }

    /// The chip said these, with no wire in between.
    pub fn hear(&self, bytes: impl IntoIterator<Item = u8>) {
        for byte in bytes {
            self.say(byte);
        }
    }

    /// The instant the next byte to send was typed at.
    pub fn next(&self) -> Option<Time> {
        if self.waiting() == 0 {
            return None;
        }
        lock(&self.0.typed).front().map(|(at, _)| *at)
    }

    fn pop(&self) -> Option<u8> {
        let mut typed = lock(&self.0.typed);
        let byte = typed.pop_front().map(|(_, byte)| byte);
        self.0.waiting.store(typed.len(), Ordering::Relaxed);
        byte
    }

    /// Drops what was typed and is not on the wire.
    fn forget(&self) {
        lock(&self.0.typed).clear();
        self.0.waiting.store(0, Ordering::Relaxed);
    }

    fn say(&self, byte: u8) {
        let mut said = lock(&self.0.said);
        if said.len() >= KEPT {
            // The oldest half goes.
            said.drain(..KEPT / 2);
        }
        said.push(byte);
    }
}

/// Kept and put back in place: whoever holds one goes on seeing this. What the
/// chip said is not in it: that is for who listens to keep.
impl State for Line {
    fn save(&self, to: &mut Vec<u8>) {
        lock(&self.0.typed).to_state(to);
        self.broken().to_state(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        let typed = VecDeque::<(Time, u8)>::from_state(from)?;
        self.0.waiting.store(typed.len(), Ordering::Relaxed);
        *lock(&self.0.typed) = typed;
        self.0
            .broken
            .store(u64::from_state(from)?, Ordering::Relaxed);
        // What it said and nobody took is of a run that is not this one.
        lock(&self.0.said).clear();
        Ok(())
    }
}

/// A frame on its way to the chip.
#[derive(Debug, Clone, Copy)]
struct Out {
    start: Time,
    bit: Span,
    /// Its levels, the first in the low bit, and how many they are.
    levels: u16,
    count: u8,
}
state!(value Out { start, bit, levels, count });

impl Out {
    fn at(&self, bit: u64) -> Time {
        self.start + Span::from_ps(bit * self.bit.as_ps())
    }

    fn end(&self) -> Time {
        self.at(u64::from(self.count))
    }

    /// Which of its bits is on the wire at `at`, at or after its start.
    fn bit(&self, at: Time) -> u64 {
        (at - self.start).as_ps() / self.bit.as_ps()
    }

    /// The level of bit `n`. After the frame the line rests high.
    fn level_of(&self, n: u64) -> bool {
        n >= u64::from(self.count) || self.levels >> n & 1 == 1
    }

    fn level(&self, at: Time) -> bool {
        at < self.start || self.level_of(self.bit(at))
    }

    /// The first instant after `at` at which its level changes, or its end.
    fn next(&self, at: Time) -> Time {
        if at < self.start {
            return self.start;
        }
        let now = self.bit(at);
        let later =
            (now + 1..u64::from(self.count)).find(|n| self.level_of(*n) != self.level_of(now));
        later.map_or_else(|| self.end(), |n| self.at(n))
    }
}

/// A frame on its way from the chip.
#[derive(Debug, Clone, Copy)]
struct Come {
    start: Time,
    framing: Framing,
}
state!(value Come { start, framing });

impl Come {
    /// The middle of bit `n`, where it is read.
    fn middle(&self, n: u8) -> Time {
        let bit = self.framing.bit.as_ps();
        self.start + Span::from_ps(u64::from(n) * bit + bit / 2)
    }

    /// The middle of its first stop bit, where all of it is known.
    fn done(&self) -> Time {
        self.middle(self.framing.before_stop())
    }
}

/// The chip between a board's serial port and its USB cable, an `ATmega16U2`
/// on an Uno, with the computer behind it. It reads the frames the board's
/// chip sends and hands the bytes to a [`Line`], and sends the chip, bit by
/// bit, what the line is given.
///
/// Through 1 kΩ, as on the board: anything else plugged in pins 0 and 1
/// wins. And at the rate and with the frames the chip is set to, whatever
/// they are.
#[derive(Debug)]
pub struct UsbSerial {
    descriptor: Descriptor,
    line: Line,
    supply: Volt,
    now: Time,
    /// The level it holds its output at; `None` before it first does.
    shown: Option<bool>,
    /// The frame it is sending.
    out: Option<Out>,
    /// No frame starts before this: the last one is not over.
    free: Time,
    /// The level on its input.
    high: bool,
    /// The frame it is reading, and each change of level in it.
    come: Option<Come>,
    edges: Vec<(Time, bool)>,
}
state!(struct UsbSerial {
    line, now, shown, out, free, high, come, edges,
} leaves { descriptor, supply });

impl UsbSerial {
    /// Where it listens: on the chip's `TXD`, pin 1 of an Uno.
    pub const RX: PinId = PinId(0);
    /// Where it talks: to the chip's `RXD`, pin 0 of an Uno.
    pub const TX: PinId = PinId(1);
    /// The resistor between it and each pin.
    pub const SERIES: Ohm = Ohm(1_000.0);

    /// A converter fed with `supply`, at this end of `line`.
    pub fn new(line: Line, supply: Volt) -> Self {
        Self {
            descriptor: Descriptor {
                name: "usb-serial".into(),
                fidelity: Fidelity::Behaviour,
                capabilities: Vec::new(),
                pins: ["RX", "TX"]
                    .map(|name| PinInfo { name: name.into() })
                    .to_vec(),
            },
            line,
            supply,
            now: Time::ZERO,
            shown: None,
            out: None,
            free: Time::ZERO,
            // A line nothing holds reads as one at rest.
            high: true,
            come: None,
            edges: Vec::new(),
        }
    }

    /// The level its output should be at now.
    fn wanted(&self) -> bool {
        self.out.is_none_or(|out| out.level(self.now))
    }

    /// Reads the frame that came, once its first stop bit is half over.
    fn read(&mut self) {
        let Some(come) = self.come.filter(|come| come.done() <= self.now) else {
            return;
        };
        self.come = None;
        let framing = come.framing;
        // Low from the start, until the first change says otherwise.
        let level = |n: u8| {
            let at = come.middle(n);
            let before = self.edges.iter().rev().find(|(when, _)| *when <= at);
            before.is_some_and(|(_, level)| *level)
        };
        if level(0) {
            // Too short for a start bit: noise.
            return;
        }
        let data = (0..framing.bits).fold(0, |data, n| data | u16::from(level(1 + n)) << n);
        let parity = framing.parity(data);
        let is_whole = level(framing.before_stop())
            && parity.is_none_or(|parity| parity == level(1 + framing.bits));
        if is_whole {
            // A ninth bit has nowhere to go.
            self.line.say(data.to_le_bytes()[0]);
        } else {
            self.line.0.broken.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Ends the frame it was sending, if it is over, and begins the next, if
    /// one waits and its instant has come.
    fn send(&mut self) {
        if let Some(out) = self.out.filter(|out| out.end() <= self.now) {
            self.free = out.end();
            self.out = None;
        }
        if self.out.is_some() || self.line.next().is_none_or(|at| at > self.now) {
            return;
        }
        let framing = self.line.framing();
        let Some(byte) = self.line.pop() else {
            return;
        };
        if framing.makes_sense() {
            let (levels, count) = framing.levels(byte);
            self.out = Some(Out {
                start: self.now,
                bit: framing.bit,
                levels,
                count,
            });
        }
    }
}

impl Engine for UsbSerial {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        if self.shown != Some(self.wanted()) {
            return Some(self.now);
        }
        let sends = match self.out {
            Some(out) => Some(out.next(self.now)),
            None => self.line.next().map(|at| at.max(self.free)),
        };
        let reads = self.come.map(|come| come.done());
        let first = match (sends, reads) {
            (Some(sends), Some(reads)) => Some(sends.min(reads)),
            (sends, reads) => sends.or(reads),
        };
        first.map(|at| at.max(self.now))
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        while let Some(at) = self.next_event().filter(|at| *at <= deadline) {
            self.now = at;
            self.read();
            self.send();
            let level = self.wanted();
            if self.shown != Some(level) {
                self.shown = Some(level);
                let voltage = if level { self.supply } else { Volt(0.0) };
                out.push(Output::Drive {
                    pin: Self::TX,
                    drive: Drive::Source {
                        voltage,
                        resistance: Self::SERIES,
                    },
                });
                return Ok(Stop::Output);
            }
        }
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        let Input::Pin { pin, voltage } = input else {
            return Err(EngineError::Unsupported(format!("{input:?}")));
        };
        if ![Self::RX, Self::TX].contains(&pin) {
            return Err(EngineError::Unsupported(format!("{input:?}")));
        }
        self.now = at;
        // A frame that is over at this very instant does not see the change.
        self.read();
        let high = voltage.is_none_or(|v| v.0 > self.supply.0 / 2.0);
        if pin != Self::RX || high == self.high {
            return Ok(());
        }
        self.high = high;
        if self.come.is_some() {
            self.edges.push((at, high));
            return Ok(());
        }
        // A start bit, if the chip is talking at all: with its transmitter
        // off the pin is the program's, to blink a light with.
        let framing = self.line.framing();
        if !high && framing.sends && framing.makes_sense() {
            self.come = Some(Come { start: at, framing });
            self.edges.clear();
        }
        Ok(())
    }

    fn reset(&mut self) {
        // What was typed was typed in a run that is gone.
        self.line.forget();
        *self = Self::new(self.line.clone(), self.supply);
    }

    snapshots!();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn framing(bit: u64, bits: u8, odd: Option<bool>, stops: u8) -> Framing {
        Framing {
            bit: Span::from_ps(bit),
            bits,
            odd,
            stops,
            sends: true,
            listens: true,
        }
    }

    /// The instants a converter changes its output at, and what to, up to
    /// `end`, never asking for more than `slice` at a time.
    fn talk(usb: &mut UsbSerial, end: Time, slice: Span) -> Vec<(Time, bool)> {
        let mut changes = Vec::new();
        let mut out = Vec::new();
        while usb.now() < end {
            out.clear();
            let deadline = (usb.now() + slice).min(end);
            if usb.advance(deadline, &mut out).unwrap() == Stop::Deadline {
                continue;
            }
            let [
                Output::Drive {
                    pin: UsbSerial::TX,
                    drive:
                        Drive::Source {
                            voltage,
                            resistance,
                        },
                },
            ] = out[..]
            else {
                panic!("{out:?}");
            };
            assert_eq!(resistance, UsbSerial::SERIES);
            changes.push((usb.now(), voltage.0 > 2.5));
        }
        changes
    }

    /// Gives a converter these changes of level on its input, and lets it
    /// run to `end`.
    fn hear(usb: &mut UsbSerial, changes: &[(Time, bool)], end: Time) {
        let mut out = Vec::new();
        for &(at, high) in changes {
            while usb.next_event().is_some_and(|event| event <= at) {
                usb.advance(at, &mut out).unwrap();
            }
            let voltage = Some(Volt(if high { 5.0 } else { 0.0 }));
            let pin = UsbSerial::RX;
            usb.apply(at, Input::Pin { pin, voltage }).unwrap();
        }
        while usb.next_event().is_some_and(|event| event <= end) {
            usb.advance(end, &mut out).unwrap();
        }
    }

    #[test]
    fn what_is_typed_goes_out_bit_by_bit() {
        let line = Line::new(|| framing(104_000, 8, None, 1));
        let mut usb = UsbSerial::new(line.clone(), Volt(5.0));
        let ps = Time::from_ps;
        // An "A", 0100 0001, the low bit first, and a "B" right behind it.
        line.send(ps(1_000), b"AB");
        assert_eq!(line.waiting(), 2);
        let bit = |n: u64| ps(1_000 + 104_000 * n);
        assert_eq!(
            talk(&mut usb, ps(5_000_000), Span::from_ps(5_000_000)),
            [
                // The line rests high.
                (ps(0), true),
                (bit(0), false),
                (bit(1), true),
                (bit(2), false),
                (bit(7), true),
                (bit(8), false),
                (bit(9), true),
                // The second, when the stop bit of the first is over.
                (bit(10), false),
                (bit(12), true),
                (bit(13), false),
                (bit(17), true),
                (bit(18), false),
                (bit(19), true),
            ]
        );
        assert_eq!(line.waiting(), 0);
    }

    #[test]
    fn however_the_run_is_cut_it_talks_the_same() {
        let said = |slice: u64| {
            let line = Line::new(|| framing(8_681, 7, Some(true), 2));
            let mut usb = UsbSerial::new(line.clone(), Volt(5.0));
            line.send(Time::from_ps(333), b"so it goes");
            line.send(Time::from_ps(700_000), &[0x00, 0xff, 0x55]);
            talk(&mut usb, Time::from_ps(2_000_000), Span::from_ps(slice))
        };
        let whole = said(2_000_000);
        assert!(whole.len() > 60);
        for slice in [1_000_003, 8_681, 977, 13] {
            assert_eq!(said(slice), whole, "cut every {slice} ps");
        }
    }

    #[test]
    fn one_hears_what_the_other_says_in_any_frame() {
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut random = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 33) % n
        };
        for _ in 0..200 {
            let bits = u8::try_from(5 + random(5)).unwrap();
            let odd = [None, Some(false), Some(true)][usize::try_from(random(3)).unwrap()];
            let stops = u8::try_from(1 + random(2)).unwrap();
            let made = framing(500 + random(200_000), bits, odd, stops);
            let bytes: Vec<u8> = (0..12).map(|_| random(256).to_le_bytes()[0]).collect();
            let (here, there) = (Line::new(move || made), Line::new(move || made));
            let mut talks = UsbSerial::new(here.clone(), Volt(5.0));
            let mut hears = UsbSerial::new(there.clone(), Volt(5.0));
            // Some at once, some after a rest.
            here.send(Time::from_ps(random(5_000)), &bytes[..7]);
            let later = Time::from_ps(made.bit.as_ps() * 100 + random(made.bit.as_ps()));
            here.send(later, &bytes[7..]);
            let end = later + Span::from_ps(made.bit.as_ps() * 80);
            let wave = talk(&mut talks, end, Span::from_ps(end.as_ps()));
            hear(&mut hears, &wave, end);
            // Only what fits in a frame gets there.
            let mask = u8::MAX >> 8_u8.saturating_sub(bits);
            let sent: Vec<u8> = bytes.iter().map(|byte| byte & mask).collect();
            assert_eq!(there.take(), sent, "{made:?}");
            assert_eq!(there.broken(), 0, "{made:?}");
            assert_eq!(there.take(), [] as [u8; 0]);
        }
    }

    #[test]
    fn a_frame_that_came_wrong_is_dropped_and_counted() {
        let ps = Time::from_ps;
        // 7E1 at 1 000 ps a bit, and a "7", 011 0111: five ones.
        let made = framing(1_000, 7, Some(false), 1);
        let frame = |from: u64, levels: [u8; 10]| {
            let mut changes = Vec::new();
            let mut last = true;
            for (n, level) in (0..).zip(levels) {
                if (level == 1) != last {
                    last = level == 1;
                    changes.push((ps(from + 1_000 * n), last));
                }
            }
            if !last {
                changes.push((ps(from + 10_000), true));
            }
            changes
        };
        let hears = |changes: &[(Time, bool)]| {
            let line = Line::new(move || made);
            let mut usb = UsbSerial::new(line.clone(), Volt(5.0));
            hear(&mut usb, changes, ps(100_000));
            (line.take(), line.broken())
        };
        // Start, the data from its low end, the parity, stop.
        let good = [0, 1, 1, 1, 0, 1, 1, 0, 1, 1];
        assert_eq!(hears(&frame(5_000, good)), (b"7".to_vec(), 0));
        // The parity bit the other way.
        let odd = [0, 1, 1, 1, 0, 1, 1, 0, 0, 1];
        assert_eq!(hears(&frame(5_000, odd)), (Vec::new(), 1));
        // No stop bit.
        let open = [0, 1, 1, 1, 0, 1, 1, 0, 1, 0];
        assert_eq!(hears(&frame(5_000, open)), (Vec::new(), 1));
        // A good one after a bad one is heard.
        let mut both = frame(5_000, open);
        both.extend(frame(20_000, good));
        assert_eq!(hears(&both), (b"7".to_vec(), 1));
        // A dip too short to be a start bit is nothing at all.
        let dip = [(ps(5_000), false), (ps(5_300), true)];
        assert_eq!(hears(&dip), (Vec::new(), 0));
    }

    #[test]
    fn a_chip_that_is_not_talking_is_not_heard() {
        let mut quiet = framing(1_000, 8, None, 1);
        quiet.sends = false;
        let line = Line::new(move || quiet);
        let mut usb = UsbSerial::new(line.clone(), Volt(5.0));
        // A light on pin 1, blinking.
        let blinks: Vec<_> = (1..40)
            .map(|n| (Time::from_ps(n * 7_000), n % 2 == 0))
            .collect();
        hear(&mut usb, &blinks, Time::from_ps(400_000));
        assert_eq!((line.take(), line.broken()), (Vec::new(), 0));
    }

    #[test]
    fn it_keeps_only_the_last_of_what_nobody_takes() {
        let line = Line::new(|| framing(1_000, 8, None, 1));
        for n in 0..KEPT + 10 {
            line.say(n.to_le_bytes()[0]);
        }
        let kept = line.take();
        assert_eq!(kept.len(), KEPT / 2 + 10);
        assert_eq!(kept.last(), Some(&(KEPT + 9).to_le_bytes()[0]));
    }

    #[test]
    fn reset_drops_what_was_typed() {
        let line = Line::new(|| framing(1_000, 8, None, 1));
        let mut usb = UsbSerial::new(line.clone(), Volt(5.0));
        line.send(Time::from_ps(50), b"x");
        usb.reset();
        assert_eq!(line.waiting(), 0);
        let end = Time::from_ps(100_000);
        assert_eq!(
            talk(&mut usb, end, Span::from_ps(100_000)),
            [(Time::ZERO, true)]
        );
    }
}
