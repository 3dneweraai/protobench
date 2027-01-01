use protobench_contracts::state;

use crate::{
    blocks::{Block, Kept, bit, bits},
    pace::{BUS, CRYSTAL},
};

/// Who may ask for an interrupt: 69 of them.
const SOURCES: usize = 69;

/// Registers of what holds the second processor.
const SECOND_HELD: u32 = 0x2c;
const SECOND_CLOCKED: u32 = 0x30;
const SECOND_STOPPED: u32 = 0x34;
const PERIOD: u32 = 0x3c;
const CACHES: [u32; 2] = [0x40, 0x58];
const HELD: u32 = 0xc4;
const CALLS: u32 = 0xdc;
const ASKED: u32 = 0xec;
const FIRST_MAP: u32 = 0x104;
const SECOND_MAP: u32 = 0x218;
/// Each map has a word for each source.
const MAP: u32 = 4 * SOURCES as u32;

/// Bits that ask for what is not simulated.
const NEVER: &[(u32, u32)] = &[
    // The memory that hears what the processors do.
    (0x74, 1),
    (0x78, 1),
    // Memory outside the chip, and a cache that is memory.
    (0x40, 1 << 2 | 1 << 10),
    (0x58, 1 << 2 | 1 << 10),
    // Memory that is somewhere else for each program.
    (0x80, 1),
    (0x84, 1),
    // To check the program that starts, with what is in the chip.
    (0x5a4, 1),
];

/// What the ESP32 has in the middle: which clocks go where, what holds the
/// second processor, the caches, and who of the two is told of each interrupt
/// (chapters 3 and 7 of its manual).
#[derive(Debug)]
pub(crate) struct Dport {
    kept: Kept,
    /// The line of each processor that each source goes to.
    maps: [[u8; SOURCES]; 2],
    /// Those that ask each processor, a bit each. They are the same but for
    /// the pins, which ask one or the other.
    asks: [[u64; 2]; 2],
    /// The lines that are up for each processor.
    lines: [u32; 2],
}

state!(struct Dport { kept, maps, asks, lines } leaves {});

/// Which of the two caches a write tells to forget all it has.
pub(super) fn forgets(at: u32, value: u32) -> Option<usize> {
    CACHES.iter().position(|one| *one == at && bit(value, 4))
}

impl Dport {
    pub(crate) fn new() -> Self {
        Self {
            kept: Kept::new(
                &[(0, 0x100), (0x3e8, 0x5b4), (0xffc, 0xffc)],
                &[
                    (SECOND_HELD, 1),
                    (0x40, 1 << 4),
                    (0x44, 1 << 11 | 3 << 6 | 0x3f),
                    (0x58, 1 << 4),
                    (0x5c, 1 << 11 | 3 << 6 | 0x3f),
                    (0x8c, 1),
                    (0x94, 3),
                    (0xa0, !0),
                    (0xa4, 1),
                    (0xac, 1 << 8 | 1),
                    (0xb4, !0),
                    (0xb8, 0x1ff),
                    (0xc0, 0xf9c1_e06f),
                    (0xcc, 0xfffc_e030),
                    (0xd4, 255),
                    (0xd8, 1 << 25 | 1 << 12 | 1),
                    // Neither cache is in the middle of anything.
                    (0x3f0, 1 << 7),
                    (0x418, 1 << 7),
                    (0x440, 1 << 8),
                    (0x468, 1 << 8),
                    (0x584, 1),
                    (0x58c, 1),
                    (0x594, 5),
                    (0xffc, 0x0160_6190),
                ],
            ),
            maps: [[16; SOURCES]; 2],
            asks: [[0; 2]; 2],
            lines: [0; 2],
        }
    }

    /// `count` sources from the first on ask as the bits of `which` say; the
    /// answer is whether a processor hears it.
    pub(crate) fn ask(&mut self, first: usize, count: usize, which: u32) -> bool {
        // Not one or the other, which would leave the second untold.
        self.ask_one(0, first, count, which) | self.ask_one(1, first, count, which)
    }

    /// The same, of one processor.
    pub(crate) fn ask_one(&mut self, who: usize, first: usize, count: usize, which: u32) -> bool {
        let asks = &mut self.asks[who];
        let was = *asks;
        for (n, source) in (first..first + count).enumerate() {
            let (word, at) = (source / 64, source % 64);
            asks[word] = asks[word] & !(1 << at) | u64::from(which >> n & 1) << at;
        }
        was != *asks && self.choose()
    }

    /// Which lines are up, and whether that is new.
    fn choose(&mut self) -> bool {
        let was = self.lines;
        self.lines = [0; 2];
        for who in 0..2 {
            for (word, mut left) in self.asks[who].into_iter().enumerate() {
                while left != 0 {
                    let source = 64 * word + left.trailing_zeros() as usize;
                    left &= left - 1;
                    self.lines[who] |= 1 << (self.maps[who][source] & 31);
                }
            }
        }
        was != self.lines
    }

    /// The lines that are up for a processor.
    pub(crate) const fn lines(&self, who: usize) -> u32 {
        self.lines[who]
    }

