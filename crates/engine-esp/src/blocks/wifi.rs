//! The radio's digital side, as much of it as Espressif's closed library asks
//! for. Espressif documents none of it: what each register means is taken from
//! esp32sim (<https://github.com/mikroverk/esp32sim>), files
//! `esp-soc/src/wifi/mac.rs`, `esp32c3/src/wifi.rs` and `esp32c3/src/bus.rs`,
//! Copyright (c) 2026 Joakim Eriksson, Alice and Mattia Fiumara, under the MIT
//! license, whose text is in `licenses/esp32sim.txt`.

use protobench_contracts::state;

use super::{Block, bit};
use crate::pace::{NEVER, TICKS};

/// Offsets from the first of its three pages, which are the same in each chip.
const RECEIVE_RELOAD: u32 = 0x084;
const RECEIVE_FIRST: u32 = 0x088;
const RECEIVE_NEXT: u32 = 0x08c;
const RECEIVE_LAST: u32 = 0x090;

/// One of the clocks of the part of the Wi-Fi that takes frames.
#[derive(Debug)]
pub(crate) struct Clock {
    /// Bits of the register of all clocks that make it tell what it is at, and
    /// that set it.
    pub(crate) tells: u32,
    pub(crate) sets: u32,
    /// Where it tells it, and where what it is set to is.
    pub(crate) told: u32,
    pub(crate) from: u32,
}

/// What differs between the chips that have it: offsets from the first of its
/// pages, and bits.
#[derive(Debug)]
pub(crate) struct Shape {
    /// Queues that send, the register of the first, 8 above that of the next,
    /// and what became of its frame, as far above that of the next.
    pub(crate) queues: u32,
    pub(crate) first: u32,
    pub(crate) result: (u32, u32),
    /// What happened, and where that is cleared.
    pub(crate) events: (u32, u32),
    /// Which of it asks, where a register says so.
    pub(crate) let_through: Option<u32>,
    pub(crate) errors: (u32, u32),
    pub(crate) done: (u32, u32),
    pub(crate) power: Option<(u32, u32)>,
    /// Where it says that it is ready.
    pub(crate) ready: u32,
    /// Where the microseconds are, where a register has them.
    pub(crate) now: Option<u32>,
    pub(crate) clock: u32,
    pub(crate) clocks: &'static [Clock],
    /// What happens when a frame came.
    pub(crate) received: u32,
    /// Whether it only takes frames when it is told to.
    pub(crate) is_told: bool,
    /// What the addresses of its lists begin with: only their low 20 bits are
    /// in its registers.
    pub(crate) memory: u32,
    /// The words in front of a frame that came: of the channel, the
    /// microsecond, and how many bytes it has.
    pub(crate) header: fn(u32, u32, u32) -> Vec<u32>,
}

const SENT: u32 = 7;

const PLACE: u32 = 0xf_ffff;

/// Bytes of the three pages.
const LEN: usize = 0x3000;
/// Ticks in a microsecond.
const MICROSECOND: u64 = TICKS / 1_000_000;

/// The part of the Wi-Fi that takes frames from memory and puts them there.
#[derive(Debug)]
pub(crate) struct Wifi {
    pub(crate) shape: &'static Shape,
    words: Vec<u32>,
    events: u32,
    power: u32,
    done: u32,
    errors: u32,
    /// Its clocks: microseconds away from those of the chip, and what each
    /// last told.
    apart: [u64; 3],
    told: [u64; 3],
    /// The list of places for what comes.
    first: u32,
    next: u32,
    last: u32,
    /// The program gave a list since the last frame came.
    is_given: bool,
    /// Queues the program started and where what they send is.
    pub(crate) sending: Vec<(u32, u32)>,
}

state!(struct Wifi {
    words, events, power, done, errors, apart, told, first, next, last, is_given, sending,
} leaves { shape });

impl Shape {
    fn queue(&self, at: u32) -> Option<u32> {
        (0..self.queues).find(|n| self.first - 8 * n == at)
    }
}

impl Wifi {
    pub(crate) fn new(shape: &'static Shape) -> Self {
        Self {
            shape,
            words: vec![0; LEN / 4],
            events: 0,
            power: 0,
            done: 0,
            errors: 0,
            apart: [0; 3],
            told: [0; 3],
            first: 0,
            next: 0,
            last: 0,
            is_given: false,
            sending: Vec::new(),
        }
    }

    /// It forgets its lists, and keeps its settings.
    pub(crate) fn restart(&mut self) {
        (self.first, self.next, self.last, self.is_given) = (0, 0, 0, false);
        (self.events, self.done, self.errors) = (0, 0, 0);
        self.sending.clear();
    }

    /// What a queue sent is gone, and somebody got it.
    pub(crate) fn sent(&mut self, queue: u32) {
        self.done |= 1 << queue;
        self.events |= 1 << SENT;
        self.words[((self.shape.first - 8 * queue) / 4) as usize] &= !(3 << 30);
        let (result, apart) = self.shape.result;
        self.words[((result - apart * queue) / 4) as usize] &= !(0xf << 12);
    }

    /// Where the next frame goes, if the program gave a place.
    pub(crate) fn place(&self) -> Option<u32> {
        let is_deaf = self.shape.is_told && !bit(self.words[RECEIVE_RELOAD as usize / 4], 31);
        if self.next == 0 || is_deaf {
            None
        } else {
            Some(self.shape.memory | self.next)
        }
    }

