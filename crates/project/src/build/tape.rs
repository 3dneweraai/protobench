//! What a bench remembers of its run: everything that was done to it, and what
//! it was at every so often. With both, it goes back to any instant: to the
//! state kept before it, and from there it does it all again.
//!
//! It is exact because a run repeats itself to the last bit, when it is cut
//! at the same instants: so where each run ended is written down too. That is
//! mostly the same step over and over, which takes no more room for a minute
//! than for one.

mod back;
mod log;

pub use back::{Found, Look, Search, Sought};
pub(super) use log::Log;

use std::{collections::VecDeque, sync::Arc};

use protobench_contracts::{Span, Time};
use protobench_core::BenchError;
use protobench_engine_avr::AnyAvr;

use super::Built;
use crate::{Did, Generator, Kind, OnAir};

/// How often the state is kept.
const EVERY: Span = Span::from_ms(100);
/// The older they are, the further from each other they may be: by one part in
/// so many of their age. What is a minute old has all of its states, and what
/// is ten has one for each second.
const AGES: u64 = 600;
/// But never further than this: it is what is done again to get to an instant
/// between two.
const FURTHEST: Span = Span::from_ms(2_000);

/// Something that was done to the bench.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// It ran until then.
    Run(Time),
    /// What there was to do at the very instant it was at was done.
    Settle,
    /// What everything did was counted, and the counts began again.
    Count,
    /// A button was pressed or let go of, by its part.
    Press(usize, bool),
    /// The same, of a key of a keypad.
    Key(usize, usize, bool),
    /// What a hand sets on a part was set.
    Set(usize, Box<Kind>),
    /// A part burned, for having taken this much.
    Burn(usize, f64),
    /// Another was put in the place of a part.
    Replace(usize),
    /// Bytes sent to the serial port.
    Type(Box<[u8]>),
    /// What a generator was told to play.
    Generate(usize, Arc<Generator>),
    /// Something was done on the network around it.
    Air(Arc<OnAir>),
}

/// Acts that came one after the other.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Acts {
    /// Only this one.
    One(Act),
    /// So many times it ran for as long, and was counted.
    Steps(Span, u64),
}

impl Acts {
    fn len(&self) -> u64 {
        match self {
            Self::One(_) => 1,
            Self::Steps(_, count) => count * 2,
        }
    }
}

/// Acts, and where they are among all.
#[derive(Debug, Clone)]
struct Stretch {
    /// The place of its first act among all there were.
    place: u64,
    /// When it began.
    from: Time,
    acts: Acts,
}

impl Stretch {
    fn end(&self) -> u64 {
        self.place + self.acts.len()
    }

    /// The act at a place inside it.
    fn at(&self, place: u64) -> Act {
        match &self.acts {
            Acts::One(act) => act.clone(),
            Acts::Steps(long, _) => {
                let nth = place - self.place;
                if nth % 2 == 1 {
                    return Act::Count;
                }
                let gone = long.as_ps() * (nth / 2 + 1);
                Act::Run(self.from + Span::from_ps(gone))
            }
        }
    }

    /// Leaves only what came before a place inside it.
    fn cut(&mut self, place: u64) -> Option<Act> {
        let Acts::Steps(_, count) = &mut self.acts else {
            return None;
        };
        let kept = place - self.place;
        *count = kept / 2;
        // Half a step is a run that was not counted.
        (kept % 2 == 1).then(|| self.at(place - 1))
    }
}

/// Writes down an act after the others, that began at `from` and was over at
/// `to`. Whether it takes any more room.
fn push(acts: &mut VecDeque<Stretch>, place: u64, from: Time, act: Act, to: Time) -> bool {
    if act == Act::Count
        && let Some(Stretch {
            acts: ran @ Acts::One(Act::Run(_)),
            from: began,
            ..
        }) = acts.back_mut()
    {
        // A step: one more of those before it, if it is as long.
        let long = to - *began;
        *ran = Acts::Steps(long, 1);
        let last = acts.len() - 1;
        if let Some(Stretch {
            acts: Acts::Steps(before, count),
            ..
        }) = last.checked_sub(1).and_then(|n| acts.get_mut(n))
            && *before == long
        {
            *count += 1;
            acts.pop_back();
        }
        return false;
    }
    acts.push_back(Stretch {
        place,
        from,
        acts: Acts::One(act),
    });
    true
}

