//! The colour displays of the kits on an SPI bus: 1.8 inches with 128 by 160
//! dots and an ST7735S that drives them, or from 2.4 inches on, with 240 by
//! 320 and an ILI9341. They are told the same things.
//!
//! The chip keeps the colour of each dot. Besides the bus it has a pin, A0 on
//! its board and DC on others, that says whether a byte is a command or what
//! goes with one, and one that resets it. A sketch wakes it, says how many
//! bits a colour has and which way up the picture is, turns the glass on, and
//! then sends windows: from where to where, and the colour of each dot.
//!
//! Its light is behind the glass and has a pin of its own. Off, or asleep,
//! the glass lets all of it through: the white screen everybody sees first.
//! What its memory holds as power comes is noise, as on the real one.
//!
//! How it makes its voltages, how often it draws and how it bends its colours
//! are taken and change nothing. Showing a part of the glass and scrolling it
//! are not simulated: the run stops there and says so. Nor does an ILI9341
//! answer what it is asked: its SDO is not there.

use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering::Relaxed},
};

use protobench_contracts::{EngineError, Span, State, Time, Unfit, Value, snapshots, state};

use crate::Slave;

/// Which of the two drives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TftChip {
    /// 128 dots across and 160 down.
    St7735,
    /// 240 dots across and 320 down.
    Ili9341,
}

impl TftChip {
    /// Dots across and down, held as its board names its pins.
    const fn size(self) -> (u16, u16) {
        match self {
            Self::St7735 => (128, 160),
            Self::Ili9341 => (240, 320),
        }
    }

    /// Whether the first row of its memory is at the top of the glass.
    fn begins_at_the_top(self) -> bool {
        self == Self::Ili9341
    }

    /// Whether its glass has the blue of each dot where the red is said to be,
    /// so that a library has to say blue comes first.
    fn is_blue_first(self) -> bool {
        self == Self::Ili9341
    }
}

/// What is on the glass, for whoever draws it or reads it. Cloned, it is the
/// same glass.
#[derive(Debug, Clone)]
pub struct Glass(Arc<Shown>);

#[derive(Debug)]
struct Shown {
    chip: TftChip,
    /// The colour of each dot in the memory, as 0xRRGGBB, row after row from
    /// the top left of the glass.
    dots: Box<[AtomicU32]>,
    /// How they are shown: the bits below.
    how: AtomicU32,
}

/// On and awake; every colour as its opposite; red and blue in each other's
/// place; and only all or nothing of each of the three.
const ON: u32 = 1;
const INVERTED: u32 = 2;
const SWAPPED: u32 = 4;
const IDLE: u32 = 8;

impl Glass {
    /// The glass of this chip, off.
    pub fn new(chip: TftChip) -> Self {
        let (across, down) = chip.size();
        let count = usize::from(across) * usize::from(down);
        let glass = Self(Arc::new(Shown {
            chip,
            dots: (0..count).map(|_| AtomicU32::new(0)).collect(),
            how: AtomicU32::new(0),
        }));
        glass.forget();
        glass
    }

    /// How many dots it has from side to side, held as its board names its
    /// pins.
    pub fn across(&self) -> usize {
        self.0.chip.size().0.into()
    }

    /// How many it has from top to bottom.
    pub fn down(&self) -> usize {
        self.0.chip.size().1.into()
    }

    /// Whether it shows its memory: awake and told to.
    pub fn is_on(&self) -> bool {
        self.is(ON)
    }

    /// The colour of a dot, red, green and blue, as it lets the light behind
    /// it through: white while it is off, whatever the memory holds.
    pub fn dot(&self, x: usize, y: usize) -> [u8; 3] {
        if x >= self.across() || y >= self.down() {
            return [0; 3];
        }
        self.shown(self.0.dots[x + self.across() * y].load(Relaxed))
    }

