use protobench_contracts::state;

use crate::blocks::{Block, Kept, Spi, bit, bits, spi::Shape};

const COMMAND: u32 = 0x00;
const ADDRESS: u32 = 0x04;
const CTRL: u32 = 0x08;
const CTRL2: u32 = 0x14;
const CLOCK: u32 = 0x18;
const USER: u32 = 0x1c;
const USER1: u32 = 0x20;
const USER2: u32 = 0x24;
const GOES: u32 = 0x28;
const COMES: u32 = 0x2c;
const PIN: u32 = 0x34;
const SLAVE: u32 = 0x38;
const WORDS: u32 = 0x80;

/// What starts a transfer, what says it is done, and what makes it ask.
const START: u32 = 18;
const DONE: u32 = 4;
const ASKS: u32 = 9;

/// Where the shared port has each.
mod to {
    pub(super) const COMMAND: u32 = 0x00;
    pub(super) const ADDRESS: u32 = 0x04;
    pub(super) const CTRL: u32 = 0x08;
    pub(super) const CLOCK: u32 = 0x0c;
    pub(super) const USER: u32 = 0x10;
    pub(super) const USER1: u32 = 0x14;
    pub(super) const USER2: u32 = 0x18;
    pub(super) const LENGTH: u32 = 0x1c;
    pub(super) const MISC: u32 = 0x20;
    pub(super) const CLEAR: u32 = 0x38;
    pub(super) const RAW: u32 = 0x3c;
    pub(super) const SET: u32 = 0x44;
    pub(super) const WORDS: u32 = 0x98;
    pub(super) const GATE: u32 = 0xe8;
    pub(super) const DONE: u32 = 12;
}

/// What the two ports have that programs may use: HSPI and VSPI.
pub(super) static SHAPES: [Shape; 2] = [
    Shape {
        clock: 8,
        comes: 9,
        goes: 10,
        chooses: &[11, 61, 62],
    },
    Shape {
        clock: 63,
        comes: 64,
        goes: 65,
        chooses: &[68, 69, 70],
    },
];

/// An SPI port of the ESP32 (chapter 7 of its manual), as the master over one
/// wire each way: that of the other chips, told what to do when it starts.
#[derive(Debug)]
pub(super) struct Port {
    pub(super) port: Spi,
    kept: Kept,
}

state!(struct Port { port, kept } leaves {});

impl Port {
    pub(super) fn new(n: usize, bus: u64) -> Self {
        let kept = Kept::new(
            &[(ADDRESS, 0x64), (0xf0, 0x14c), (0x3fc, 0x3fc)],
            &[
                (CTRL, 1 << 21 | 1 << 15 | 1 << 13 | 1 << 10),
                (0x0c, 5 << 28 | 0xfff << 16),
                (CTRL2, 1 << 4 | 1),
                (CLOCK, 1 << 31 | 3 << 12 | 1 << 6 | 3),
                (USER, 1 << 31 | 1 << 6),
                (USER1, 23 << 26 | 7),
                (USER2, 7 << 28),
                (PIN, 6),
                (SLAVE, 1 << ASKS),
                (0x3c, 1 << 25),
                (0x54, 1 << 28 | 23 << 22 | 1 << 14 | 32 << 6 | 3 << 4),
                (0x3fc, 0x0160_4270),
            ],
        );
        let mut port = Self {
            port: Spi::new(bus, &SHAPES[n]),
            kept,
        };
        port.settle(0);
        port
    }

    /// Tells the port all it is set to do. `None` for what it does not do
    /// here: more wires than one each way, waits, half of its words, bytes the
    /// other way round, or to listen to another master.
    fn settle(&mut self, now: u64) -> Option<()> {
        let get = |at| self.kept.get(at);
        let (ctrl, user, pin) = (get(CTRL), get(USER), get(PIN));
        let several = 1 << 24 | 1 << 23 | 1 << 20 | 1 << 14;
        let beyond = 3 << 24 | 0x7f << 17 | 1 << 16 | 0xf << 12 | 3 << 10;
        if ctrl & several != 0 || user & beyond != 0 || bit(get(SLAVE), 30) {
            return None;
        }
        let edges = bits(user, 4, 2) << 6 | bits(user, 7, 1) << 9;
        let all = [
            (to::GATE, 1 << 2),
            (to::ADDRESS, get(ADDRESS)),
            (to::CTRL, ctrl & (3 << 25)),
            (to::CLOCK, get(CLOCK)),
            (to::USER, user & (0x1f << 27 | 1) | edges),
            (
                to::USER1,
                bits(get(USER1), 26, 5) << 27 | bits(get(CTRL2), 0, 4) << 17 | get(USER1) & 0xff,
            ),
            (to::USER2, get(USER2)),
            (to::LENGTH, get(GOES)),
            (
                to::MISC,
                pin & (3 << 29) | bits(pin, 6, 3) << 7 | bits(pin, 5, 1) << 6 | 7 << 3 | pin & 7,
            ),
        ];
        self.port.takes(bits(self.kept.get(COMES), 0, 24) + 1);
        for (at, value) in all {
            self.port.write(at, value, now)?;
        }
        Some(())
    }

    fn is_done(&mut self) -> bool {
        self.port
            .read(to::RAW, 0)
            .is_some_and(|raw| bit(raw, to::DONE))
    }
}

impl Block for Port {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        Some(match at {
            COMMAND => bits(self.port.read(to::COMMAND, now)?, 24, 1) << START,
            SLAVE => self.kept.get(SLAVE) | u32::from(self.is_done()) << DONE,
            WORDS..0xc0 => self.port.read(at - WORDS + to::WORDS, now)?,
            _ => return self.kept.read(at, now),
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        match at {
            // The others are commands for a flash.
            COMMAND if value & !(1 << START) != 0 => return None,
            COMMAND if value != 0 => {
                self.settle(now)?;
                self.port.write(to::COMMAND, 1 << 24, now)?;
            }
            COMMAND => {}
            SLAVE => {
                self.kept.set(SLAVE, value & !(1 << 31 | 1 << DONE));
                let to = if bit(value, DONE) { to::SET } else { to::CLEAR };
                self.port.write(to, 1 << to::DONE, now)?;
            }
            WORDS..0xc0 => self.port.write(at - WORDS + to::WORDS, value, now)?,
            // To take from memory, or put there.
            0x104 | 0x108 if value & (3 << 29) != 0 => return None,
            PIN => {
                self.kept.set(PIN, value);
                self.settle(now)?;
            }
            _ => return self.kept.write(at, value, now),
        }
        Some(())
    }

    fn next(&self) -> u64 {
        self.port.next()
    }

    fn turn(&mut self, now: u64) {
        self.port.turn(now);
    }

    fn asks(&self) -> bool {
        bit(self.kept.get(SLAVE), ASKS) && self.port.is_done()
    }
}
