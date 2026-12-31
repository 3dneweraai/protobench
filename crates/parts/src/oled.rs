//! A small display of 128 by 64 dots that shine by themselves, with the chip
//! that drives it, an SSD1306, on an I²C bus.
//!
//! The chip keeps a bit for each dot, eight to a byte: a byte is a column of
//! eight dots, the lowest bit at the top, and eight of these rows of bytes,
//! the pages, fill the glass. After its address a control byte says what
//! follows: 0x00 commands, 0x40 dots.
//!
//! What its memory holds when power comes is noise, as on the real one: a
//! program clears it before it turns the glass on. Told to, it scrolls by
//! itself, a column at a time. A glass of another size is not simulated, nor
//! one shifted by `0xD3`: asking for one stops the run.

use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering::Relaxed},
};

use protobench_contracts::{EngineError, Span, State, Time, Unfit, Value, snapshots, state};

use crate::{Device, I2c};

/// What is on the glass, for whoever draws it or reads it.
#[derive(Debug, Clone)]
pub struct Panel(Arc<Shown>);

#[derive(Debug)]
struct Shown {
    /// The dots that shine, a bit each, row after row from the top left.
    lit: [AtomicU32; Panel::WORDS],
    /// How bright they are, from 1 to 256; 0 while the glass is off.
    bright: AtomicU32,
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

impl Panel {
    /// Dots across and down.
    pub const ACROSS: usize = 128;
    /// See [`Panel::ACROSS`].
    pub const DOWN: usize = 64;
    /// Words of 32 bits that hold the dots.
    pub const WORDS: usize = Self::ACROSS * Self::DOWN / 32;

    /// A glass that is off.
    pub fn new() -> Self {
        Self(Arc::new(Shown {
            lit: [const { AtomicU32::new(0) }; Self::WORDS],
            bright: AtomicU32::new(0),
        }))
    }

    /// Every dot: bit `x + 128 × y`, counting from the lowest bit of the
    /// first word, is the one `x` from the left and `y` from the top. Set
    /// where the dot shines.
    pub fn dots(&self) -> [u32; Self::WORDS] {
        std::array::from_fn(|n| self.0.lit[n].load(Relaxed))
    }

    /// Whether one dot shines.
    pub fn dot(&self, x: usize, y: usize) -> bool {
        let bit = x + Self::ACROSS * y;
        x < Self::ACROSS
            && y < Self::DOWN
            && self.0.lit[bit / 32].load(Relaxed) >> (bit % 32) & 1 == 1
    }

    /// How many dots shine.
    pub fn count(&self) -> u32 {
        self.0
            .lit
            .iter()
            .map(|word| word.load(Relaxed).count_ones())
            .sum()
    }

    /// Whether the glass is on. One that is on with no dot lit is dark too.
    pub fn is_on(&self) -> bool {
        self.0.bright.load(Relaxed) > 0
    }

    /// How bright a dot that shines is, from 0, with the glass off, to 1.
    pub fn brightness(&self) -> f32 {
        // At most 256: a float holds it whole.
        #[allow(clippy::cast_precision_loss)]
        let bright = self.0.bright.load(Relaxed) as f32;
        bright / 256.0
    }

    /// The rows that have a dot lit, as text: `#` where one shines and `.`
    /// where none does, cut to the columns that have any. Empty with nothing
    /// lit.
    pub fn drawn(&self) -> Vec<String> {
        let lit = |x: usize, y: usize| self.dot(x, y);
        let rows: Vec<usize> = (0..Self::DOWN)
            .filter(|y| (0..Self::ACROSS).any(|x| lit(x, *y)))
            .collect();
        let columns: Vec<usize> = (0..Self::ACROSS)
            .filter(|x| (0..Self::DOWN).any(|y| lit(*x, y)))
            .collect();
        let (Some(&top), Some(&bottom)) = (rows.first(), rows.last()) else {
            return Vec::new();
        };
        let (Some(&left), Some(&right)) = (columns.first(), columns.last()) else {
            return Vec::new();
        };
        let row = |y: usize| {
            let dot = |x: usize| if lit(x, y) { '#' } else { '.' };
            (left..=right).map(dot).collect()
        };
        (top..=bottom).map(row).collect()
    }

    /// The corner of what is lit: the first column and row with a dot that
    /// shines, and the last. `None` with nothing lit.
    pub fn bounds(&self) -> Option<[usize; 4]> {
        let mut bounds: Option<[usize; 4]> = None;
        for y in 0..Self::DOWN {
            for x in (0..Self::ACROSS).filter(|x| self.dot(*x, y)) {
                let [left, top, right, bottom] = bounds.unwrap_or([x, y, x, y]);
                bounds = Some([left.min(x), top.min(y), right.max(x), bottom.max(y)]);
            }
        }
        bounds
    }

