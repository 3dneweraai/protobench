use protobench_contracts::state;

use super::pins::Pad;
use crate::blocks::{Block, Kept, bit, bits};

/// A pin the always-on part reaches: its number, its register, the bit that
/// gives it to that part, and the bits of its resistors up and down.
struct Reach {
    pin: usize,
    at: u32,
    taken: u32,
    pulls: Option<(u32, u32)>,
}

const fn reach(pin: usize, at: u32, taken: u32, pulls: Option<(u32, u32)>) -> Reach {
    Reach {
        pin,
        at,
        taken,
        pulls,
    }
}

const REACHED: &[Reach] = &[
    reach(36, 0x7c, 27, None),
    reach(37, 0x7c, 26, None),
    reach(38, 0x7c, 25, None),
    reach(39, 0x7c, 24, None),
    reach(34, 0x80, 29, None),
    reach(35, 0x80, 28, None),
    reach(25, 0x84, 17, Some((27, 28))),
    reach(26, 0x88, 17, Some((27, 28))),
    reach(33, 0x8c, 18, Some((27, 28))),
    reach(32, 0x8c, 17, Some((22, 23))),
    reach(4, 0x94, 19, Some((27, 28))),
    reach(0, 0x98, 19, Some((27, 28))),
    reach(2, 0x9c, 19, Some((27, 28))),
    reach(15, 0xa0, 19, Some((27, 28))),
    reach(13, 0xa4, 19, Some((27, 28))),
    reach(12, 0xa8, 19, Some((27, 28))),
    reach(14, 0xac, 19, Some((27, 28))),
    reach(27, 0xb0, 19, Some((27, 28))),
];

/// What the always-on part of the ESP32 does to the pins it reaches: it has
/// their resistors, takes them for the analog parts, and gives a voltage on
/// two of them (chapters 4 and 29 of its manual).
#[derive(Debug)]
pub(super) struct Pads {
    kept: Kept,
}

state!(struct Pads { kept } leaves {});

impl Pads {
    pub(super) fn new() -> Self {
        // The pull of each after a reset is that of the table of the pins.
        const TOUCH: u32 = 2 << 29 | 4 << 23;
        Self {
            kept: Kept::new(
                &[(0, 0xc8)],
                &[
                    (0x84, 2 << 30),
                    (0x88, 2 << 30),
                    (0x8c, 2 << 30 | 2 << 25 | 1 << 20 | 2 << 3),
                    (0x90, 3 << 29 | 3 << 25),
                    (0x94, TOUCH | 1 << 28),
                    (0x98, TOUCH | 1 << 27),
                    (0x9c, TOUCH | 1 << 28),
                    (0xa0, TOUCH | 1 << 27),
                    (0xa4, TOUCH | 1 << 28),
                    (0xa8, TOUCH | 1 << 28),
                    (0xac, TOUCH | 1 << 27),
                    (0xb0, TOUCH),
                    (0xb4, 4 << 23),
                    (0xb8, 4 << 23),
                    (0xc8, 0x0160_3160),
                ],
            ),
        }
    }

    /// What it does to a pin, if it reaches it.
    pub(super) fn pad(&self, pin: usize) -> Pad {
        let Some(one) = REACHED.iter().find(|one| one.pin == pin) else {
            return Pad::default();
        };
        let word = self.kept.get(one.at);
        let pulls = one.pulls.map_or((false, false), |(up, down)| {
            (bit(word, up), bit(word, down))
        });
        // The converter is on, and told to be from here.
        let gives = (matches!(pin, 25 | 26) && bit(word, 18) && bit(word, 10))
            .then(|| f64::from(bits(word, 19, 8)) / 255.0);
        Pad {
            pulls: Some(pulls),
            is_taken: bit(word, one.taken),
            gives,
        }
    }
}

impl Block for Pads {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        match at {
            // The levels of the pins as this part reads them: a program that
            // has it drive them stops too.
            0x24 => None,
            _ => self.kept.read(at, now),
        }
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        match at {
            // Pins it drives itself, or wakes by, or keeps as they are.
            0x00..=0x08 | 0x0c | 0x10 | 0x74 if value != 0 => None,
            0x18..=0x20 => Some(()),
            _ => self.kept.write(at, value, now),
        }
    }
}
