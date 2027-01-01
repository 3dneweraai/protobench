use protobench_contracts::state;

use crate::blocks::{self, Bits, Block, Changed, Kept, Moved, Table, bit, bits};

const COMMAND: u32 = 0x00;
const ADDRESS: u32 = 0x04;
const CLOCK: u32 = 0x18;
const USER: u32 = 0x1c;
const USER_1: u32 = 0x20;
/// Where the shared controller has its clock.
const TO_CLOCK: u32 = 0x14;

static TABLE: Table = Table {
    whole: &[
        (COMMAND, COMMAND, 0x00),
        (0x08, 0x0c, 0x08),
        (0x10, 0x10, 0x2c),
        (0x14, 0x14, 0x10),
        (USER, 0x2c, 0x18),
        (0x80, 0xbc, 0x58),
    ],
    bits: &[
        Bits {
            at: CLOCK,
            from: 12,
            count: 6,
            to_at: TO_CLOCK,
            to: 16,
        },
        Bits {
            at: CLOCK,
            from: 31,
            count: 1,
            to_at: TO_CLOCK,
            to: 31,
        },
    ],
    never: &[],
};

/// The controller the ESP32 talks to its flash with (chapter 7 of its manual):
/// the one of the other chips, with its registers in other places, and the
/// address of a command that the program makes up at the top of its word.
#[derive(Debug)]
pub(super) struct Flash {
    flash: Moved<blocks::Flash>,
}

state!(struct Flash { flash } leaves {});

impl Flash {
    pub(super) fn new() -> Self {
        let kept = Kept::new(
            &[
                (ADDRESS, ADDRESS),
                (CLOCK, CLOCK),
                (0x30, 0x7c),
                (0xf0, 0x3fc),
            ],
            &[(CLOCK, 1 << 31), (0x34, 6), (0x3fc, 0x0160_4270)],
        );
        Self {
            flash: Moved::new(blocks::Flash::new(), kept, &TABLE),
        }
    }

    pub(super) fn reset(&mut self) {
        self.flash.block.reset();
        self.flash.kept.reset();
    }

    pub(super) fn about(&self, asked: u32) -> String {
        self.flash.block.about(asked)
    }

    /// Does what was asked, on the bytes of the flash.
    pub(super) fn work(&mut self, bytes: &mut [u8], now: u64) -> Option<Changed> {
        self.flash.block.work(bytes, now)
    }
}

impl Block for Flash {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        self.flash.read(at, now)
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        if at == COMMAND && value != 0 {
            let address = self.flash.kept.get(ADDRESS);
            let len = bits(self.flash.read(USER_1, now)?, 26, 6) + 1;
            let is_sent = bit(self.flash.read(USER, now)?, 30);
            let address = if bit(value, 18) && is_sent {
                address >> (32 - len)
            } else {
                address
            };
            self.flash.block.write(ADDRESS, address, now)?;
        }
        self.flash.write(at, value, now)
    }
}