    /// The bits by which one processor calls the other.
    pub(crate) fn calls(&self) -> u32 {
        (0..4).fold(0, |calls, n| {
            calls | (self.kept.get(CALLS + 4 * n) & 1) << n
        })
    }

    /// Whether the second processor is held at its start.
    pub(crate) fn is_second_held(&self) -> bool {
        self.kept.get(SECOND_HELD) & 1 != 0
    }

    /// Whether it does nothing for now.
    pub(crate) fn is_second_stopped(&self) -> bool {
        self.kept.get(SECOND_CLOCKED) & 1 == 0 || self.kept.get(SECOND_STOPPED) & 1 != 0
    }

    /// The peripherals that are held as after a reset.
    pub(crate) fn held(&self) -> u32 {
        self.kept.get(HELD)
    }

    /// Whether the Wi-Fi is.
    pub(crate) fn is_radio_held(&self) -> bool {
        bit(self.kept.get(0xd0), 2)
    }

    /// Ticks of a cycle of the processors and of the peripherals' clock, given
    /// which clock is chosen and what the crystal's is divided by. `None` for
    /// one that is not simulated.
    pub(crate) fn ticks(&self, source: u32, divider: u32) -> Option<(u64, u64)> {
        match source {
            0 => {
                let each = CRYSTAL * u64::from(divider + 1);
                Some((each, each))
            }
            1 => match bits(self.kept.get(PERIOD), 0, 2) {
                0 => Some((BUS, BUS)),
                1 => Some((BUS / 2, BUS)),
                2 => Some((BUS / 3, BUS)),
                _ => None,
            },
            _ => None,
        }
    }
}

impl Block for Dport {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        let word = |map: &[u8; SOURCES], from: u32| map[((at - from) / 4) as usize].into();
        Some(match at {
            ASKED..=0x100 => {
                let n = (at - ASKED) / 4;
                let (who, n) = (n as usize / 3, n % 3);
                (self.asks[who][n as usize / 2] >> (32 * (n % 2))) as u32
            }
            _ if (FIRST_MAP..FIRST_MAP + MAP).contains(&at) => word(&self.maps[0], FIRST_MAP),
            _ if (SECOND_MAP..SECOND_MAP + MAP).contains(&at) => word(&self.maps[1], SECOND_MAP),
            _ => self.kept.has(at).then(|| self.kept.get(at))?,
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        if NEVER.iter().any(|one| one.0 == at && value & one.1 != 0) {
            return None;
        }
        let maps = [(0, FIRST_MAP), (1, SECOND_MAP)];
        for (who, from) in maps {
            if (from..from + MAP).contains(&at) {
                self.maps[who][((at - from) / 4) as usize] = value as u8 & 31;
                self.choose();
                return Some(());
            }
        }
        // To forget what a cache has is done at once.
        let value = if CACHES.contains(&at) {
            value & !(1 << 5) | u32::from(bit(value, 4)) << 5
        } else {
            value
        };
        match at {
            ASKED..=0x100 | 0x3e8..=0x43c => Some(()),
            _ => self.kept.write(at, value, now),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_processor_is_told_on_the_line_it_chose() {
        let mut dport = Dport::new();
        assert_eq!(dport.write(FIRST_MAP + 4 * 34, 5, 0), Some(()));
        assert_eq!(dport.write(SECOND_MAP + 4 * 68, 31, 0), Some(()));
        assert!(dport.ask(34, 3, 1));
        assert!(!dport.ask(34, 3, 1));
        assert!(dport.ask(66, 3, 4));
        // Whom nobody gave a line is on line 16, which no interrupt from
        // outside has.
        assert_eq!(dport.lines(0), 1 << 5 | 1 << 16);
        assert_eq!(dport.lines(1), 1 << 31 | 1 << 16);
        assert_eq!(dport.read(ASKED + 4, 0), Some(1 << 2));
        assert_eq!(dport.read(ASKED + 20, 0), Some(1 << 4));
        assert!(dport.ask(34, 1, 0));
        assert_eq!(dport.lines(0), 1 << 16);
    }

    #[test]
    fn a_pin_asks_one_processor_and_not_the_other() {
        let mut dport = Dport::new();
        for map in [FIRST_MAP, SECOND_MAP] {
            assert_eq!(dport.write(map + 4 * 22, 3, 0), Some(()));
        }
        assert!(dport.ask_one(1, 22, 2, 1));
        assert_eq!([0, 1].map(|who| dport.lines(who)), [0, 1 << 3]);
        assert_eq!(dport.read(ASKED, 0), Some(0));
        assert_eq!(dport.read(ASKED + 12, 0), Some(1 << 22));
    }

    #[test]
    fn a_clock_that_is_not_simulated_is_not_guessed() {
        let mut dport = Dport::new();
        assert_eq!(dport.ticks(0, 0), Some((CRYSTAL, CRYSTAL)));
        assert_eq!(dport.write(PERIOD, 2, 0), Some(()));
        assert_eq!(dport.ticks(1, 0), Some((4, 12)));
        assert_eq!(dport.ticks(2, 0), None);
    }
}