/// Leaves only the acts that came before a place.
fn cut(all: &mut VecDeque<Stretch>, place: u64) {
    while all.back().is_some_and(|acts| acts.place >= place) {
        all.pop_back();
    }
    if let Some(last) = all.back_mut()
        && last.end() > place
        && let Some(half) = last.cut(place)
    {
        let from = last.from;
        let Acts::Steps(long, count) = last.acts else {
            return;
        };
        if count == 0 {
            all.pop_back();
        }
        all.push_back(Stretch {
            place: place - 1,
            from: from + Span::from_ps(long.as_ps() * count),
            acts: Acts::One(half),
        });
    }
}

/// A state, as what is not the same as in the first of its group.
#[derive(Debug, Clone)]
struct Kept {
    at: Time,
    /// The place of the first act that came after it.
    place: u64,
    first: Arc<[u8]>,
    other: Box<[u8]>,
}

/// What a bench has behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Past {
    /// The first instant there is a way back to, where the bench is, and the
    /// last instant it got to.
    pub from: Time,
    /// See `from`.
    pub now: Time,
    /// See `from`.
    pub to: Time,
    /// Whether it went back, and what came after is still there.
    pub is_behind: bool,
    /// How many times what came after was dropped, for the bench to go on from
    /// where it was. While it is the same number, what anybody else saw of
    /// later instants is still what comes.
    pub dropped: u32,
    /// The states kept.
    pub states: usize,
    /// What all of it takes, in bytes, and what it may take.
    pub bytes: usize,
    /// See `bytes`.
    pub most: usize,
    /// All the bytes of state that were ever kept, before they were made
    /// smaller: what remembering costs a run.
    pub taken: u64,
}

/// Where the bench is, by what was written down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spot {
    /// Right after an act.
    After,
    /// Inside a run that was cut to look at it there. To go on as if it was
    /// not, it goes back first.
    Inside,
    /// Somewhere a run that went wrong left it: there is nothing to write
    /// down until it goes back.
    Nowhere,
}

/// See the module.
#[derive(Debug)]
pub(super) struct Tape {
    most: usize,
    /// How many bytes may still be written before all of it is measured
    /// again.
    room: usize,
    acts: VecDeque<Stretch>,
    kept: VecDeque<Kept>,
    spot: Spot,
    /// The place of the act that comes next, and the instant the last one
    /// before it was over.
    place: u64,
    at: Time,
    /// One past the place of the last act there is, and when that was over.
    end: u64,
    until: Time,
    /// How many times what came after was dropped.
    dropped: u32,
    /// The bytes of all the states as they were taken: what it cost.
    taken: u64,
}

impl Tape {
    fn new(most: usize, now: Time) -> Self {
        Self {
            most,
            room: 0,
            acts: VecDeque::new(),
            kept: VecDeque::new(),
            spot: Spot::After,
            place: 0,
            at: now,
            end: 0,
            until: now,
            dropped: 0,
            taken: 0,
        }
    }

    fn is_behind(&self) -> bool {
        self.place < self.end
    }

    fn act(&self, place: u64) -> Option<Act> {
        let next = self.acts.partition_point(|acts| acts.end() <= place);
        let stretch = self.acts.get(next).filter(|acts| acts.place <= place);
        stretch.map(|acts| acts.at(place))
    }

    /// Writes down an act that was over at `to`.
    fn write(&mut self, act: Act, to: Time) {
        let (place, from) = (self.place, self.at);
        (self.place, self.end) = (place + 1, place + 1);
        (self.at, self.until) = (to, to);
        let bytes = size_of::<Stretch>() + typed(&act);
        if !push(&mut self.acts, place, from, act, to) {
            return;
        }
        match self.room.checked_sub(bytes) {
            Some(room) => self.room = room,
            None => self.trim(),
        }
    }

    /// Lets go of the oldest while it takes more than it may. It leaves some
    /// room, not to be measured at every step.
    fn trim(&mut self) {
        let (all, spare) = (self.bytes(), self.most / 32);
        if all + spare > self.most {
            while self.bytes() + 2 * spare > self.most && self.kept.len() > 2 {
                self.kept.pop_front();
                let from = self.kept[0].place;
                while self.acts.front().is_some_and(|acts| acts.end() <= from) {
                    self.acts.pop_front();
                }
            }
        }
        self.room = self.most.saturating_sub(self.bytes());
    }