    /// Every dot, row after row from the top left.
    pub fn dots(&self) -> impl Iterator<Item = [u8; 3]> {
        let dots = self.0.dots.iter();
        dots.map(|dot| self.shown(dot.load(Relaxed)))
    }

    fn is(&self, bit: u32) -> bool {
        self.0.how.load(Relaxed) & bit != 0
    }

    fn set(&self, bit: u32, is_set: bool) {
        if is_set {
            self.0.how.fetch_or(bit, Relaxed);
        } else {
            self.0.how.fetch_and(!bit, Relaxed);
        }
    }

    fn shown(&self, dot: u32) -> [u8; 3] {
        if !self.is(ON) {
            return [0xff; 3];
        }
        let [_, mut color @ ..] = dot.to_be_bytes();
        if self.is(IDLE) {
            color = color.map(|part| if part < 0x80 { 0 } else { 0xff });
        }
        if self.is(INVERTED) {
            color = color.map(|part| !part);
        }
        if self.is(SWAPPED) {
            color.swap(0, 2);
        }
        color
    }

    /// Off, with noise in its memory: the same each time.
    fn forget(&self) {
        let mut noise = 0x2545_f491_u32;
        for dot in &self.0.dots {
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            dot.store(noise >> 8, Relaxed);
        }
        self.off();
    }

    /// Off, and nothing asked of how it shows.
    fn off(&self) {
        let how = if self.0.chip.is_blue_first() {
            SWAPPED
        } else {
            0
        };
        self.0.how.store(how, Relaxed);
    }
}

/// Kept and put back in place: whoever holds one goes on seeing this.
impl State for Glass {
    fn save(&self, to: &mut Vec<u8>) {
        for dot in &self.0.dots {
            to.extend_from_slice(&dot.load(Relaxed).to_be_bytes()[1..]);
        }
        self.0.how.load(Relaxed).to_state(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        for dot in &self.0.dots {
            let color = <[u8; 3]>::from_state(from)?;
            dot.store(rgb(color), Relaxed);
        }
        self.0.how.store(u32::from_state(from)?, Relaxed);
        Ok(())
    }
}

fn rgb([red, green, blue]: [u8; 3]) -> u32 {
    u32::from_be_bytes([0, red, green, blue])
}

/// So many bits of a colour, the highest first, as eight of them: the chip
/// repeats the first ones after the last.
fn eight(bits: u16, count: u32) -> u8 {
    let all = u32::from(bits) << (32 - count);
    let all = all | all >> count | all >> (2 * count);
    all.to_be_bytes()[0]
}

/// The display. On a bus it is a [`Spi`](crate::Spi) of this, with `A0` and
/// `RESET` after the pins of the bus.
#[derive(Debug)]
pub struct Tft {
    glass: Glass,
    /// Whether what comes goes with a command, as A0 says.
    is_data: bool,
    /// Since when RESET is low; `None` while it is high.
    held: Option<Time>,
    /// Until when it hears nothing, busy with what it was told.
    deaf: Time,
    asleep: bool,
    /// Whether it was told to show its memory.
    is_on: bool,
    /// The last command, and what came with it so far.
    command: u8,
    args: [u8; 4],
    count: u8,
    /// Which way it goes through its memory, and the bits of a colour.
    turns: u8,
    depth: u8,
    /// The window, across and down, and where in it the next dot goes.
    across: [u16; 2],
    down: [u16; 2],
    x: u16,
    y: u16,
}
state!(struct Tft {
    glass, is_data, held, deaf, asleep, is_on, command, args, count, turns,
    depth, across, down, x, y,
});

/// Its commands, by their names.
const NOP: u8 = 0x00;
const SWRESET: u8 = 0x01;
const SLPIN: u8 = 0x10;
const SLPOUT: u8 = 0x11;
const PTLON: u8 = 0x12;
const INVOFF: u8 = 0x20;
const INVON: u8 = 0x21;
const DISPOFF: u8 = 0x28;
const DISPON: u8 = 0x29;
const CASET: u8 = 0x2a;
const RASET: u8 = 0x2b;
const RAMWR: u8 = 0x2c;
const VSCSAD: u8 = 0x37;
const MADCTL: u8 = 0x36;
const IDMOFF: u8 = 0x38;
const IDMON: u8 = 0x39;
const COLMOD: u8 = 0x3a;

/// In what goes with `MADCTL`: rows from the other end, columns from the other
/// end, the one for the other, and blue first.
const MY: u8 = 0x80;
const MX: u8 = 0x40;
const MV: u8 = 0x20;
const BGR: u8 = 0x08;

fn unsupported(what: &str) -> EngineError {
    EngineError::Unsupported(format!("a colour display asked to {what}"))
}

impl Tft {
    /// A0, by its place in [`Slave::MORE`]: low for a command.
    pub const A0: usize = 0;
    /// RESET, by its place there.
    pub const RESET: usize = 1;