    fn set(&self, lit: &[u32; Self::WORDS], bright: u32) {
        for (shown, lit) in self.0.lit.iter().zip(lit) {
            shown.store(*lit, Relaxed);
        }
        self.0.bright.store(bright, Relaxed);
    }
}

/// Kept and put back in place: whoever holds one goes on seeing this.
impl State for Panel {
    fn save(&self, to: &mut Vec<u8>) {
        for word in &self.0.lit {
            word.load(Relaxed).to_state(to);
        }
        self.0.bright.load(Relaxed).to_state(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        for word in &self.0.lit {
            word.store(u32::from_state(from)?, Relaxed);
        }
        self.0.bright.store(u32::from_state(from)?, Relaxed);
        Ok(())
    }
}

/// How the place of the next byte moves on after each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fills {
    /// Along a page, then down to the next.
    Across,
    /// Down the pages, then on to the next column.
    Down,
    /// Along one page, around and around.
    Page,
}
state!(
    enum Fills {
        Across,
        Down,
        Page,
    }
);

/// How it scrolls by itself, once it is told to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Scroll {
    /// Towards the last column, or towards the first.
    onwards: bool,
    /// The first and the last page that go sideways.
    pages: (u8, u8),
    /// How many pictures it shows between two steps.
    frames: u64,
    /// How many rows it goes up in each step.
    up: u8,
}
state!(value Scroll { onwards, pages, frames, up });

/// What it does with the next byte of a write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    /// It says what follows.
    Control,
    /// A command or dots: one byte and then a control byte again, or all the
    /// bytes there are until the master lets go.
    Byte { dots: bool, once: bool },
}
impl Value for Next {
    fn to_state(&self, to: &mut Vec<u8>) {
        let byte = match *self {
            Self::Control => None,
            Self::Byte { dots, once } => Some((dots, once)),
        };
        byte.to_state(to);
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        let byte = Option::<(bool, bool)>::from_state(from)?;
        Ok(byte.map_or(Self::Control, |(dots, once)| Self::Byte { dots, once }))
    }
}

/// The chip and its glass. On a bus it is an [`I2c`] of this.
// Each is a setting of the chip that is on or off by itself.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug)]
pub struct Oled {
    panel: Panel,
    /// A byte for each column of each page, by the line of the glass it
    /// drives: the segment, which is not the column when they are remapped.
    memory: [u8; 1024],
    fills: Fills,
    /// The columns and the pages a write goes over, from the first to the
    /// last, and where the next byte goes.
    columns: (u8, u8),
    pages: (u8, u8),
    column: u8,
    page: u8,
    on: bool,
    /// The pump that makes the voltage the dots need: on this module nothing
    /// shines without it.
    pumps: bool,
    all_lit: bool,
    inverse: bool,
    contrast: u8,
    /// Column 0 at the right end of the chip, and the rows from the last to
    /// the first: both, on this module, show a picture the right way up.
    remapped: bool,
    backwards: bool,
    /// The row of the memory that is shown first.
    first: u8,
    /// How it scrolls, as last set up, and when it next moves if it does.
    scroll: Option<Scroll>,
    moves: Option<Time>,
    /// The rows that go up when it scrolls that way: how many above them stay
    /// and how many they are. And how far up they went.
    area: (u8, u8),
    risen: u8,
    /// What says how fast it shows a picture: its clock, by 0xD5, and how
    /// long it charges a dot, by 0xD9.
    clock: u8,
    charge: u8,
    next: Next,
    /// A command that takes more bytes, the ones that came and how many are
    /// to come.
    command: (u8, [u8; 6], usize, usize),
    /// Whether the glass shows what it should.
    stale: bool,
    fed: bool,
}
state!(struct Oled {
    panel, memory, fills, columns, pages, column, page, on, pumps, all_lit,
    inverse, contrast, remapped, backwards, first, scroll, moves, area,
    risen, clock, charge, next, command, stale, fed,
});

impl Oled {
    /// Its address on the bus, as the module comes.
    pub const ADDRESS: u8 = 0x3c;

