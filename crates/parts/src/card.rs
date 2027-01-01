//! A memory card in its slot, as it talks over SPI.
//!
//! It is a card of 32 MB of the second version of the standard: it is woken
//! by CMD0 with its select low, takes a while to be ready after it is asked to
//! with ACMD41, and is told where to read and write by the byte. It reads and
//! writes blocks of 512 bytes, one or many.
//!
//! How long it takes to find a block, to write one and to be ready is what is
//! usual of such a card: the standard only says the most it may, and each card
//! is another. It answers though nobody gave it the 74 clocks it wants before
//! the first command, which a real one may not.

use std::collections::VecDeque;

use protobench_contracts::{EngineError, Span, Time, Unfit, Value, snapshots, state};

use crate::Slave;
use crate::disk::{BLOCK, Block, Disk};

/// How far it is from being asked to write or read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wakes {
    /// It has not heard CMD0, and answers to nothing else.
    Sleeps,
    /// It heard it, and was not told to go on.
    Idle,
    Ready,
}
state!(
    enum Wakes {
        Sleeps,
        Idle,
        Ready,
    }
);

/// What it is in the middle of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Does {
    /// Waiting for a command.
    Listens,
    /// Sending this block, once it finds it, and the ones after it if it was
    /// asked for many.
    Reads { block: u32, found: Time, many: bool },
    /// Waiting for the byte that comes before what it is to write in this
    /// block.
    Waits { block: u32, many: bool },
    /// Taking it.
    Takes { block: u32, many: bool },
}

impl Value for Does {
    fn to_state(&self, to: &mut Vec<u8>) {
        match *self {
            Self::Listens => (0_u8, 0, Time::ZERO, false),
            Self::Reads { block, found, many } => (1, block, found, many),
            Self::Waits { block, many } => (2, block, Time::ZERO, many),
            Self::Takes { block, many } => (3, block, Time::ZERO, many),
        }
        .to_state(to);
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        Ok(match <(u8, u32, Time, bool)>::from_state(from)? {
            (0, ..) => Self::Listens,
            (1, block, found, many) => Self::Reads { block, found, many },
            (2, block, _, many) => Self::Waits { block, many },
            (3, block, _, many) => Self::Takes { block, many },
            _ => return Err(Unfit),
        })
    }
}

/// What it says of a command, in the bits of one byte.
const IS_IDLE: u8 = 0x01;
const ILLEGAL: u8 = 0x04;
const WRONG_SUM: u8 = 0x08;
const OUT_OF_ORDER: u8 = 0x10;
const CROOKED: u8 = 0x20;
const OUT_OF_IT: u8 = 0x40;

/// What comes before a block, before one of many that are written, and in
/// place of one when there are no more.
const BLOCK_COMES: u8 = 0xfe;
const ONE_OF_MANY: u8 = 0xfc;
const NO_MORE: u8 = 0xfd;

/// What it is: a card of 32 MB, that takes clocks of up to 25 MHz.
const CSD: [u8; 15] = [
    0x00, 0x26, 0x00, 0x32, 0x5b, 0x59, 0x80, 0x1f, 0xff, 0xff, 0xff, 0x80, 0x16, 0x40, 0x00,
];
/// Who made it: nobody. Of December of 2026.
const CID: [u8; 15] = [
    0x00, b'P', b'B', b'B', b'E', b'N', b'C', b'H', 0x10, 0, 0, 0, 1, 0x01, 0xac,
];
/// The volts it takes, 2.7 to 3.6.
const OCR: [u8; 3] = [0xff, 0x80, 0x00];

