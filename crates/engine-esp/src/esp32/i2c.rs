use protobench_contracts::state;

use crate::blocks::{Block, I2c, i2c::Shape};

const SETTINGS: u32 = 0x04;
const STATUS: u32 = 0x08;
const QUEUES: u32 = 0x18;

/// Where the shared port says that a byte went through, and where this does.
const BYTE: u32 = 4;
const TO_BYTE: u32 = 6;
/// What it may ask for that it has here.
const ASKS: u32 = 0x7af;

/// What the two ports have.
pub(super) static SHAPES: [Shape; 2] = [
    Shape {
        clock: 29,
        data: 30,
        commands: 16,
        calls: [0, 1, 2, 3, 4],
    },
    Shape {
        clock: 95,
        data: 96,
        commands: 16,
        calls: [0, 1, 2, 3, 4],
    },
];

/// An I²C port of the ESP32 (chapter 11 of its manual): that of the other
/// chips, by the clock of the peripherals and with some bits elsewhere.
#[derive(Debug)]
pub(super) struct Port {
    pub(super) port: I2c,
    queues: u32,
}

state!(struct Port { port, queues } leaves {});

const fn to_program(asks: u32) -> u32 {
    asks & ASKS | (asks >> BYTE & 1) << TO_BYTE
}

const fn from_program(asks: u32) -> u32 {
    asks & ASKS | (asks >> TO_BYTE & 1) << BYTE
}

impl Port {
    pub(super) fn new(n: usize, bus: u64) -> Self {
        let mut port = I2c::new(&SHAPES[n]);
        port.go_by(bus);
        Self {
            port,
            queues: 21 << 20 | 21 << 14 | 4 << 5 | 0xb,
        }
    }
}

impl Block for Port {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        let word = self.port.read(at, now)?;
        Some(match at {
            SETTINGS => word & 0x1ff,
            STATUS => word & !(3 << 14),
            QUEUES => self.queues,
            0x20 | 0x28 | 0x2c => to_program(word),
            _ => word,
        })
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        let value = match at {
            // It always gives way to another that holds the wire.
            SETTINGS => value & 0x1ff | 1 << 9,
            QUEUES => {
                self.queues = value;
                value & 0x3fff | 1 << 14
            }
            0x24 | 0x28 => from_program(value),
            _ => value,
        };
        self.port.write(at, value, now)
    }

    fn next(&self) -> u64 {
        self.port.next()
    }

    fn turn(&mut self, now: u64) {
        self.port.turn(now);
    }

    fn asks(&self) -> bool {
        self.port.asks()
    }
}