    /// A display that shows on `panel`.
    pub fn new(panel: Panel) -> Self {
        Self {
            panel,
            memory: [0; 1024],
            fills: Fills::Page,
            columns: (0, 127),
            pages: (0, 7),
            column: 0,
            page: 0,
            on: false,
            pumps: false,
            all_lit: false,
            inverse: false,
            contrast: 0x7f,
            remapped: false,
            backwards: false,
            first: 0,
            scroll: None,
            moves: None,
            area: (0, 64),
            risen: 0,
            clock: 0x80,
            charge: 0x22,
            next: Next::Control,
            command: (0, [0; 6], 0, 0),
            stale: false,
            fed: false,
        }
    }

    /// The display on a bus: an engine with the pins GND, VCC, SDA and SCL.
    pub fn on_bus(panel: Panel) -> I2c<Self> {
        I2c::new("ssd1306", Self::new(panel))
    }

    /// How long it takes to show so many pictures: its 370 kHz, divided, for
    /// the 64 rows of each, a row being the two charges and then 50 ticks of
    /// light.
    fn shows(&self, frames: u64) -> Span {
        let divided = u64::from(self.clock & 0x0f) + 1;
        let row = u64::from(self.charge & 0x0f) + u64::from(self.charge >> 4) + 50;
        Span::from_ns(frames * divided * row * 64 * 1_000_000 / 370)
    }

    /// One step of what it scrolls by itself. The bytes go around in its
    /// memory; the rows only on the glass.
    fn step(&mut self, scroll: Scroll) {
        let (first, last) = scroll.pages;
        let pages = self.memory.chunks_mut(Panel::ACROSS);
        for page in pages.take(usize::from(last) + 1).skip(usize::from(first)) {
            // Column 0 is the last segment when they are remapped.
            if scroll.onwards == self.remapped {
                page.rotate_left(1);
            } else {
                page.rotate_right(1);
            }
        }
        if self.area.1 > 0 {
            self.risen = (self.risen + scroll.up) % self.area.1;
        }
        self.show();
    }

    /// Puts on the glass what the chip shows now.
    fn show(&mut self) {
        self.stale = false;
        let mut lit = [0_u32; Panel::WORDS];
        let shines = self.fed && self.on && self.pumps;
        if shines {
            // A row of the glass at a time: eight bytes side by side, turned
            // over, are a byte of each of eight rows.
            let mut rows = [[0_u32; Panel::ACROSS / 32]; Panel::DOWN];
            for (page, bytes) in self
                .memory
                .as_chunks::<{ Panel::ACROSS }>()
                .0
                .iter()
                .enumerate()
            {
                for (group, eight) in bytes.as_rchunks().1.iter().rev().enumerate() {
                    let mut x = u64::from_be_bytes(*eight);
                    let t = (x ^ (x >> 7)) & 0x00aa_00aa_00aa_00aa;
                    x ^= t ^ (t << 7);
                    let t = (x ^ (x >> 14)) & 0x0000_cccc_0000_cccc;
                    x ^= t ^ (t << 14);
                    let t = (x ^ (x >> 28)) & 0x0000_0000_f0f0_f0f0;
                    x ^= t ^ (t << 28);
                    for (row, byte) in x.to_le_bytes().into_iter().enumerate() {
                        rows[page * 8 + row][group / 4] |= u32::from(byte) << (group % 4 * 8);
                    }
                }
            }
            for (y, shown) in lit
                .as_chunks_mut::<{ Panel::ACROSS / 32 }>()
                .0
                .iter_mut()
                .enumerate()
            {
                // The module is read with the last row of the chip at the top.
                let line = if self.backwards {
                    y
                } else {
                    Panel::DOWN - 1 - y
                };
                let (still, goes) = (usize::from(self.area.0), usize::from(self.area.1));
                let line = if (still..still + goes).contains(&line) {
                    still + (line - still + usize::from(self.risen)) % goes
                } else {
                    line
                };
                let row = (line + usize::from(self.first)) % Panel::DOWN;
                for (shown, word) in shown.iter_mut().zip(rows[row]) {
                    *shown = if self.all_lit {
                        u32::MAX
                    } else if self.inverse {
                        !word
                    } else {
                        word
                    };
                }
            }
        }
        let bright = if shines {
            u32::from(self.contrast) + 1
        } else {
            0
        };
        self.panel.set(&lit, bright);
    }

    /// A byte of dots, to where the next one goes.
    fn write(&mut self, byte: u8) {
        let column = usize::from(self.column);
        let segment = if self.remapped {
            Panel::ACROSS - 1 - column
        } else {
            column
        };
        self.memory[usize::from(self.page) * Panel::ACROSS + segment] = byte;
        self.stale = true;
        let (first_column, last_column) = self.columns;
        let (first_page, last_page) = self.pages;
        match self.fills {
            Fills::Page => self.column = (self.column + 1) % 128,
            Fills::Across => {
                if self.column == last_column {
                    self.column = first_column;
                    self.page = if self.page == last_page {
                        first_page
                    } else {
                        (self.page + 1) % 8
                    };
                } else {
                    self.column = (self.column + 1) % 128;
                }
            }
            Fills::Down => {
                if self.page == last_page {
                    self.page = first_page;
                    self.column = if self.column == last_column {
                        first_column
                    } else {
                        (self.column + 1) % 128
                    };
                } else {
                    self.page = (self.page + 1) % 8;
                }
            }
        }
    }

