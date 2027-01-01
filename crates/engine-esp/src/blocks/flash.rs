use std::ops::Range;

use protobench_contracts::state;

use super::{Block, Kept, bit, bits};
use crate::pace::{BUS, TICKS};

/// What the flash does while it writes or erases, in ticks: the usual times
/// of a GD25Q32, which is what an ESP32-C3 with flash inside has.
const PAGE: u64 = TICKS / 10_000 * 5;
const SECTOR: u64 = TICKS / 1_000 * 45;
const HALF_BLOCK: u64 = TICKS / 1_000 * 150;
const BLOCK: u64 = TICKS / 1_000 * 250;
const CHIP: u64 = TICKS * 10;

/// Its status: it is busy, and it may be written.
const BUSY: u32 = 1;
const OPEN: u32 = 1 << 1;

/// The flash itself, by its commands. Its bytes are with the rest of the
/// memory, where the program runs from.
#[derive(Debug, Clone, Default)]
pub(crate) struct FlashChip {
    status: u32,
    busy: u64,
    /// It sleeps, and hears nothing but the order to wake.
    sleeps: bool,
}

state!(struct FlashChip { status, busy, sleeps } leaves {});

/// Which of the flash's bytes a command changed.
pub(crate) type Changed = Option<Range<usize>>;

impl FlashChip {
    fn status(&self, now: u64) -> u32 {
        if now < self.busy {
            self.status | BUSY
        } else {
            self.status
        }
    }

    /// One command, with what it is sent after its address, and what it
    /// answers in `back`. `None` for one that is not simulated.
    fn command(
        &mut self,
        (code, at): (u8, u32),
        sent: &[u8],
        back: &mut [u8],
        bytes: &mut [u8],
        now: u64,
    ) -> Option<Changed> {
        if self.sleeps && code != 0xab {
            back.fill(0xff);
            return Some(None);
        }
        let len = bytes.len();
        // It has no more address lines than its size asks for.
        let at = at as usize % len;
        let mut answer = |with: &[u8]| {
            for (n, byte) in back.iter_mut().enumerate() {
                *byte = with[n % with.len()];
            }
        };
        let size = u8::try_from(len.trailing_zeros()).unwrap_or(0);
        let mut erase = |chip: &mut Self, size: usize, lasts: u64| {
            if chip.status(now) & (OPEN | BUSY) != OPEN {
                return None;
            }
            chip.status &= !OPEN;
            chip.busy = now + lasts;
            let from = at & !(size - 1);
            bytes[from..from + size].fill(0xff);
            Some(from..from + size)
        };
        match code {
            0x9f => answer(&[0xc8, 0x40, size]),
            0x90 => answer(&[0xc8, size - 1]),
            // The number of this one flash.
            0x4b => answer(b"Protobench flash"),
            0x5a => {
                let table = about_itself(len);
                for (n, byte) in back.iter_mut().enumerate() {
                    *byte = table.get(at + n).copied().unwrap_or(0xff);
                }
            }
            0xab => {
                self.sleeps = false;
                answer(&[size - 1]);
            }
            0xb9 => self.sleeps = true,
            0x05 => answer(&[self.status(now) as u8]),
            0x35 => answer(&[(self.status >> 8) as u8]),
            0x15 => answer(&[(self.status >> 16) as u8]),
            0x06 => self.status |= OPEN,
            // A write that is only to last until power goes: the next one is.
            0x50 => {}
            0x04 => self.status &= !OPEN,
            0x01 | 0x31 | 0x11 => {
                let from = match code {
                    0x01 => 0,
                    0x31 => 8,
                    _ => 16,
                };
                for (n, byte) in sent.iter().enumerate() {
                    let from = from + 8 * u32::try_from(n).ok()?;
                    self.status = self.status & !(0xff << from) | u32::from(*byte) << from;
                }
                self.status &= !(BUSY | OPEN);
            }
            0x03 | 0x0b | 0x3b | 0x6b | 0xbb | 0xeb => {
                for (n, byte) in back.iter_mut().enumerate() {
                    *byte = bytes[(at + n) % len];
                }
            }
            0x02 | 0x32 => {
                if self.status(now) & (OPEN | BUSY) != OPEN {
                    return Some(None);
                }
                self.status &= !OPEN;
                self.busy = now + PAGE;
                // A page is written round: what does not fit starts it again.
                let page = at & !0xff;
                for (n, byte) in sent.iter().enumerate() {
                    bytes[page + (at + n) % 0x100] &= *byte;
                }
                return Some(Some(page..page + 0x100));
            }
            0x20 => return Some(erase(self, 0x1000, SECTOR)),
            0x52 => return Some(erase(self, 0x8000, HALF_BLOCK)),
            0xd8 => return Some(erase(self, 0x1_0000, BLOCK)),
            0x60 | 0xc7 => return Some(erase(self, len, CHIP)),
            // Out of the way of reading with no command, and starting again.
            0xff | 0x66 | 0x99 => {}
            // Going on with what was suspended: nothing ever is.
            0x7a => {}
            _ => return None,
        }
        Some(None)
    }
}