    /// Forgets what came after where it is: how many acts.
    fn drop_future(&mut self) -> u64 {
        self.dropped += 1;
        let place = self.place;
        cut(&mut self.acts, place);
        self.kept.retain(|kept| kept.place <= place);
        let count = self.end - place;
        (self.end, self.until) = (place, self.at);
        count
    }

    fn keep(&mut self, at: Time, state: &[u8]) {
        self.taken += state.len() as u64;
        let last = self.kept.back().map(|kept| kept.first.clone());
        // Once too much is other, it is the first of another group.
        let near = last.map(|first| (pack(&first, state), first));
        let near = near.filter(|(other, _)| other.len() < state.len() / 4);
        let (other, first) = near.unwrap_or_else(|| (pack(state, state), state.into()));
        self.kept.push_back(Kept {
            at,
            place: self.place,
            first,
            other,
        });
        self.thin(at);
        self.trim();
    }

    /// Lets go of states that are nearer to each other than their age asks
    /// for.
    fn thin(&mut self, now: Time) {
        let mut n = 1;
        while n + 1 < self.kept.len() {
            let age = (now - self.kept[n].at).as_ps();
            let gap = (age / AGES).min(FURTHEST.as_ps());
            if gap < EVERY.as_ps() {
                break;
            }
            if (self.kept[n + 1].at - self.kept[n - 1].at).as_ps() <= gap {
                self.kept.remove(n);
            } else {
                n += 1;
            }
        }
    }

    fn bytes(&self) -> usize {
        let mut before: Option<&Arc<[u8]>> = None;
        let mut all = self.acts.len() * size_of::<Stretch>();
        for acts in &self.acts {
            if let Acts::One(act) = &acts.acts {
                all += typed(act);
            }
        }
        for kept in &self.kept {
            all += size_of::<Kept>() + kept.other.len();
            if !before.is_some_and(|before| Arc::ptr_eq(before, &kept.first)) {
                all += kept.first.len();
            }
            before = Some(&kept.first);
        }
        all
    }

    /// The last state kept at an instant or before it; the first of all when
    /// there is none.
    fn before(&self, at: Time) -> Option<&Kept> {
        let after = self.kept.partition_point(|kept| kept.at <= at);
        self.kept.get(after.saturating_sub(1))
    }
}

/// The bytes an act has besides itself.
fn typed(act: &Act) -> usize {
    match act {
        Act::Type(bytes) => bytes.len(),
        Act::Set(_, kind) => size_of_val(&**kind),
        Act::Air(what) => size_of::<OnAir>() + what.size(),
        Act::Generate(_, now) => size_of::<Generator>() + now.id.len() + now.wave.size(),
        _ => 0,
    }
}

/// Appends a number in as few bytes as it takes, seven bits in each.
fn put(mut number: usize, to: &mut Vec<u8>) {
    while number > 0x7f {
        to.push(number.to_le_bytes()[0] | 0x80);
        number >>= 7;
    }
    to.push(number.to_le_bytes()[0]);
}

fn get(from: &mut &[u8]) -> usize {
    let (mut number, mut shift) = (0, 0);
    while let Some((&byte, rest)) = from.split_first() {
        *from = rest;
        number |= usize::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            break;
        }
        shift += 7;
    }
    number
}

/// What of a state is not as in `first`: how long it is; then, over and over,
/// how many bytes are the same, how many are not, and those.
fn pack(first: &[u8], state: &[u8]) -> Box<[u8]> {
    let is_same = |at: usize| first.get(at) == state.get(at);
    let mut packed = Vec::new();
    put(state.len(), &mut packed);
    let mut at = 0;
    while at < state.len() {
        let same = (at..state.len()).take_while(|at| is_same(*at)).count();
        let from = at + same;
        if from == state.len() {
            break;
        }
        // Two that are the same between others are not worth a stop.
        let mut to = from + 1;
        while to < state.len() && !(to..(to + 3).min(state.len())).all(is_same) {
            to += 1;
        }
        put(same, &mut packed);
        put(to - from, &mut packed);
        packed.extend_from_slice(&state[from..to]);
        at = to;
    }
    packed.into()
}

fn unpack(first: &[u8], mut packed: &[u8]) -> Vec<u8> {
    let long = get(&mut packed);
    let mut state = first.to_vec();
    state.resize(long, 0);
    let mut at = 0;
    while !packed.is_empty() {
        at += get(&mut packed);
        let count = get(&mut packed).min(packed.len());
        let (other, rest) = packed.split_at(count);
        state[at..at + other.len()].copy_from_slice(other);
        at += other.len();
        packed = rest;
    }
    state
}