    /// How many more bytes a command takes.
    fn more(command: u8) -> usize {
        match command {
            0x20 | 0x81 | 0x8d | 0xa8 | 0xd3 | 0xd5 | 0xd9 | 0xda | 0xdb => 1,
            0x21 | 0x22 | 0xa3 => 2,
            0x29 | 0x2a => 5,
            0x26 | 0x27 => 6,
            _ => 0,
        }
    }

    /// A byte of a command: the command, or one of the bytes it takes.
    fn told(&mut self, at: Time, byte: u8) -> Result<(), EngineError> {
        let (command, mut given, mut count, left) = self.command;
        if left == 0 {
            let more = Self::more(byte);
            if more == 0 {
                return self.obey(at, byte, &[]);
            }
            self.command = (byte, [0; 6], 0, more);
            return Ok(());
        }
        given[count] = byte;
        count += 1;
        self.command = (command, given, count, left - 1);
        if left == 1 {
            self.obey(at, command, &given[..count])?;
        }
        Ok(())
    }

    /// A whole command, with the bytes it takes.
    fn obey(&mut self, at: Time, command: u8, given: &[u8]) -> Result<(), EngineError> {
        let refuse = |what: String| Err(EngineError::Unsupported(what));
        let byte_of = |n: usize| given.get(n).copied().unwrap_or(0);
        let (first, second) = (byte_of(0), byte_of(1));
        self.stale = true;
        match command {
            0x00..=0x0f => self.column = self.column & 0x70 | command,
            0x10..=0x1f => self.column = self.column & 0x0f | (command & 0x07) << 4,
            0x20 => {
                self.fills = match first & 3 {
                    0 => Fills::Across,
                    1 => Fills::Down,
                    _ => Fills::Page,
                }
            }
            0x21 => {
                self.columns = (first & 0x7f, second & 0x7f);
                self.column = first & 0x7f;
            }
            0x22 => {
                self.pages = (first & 7, second & 7);
                self.page = first & 7;
            }
            0x26 | 0x27 | 0x29 | 0x2a => {
                let frames = [5, 64, 128, 256, 3, 4, 25, 2][usize::from(byte_of(2) & 7)];
                self.scroll = Some(Scroll {
                    onwards: matches!(command, 0x26 | 0x29),
                    pages: (second & 7, byte_of(3) & 7),
                    frames,
                    up: if command < 0x29 { 0 } else { byte_of(4) & 0x3f },
                });
            }
            // It stops where it is: the bytes that went around stay so, and
            // the rows are where they were.
            0x2e => (self.moves, self.risen) = (None, 0),
            0x2f => {
                let Some(scroll) = self.scroll else {
                    return refuse(
                        "the display told to scroll, by 0x2F, before it was told how, by 0x26, \
                         0x27, 0x29 or 0x2A"
                            .into(),
                    );
                };
                self.moves = Some(at + self.shows(scroll.frames));
            }
            0xa3 => {
                let (still, goes) = (first & 0x3f, second & 0x7f);
                if still + goes > 64 {
                    return refuse(format!(
                        "the display scrolling {goes} rows below {still} that stay, by 0xA3: it \
                         has 64"
                    ));
                }
                (self.area, self.risen) = ((still, goes), 0);
            }
            0xd5 => self.clock = first,
            0xd9 => self.charge = first,
            0x40..=0x7f => self.first = command & 0x3f,
            0x81 => self.contrast = first,
            0x8d => self.pumps = first & 0x04 != 0,
            0xa0 | 0xa1 => self.remapped = command & 1 == 1,
            0xa4 | 0xa5 => self.all_lit = command & 1 == 1,
            0xa6 | 0xa7 => self.inverse = command & 1 == 1,
            0xa8 if first != 63 => {
                return refuse(format!(
                    "the display driving {} rows, by 0xA8 {first:#04x}: this glass has 64, and \
                     wants 0xA8 0x3F",
                    u16::from(first & 0x3f) + 1
                ));
            }
            0xae | 0xaf => self.on = command & 1 == 1,
            0xb0..=0xb7 => self.page = command & 7,
            0xc0 | 0xc8 => self.backwards = command & 8 != 0,
            0xd3 if first & 0x3f != 0 => {
                return refuse(format!(
                    "the display shifted down by {} rows, by 0xD3 {first:#04x}",
                    first & 0x3f
                ));
            }
            0xda if first != 0x12 => {
                return refuse(format!(
                    "the rows of the display wired as 0xDA {first:#04x} says: on this glass, of \
                     128 by 64, they are as 0xDA 0x12 says"
                ));
            }
            // What this glass is, said as it is, and what is nothing to see.
            0xa8 | 0xd3 | 0xda | 0xdb | 0xe3 => {}
            _ => return refuse(format!("the command {command:#04x} of the display")),
        }
        Ok(())
    }
}

