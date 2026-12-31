//! The radio's digital side, as much of it as Espressif's closed library asks
//! for. Espressif documents none of it: what each register means is taken from
//! esp32sim (<https://github.com/mikroverk/esp32sim>), files
//! `esp-soc/src/wifi/mac.rs`, `esp32c3/src/wifi.rs` and `esp32c3/src/bus.rs`,
//! Copyright (c) 2026 Joakim Eriksson, Alice and Mattia Fiumara, under the MIT
//! license, whose text is in `licenses/esp32sim.txt`.

use protobench_contracts::state;

use super::{Block, bit};
use crate::pace::{NEVER, TICKS};

/// Queues that send. The register of the first is at 0xd08, and each of the
/// others 8 below the one before.
const QUEUES: u32 = 11;
const FIRST_QUEUE: u32 = 0xd08;

/// Offsets from the first of its three pages.
const RECEIVE_RELOAD: u32 = 0x084;
const RECEIVE_FIRST: u32 = 0x088;
const RECEIVE_NEXT: u32 = 0x08c;
const RECEIVE_LAST: u32 = 0x090;
const EVENTS: u32 = 0xc3c;
const CLEAR_EVENTS: u32 = 0xc40;
const CLEAR_ERRORS: u32 = 0xca4;
const ERRORS: u32 = 0xca8;
const CLEAR_DONE: u32 = 0xcac;
const DONE: u32 = 0xcb0;
const START: u32 = 0xd14;
const CLOCK_DOES: u32 = 0x200c;
const CLOCK_LOAD: u32 = 0x2010;
const CLOCK_TOLD: u32 = 0x2018;
const POWER_EVENTS: u32 = 0x2118;
const CLEAR_POWER: u32 = 0x211c;
/// What became of the frame of a queue; that of each other is 76 below.
const RESULT: u32 = 0x2320;

const SENT: u32 = 7;
const RECEIVED: u32 = 1 << 14 | 1 << 24;

/// The addresses of its lists have only their low 20 bits in its registers.
const PLACE: u32 = 0xf_ffff;
const MEMORY: u32 = 0x3fc0_0000;

/// Bytes of the three pages.
const LEN: usize = 0x3000;
/// Ticks in a microsecond.
const MICROSECOND: u64 = TICKS / 1_000_000;

/// The part of the Wi-Fi that takes frames from memory and puts them there.
#[derive(Debug)]
pub(crate) struct Wifi {
    words: Vec<u32>,
    events: u32,
    power: u32,
    done: u32,
    errors: u32,
    /// Its clock: microseconds away from those of the chip.
    apart: i64,
    told: u64,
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
} leaves {});

const fn queue(at: u32) -> Option<u32> {
    if at <= FIRST_QUEUE && at > FIRST_QUEUE - 8 * QUEUES && (FIRST_QUEUE - at).is_multiple_of(8) {
        Some((FIRST_QUEUE - at) / 8)
    } else {
        None
    }
}

impl Wifi {
    pub(crate) fn new() -> Self {
        Self {
            words: vec![0; LEN / 4],
            events: 0,
            power: 0,
            done: 0,
            errors: 0,
            apart: 0,
            told: 0,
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
        self.words[((FIRST_QUEUE - 8 * queue) / 4) as usize] &= !(3 << 30);
        self.words[((RESULT - 76 * queue) / 4) as usize] &= !(0xf << 12);
    }

    /// Where the next frame goes, if the program gave a place.
    pub(crate) const fn place(&self) -> Option<u32> {
        if self.next == 0 {
            None
        } else {
            Some(MEMORY | self.next)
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
        self.events |= RECEIVED;
    }

    const fn clock(&self, now: u64) -> u64 {
        ((now / MICROSECOND) as i64).wrapping_add(self.apart) as u64
    }
}

impl Block for Wifi {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        Some(match at {
            START => self.words[at as usize / 4] | 1,
            EVENTS => self.events,
            RECEIVE_FIRST => self.first,
            RECEIVE_NEXT => self.next,
            RECEIVE_LAST => self.last,
            ERRORS => self.errors,
            DONE => self.done & 0xf,
            POWER_EVENTS => self.power,
            CLOCK_TOLD => self.told as u32,
            0x201c => (self.told >> 32) as u32,
            _ => *self.words.get(at as usize / 4)?,
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        let mut kept = value;
        match at {
            CLEAR_EVENTS => self.events &= !value,
            CLEAR_POWER => self.power &= !value,
            CLEAR_ERRORS => self.errors &= !value,
            CLEAR_DONE => self.done &= !value,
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
            CLOCK_DOES => {
                if value & 3 != 0 {
                    self.told = self.clock(now);
                }
                if bit(value, 4) {
                    let at = CLOCK_LOAD as usize / 4;
                    let to = u64::from(self.words[at]) | u64::from(self.words[at + 1]) << 32;
                    self.apart = (to as i64).wrapping_sub((now / MICROSECOND) as i64);
                }
            }
            _ => {
                if let Some(queue) = queue(at)
                    && bit(value, 31)
                {
                    self.sending.push((queue, MEMORY | value & PLACE));
                }
            }
        }
        *self.words.get_mut(at as usize / 4)? = kept;
        Some(())
    }

    fn asks(&self) -> bool {
        self.events != 0 || self.power != 0
    }
}

/// The analog front of the radio. It measures a perfect one: a measurement
/// that is started ends a microsecond later, and finds nothing to correct.
#[derive(Debug)]
pub(crate) struct Front {
    words: Vec<u32>,
    ends: u64,
}

state!(struct Front { words, ends } leaves {});

const MEASURE: u32 = 0x144;
const MEASURED: u32 = 0x174;

impl Front {
    pub(crate) fn new() -> Self {
        Self {
            words: vec![0; 0x400],
            ends: NEVER,
        }
    }
}

impl Block for Front {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        let word = *self.words.get(at as usize / 4)?;
        let is_over = at == MEASURED && now >= self.ends;
        Some(word | u32::from(is_over) << 16)
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        let word = self.words.get_mut(at as usize / 4)?;
        if at == MEASURE && value & 3 == 3 && *word & 3 != 3 {
            self.ends = now + MICROSECOND;
        }
        if at != MEASURED {
            *word = value;
        }
        Some(())
    }
}
