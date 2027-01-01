use protobench_contracts::state;

use crate::{
    blocks::{Block, Each, Ledc, Signals, bit, bits, ledc::Shape},
    pace::TICKS,
};

/// Registers of the channels of a group, of its counters, and those of both.
const CHANNELS: u32 = 0xa0;
const TIMERS: u32 = 0x20;
const COUNTERS: u32 = 0x140;
const RAW: u32 = 0x180;
const CONF: u32 = 0x190;

/// Where the shared one has its counters and what it asks with.
const TO_COUNTERS: u32 = 0xa0;
const TO_ASKS: u32 = 0xc0;

/// Parts of a tick: how the shared one is told its clocks.
const PARTS: u64 = 256;
/// The clock that is of 1 MHz whatever the processor goes by, and the one of
/// the always-on part.
const STEADY: u64 = TICKS / 1_000_000 * PARTS;
const SLOW: u64 = TICKS * PARTS / 8_500_000;

/// What makes what a channel and a counter are set to be taken, which the
/// first group does by itself.
const TAKE_CHANNEL: u32 = 4;
const TAKE_COUNTER: u32 = 26;
/// Which clock a counter goes by.
const CLOCK: u32 = 25;

static SHAPES: [Shape; 2] = [
    Shape {
        signal: 71,
        limit: 5,
        most: 20,
    },
    Shape {
        signal: 79,
        limit: 5,
        most: 20,
    },
];

/// The PWM of the ESP32 (chapter 14 of its manual): two groups, each the one
/// of the other chips, with eight channels.
#[derive(Debug)]
pub(super) struct Groups {
    two: Each<Ledc<8>, 2>,
    bus: u64,
    conf: u32,
}

state!(struct Groups { two, bus, conf } leaves {});

/// The group a register is of, and where the shared one has it.
const fn place(at: u32) -> Option<(usize, u32)> {
    if at < 2 * CHANNELS {
        return Some(((at / CHANNELS) as usize, at % CHANNELS));
    }
    match at {
        COUNTERS..RAW => {
            let at = at - COUNTERS;
            Some(((at / TIMERS) as usize, at % TIMERS + TO_COUNTERS))
        }
        _ => None,
    }
}

/// What the two groups ask, as the program sees it: the counters of each, and
/// then the channels of each.
const fn gather([one, two]: [u32; 2]) -> u32 {
    one & 0xf | (two & 0xf) << 4 | (one >> 4 & 0xff) << 8 | (two >> 4 & 0xff) << 16
}

const fn part(all: u32, group: usize) -> u32 {
    let n = group as u32;
    all >> (4 * n) & 0xf | (all >> (8 + 8 * n) & 0xff) << 4
}

impl Groups {
    pub(super) fn new(bus: u64) -> Self {
        let mut groups = Self {
            two: Each([0, 1].map(|n| Ledc::new(bus, &SHAPES[n]))),
            bus,
            conf: 0,
        };
        groups.set_clocks(0);
        groups
    }

    pub(super) fn clocked(&mut self, bus: u64, now: u64) {
        self.bus = bus;
        self.set_clocks(now);
    }

    fn set_clocks(&mut self, now: u64) {
        let bus = self.bus * PARTS;
        let slow = if bit(self.conf, 0) { bus } else { SLOW };
        for (group, fast) in self.two.iter_mut().zip([bus, slow]) {
            for n in 0..4 {
                let conf = group.read(TO_COUNTERS + 8 * n, now).unwrap_or(0);
                let clock = if bit(conf, CLOCK) { fast } else { STEADY };
                group.go_by(n as usize, clock, now);
            }
        }
    }

    pub(super) fn signal(&self, signals: &mut Signals, now: u64) {
        for group in self.two.iter() {
            group.signal(signals, now);
        }
    }
}

impl Block for Groups {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        if let Some((group, to)) = place(at) {
            return self.two[group].read(to, now);
        }
        Some(match at {
            RAW..CONF => {
                let to = at - RAW + TO_ASKS;
                let [one, two] = &mut *self.two;
                gather([
                    one.read(to, now).unwrap_or(0),
                    two.read(to, now).unwrap_or(0),
                ])
            }
            CONF => self.conf,
            0x1fc => 0x1603_1700,
            _ => return None,
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        if let Some((group, to)) = place(at) {
            let is_counter = to >= TO_COUNTERS;
            let by_itself = match (group, is_counter, to % 0x14) {
                (0, true, _) => 1 << TAKE_COUNTER,
                (0, false, 0) => 1 << TAKE_CHANNEL,
                _ => 0,
            };
            self.two[group].write(to, value | by_itself, now)?;
            if is_counter {
                self.set_clocks(now);
            } else if group == 0 && to % 0x14 == 4 {
                // Where it begins to be up is taken with the rest.
                let conf = to - 4;
                let word = self.two[0].read(conf, now)?;
                self.two[0].write(conf, word | 1 << TAKE_CHANNEL, now)?;
            }
            return Some(());
        }
        match at {
            // Those that say what is asked are only to be read.
            0x180 | 0x184 | 0x1fc => {}
            0x188 | 0x18c => {
                for (n, group) in self.two.iter_mut().enumerate() {
                    group.write(at - RAW + TO_ASKS, part(value, n), now)?;
                }
            }
            CONF => {
                self.conf = bits(value, 0, 1);
                self.set_clocks(now);
            }
            _ => return None,
        }
        Some(())
    }

    fn next(&self) -> u64 {
        self.two[0].next().min(self.two[1].next())
    }

    fn turn(&mut self, now: u64) {
        for group in self.two.iter_mut() {
            group.turn(now);
        }
    }

    fn asks(&self) -> bool {
        self.two.iter().any(Block::asks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pace::BUS;

    #[test]
    fn what_each_group_asks_has_its_bits() {
        for n in 0..24 {
            let parts = [part(1 << n, 0), part(1 << n, 1)];
            assert_eq!(gather(parts), 1 << n);
        }
    }

    #[test]
    fn a_channel_is_up_for_its_part_of_a_round() {
        // Both groups, 10 bits at 80 MHz / 80, a quarter of it up.
        for (group, signal) in [(0, 71), (1, 79)] {
            let mut pwm = Groups::new(BUS);
            let (channel, counter) = (CHANNELS * group, COUNTERS + TIMERS * group);
            let settings = [
                (CONF, 1),
                (counter, 1 << 26 | 1 << 25 | (80 << 8) << 5 | 0xa),
                (channel + 8, 256 << 4),
                (channel + 0xc, 1 << 31 | 1 << 30 | 1 << 20 | 1 << 10),
                (channel, 1 << 4 | 1 << 2),
            ];
            for (at, value) in settings {
                assert_eq!(pwm.write(at, value, 0), Some(()), "0x{at:x}");
            }
            let mut edges = Vec::new();
            let mut was = false;
            while edges.len() < 4 {
                let now = pwm.next();
                pwm.turn(now);
                let mut signals = Signals::default();
                pwm.signal(&mut signals, now);
                if signals.get(signal).0 != was {
                    was = !was;
                    edges.push(now);
                }
            }
            let us = TICKS / 1_000_000;
            assert_eq!(edges[1] - edges[0], 256 * us);
            assert_eq!(edges[2] - edges[0], 1_024 * us);
        }
    }
}