impl Device for Oled {
    fn answers(&self, address: u8) -> bool {
        address == Self::ADDRESS
    }

    fn called(&mut self, _at: Time, _reads: bool) -> Result<(), EngineError> {
        self.next = Next::Control;
        Ok(())
    }

    fn take(&mut self, at: Time, byte: u8) -> Result<bool, EngineError> {
        match self.next {
            Next::Control if byte.trailing_zeros() >= 6 => {
                self.next = Next::Byte {
                    dots: byte & 0x40 != 0,
                    once: byte & 0x80 != 0,
                };
            }
            Next::Control => {
                return Err(EngineError::Unsupported(format!(
                    "the byte {byte:#04x} where the display waits for one that says what follows: \
                     0x00 before commands, 0x40 before dots"
                )));
            }
            Next::Byte { dots, once } => {
                if dots {
                    self.write(byte);
                } else {
                    self.told(at, byte)?;
                }
                if once {
                    self.next = Next::Control;
                }
            }
        }
        Ok(true)
    }

    fn give(&mut self, _at: Time) -> Result<u8, EngineError> {
        // Its status: bit 6 is up while the glass is off.
        Ok(u8::from(!self.on) << 6)
    }

    fn released(&mut self, _at: Time) -> Result<(), EngineError> {
        // The glass is looked at between two talks, not in the middle of one.
        if self.stale {
            self.show();
        }
        Ok(())
    }

    fn next(&self) -> Option<Time> {
        self.moves
    }

    fn wake(&mut self, at: Time) {
        if let (Some(due), Some(scroll)) = (self.moves, self.scroll)
            && due <= at
        {
            self.step(scroll);
            self.moves = Some(due + self.shows(scroll.frames));
        }
    }

    fn powered(&mut self, _at: Time) {
        *self = Self::new(self.panel.clone());
        self.fed = true;
        // Whatever was left in each bit: the same noise every time, so that
        // a run is the same run again.
        let mut noise = 0x2545_f491_u32;
        for byte in &mut self.memory {
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            *byte = noise.to_le_bytes()[1];
        }
        self.show();
    }

    fn reset(&mut self) {
        *self = Self::new(self.panel.clone());
        self.show();
    }

    snapshots!();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A display with power, and what it shows.
    fn fed() -> (Oled, Panel) {
        let panel = Panel::new();
        let mut oled = Oled::new(panel.clone());
        oled.powered(Time::ZERO);
        (oled, panel)
    }

    /// One talk: who is called, a control byte, and the bytes after it.
    fn talk(oled: &mut Oled, control: u8, bytes: &[u8]) -> Result<(), EngineError> {
        oled.called(Time::ZERO, false).unwrap();
        assert!(oled.take(Time::ZERO, control)?);
        for byte in bytes {
            assert!(oled.take(Time::ZERO, *byte)?);
        }
        oled.released(Time::ZERO).unwrap();
        Ok(())
    }

    fn commands(oled: &mut Oled, bytes: &[u8]) {
        talk(oled, 0x00, bytes).unwrap();
    }

    /// What the library of Adafruit sends when it begins, for a glass of 128
    /// by 64 that makes its own voltage.
    const ADAFRUIT: [u8; 25] = [
        0xae, 0xd5, 0x80, 0xa8, 0x3f, 0xd3, 0x00, 0x40, 0x8d, 0x14, 0x20, 0x00, 0xa1, 0xc8, 0xda,
        0x12, 0x81, 0xcf, 0xd9, 0xf1, 0xdb, 0x40, 0xa4, 0xa6, 0x2e,
    ];