impl Built {
    /// Remembers from now on, in at most so many bytes, all that is done to
    /// the bench: with it, [`Built::seek`] goes back. What it remembered
    /// before is gone.
    ///
    /// Only what is done through this is remembered: not what is done to
    /// [`Built::bench`] itself, nor sent to [`Built::serial`] and not with
    /// [`Built::type_in`].
    pub fn remember(&mut self, most: usize) {
        // What came after where it is, if it went back, is gone as well.
        self.log_forgets();
        let mut tape = Tape::new(most, self.bench.now());
        if let Some(was) = &self.tape {
            tape.dropped = was.dropped;
        }
        self.tape = Some(Box::new(tape));
    }

    /// Remembers nothing any more, and forgets what it did.
    pub fn forget(&mut self) {
        self.log_forgets();
        self.tape = None;
    }

    /// Whether it went back, and what came after is still there.
    pub fn is_behind(&self) -> bool {
        self.tape.as_ref().is_some_and(|tape| tape.is_behind())
    }

    /// When a part burned last, by now, if it remembers that.
    pub fn burned(&self, part: usize) -> Option<Time> {
        let tape = self.tape.as_ref()?;
        let done = tape.acts.iter().rev();
        let mut done = done.filter(|acts| acts.place < tape.place);
        let burned = done.find(|acts| matches!(acts.acts, Acts::One(Act::Burn(n, _)) if n == part));
        burned.map(|acts| acts.from)
    }

    /// What it remembers, once there is any.
    pub fn past(&self) -> Option<Past> {
        let tape = self.tape.as_ref()?;
        Some(Past {
            from: tape.kept.front()?.at,
            now: self.shown(tape),
            to: tape.until,
            is_behind: tape.is_behind(),
            dropped: tape.dropped,
            states: tape.kept.len(),
            bytes: tape.bytes(),
            most: tape.most,
            taken: tape.taken,
        })
    }

    /// The instant it is at. After something went wrong it is at none, and the
    /// last there is a way to is told.
    fn shown(&self, tape: &Tape) -> Time {
        if tape.spot == Spot::Nowhere {
            tape.until
        } else {
            self.bench.now()
        }
    }

    /// [`Past::dropped`] alone, which costs nothing to ask at every step.
    pub fn dropped(&self) -> Option<u32> {
        self.tape.as_ref().map(|tape| tape.dropped)
    }

    /// Goes to an instant it remembers, back or forward, or to the nearest to
    /// it. What comes after is kept, and it can go forward again, until
    /// [`Built::go_on`] or until anything is done to it.
    ///
    /// What the board said and nobody took is lost, and what it says on the
    /// way is of the past, and not said again.
    pub fn seek(&mut self, to: Time) -> Result<(), BenchError> {
        let Some(mut tape) = self.tape.take() else {
            return Ok(());
        };
        // After an error there is no way back in what is written.
        self.unstopped(|built| built.play(&mut tape, to))?;
        self.tape = Some(tape);
        Ok(())
    }

    /// Does something again: where a debugger stops was not there then, and
    /// what the board says was already said.
    fn unstopped<T>(&mut self, act: impl FnOnce(&mut Self) -> T) -> T {
        let stops = self.avr().map(AnyAvr::stops).unwrap_or_default();
        self.stop_at(&[]);
        let done = act(self);
        self.stop_at(&stops);
        self.serial.take();
        done
    }

    fn stop_at(&mut self, stops: &[u32]) {
        if let Some(chip) = self.avr_mut() {
            chip.stop_at(stops);
        }
    }

    fn play(&mut self, tape: &mut Tape, to: Time) -> Result<(), BenchError> {
        let Some(kept) = tape.before(to) else {
            return Ok(());
        };
        let to = to.max(kept.at).min(tape.until);
        // From where it is may be less to do again.
        let goes_on = tape.spot == Spot::After && tape.at <= to && tape.place >= kept.place;
        if !goes_on {
            self.rewind(&unpack(&kept.first, &kept.other))?;
            (tape.place, tape.at) = (kept.place, kept.at);
            tape.spot = Spot::After;
        }
        self.play_on(tape, to)
    }