    /// The shortest low on RESET that resets it.
    const PULSE: Span = Span::from_us(10);
    /// How long it hears nothing after it was reset or woken, and after it
    /// was reset awake.
    const SHORT: Span = Span::from_ms(5);
    const LONG: Span = Span::from_ms(120);

    /// One with this glass, with no power yet.
    pub fn new(glass: Glass) -> Self {
        glass.forget();
        let (across, down) = glass.0.chip.size();
        Self {
            glass,
            is_data: false,
            held: Some(Time::ZERO),
            deaf: Time::ZERO,
            asleep: true,
            is_on: false,
            command: NOP,
            args: [0; 4],
            count: 0,
            turns: 0,
            depth: 6,
            across: [0, across - 1],
            down: [0, down - 1],
            x: 0,
            y: 0,
        }
    }

    /// What is on the glass.
    pub fn glass(&self) -> &Glass {
        &self.glass
    }

    /// As after a reset: all as it came but the memory.
    fn restart(&mut self, at: Time) {
        self.deaf = at + if self.asleep { Self::SHORT } else { Self::LONG };
        (self.asleep, self.is_on) = (true, false);
        (self.command, self.count) = (NOP, 0);
        (self.turns, self.depth) = (0, 6);
        let (across, down) = self.glass.0.chip.size();
        (self.across, self.down) = ([0, across - 1], [0, down - 1]);
        (self.x, self.y) = (0, 0);
        self.glass.off();
    }

    fn order(&mut self, at: Time, command: u8) -> Result<(), EngineError> {
        (self.command, self.count) = (command, 0);
        match command {
            SWRESET => self.restart(at),
            SLPIN | SLPOUT => {
                self.asleep = command == SLPIN;
                self.deaf = at + Self::SHORT;
            }
            INVOFF | INVON => self.glass.set(INVERTED, command == INVON),
            IDMOFF | IDMON => self.glass.set(IDLE, command == IDMON),
            DISPOFF | DISPON => self.is_on = command == DISPON,
            RAMWR => (self.x, self.y) = (self.across[0], self.down[0]),
            PTLON => return Err(unsupported("show a part of its glass")),
            _ => {}
        }
        self.glass.set(ON, self.is_on && !self.asleep);
        Ok(())
    }