    /// And what U8g2 sends for the same glass, which then writes page by
    /// page.
    const U8G2: [u8; 25] = [
        0xae, 0xd5, 0x80, 0xa8, 0x3f, 0xd3, 0x00, 0x40, 0x8d, 0x14, 0x20, 0x00, 0xa1, 0xc8, 0xda,
        0x12, 0x81, 0xcf, 0xd9, 0xf1, 0xdb, 0x40, 0x2e, 0xa4, 0xa6,
    ];

    /// Clears all of the memory, as a library does before it shows anything.
    fn clear(oled: &mut Oled) {
        commands(oled, &[0x20, 0x00, 0x22, 0x00, 0xff, 0x21, 0x00, 0x7f]);
        for _ in 0..32 {
            talk(oled, 0x40, &[0; 32]).unwrap();
        }
    }

    #[test]
    fn what_a_library_sends_at_the_start_is_taken_and_the_glass_comes_on() {
        for start in [ADAFRUIT, U8G2] {
            let (mut oled, panel) = fed();
            assert!(!panel.is_on() && panel.count() == 0);
            commands(&mut oled, &start);
            clear(&mut oled);
            commands(&mut oled, &[0xaf]);
            assert!(panel.is_on() && panel.count() == 0);
            // As bright as 0xCF of 0xFF.
            assert!((panel.brightness() - 208.0 / 256.0).abs() < 1e-6);
        }
        // Each command alone in its talk, as U8g2 sends them, is the same.
        let (mut oled, panel) = fed();
        for byte in U8G2 {
            talk(&mut oled, 0x80, &[byte]).unwrap();
        }
        clear(&mut oled);
        commands(&mut oled, &[0xaf]);
        assert!(panel.is_on() && panel.count() == 0);
    }

    #[test]
    fn a_byte_is_eight_dots_down_with_the_lowest_at_the_top() {
        let (mut oled, panel) = fed();
        commands(&mut oled, &ADAFRUIT);
        clear(&mut oled);
        commands(&mut oled, &[0xaf]);
        // The third page, from the eleventh column on.
        commands(&mut oled, &[0x22, 2, 7, 0x21, 10, 127]);
        talk(&mut oled, 0x40, &[0x01, 0x80, 0x05]).unwrap();
        let lit: Vec<(usize, usize)> = (0..64)
            .flat_map(|y| (0..128).map(move |x| (x, y)))
            .filter(|(x, y)| panel.dot(*x, *y))
            .collect();
        assert_eq!(lit, [(10, 16), (12, 16), (12, 18), (11, 23)]);
        assert_eq!(panel.count(), 4);
        assert_eq!(panel.bounds(), Some([10, 16, 12, 23]));
        assert_eq!(panel.drawn()[0], "#.#");
        assert_eq!(panel.drawn()[7], ".#.");
    }

    #[test]
    fn bytes_go_along_a_page_and_down_or_down_the_pages_and_along() {
        let (mut oled, panel) = fed();
        commands(&mut oled, &ADAFRUIT);
        clear(&mut oled);
        commands(&mut oled, &[0xaf]);
        // A window of three columns and two pages: along, the fourth byte is
        // under the first.
        commands(&mut oled, &[0x20, 0, 0x21, 4, 6, 0x22, 1, 2]);
        talk(&mut oled, 0x40, &[1, 1, 1, 1]).unwrap();
        let lit = |panel: &Panel| -> Vec<(usize, usize)> {
            let all = (0..64).flat_map(|y| (0..128).map(move |x| (x, y)));
            all.filter(|(x, y)| panel.dot(*x, *y)).collect()
        };
        assert_eq!(lit(&panel), [(4, 8), (5, 8), (6, 8), (4, 16)]);
        // After the last of the window comes its first again.
        talk(&mut oled, 0x40, &[0, 0, 3]).unwrap();
        assert_eq!(lit(&panel), [(4, 8), (5, 8), (6, 8), (4, 9), (4, 16)]);

        // Down, the third byte is beside the first.
        clear(&mut oled);
        commands(&mut oled, &[0x20, 1, 0x21, 4, 6, 0x22, 1, 2]);
        talk(&mut oled, 0x40, &[1, 1, 1]).unwrap();
        assert_eq!(lit(&panel), [(4, 8), (5, 8), (4, 16)]);

        // Page by page, as U8g2 writes: a page and a column by their own
        // commands, and the column goes around on the same page.
        clear(&mut oled);
        commands(&mut oled, &[0x20, 2, 0xb3, 0x0e, 0x17]);
        talk(&mut oled, 0x40, &[1, 1, 1]).unwrap();
        assert_eq!(lit(&panel), [(0, 24), (126, 24), (127, 24)]);
    }

