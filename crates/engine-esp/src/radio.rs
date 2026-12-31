//! What goes between the antenna and the memory: the frames the program sends
//! are taken from where it left them, and those that come are put where it
//! made room.
//!
//! The header in front of a frame that came, and what its place looks like
//! before and after, are Espressif's own and not documented. They are taken
//! from esp32sim (<https://github.com/mikroverk/esp32sim>), file
//! `esp32c3/src/bus.rs`, Copyright (c) 2026 Joakim Eriksson, Alice and Mattia
//! Fiumara, under the MIT license, whose text is in `licenses/esp32sim.txt`.

use std::collections::VecDeque;

use protobench_air::Air;
use protobench_contracts::{State, Time, Unfit, state};

use crate::{
    blocks::Wifi,
    memory::Memory,
    pace::{NEVER, TICKS, clock},
};

const MICROSECOND: u64 = TICKS / 1_000_000;
/// What a frame takes in the air besides its bytes: its beginning, and the
/// answer that it was heard.
const AROUND: u64 = 100 * MICROSECOND;
/// A byte at 24 Mb/s.
const BYTE: u64 = MICROSECOND / 3;
/// How long a frame that came waits for the program to take the one before,
/// and how often that is looked at.
const PATIENCE: u64 = 50_000 * MICROSECOND;
const AGAIN: u64 = 50 * MICROSECOND;

/// Bytes in front of a frame that came, and after it.
const HEADER: usize = 48;
const SUM: usize = 4;
/// Bits of a place: it is the radio's, and there is something in it.
const OWNED: u32 = 1 << 31;
const FULL: u32 = 1 << 30;

/// What is in the air around, if anything is.
#[derive(Debug, Default)]
struct Around(Option<Air>);

impl State for Around {
    fn save(&self, to: &mut Vec<u8>) {
        if let Some(air) = &self.0 {
            air.save(to);
        }
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.0.as_mut().map_or(Ok(()), |air| air.restore(from))
    }
}

/// The way of the frames.
#[derive(Debug, Default)]
pub(crate) struct Radio {
    around: Around,
    /// The state of what is around when it was put there.
    first: Vec<u8>,
    /// Frames being sent: when each is over, its queue, and its bytes.
    going: VecDeque<(u64, u32, Vec<u8>)>,
    /// Frames that came and are not in memory yet, and since when the first
    /// waits.
    coming: VecDeque<Vec<u8>>,
    since: u64,
    /// When to look again whether there is room.
    look: Option<u64>,
    /// Where the last one was put.
    last: u32,
    /// How many found no room.
    pub(crate) lost: u32,
}

state!(struct Radio { around, going, coming, since, look, last, lost } leaves { first });

/// The first tick at an instant or after it.
fn tick(at: Time) -> u64 {
    let tick = clock().cycles_at(at);
    tick + u64::from(clock().time_of(tick) < at)
}

fn word(memory: &Memory, at: u32) -> u32 {
    memory.near(at).map_or(0, u32::from_le_bytes)
}

impl Radio {
    pub(crate) fn set_air(&mut self, air: Air) {
        self.first.clear();
        air.save(&mut self.first);
        self.around = Around(Some(air));
    }

    pub(crate) const fn air(&self) -> Option<&Air> {
        self.around.0.as_ref()
    }

    pub(crate) const fn air_mut(&mut self) -> Option<&mut Air> {
        self.around.0.as_mut()
    }

    /// Everything is as when it was put there.
    pub(crate) fn power(&mut self) {
        self.restart();
        (self.since, self.lost) = (0, 0);
        let is_back = self.around.restore(&mut &self.first[..]);
        debug_assert!(is_back.is_ok(), "the air takes its own state");
    }

    /// The chip started again: what it had on the way is lost.
    pub(crate) fn restart(&mut self) {
        self.going.clear();
        self.coming.clear();
        self.look = None;
        self.last = 0;
    }

    pub(crate) fn next(&self) -> u64 {
        let going = self.going.front().map(|one| one.0);
        let air = self.air().and_then(Air::next).map(tick);
        let all = [going, air, self.look];
        all.into_iter().flatten().min().unwrap_or(NEVER)
    }