    /// A byte that goes with the last command.
    fn with(&mut self, byte: u8) -> Result<(), EngineError> {
        if self.command == RAMWR {
            self.paint(byte);
            return Ok(());
        }
        let Some(arg) = self.args.get_mut(usize::from(self.count)) else {
            return Ok(());
        };
        *arg = byte;
        self.count += 1;
        match (self.command, self.count) {
            (MADCTL, 1) => {
                self.turns = byte;
                let is_blue_first = self.glass.0.chip.is_blue_first();
                self.glass.set(SWAPPED, (byte & BGR != 0) != is_blue_first);
            }
            // Libraries put it where it already is as they start.
            (VSCSAD, _) if byte != 0 => return Err(unsupported("scroll its glass")),
            (COLMOD, 1) => {
                // An ILI9341 takes no colours of 12 bits.
                self.depth = match byte & 7 {
                    3 if self.glass.0.chip == TftChip::Ili9341 => 0,
                    depth => depth,
                };
            }
            (CASET | RASET, 4) => {
                let [a, b, c, d] = self.args;
                let ends = [[a, b], [c, d]].map(u16::from_be_bytes);
                // One that ends before it starts is none.
                if ends[0] <= ends[1] {
                    if self.command == CASET {
                        self.across = ends;
                    } else {
                        self.down = ends;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// A byte of the colours of the dots.
    fn paint(&mut self, byte: u8) {
        self.args[usize::from(self.count)] = byte;
        self.count += 1;
        let [a, b, c, _] = self.args.map(u16::from);
        match (self.depth, self.count) {
            // Two dots in three bytes.
            (3, 2) => self.put([a >> 4, a & 15, b >> 4].map(|part| eight(part, 4))),
            (3, 3) => {
                self.put([b & 15, c >> 4, c & 15].map(|part| eight(part, 4)));
                self.count = 0;
            }
            (5, 2) => {
                let green = (a & 7) << 3 | b >> 5;
                self.put([eight(a >> 3, 5), eight(green, 6), eight(b & 31, 5)]);
                self.count = 0;
            }
            // The two lowest bits of each are not kept.
            (6, 3) => {
                self.put([a, b, c].map(|part| eight(part >> 2, 6)));
                self.count = 0;
            }
            (3 | 5 | 6, _) => {}
            // It has no such colours.
            _ => self.count = 0,
        }
    }

    /// The colour of the next dot of the window, which begins again after its
    /// last.
    fn put(&mut self, color: [u8; 3]) {
        let is_turned = self.turns & MV != 0;
        let (column, row) = if is_turned {
            (self.y, self.x)
        } else {
            (self.x, self.y)
        };
        let (column, row) = (usize::from(column), usize::from(row));
        let (wide, high) = (self.glass.across(), self.glass.down());
        // What falls out of the memory is lost.
        if column < wide && row < high {
            // Its board holds the glass with the first column of the memory on
            // the right, and the first row where the chip has it.
            let across = if self.turns & MX != 0 {
                column
            } else {
                wide - 1 - column
            };
            let begins_at_the_top = self.glass.0.chip.begins_at_the_top();
            let down = if (self.turns & MY != 0) == begins_at_the_top {
                high - 1 - row
            } else {
                row
            };
            self.glass.0.dots[across + wide * down].store(rgb(color), Relaxed);
        }
        if self.x < self.across[1] {
            self.x += 1;
            return;
        }
        self.x = self.across[0];
        self.y = if self.y < self.down[1] {
            self.y + 1
        } else {
            self.down[0]
        };
    }
}

impl Slave for Tft {
    const ANSWERS: bool = false;
    const MORE: &'static [&'static str] = &["A0", "RESET"];

    fn heard(&mut self, at: Time, which: usize, is_high: bool) {
        if which == Self::A0 {
            self.is_data = is_high;
        } else if !is_high {
            self.held = Some(at);
        } else if let Some(since) = self.held.take()
            && at - since >= Self::PULSE
        {
            self.restart(at);
        }
    }

    fn swap(&mut self, at: Time, byte: u8) -> Result<u8, EngineError> {
        if self.held.is_some() || at < self.deaf {
            // Neither the command nor what goes with it.
            self.command = NOP;
        } else if self.is_data {
            self.with(byte)?;
        } else {
            self.order(at, byte)?;
        }
        Ok(0xff)
    }

    /// Its board makes 3.3 V of the 5 V it is fed.
    fn least(&self) -> f64 {
        2.5
    }

    fn reset(&mut self) {
        *self = Self::new(self.glass.clone());
    }

    snapshots!();
}