/// The table a flash tells about itself with (JESD216): who made it and how
/// many bits it has. The rest of what it may say is left empty.
fn about_itself(len: usize) -> [u8; 0x38] {
    let mut table = [0xff; 0x38];
    table[..8].copy_from_slice(b"SFDP\x00\x01\x01\xff");
    table[8..16].copy_from_slice(&[0x00, 0x00, 0x01, 0x02, 0x30, 0x00, 0x00, 0xff]);
    table[16..24].copy_from_slice(&[0xc8, 0x00, 0x01, 0x00, 0x38, 0x00, 0x00, 0xff]);
    let last = u32::try_from(8 * len - 1).unwrap_or(u32::MAX);
    table[0x34..].copy_from_slice(&last.to_le_bytes());
    table
}

const COMMAND: u32 = 0x00;
const ADDRESS: u32 = 0x04;
const CONTROL: u32 = 0x08;
const CLOCK: u32 = 0x14;
const USER: u32 = 0x18;
const USER_1: u32 = 0x1c;
const USER_2: u32 = 0x20;
const SENDS: u32 = 0x24;
const TAKES: u32 = 0x28;
const STATUS: u32 = 0x2c;
const WORDS: u32 = 0x58;

/// The controller the program talks to the flash with.
#[derive(Debug)]
pub(crate) struct Flash {
    kept: Kept,
    pub(crate) chip: FlashChip,
    /// What was asked and is not done.
    asked: u32,
    /// When it ends.
    ready: u64,
}

state!(struct Flash { kept, chip, asked, ready } leaves {});

impl Flash {
    pub(crate) fn new() -> Self {
        Self {
            kept: Kept::new(
                &[(0, 0xcc), (0xdc, 0xe0), (0x3fc, 0x3fc)],
                &[
                    (0x08, 0x002c_a000),
                    (0x0c, 0x28 << 2),
                    (CLOCK, 0x0003_0103),
                    (USER, 1 << 31),
                    (USER_1, 23 << 26 | 7),
                    (USER_2, 7 << 28),
                    (0x34, 2),
                    (0x54, 4 << 7),
                    (0x98, 0x05 << 2),
                    (0x9c, 0x0800_2000),
                    (0xa0, 0x0005_757a),
                    (0xdc, 1),
                    (0x3fc, 0x0200_7230),
                ],
            ),
            chip: FlashChip::default(),
            asked: 0,
            ready: 0,
        }
    }

    pub(crate) fn reset(&mut self) {
        let chip = self.chip.clone();
        *self = Self {
            chip,
            ..Self::new()
        };
    }

    /// What it was asked for, to be told by its name.
    pub(crate) fn about(&self, asked: u32) -> String {
        let [user, sends, takes] = [USER, SENDS, TAKES].map(|at| self.kept.get(at));
        format!(
            "the command 0x{:02x} of the flash (0x{asked:x}, 0x{user:x}, {sends} bits out, {takes} in)",
            self.kept.get(USER_2) as u8
        )
    }