/// The slot of a card, with whatever card is in it. On a bus it is a
/// [`Spi`](crate::Spi) of this.
#[derive(Debug)]
pub struct Card {
    disk: Disk,
    /// The card it knows, by how often one was put in and taken out.
    knows: u64,
    wakes: Wakes,
    /// When it is ready, once it is asked to be.
    ready: Option<Time>,
    /// The command on its way in, and how much of it came.
    command: [u8; 6],
    heard: u8,
    /// The last one was CMD55: the next is of the other list.
    is_other: bool,
    /// Whether it minds the sums of what it is sent.
    sums: bool,
    does: Does,
    /// What it has to say, before anything else.
    says: VecDeque<u8>,
    /// The block on its way in, with its sum.
    comes: Vec<u8>,
    busy: Time,
    /// The blocks to erase, the first and the last.
    erases: [Option<u32>; 2],
}
state!(struct Card {
    disk, knows, wakes, ready, command, heard, is_other, sums, does, says,
    comes, busy, erases,
});

impl Card {
    /// How long it takes to be ready, from the first time it is asked.
    pub const WAKES: Span = Span::from_ms(20);
    /// To find a block that is to be read.
    pub const FINDS: Span = Span::from_us(300);
    /// To write one.
    pub const WRITES: Span = Span::from_us(1_500);
    /// To erase what it is told to.
    pub const ERASES: Span = Span::from_ms(10);

    /// A slot for this card.
    pub fn new(disk: Disk) -> Self {
        Self {
            knows: disk.turns(),
            disk,
            wakes: Wakes::Sleeps,
            ready: None,
            command: [0; 6],
            heard: 0,
            is_other: false,
            sums: false,
            does: Does::Listens,
            says: VecDeque::new(),
            comes: Vec::new(),
            busy: Time::ZERO,
            erases: [None; 2],
        }
    }

    /// The card.
    pub fn disk(&self) -> &Disk {
        &self.disk
    }

    /// Whether a program has it ready to read and write.
    pub fn is_ready(&self) -> bool {
        self.is_there() && self.wakes == Wakes::Ready
    }

    /// Whether the card it knows is still in.
    fn is_there(&self) -> bool {
        self.disk.is_in() && self.disk.turns() == self.knows
    }

    /// Power came, or another card did.
    fn begin(&mut self) {
        *self = Self::new(self.disk.clone());
    }

    /// The next byte it sends.
    fn next(&mut self, at: Time) -> u8 {
        if let Some(byte) = self.says.pop_front() {
            return byte;
        }
        if at < self.busy {
            return 0x00;
        }
        if let Does::Reads { block, found, many } = self.does
            && at >= found
        {
            self.does = if many && block + 1 < Disk::BLOCKS {
                Does::Reads {
                    block: block + 1,
                    found: at + Self::FINDS,
                    many,
                }
            } else {
                Does::Listens
            };
            let bytes = self.disk.block(block);
            self.sends(&bytes);
            return BLOCK_COMES;
        }
        0xff
    }

    /// Some bytes and their sum, after what says that they come.
    fn sends(&mut self, bytes: &[u8]) {
        self.says.extend(bytes);
        self.says.extend(sum(bytes).to_be_bytes());
    }

    /// What it is, in a block of its own.
    fn sends_about(&mut self, about: [u8; 15]) {
        let mut whole = [0; 16];
        whole[..15].copy_from_slice(&about);
        whole[15] = small_sum(&about);
        self.says.extend([0xff, BLOCK_COMES]);
        self.sends(&whole);
    }