    #[test]
    fn nothing_shines_before_the_pump_and_the_glass_are_on() {
        let (mut oled, panel) = fed();
        commands(&mut oled, &[0xa1, 0xc8]);
        clear(&mut oled);
        talk(&mut oled, 0x40, &[0xff]).unwrap();
        // On, with no pump: this module has no other voltage for its dots.
        commands(&mut oled, &[0xaf]);
        assert!(!panel.is_on() && panel.count() == 0);
        commands(&mut oled, &[0x8d, 0x14]);
        assert!(panel.is_on());
        assert_eq!(panel.count(), 8);
        commands(&mut oled, &[0xae]);
        assert!(!panel.is_on() && panel.count() == 0);
        // Off, it kept what was written.
        commands(&mut oled, &[0xaf]);
        assert_eq!(panel.count(), 8);
    }

    #[test]
    fn what_is_in_its_memory_when_power_comes_is_noise() {
        let (mut oled, panel) = fed();
        commands(&mut oled, &ADAFRUIT);
        commands(&mut oled, &[0xaf]);
        // About half of the dots, here and there.
        let count = panel.count();
        assert!((3_500..4_700).contains(&count), "{count}");
        // And the same noise at every power-on.
        let (mut again, other) = fed();
        commands(&mut again, &ADAFRUIT);
        commands(&mut again, &[0xaf]);
        assert_eq!(panel.dots(), other.dots());
    }

    #[test]
    fn the_picture_turns_over_and_inverts_and_lights_whole() {
        let (mut oled, panel) = fed();
        commands(&mut oled, &ADAFRUIT);
        clear(&mut oled);
        commands(&mut oled, &[0xaf, 0x22, 0, 7, 0x21, 0, 127]);
        talk(&mut oled, 0x40, &[0x03]).unwrap();
        assert_eq!(panel.bounds(), Some([0, 0, 0, 1]));
        // The rows from the first to the last: upside down at once.
        commands(&mut oled, &[0xc0]);
        assert_eq!(panel.bounds(), Some([0, 62, 0, 63]));
        commands(&mut oled, &[0xc8]);
        // The columns the other way: only for what is written after it.
        commands(&mut oled, &[0xa0]);
        assert_eq!(panel.bounds(), Some([0, 0, 0, 1]));
        commands(&mut oled, &[0x22, 0, 7, 0x21, 0, 127]);
        talk(&mut oled, 0x40, &[0x03]).unwrap();
        assert_eq!(panel.bounds(), Some([0, 0, 127, 1]));
        commands(&mut oled, &[0xa7]);
        assert_eq!(panel.count(), 8192 - 4);
        commands(&mut oled, &[0xa6, 0xa5]);
        assert_eq!(panel.count(), 8192);
        commands(&mut oled, &[0xa4]);
        // From the third row of the memory on: the picture goes up by two.
        commands(&mut oled, &[0x42]);
        assert_eq!(panel.bounds(), Some([0, 62, 127, 63]));
    }

    #[test]
    fn it_scrolls_by_itself_a_column_at_a_time_until_it_is_told_to_stop() {
        let (mut oled, panel) = fed();
        commands(&mut oled, &ADAFRUIT);
        clear(&mut oled);
        commands(&mut oled, &[0xaf, 0x22, 0, 7, 0x21, 126, 127]);
        // Two dots at the right end of the first page, and one of the third.
        talk(&mut oled, 0x40, &[0x01, 0x01]).unwrap();
        commands(&mut oled, &[0x22, 2, 7, 0x21, 0, 127]);
        talk(&mut oled, 0x40, &[0x01]).unwrap();
        let lit = |panel: &Panel| -> Vec<(usize, usize)> {
            let all = (0..64).flat_map(|y| (0..128).map(move |x| (x, y)));
            all.filter(|(x, y)| panel.dot(*x, *y)).collect()
        };
        assert_eq!(lit(&panel), [(126, 0), (127, 0), (0, 16)]);
        let after = |oled: &mut Oled, steps: usize| {
            for _ in 0..steps {
                let due = oled.next().unwrap();
                oled.wake(due);
            }
        };
        // As Adafruit sends it: to the right, the first two pages, a step
        // every 5 pictures. The bytes go around.
        commands(&mut oled, &[0x26, 0, 0, 0, 1, 0, 0xff, 0x2f]);
        // 370 kHz for 64 rows of 1 + 15 + 50 ticks: 87.6 pictures a second.
        let first = oled.next().unwrap() - Time::ZERO;
        assert!((first.as_secs_f64() - 5.0 / 87.594).abs() < 1e-5);
        after(&mut oled, 1);
        assert_eq!(lit(&panel), [(0, 0), (127, 0), (0, 16)]);
        after(&mut oled, 10);
        assert_eq!(lit(&panel), [(9, 0), (10, 0), (0, 16)]);
        // Stopped, what moved stays where it went.
        commands(&mut oled, &[0x2e]);
        assert_eq!(oled.next(), None);
        assert_eq!(lit(&panel), [(9, 0), (10, 0), (0, 16)]);
        // To the left, and up by a row in each step, all of the glass.
        commands(&mut oled, &[0xa3, 0, 64, 0x2a, 0, 0, 7, 1, 1, 0x2f]);
        let slower = oled.next().unwrap() - Time::ZERO;
        assert!((slower.as_secs_f64() - 2.0 / 87.594).abs() < 1e-5);
        after(&mut oled, 3);
        assert_eq!(lit(&panel), [(0, 13), (6, 61), (7, 61)]);
        commands(&mut oled, &[0x2e]);
        assert_eq!(lit(&panel), [(6, 0), (7, 0), (0, 16)]);
        // With four rows that stay, the others go around below them.
        commands(&mut oled, &[0xa3, 4, 60, 0x29, 0, 0, 7, 7, 2, 0x2f]);
        after(&mut oled, 7);
        assert_eq!(lit(&panel), [(13, 0), (14, 0), (7, 62)]);
    }