    /// Does what came right before where it is again, and ends there. What
    /// each step of them counted is handed over with the instant they began
    /// at: it may be a little sooner than was asked, or later when no more is
    /// remembered.
    pub(crate) fn retrace(
        &mut self,
        back: Span,
        mut each: impl FnMut(&Self, Time, &Did),
    ) -> Result<(), BenchError> {
        let now = self.bench.now();
        let Some(mut tape) = self.tape.take() else {
            return Ok(());
        };
        let from = Time::from_ps(now.as_ps().saturating_sub(back.as_ps()));
        self.unstopped(|built| {
            let Some(kept) = tape.before(from) else {
                return Ok(());
            };
            let from = kept.at;
            built.rewind(&unpack(&kept.first, &kept.other))?;
            (tape.place, tape.at) = (kept.place, from);
            tape.spot = Spot::After;
            built.play_telling(&mut tape, now, |built, did| each(built, from, did))
        })?;
        self.tape = Some(tape);
        Ok(())
    }

    /// Does again what comes next, up to an instant it got to, from right
    /// after an act.
    fn play_on(&mut self, tape: &mut Tape, to: Time) -> Result<(), BenchError> {
        self.play_telling(tape, to, |_, _| {})
    }

    /// The same, and tells what is counted on the way.
    fn play_telling(
        &mut self,
        tape: &mut Tape,
        to: Time,
        mut each: impl FnMut(&Self, &Did),
    ) -> Result<(), BenchError> {
        while let Some(act) = tape.act(tape.place) {
            if matches!(act, Act::Run(end) if end > to) {
                break;
            }
            if act == Act::Count {
                let did = self.count();
                each(self, &did);
            } else {
                self.redo(act)?;
            }
            (tape.place, tape.at) = (tape.place + 1, self.bench.now());
        }
        if tape.at < to {
            tape.spot = Spot::Inside;
            self.advance(to).1?;
        }
        Ok(())
    }

    fn redo(&mut self, act: Act) -> Result<(), BenchError> {
        match act {
            Act::Run(until) => self.advance(until).1,
            Act::Settle => self.bench.run_until(self.bench.now()),
            Act::Count => {
                self.count();
                Ok(())
            }
            Act::Press(part, pressed) => self.push(part, pressed),
            Act::Key(part, key, pressed) => self.push_key(part, key, pressed),
            Act::Set(part, kind) => self.turn(part, *kind),
            Act::Burn(part, by) => self.char(part, by).map(drop),
            Act::Replace(part) => self.mend(part),
            Act::Type(bytes) => {
                self.serial.send(self.bench.now(), &bytes);
                Ok(())
            }
            Act::Generate(generator, now) => {
                self.generate(generator, &now);
                Ok(())
            }
            Act::Air(what) => {
                self.change_air(&what);
                Ok(())
            }
        }
    }

    /// Goes on from where it is: what came after is forgotten. Anything that
    /// is done to a bench that went back does this first.
    pub fn go_on(&mut self) {
        let now = self.bench.now();
        let Some(tape) = &mut self.tape else { return };
        let is_inside = tape.spot == Spot::Inside;
        let dropped = tape.is_behind().then(|| (tape.drop_future(), tape.at));
        if let Some((count, at)) = dropped {
            self.log_drops(count, at);
        }
        if is_inside && let Some(tape) = &mut self.tape {
            // The run that was cut to look at it did end here.
            tape.spot = Spot::After;
            tape.write(Act::Run(now), now);
            self.logs(&Act::Run(now), now);
        }
    }

    /// What comes before a run: its state is kept, when the last one is old
    /// enough.
    fn begins(&mut self) {
        self.go_on();
        let now = self.bench.now();
        let Some(mut tape) = self.tape.take() else {
            return;
        };
        let last = tape.kept.back().map(|kept| kept.at);
        if tape.spot != Spot::Nowhere && last.is_none_or(|last| now - last >= EVERY) {
            let mut state = Vec::new();
            // One it cannot tell is told by the one before it.
            if self.snapshot(&mut state).is_ok() {
                tape.keep(now, &state);
            }
        }
        self.tape = Some(tape);
    }

    /// Writes down what was done.
    fn wrote(&mut self, act: Act) {
        self.wrote_until(act, self.bench.now());
    }

    /// The same, for an act that was over at `now`.
    fn wrote_until(&mut self, act: Act, now: Time) {
        self.logs(&act, now);
        if let Some(tape) = &mut self.tape
            && tape.spot != Spot::Nowhere
        {
            // With no state before it, there is no way back to it.
            if tape.kept.is_empty() {
                (tape.at, tape.until) = (now, now);
            } else {
                tape.write(act, now);
            }
        }
    }