    /// A byte came, and it was not in the middle of sending.
    fn hear(&mut self, at: Time, byte: u8) -> Result<(), EngineError> {
        match self.does {
            Does::Waits { block, many } => match (byte, many) {
                (BLOCK_COMES, false) | (ONE_OF_MANY, true) => {
                    self.comes.clear();
                    self.does = Does::Takes { block, many };
                }
                (NO_MORE, true) => {
                    self.does = Does::Listens;
                    // One byte more, and then it is busy.
                    self.says.push_back(0xff);
                    self.busy = at + Self::WRITES;
                }
                _ => {}
            },
            Does::Takes { block, many } => {
                self.comes.push(byte);
                if let Some((bytes, sent)) = self.comes.split_first_chunk::<BLOCK>()
                    && let Ok(sent) = <[u8; 2]>::try_from(sent)
                {
                    let bytes = *bytes;
                    self.writes(at, block, many, &bytes, u16::from_be_bytes(sent));
                }
            }
            Does::Listens | Does::Reads { .. } => {
                // A command begins with a 0 and a 1.
                if self.heard > 0 || byte & 0xc0 == 0x40 {
                    self.command[usize::from(self.heard)] = byte;
                    self.heard += 1;
                }
                if self.heard == 6 {
                    self.heard = 0;
                    self.obey(at)?;
                }
            }
        }
        Ok(())
    }

    fn writes(&mut self, at: Time, block: u32, many: bool, bytes: &Block, sent: u16) {
        self.does = if many {
            Does::Waits {
                block: block + 1,
                many,
            }
        } else {
            Does::Listens
        };
        if self.sums && sent != sum(bytes) {
            self.says.push_back(0x0b);
        } else if block >= Disk::BLOCKS {
            self.says.push_back(0x0d);
        } else {
            self.disk.write(block, bytes);
            self.says.push_back(0x05);
            self.busy = at + Self::WRITES;
        }
    }

    /// Does what the command says, and answers it.
    fn obey(&mut self, at: Time) -> Result<(), EngineError> {
        let [number, told @ .., sent] = self.command;
        let number = number & 0x3f;
        let told = u32::from_be_bytes(told);
        let is_other = std::mem::take(&mut self.is_other);
        let is_right = sent == small_sum(&self.command[..5]);
        if self.wakes == Wakes::Sleeps && !(number == 0 && is_right) {
            return Ok(());
        }
        // Whatever it was sending is over.
        self.says.clear();
        self.does = Does::Listens;
        if self.ready.is_some_and(|ready| at >= ready) {
            self.wakes = Wakes::Ready;
        }
        // There is one byte of nothing before each answer.
        self.says.push_back(0xff);
        // Before it minds them, these two are minded all the same.
        if !is_right && (self.sums || matches!(number, 0 | 8)) {
            self.says.push_back(self.idle() | WRONG_SUM);
            return Ok(());
        }
        let early = matches!(number, 0 | 1 | 8 | 13 | 55 | 58 | 59) || is_other && number == 41;
        if self.wakes != Wakes::Ready && !early {
            self.says.push_back(self.idle() | ILLEGAL);
            return Ok(());
        }
        // One that is on no such list is as if CMD55 had not come.
        if is_other && matches!(number, 13 | 18 | 22 | 23 | 25 | 26 | 38 | 41..=49 | 51) {
            return self.obey_other(at, number);
        }
        match number {
            0 => {
                self.begin();
                self.wakes = Wakes::Idle;
                self.says.extend([0xff, IS_IDLE]);
            }
            1 => self.wake(at),
            // It takes these volts, and says back what it was told.
            8 => {
                let [.., volts, back] = told.to_be_bytes();
                self.says.extend([self.idle(), 0, 0, volts & 0x0f, back]);
            }
            9 | 10 => {
                self.says.push_back(0);
                self.sends_about(if number == 9 { CSD } else { CID });
            }
            // It was sending many: a byte that counts for nothing goes first.
            12 => self.says.extend([0xff, 0]),
            13 => self.says.extend([self.idle(), 0]),
            16 if told == 512 => self.says.push_back(0),
            17 | 18 => {
                if let Some(block) = self.place(told) {
                    let (found, many) = (at + Self::FINDS, number == 18);
                    self.does = Does::Reads { block, found, many };
                }
            }
            24 | 25 => {
                if let Some(block) = self.place(told) {
                    let many = number == 25;
                    self.does = Does::Waits { block, many };
                }
            }
            32 | 33 => self.erases[usize::from(number - 32)] = self.place(told),
            38 => {
                if let [Some(first), Some(last)] = std::mem::take(&mut self.erases) {
                    self.disk.erase(first..=last);
                    self.says.push_back(0);
                    self.busy = at + Self::ERASES;
                } else {
                    self.says.push_back(OUT_OF_ORDER);
                }
            }
            55 => {
                self.is_other = true;
                self.says.push_back(self.idle());
            }
            58 => {
                let is_awake = u8::from(self.wakes == Wakes::Ready) << 7;
                self.says.extend([self.idle(), is_awake]);
                self.says.extend(OCR);
            }
            59 => {
                self.sums = told & 1 == 1;
                self.says.push_back(self.idle());
            }
            6 | 16 | 27..=30 | 42 | 56 => return Err(not_done("CMD", number)),
            _ => self.says.push_back(ILLEGAL),
        }
        Ok(())
    }