    #[test]
    fn it_tells_whether_the_glass_is_off() {
        let (mut oled, _) = fed();
        assert_eq!(oled.give(Time::ZERO), Ok(0x40));
        commands(&mut oled, &[0xaf]);
        assert_eq!(oled.give(Time::ZERO), Ok(0x00));
    }

    #[test]
    fn what_this_glass_cannot_do_stops_the_run() {
        let refused = |control: u8, bytes: &[u8]| {
            let (mut oled, _) = fed();
            let Err(EngineError::Unsupported(why)) = talk(&mut oled, control, bytes) else {
                panic!("{bytes:02x?} was taken");
            };
            why
        };
        assert!(refused(0x00, &[0x2f]).contains("before it was told how"));
        assert!(refused(0x00, &[0xa3, 1, 64]).contains("it has 64"));
        assert!(refused(0x00, &[0xa8, 0x1f]).contains("32 rows"));
        assert!(refused(0x00, &[0xda, 0x02]).contains("0xDA 0x12"));
        assert!(refused(0x00, &[0xd3, 0x08]).contains("8 rows"));
        assert!(refused(0x00, &[0xff]).contains("0xff"));
        // A byte that is no control byte, where one is waited for.
        let (mut oled, _) = fed();
        oled.called(Time::ZERO, false).unwrap();
        assert!(matches!(
            oled.take(Time::ZERO, 0xae),
            Err(EngineError::Unsupported(_))
        ));
    }

    /// The glass worked out a dot at a time, as the data sheet tells it.
    fn dot_by_dot(oled: &Oled) -> [u32; Panel::WORDS] {
        let mut lit = [0_u32; Panel::WORDS];
        for y in 0..Panel::DOWN {
            let mut line = if oled.backwards {
                y
            } else {
                Panel::DOWN - 1 - y
            };
            let (still, goes) = (usize::from(oled.area.0), usize::from(oled.area.1));
            if (still..still + goes).contains(&line) {
                line = still + (line - still + usize::from(oled.risen)) % goes;
            }
            let row = (line + usize::from(oled.first)) % Panel::DOWN;
            for x in 0..Panel::ACROSS {
                let byte = oled.memory[row / 8 * Panel::ACROSS + Panel::ACROSS - 1 - x];
                let dot = oled.all_lit || (byte >> (row % 8) & 1 == 1) != oled.inverse;
                let bit = x + Panel::ACROSS * y;
                lit[bit / 32] |= u32::from(dot) << (bit % 32);
            }
        }
        lit
    }

    #[test]
    fn a_row_at_a_time_shows_what_a_dot_at_a_time_does() {
        let (mut oled, panel) = fed();
        (oled.on, oled.pumps) = (true, true);
        // The memory is noise, so every place in it tells itself from the rest.
        for setting in 0..64_u8 {
            oled.backwards = setting & 1 == 1;
            oled.inverse = setting & 2 == 2;
            oled.all_lit = setting % 16 == 15;
            oled.first = setting % 13 * 5;
            oled.area = [(0, 64), (16, 32), (0, 1), (8, 0)][usize::from(setting >> 2 & 3)];
            oled.risen = setting % oled.area.1.max(1);
            oled.show();
            assert_eq!(panel.dots(), dot_by_dot(&oled), "{setting}: {oled:?}");
        }
    }
}