    /// Does what was asked, on the bytes of the flash.
    pub(crate) fn work(&mut self, bytes: &mut [u8], now: u64) -> Option<Changed> {
        let asked = std::mem::take(&mut self.asked);
        if asked == 0 {
            return Some(None);
        }
        let user = self.kept.get(USER);
        let address = self.kept.get(ADDRESS);
        let mut words = [0; 64];
        for (word, at) in words
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip((WORDS..).step_by(4))
        {
            *word = self.kept.get(at).to_le_bytes();
        }
        let (mut sends, mut takes) = (0, 0);
        let code = match asked.ilog2() {
            18 => {
                if bit(user, 27) {
                    sends = (bits(self.kept.get(SENDS), 0, 10) as usize + 1).div_ceil(8);
                }
                if bit(user, 28) {
                    takes = (bits(self.kept.get(TAKES), 0, 10) as usize + 1).div_ceil(8);
                }
                if !bit(user, 31) || user & 3 << 24 != 0 {
                    return None;
                }
                self.kept.get(USER_2) as u8
            }
            20 => 0xab,
            21 => 0xb9,
            22 => 0xc7,
            23 => 0xd8,
            24 => 0x20,
            25 => {
                sends = (address >> 24) as usize;
                0x02
            }
            26 => {
                sends = if bit(self.kept.get(CONTROL), 22) {
                    2
                } else {
                    1
                };
                words[..4].copy_from_slice(&self.kept.get(STATUS).to_le_bytes());
                0x01
            }
            27 => {
                takes = 1;
                0x05
            }
            28 => {
                takes = 3;
                0x9f
            }
            29 => 0x04,
            30 => 0x06,
            _ => return None,
        };
        if sends > 64 || takes > 64 {
            return None;
        }
        let sent = words;
        let mut back = [0; 64];
        let at = address & 0xff_ffff;
        let changed =
            self.chip
                .command((code, at), &sent[..sends], &mut back[..takes], bytes, now)?;
        if code == 0x05 && asked.ilog2() == 27 {
            self.kept.set(STATUS, back[0].into());
        } else {
            for (n, word) in back
                .as_chunks::<4>()
                .0
                .iter()
                .enumerate()
                .take(takes.div_ceil(4))
            {
                self.kept
                    .set(WORDS + 4 * n as u32, u32::from_le_bytes(*word));
            }
        }
        self.ready = now + self.lasts(user, sends + takes);
        Some(changed)
    }

    /// Ticks a transaction of so many bytes takes on the wires.
    fn lasts(&self, user: u32, len: usize) -> u64 {
        let control = self.kept.get(CONTROL);
        let lines = |four: [u32; 2], two: [u32; 2]| match () {
            () if four.iter().any(|n| bit(control, *n)) => 4,
            () if two.iter().any(|n| bit(control, *n)) => 2,
            () => 1,
        };
        let mut turns = 8 + 8 * len as u64 / lines([24, 20], [23, 14]);
        if bit(user, 30) {
            turns += u64::from(bits(self.kept.get(USER_1), 26, 6) + 1) / lines([24; 2], [23; 2]);
        }
        if bit(user, 29) {
            turns += u64::from(bits(self.kept.get(USER_1), 0, 6) + 1);
        }
        let clock = self.kept.get(CLOCK);
        let divider = if bit(clock, 31) {
            1
        } else {
            bits(clock, 16, 8) + 1
        };
        turns * u64::from(divider) * BUS
    }
}

impl Block for Flash {
    fn read(&mut self, at: u32, now: u64) -> Option<u32> {
        if at == COMMAND {
            // It is done as soon as it is asked, but does not say so before
            // the wires would have.
            return Some(if now < self.ready {
                self.kept.get(at)
            } else {
                0
            });
        }
        self.kept.read(at, now)
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Option<()> {
        self.kept.write(at, value, now)?;
        if at == COMMAND {
            self.asked = value & !0x1_ffff;
        }
        Some(())
    }
}