    /// The place it was at is taken: it goes on at the head of the list it was
    /// given since, if it was.
    pub(crate) const fn go_to_given(&mut self) -> bool {
        let is_given = self.is_given;
        if is_given {
            self.next = self.first;
            self.is_given = false;
        }
        is_given
    }

    /// A frame was put where `place` says, and `next` comes after it.
    pub(crate) const fn received(&mut self, place: u32, next: u32) {
        self.last = place & PLACE | 1 << 24;
        self.next = next & PLACE;
        self.is_given = false;
        self.events |= self.shape.received;
    }

    /// The register of a list: the whole address on the chips that have it.
    const fn list(&self, place: u32) -> u32 {
        if self.shape.is_told {
            self.shape.memory | place
        } else {
            place
        }
    }

    /// Its clocks tell what they are at, or are set.
    fn turn_clocks(&mut self, value: u32, now: u64) {
        let now = now / MICROSECOND;
        for (n, clock) in self.shape.clocks.iter().enumerate() {
            if value & clock.tells != 0 {
                self.told[n] = now.wrapping_add(self.apart[n]);
            }
            if value & clock.sets != 0 {
                let at = clock.from as usize / 4;
                let to = u64::from(self.words[at]) | u64::from(self.words[at + 1]) << 32;
                self.apart[n] = to.wrapping_sub(now);
            }
        }
    }

    /// The registers that are not only what was written there.
    fn own(&self, at: u32, now: u64) -> Option<u32> {
        let shape = self.shape;
        let told = shape
            .clocks
            .iter()
            .zip(self.told)
            .find_map(|(clock, told)| {
                let word = at.wrapping_sub(clock.told);
                (word == 0 || word == 4).then(|| (told >> (8 * word)) as u32)
            });
        Some(match at {
            _ if told.is_some() => return told,
            RECEIVE_FIRST => self.list(self.first),
            RECEIVE_NEXT => self.list(self.next),
            RECEIVE_LAST => self.list(self.last),
            _ if at == shape.ready => self.words[at as usize / 4] | 1,
            _ if at == shape.events.0 => self.events,
            _ if at == shape.errors.0 => self.errors,
            _ if at == shape.done.0 => self.done & 0x1f,
            _ if Some(at) == shape.power.map(|power| power.0) => self.power,
            _ if Some(at) == shape.now => (now / MICROSECOND) as u32,
            _ => return None,
        })
    }
}

impl Block for Wifi {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        let word = *self.words.get(at as usize / 4)?;
        Some(self.own(at, now).unwrap_or(word))
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        let mut kept = value;
        let shape = self.shape;
        match at {
            RECEIVE_FIRST => {
                // One that receives goes on where it is until its list ends.
                self.first = value & PLACE;
                self.is_given = true;
                if self.next == 0 {
                    self.next = self.first;
                }
            }
            RECEIVE_RELOAD => {
                if bit(value, 0) && self.next == 0 {
                    self.next = self.first;
                }
                kept &= !1;
            }
            _ if at == shape.events.1 => self.events &= !value,
            _ if at == shape.errors.1 => self.errors &= !value,
            _ if at == shape.done.1 => self.done &= !value,
            _ if Some(at) == shape.power.map(|power| power.1) => self.power &= !value,
            _ if at == shape.clock => self.turn_clocks(value, now),
            _ => {
                if let Some(queue) = shape.queue(at)
                    && bit(value, 31)
                {
                    self.sending.push((queue, shape.memory | value & PLACE));
                }
            }
        }
        *self.words.get_mut(at as usize / 4)? = kept;
        Some(())
    }

    fn asks(&self) -> bool {
        let let_through = self.shape.let_through;
        let let_through = let_through.map_or(!0, |at| self.words[at as usize / 4]);
        self.events & let_through != 0 || self.power != 0
    }
}

/// The analog front of the radio. It measures a perfect one: a measurement
/// that is started ends a microsecond later, and finds nothing to correct.
#[derive(Debug)]
pub(crate) struct Front {
    shape: &'static FrontShape,
    words: Vec<u32>,
    ends: u64,
}

state!(struct Front { words, ends } leaves { shape });

/// Where a measurement is started, and where and with which bit it says that
/// it is over.
#[derive(Debug)]
pub(crate) struct FrontShape {
    pub(crate) measure: u32,
    pub(crate) measured: u32,
    pub(crate) over: u32,
}

impl Front {
    pub(crate) fn new(shape: &'static FrontShape) -> Self {
        Self {
            shape,
            words: vec![0; 0x400],
            ends: NEVER,
        }
    }
}

impl Block for Front {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        let word = *self.words.get(at as usize / 4)?;
        let is_over = at == self.shape.measured && now >= self.ends;
        Some(word | u32::from(is_over) << self.shape.over)
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        let FrontShape {
            measure,
            measured,
            over,
        } = *self.shape;
        let word = self.words.get_mut(at as usize / 4)?;
        if at == measure && value & 3 == 3 && *word & 3 != 3 {
            self.ends = now + MICROSECOND;
        }
        if at == measured && measure == measured {
            *word = value & !(1 << over);
        } else if at != measured {
            *word = value;
        }
        Some(())
    }
}