    /// One of the list that CMD55 comes before.
    fn obey_other(&mut self, at: Time, number: u8) -> Result<(), EngineError> {
        match number {
            41 => self.wake(at),
            // How many blocks to erase ahead, and the resistor on its select:
            // neither changes what is seen.
            23 | 42 => self.says.push_back(0),
            _ => return Err(not_done("ACMD", number)),
        }
        Ok(())
    }

    /// The block that begins at this byte, if there is one, and says so.
    fn place(&mut self, told: u32) -> Option<u32> {
        let refused = if !told.is_multiple_of(512) {
            CROOKED
        } else if told / 512 >= Disk::BLOCKS {
            OUT_OF_IT
        } else {
            0
        };
        self.says.push_back(refused);
        (refused == 0).then_some(told / 512)
    }

    /// It is asked whether it is ready, and to become so.
    fn wake(&mut self, at: Time) {
        self.ready.get_or_insert(at + Self::WAKES);
        self.says.push_back(self.idle());
    }

    fn idle(&self) -> u8 {
        if self.wakes == Wakes::Ready {
            0
        } else {
            IS_IDLE
        }
    }
}

fn not_done(list: &str, number: u8) -> EngineError {
    EngineError::Unsupported(format!("a memory card asked for {list}{number}"))
}

/// The sum of a command, with the 1 at its end.
fn small_sum(bytes: &[u8]) -> u8 {
    let mut sum = 0_u8;
    for byte in bytes {
        sum ^= byte;
        for _ in 0..8 {
            sum = sum << 1 ^ if sum & 0x80 == 0 { 0 } else { 0x12 };
        }
    }
    sum | 1
}

/// The sum of a block.
fn sum(bytes: &[u8]) -> u16 {
    let mut sum = 0_u16;
    for byte in bytes {
        sum ^= u16::from(*byte) << 8;
        for _ in 0..8 {
            sum = sum << 1 ^ if sum & 0x8000 == 0 { 0 } else { 0x1021 };
        }
    }
    sum
}

impl Slave for Card {
    fn selected(&mut self, at: Time) -> u8 {
        if !self.is_there() {
            return 0xff;
        }
        self.next(at)
    }

    fn swap(&mut self, at: Time, byte: u8) -> Result<u8, EngineError> {
        if !self.is_there() {
            if self.disk.is_in() {
                self.begin();
            } else {
                // Nobody holds the wire but the resistor of the slot.
                return Ok(0xff);
            }
        }
        // While it is busy it does not listen.
        if at >= self.busy {
            self.hear(at, byte)?;
        }
        Ok(self.next(at))
    }

    fn released(&mut self, _at: Time) {
        // What it writes goes on; the rest is over.
        (self.heard, self.does) = (0, Does::Listens);
        self.says.clear();
        self.comes.clear();
    }

    fn unpowered(&mut self, _at: Time) {
        self.begin();
    }

    fn reset(&mut self) {
        self.disk.undo();
        self.begin();
    }

    snapshots!();
}