    /// Takes what the program gave to be sent, in its order.
    pub(crate) fn take(&mut self, wifi: &mut Wifi, memory: &Memory, now: u64) {
        for (queue, place) in wifi.sending.drain(..) {
            let len = word(memory, place) >> 12 & 0xfff;
            let from = word(memory, place + 4);
            let frame: Vec<u8> = (0..len)
                .map(|n| memory.near(from.wrapping_add(n)).map_or(0, |[byte]| byte))
                .collect();
            // One queue has one frame on its way: a new one takes its place.
            self.going.retain(|one| one.1 != queue);
            let free = self.going.back().map_or(now, |last| last.0.max(now));
            let ends = free + AROUND + BYTE * u64::from(len);
            self.going.push_back((ends, queue, frame));
        }
    }

    /// Does what is due at `now`.
    pub(crate) fn turn(&mut self, wifi: &mut Wifi, memory: &mut Memory, now: u64) {
        while let Some((_, queue, frame)) = self.going.pop_front_if(|one| one.0 <= now) {
            wifi.sent(queue);
            if let Some(air) = &mut self.around.0 {
                air.hear(clock().time_of(now), &frame);
            }
        }
        if let Some(air) = &mut self.around.0 {
            for one in air.run(clock().time_of(now)) {
                if self.coming.is_empty() {
                    self.since = now;
                }
                self.coming.push_back(one.frame);
            }
        }
        self.look = None;
        let channel = self.air().map_or(0, |air| air.point().settings().channel);
        while let Some(frame) = self.coming.front() {
            let is_busy = self.last != 0 && word(memory, self.last) & FULL != 0;
            if is_busy && now < self.since + PATIENCE {
                self.look = Some(now + AGAIN);
                break;
            }
            if let Some(place) = put(wifi, memory, frame, channel, now) {
                self.last = place;
            } else if wifi.place().is_some() {
                self.lost += 1;
            }
            self.coming.pop_front();
            self.since = now;
        }
    }
}

/// The place the next frame goes to, if it is the radio's, empty, and has
/// room for `total` bytes.
fn room(wifi: &Wifi, memory: &Memory, total: usize) -> Option<u32> {
    let place = wifi.place()?;
    let about = word(memory, place);
    let is_fit = about & (OWNED | FULL) == OWNED
        && about as usize & 0xfff >= total
        && word(memory, place + 4) != 0;
    is_fit.then_some(place)
}

/// Puts a frame in memory, and says where its place is.
#[allow(clippy::cast_possible_truncation)]
fn put(wifi: &mut Wifi, memory: &mut Memory, frame: &[u8], channel: u8, now: u64) -> Option<u32> {
    let total = HEADER + frame.len() + SUM;
    let mut place = room(wifi, memory, total);
    if place.is_none() && wifi.go_to_given() {
        place = room(wifi, memory, total);
    }
    let place = place?;
    // It is for the station; the signal is -40 dBm and the noise -90; the
    // channel, twice; when it came; how long it is.
    let channel = u32::from(channel);
    let mut header = [0_u32; HEADER / 4];
    header[0] = 1 << 28 | u32::from((-40_i8).cast_unsigned());
    header[2] = channel << 16 | channel << 20;
    header[3] = (now / MICROSECOND) as u32;
    header[5] = 0xa6;
    header[11] = (frame.len() + SUM) as u32 & 0xfff;
    let mut bytes = Vec::with_capacity(total);
    for word in header {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend_from_slice(frame);
    bytes.extend(sum(frame).to_le_bytes());
    let (to, next) = (word(memory, place + 4), word(memory, place + 8));
    if !memory.write(to, &bytes) {
        return None;
    }
    let about = word(memory, place) & !(0xfff << 12) | (total as u32) << 12 | OWNED | FULL;
    memory.write(place, &about.to_le_bytes());
    wifi.received(place, next);
    Some(place)
}

/// The sum at the end of a frame: the CRC-32 of Ethernet.
fn sum(frame: &[u8]) -> u32 {
    !frame.iter().fold(!0, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            sum >> 1 ^ (0xedb8_8320 & (sum & 1).wrapping_neg())
        })
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_sum_is_the_one_of_ethernet() {
        assert_eq!(super::sum(b"123456789"), 0xcbf4_3926);
    }
}