    /// Runs everything until `deadline`: the bench, and what moves on it. The
    /// chip may stop before, where it was told to: then it ends there, with
    /// [`BenchError::Paused`].
    pub fn run_until(&mut self, deadline: Time) -> Result<(), BenchError> {
        self.begins();
        let from = self.bench.now();
        let (is_settled, ran) = self.advance(deadline);
        if !matches!(ran, Ok(()) | Err(BenchError::Paused)) {
            // It is done again up to the instruction that went wrong, which
            // is not. Of what else goes wrong, nothing is.
            let chip = self.board.chip().time(&self.bench, self.chip);
            let is_chip = matches!(ran, Err(BenchError::Engine { .. }));
            let good = chip.filter(|to| is_chip && (from..=deadline).contains(to));
            if let Some(to) = good.filter(|to| *to > from) {
                self.wrote_until(Act::Run(to), to);
            }
            self.goes_nowhere();
            return ran;
        }
        let now = self.bench.now();
        if now > from {
            self.wrote(Act::Run(now));
        }
        if is_settled {
            self.wrote(Act::Settle);
        }
        ran
    }

    /// What went on on the bench since the last time this was asked.
    pub fn did(&mut self) -> Did {
        self.go_on();
        let did = self.count();
        self.wrote(Act::Count);
        did
    }

    /// Presses or lets go of a button, or of the knob of an encoder.
    pub fn press(&mut self, button: usize, pressed: bool) -> Result<(), BenchError> {
        self.go_on();
        self.push(button, pressed)?;
        self.wrote(Act::Press(button, pressed));
        Ok(())
    }

    /// Holds down a key of a keypad, or lets go of it.
    pub fn press_key(&mut self, part: usize, key: usize, pressed: bool) -> Result<(), BenchError> {
        self.go_on();
        self.push_key(part, key, pressed)?;
        self.wrote(Act::Key(part, key, pressed));
        Ok(())
    }

    /// Sets what a person sets on a part, with everything running: a switch, a
    /// knob, how warm or how far something is.
    pub fn set(&mut self, part: usize, kind: Kind) -> Result<(), BenchError> {
        self.go_on();
        self.turn(part, kind)?;
        self.wrote(Act::Set(part, Box::new(kind)));
        Ok(())
    }

    /// Has a generator play what it now says, from now on, or turns it off,
    /// with everything running. Where its outputs go is as it was built.
    pub fn set_generator(&mut self, generator: usize, now: &Generator) {
        self.go_on();
        self.generate(generator, now);
        if self.tape.is_some() || self.log.is_some() {
            self.wrote(Act::Generate(generator, Arc::new(now.clone())));
        }
    }

    /// Does something on the network around the board, when its chip has a
    /// radio. What is opened has a number, when there is somebody to open it
    /// from: see [`protobench_air::Network::opened`].
    pub fn set_on_air(&mut self, what: OnAir) -> Option<u64> {
        self.go_on();
        let number = self.change_air(&what);
        self.wrote(Act::Air(Arc::new(what)));
        number
    }

    /// Burns a part: from now on nothing goes through it. Of what has a chip
    /// inside it is not known what is left, and it stays as it is. Whether it
    /// burned is the answer.
    pub fn burn(&mut self, part: usize) -> Result<bool, BenchError> {
        self.burn_by(part, self.harms.took(part))
    }

    /// The same of a part that burned already, on a bench that this one takes
    /// the place of: it is told what burned it there.
    pub fn burn_by(&mut self, part: usize, by: f64) -> Result<bool, BenchError> {
        self.go_on();
        let burned = self.char(part, by)?;
        self.wrote(Act::Burn(part, by));
        Ok(burned)
    }

    /// Puts another in the place of a part that burned.
    pub fn replace(&mut self, part: usize) -> Result<(), BenchError> {
        self.go_on();
        self.mend(part)?;
        self.wrote(Act::Replace(part));
        Ok(())
    }

    /// Types to the board on its serial port.
    pub fn type_in(&mut self, bytes: &[u8]) {
        self.go_on();
        self.serial.send(self.bench.now(), bytes);
        self.wrote(Act::Type(bytes.into()));
    }
}

#[cfg(test)]
mod tests;
