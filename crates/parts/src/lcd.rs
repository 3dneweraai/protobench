//! A display of two lines of sixteen characters, with the I²C adapter that is
//! soldered to its back.
//!
//! Two chips. The adapter is a PCF8574: a byte written to it over I²C comes
//! out on eight pins. Four of them are the upper half of the data bus of the
//! display, one its backlight, and three the lines RS, RW and E of the chip
//! that drives the glass, an HD44780. That one takes what is on the data bus
//! each time E falls, half a byte at a time.
//!
//! The dots of each character are drawn after the usual font of 5 × 7 that
//! these displays have; they were not read out of a chip. The katakana and
//! most symbols above 0x7F are not drawn at all, and writing one stops the
//! run, as does talking to the display while it is still busy.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

use protobench_contracts::{EngineError, Span, State, Time, Unfit, Value, snapshots, state};

use crate::{Device, I2c};

/// What is on the glass, for whoever draws it or reads it.
#[derive(Debug, Clone)]
pub struct Screen(Arc<Shown>);

#[derive(Debug)]
struct Shown {
    /// The dots, a bit each, row after row from the top left.
    dots: [AtomicU32; Screen::WORDS],
    /// The character in each place, a byte each, line after line.
    places: [AtomicU32; 8],
    lit: AtomicBool,
}

impl Default for Screen {
    fn default() -> Self {
        Self::new()
    }
}

impl Screen {
    /// Characters in a line, and lines.
    pub const COLUMNS: usize = 16;
    /// See [`Screen::COLUMNS`].
    pub const LINES: usize = 2;
    /// Dots across and down: each character is 5 by 8, the last row being
    /// where the cursor goes.
    pub const ACROSS: usize = 5 * Self::COLUMNS;
    /// See [`Screen::ACROSS`].
    pub const DOWN: usize = 8 * Self::LINES;
    /// Words of 32 bits that hold the dots.
    pub const WORDS: usize = Self::ACROSS * Self::DOWN / 32;

    /// A glass with nothing on it.
    pub fn new() -> Self {
        Self(Arc::new(Shown {
            dots: [const { AtomicU32::new(0) }; Self::WORDS],
            places: [const { AtomicU32::new(0x2020_2020) }; 8],
            lit: AtomicBool::new(false),
        }))
    }

    /// Every dot: bit `x + 80 × y`, counting from the lowest bit of the first
    /// word, is the one `x` from the left and `y` from the top. Set where
    /// the dot is dark.
    pub fn dots(&self) -> [u32; Self::WORDS] {
        std::array::from_fn(|n| self.0.dots[n].load(Relaxed))
    }

    /// Whether one dot is dark.
    pub fn dot(&self, x: usize, y: usize) -> bool {
        let bit = x + Self::ACROSS * y;
        x < Self::ACROSS
            && y < Self::DOWN
            && self.0.dots[bit / 32].load(Relaxed) >> (bit % 32) & 1 == 1
    }

    /// Whether the light behind the glass is on.
    pub fn is_lit(&self) -> bool {
        self.0.lit.load(Relaxed)
    }

    /// What is written on each line. A character the program drew itself
    /// reads as `�`.
    pub fn lines(&self) -> [String; Self::LINES] {
        std::array::from_fn(|line| {
            (0..Self::COLUMNS)
                .map(|column| {
                    let place = line * Self::COLUMNS + column;
                    let word = self.0.places[place / 4].load(Relaxed);
                    written(word.to_le_bytes()[place % 4])
                })
                .collect()
        })
    }

    fn set(&self, dots: &[u32; Self::WORDS], places: &[u8; 32], lit: bool) {
        for (shown, dots) in self.0.dots.iter().zip(dots) {
            shown.store(*dots, Relaxed);
        }
        for (shown, places) in self.0.places.iter().zip(places.as_chunks().0) {
            shown.store(u32::from_le_bytes(*places), Relaxed);
        }
        self.0.lit.store(lit, Relaxed);
    }
}

/// Kept and put back in place: whoever holds one goes on seeing this.
impl State for Screen {
    fn save(&self, to: &mut Vec<u8>) {
        for word in self.0.dots.iter().chain(&self.0.places) {
            word.load(Relaxed).to_state(to);
        }
        self.is_lit().to_state(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        for word in self.0.dots.iter().chain(&self.0.places) {
            word.store(u32::from_state(from)?, Relaxed);
        }
        self.0.lit.store(bool::from_state(from)?, Relaxed);
        Ok(())
    }
}

/// The character of a code of the display, as text.
fn written(code: u8) -> char {
    match code {
        0x00..=0x0f => '\u{fffd}',
        0x5c => '¥',
        0x7e => '→',
        0x7f => '←',
        0x20..=0x7d => char::from(code),
        0xdf => '°',
        0xff => '█',
        _ => ' ',
    }
}

/// The characters from 0x20 to 0x7F, five columns each from the left, the top
/// dot in the lowest bit. As ASCII, but for the yen where the backslash would
/// be, and two arrows at the end.
#[rustfmt::skip]
const FONT: [[u8; 5]; 96] = [
    [0x00, 0x00, 0x00, 0x00, 0x00], [0x00, 0x00, 0x5f, 0x00, 0x00], [0x00, 0x07, 0x00, 0x07, 0x00],
    [0x14, 0x7f, 0x14, 0x7f, 0x14], [0x24, 0x2a, 0x7f, 0x2a, 0x12], [0x23, 0x13, 0x08, 0x64, 0x62],
    [0x36, 0x49, 0x55, 0x22, 0x50], [0x00, 0x05, 0x03, 0x00, 0x00], [0x00, 0x1c, 0x22, 0x41, 0x00],
    [0x00, 0x41, 0x22, 0x1c, 0x00], [0x08, 0x2a, 0x1c, 0x2a, 0x08], [0x08, 0x08, 0x3e, 0x08, 0x08],
    [0x00, 0x50, 0x30, 0x00, 0x00], [0x08, 0x08, 0x08, 0x08, 0x08], [0x00, 0x60, 0x60, 0x00, 0x00],
    [0x20, 0x10, 0x08, 0x04, 0x02],
    // 0 to 9, and what follows.
    [0x3e, 0x51, 0x49, 0x45, 0x3e], [0x00, 0x42, 0x7f, 0x40, 0x00], [0x42, 0x61, 0x51, 0x49, 0x46],
    [0x21, 0x41, 0x45, 0x4b, 0x31], [0x18, 0x14, 0x12, 0x7f, 0x10], [0x27, 0x45, 0x45, 0x45, 0x39],
    [0x3c, 0x4a, 0x49, 0x49, 0x30], [0x01, 0x71, 0x09, 0x05, 0x03], [0x36, 0x49, 0x49, 0x49, 0x36],
    [0x06, 0x49, 0x49, 0x29, 0x1e], [0x00, 0x36, 0x36, 0x00, 0x00], [0x00, 0x56, 0x36, 0x00, 0x00],
    [0x00, 0x08, 0x14, 0x22, 0x41], [0x14, 0x14, 0x14, 0x14, 0x14], [0x41, 0x22, 0x14, 0x08, 0x00],
    [0x02, 0x01, 0x51, 0x09, 0x06],
    // @, and A to O.
    [0x32, 0x49, 0x79, 0x41, 0x3e], [0x7e, 0x11, 0x11, 0x11, 0x7e], [0x7f, 0x49, 0x49, 0x49, 0x36],
    [0x3e, 0x41, 0x41, 0x41, 0x22], [0x7f, 0x41, 0x41, 0x22, 0x1c], [0x7f, 0x49, 0x49, 0x49, 0x41],
    [0x7f, 0x09, 0x09, 0x01, 0x01], [0x3e, 0x41, 0x41, 0x51, 0x32], [0x7f, 0x08, 0x08, 0x08, 0x7f],
    [0x00, 0x41, 0x7f, 0x41, 0x00], [0x20, 0x40, 0x41, 0x3f, 0x01], [0x7f, 0x08, 0x14, 0x22, 0x41],
    [0x7f, 0x40, 0x40, 0x40, 0x40], [0x7f, 0x02, 0x04, 0x02, 0x7f], [0x7f, 0x04, 0x08, 0x10, 0x7f],
    [0x3e, 0x41, 0x41, 0x41, 0x3e],
    // P to Z, and what follows.
    [0x7f, 0x09, 0x09, 0x09, 0x06], [0x3e, 0x41, 0x51, 0x21, 0x5e], [0x7f, 0x09, 0x19, 0x29, 0x46],
    [0x46, 0x49, 0x49, 0x49, 0x31], [0x01, 0x01, 0x7f, 0x01, 0x01], [0x3f, 0x40, 0x40, 0x40, 0x3f],
    [0x1f, 0x20, 0x40, 0x20, 0x1f], [0x7f, 0x20, 0x18, 0x20, 0x7f], [0x63, 0x14, 0x08, 0x14, 0x63],
    [0x03, 0x04, 0x78, 0x04, 0x03], [0x61, 0x51, 0x49, 0x45, 0x43], [0x00, 0x00, 0x7f, 0x41, 0x41],
    [0x15, 0x16, 0x7c, 0x16, 0x15], [0x41, 0x41, 0x7f, 0x00, 0x00], [0x04, 0x02, 0x01, 0x02, 0x04],
    [0x40, 0x40, 0x40, 0x40, 0x40],
    // `, and a to o.
    [0x00, 0x01, 0x02, 0x04, 0x00], [0x20, 0x54, 0x54, 0x54, 0x78], [0x7f, 0x48, 0x44, 0x44, 0x38],
    [0x38, 0x44, 0x44, 0x44, 0x20], [0x38, 0x44, 0x44, 0x48, 0x7f], [0x38, 0x54, 0x54, 0x54, 0x18],
    [0x08, 0x7e, 0x09, 0x01, 0x02], [0x08, 0x54, 0x54, 0x54, 0x3c], [0x7f, 0x08, 0x04, 0x04, 0x78],
    [0x00, 0x44, 0x7d, 0x40, 0x00], [0x20, 0x40, 0x44, 0x3d, 0x00], [0x00, 0x7f, 0x10, 0x28, 0x44],
    [0x00, 0x41, 0x7f, 0x40, 0x00], [0x7c, 0x04, 0x18, 0x04, 0x78], [0x7c, 0x08, 0x04, 0x04, 0x78],
    [0x38, 0x44, 0x44, 0x44, 0x38],
    // p to z, and what follows.
    [0x7c, 0x14, 0x14, 0x14, 0x08], [0x08, 0x14, 0x14, 0x18, 0x7c], [0x7c, 0x08, 0x04, 0x04, 0x08],
    [0x48, 0x54, 0x54, 0x54, 0x20], [0x04, 0x3f, 0x44, 0x40, 0x20], [0x3c, 0x40, 0x40, 0x20, 0x7c],
    [0x1c, 0x20, 0x40, 0x20, 0x1c], [0x3c, 0x40, 0x30, 0x40, 0x3c], [0x44, 0x28, 0x10, 0x28, 0x44],
    [0x0c, 0x50, 0x50, 0x50, 0x3c], [0x44, 0x64, 0x54, 0x4c, 0x44], [0x00, 0x08, 0x36, 0x41, 0x00],
    [0x00, 0x00, 0x7f, 0x00, 0x00], [0x00, 0x41, 0x36, 0x08, 0x00], [0x08, 0x08, 0x2a, 0x1c, 0x08],
    [0x08, 0x1c, 0x2a, 0x08, 0x08],
];

// The pins of the adapter, as the common ones are wired.
const RS: u8 = 1 << 0;
const RW: u8 = 1 << 1;
const E: u8 = 1 << 2;
const LIGHT: u8 = 1 << 3;

/// What the display takes its time with, and for how long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Busy {
    Starting,
    Clearing,
    Other,
}
state!(
    enum Busy {
        Starting,
        Clearing,
        Other,
    }
);

impl Busy {
    fn lasts(self) -> Span {
        match self {
            Self::Starting => Span::from_ms(10),
            Self::Clearing => Span::from_us(1_520),
            Self::Other => Span::from_us(37),
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Starting => "starting, which takes 10 ms from when power comes",
            Self::Clearing => "clearing or going home, which takes 1.52 ms",
            Self::Other => "the instruction before, which takes 37 µs",
        }
    }
}

/// The display and its adapter. On a bus it is an [`I2c`] of this.
// Each is a setting of the display that is on or off by itself.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug)]
pub struct Lcd {
    screen: Screen,
    /// The eight pins of the adapter, as last written.
    port: u8,
    /// Whether a byte comes in two halves, and the first of them while it
    /// waits for the second.
    halves: bool,
    half: Option<u8>,
    /// The 80 characters it keeps, of which 32 show, and the 8 a program
    /// draws.
    text: [u8; 80],
    drawn: [u8; 64],
    /// Where the next byte goes, and whether that is among the drawn ones.
    at: u8,
    drawing: bool,
    /// Whether that moves left after each byte, and the display with it.
    backwards: bool,
    follows: bool,
    on: bool,
    cursor: bool,
    blinks: bool,
    two_lines: bool,
    /// How far the display is shifted over its text.
    shift: u8,
    /// What it is busy with, and until when.
    busy: (Busy, Time),
    /// When power came: the blinking counts from there. And when the glass
    /// was last drawn.
    since: Option<Time>,
    seen: Time,
}
state!(struct Lcd {
    screen, port, halves, half, text, drawn, at, drawing, backwards,
    follows, on, cursor, blinks, two_lines, shift, busy, since, seen,
});

impl Lcd {
    /// Its address on the bus, with the three jumpers of the adapter open.
    pub const ADDRESS: u8 = 0x27;
    /// How long a blinking cursor is dark, and then not.
    pub const BLINK: Span = Span::from_us(409_600);

    /// A display that shows on `screen`.
    pub fn new(screen: Screen) -> Self {
        Self {
            screen,
            port: 0,
            halves: false,
            half: None,
            text: [b' '; 80],
            drawn: [0; 64],
            at: 0,
            drawing: false,
            backwards: false,
            follows: false,
            on: false,
            cursor: false,
            blinks: false,
            two_lines: false,
            shift: 0,
            busy: (Busy::Other, Time::ZERO),
            since: None,
            seen: Time::ZERO,
        }
    }

    /// The display on a bus: an engine with the pins GND, VCC, SDA and SCL.
    pub fn on_bus(screen: Screen) -> I2c<Self> {
        I2c::new("lcd-i2c", Self::new(screen))
    }

    /// The eight rows of a character, the left dot in bit 4.
    fn rows(&self, code: u8) -> [u8; 8] {
        match code {
            0x00..=0x0f => {
                let first = usize::from(code & 7) * 8;
                std::array::from_fn(|row| self.drawn[first + row] & 0x1f)
            }
            0x20..=0x7f => {
                let columns = FONT[usize::from(code - 0x20)];
                std::array::from_fn(|row| {
                    let dot = |column: usize| (columns[column] >> row & 1) << (4 - column);
                    (0..5).map(dot).sum()
                })
            }
            // A small ring at the top left, and a place all dark.
            0xdf => [0x1c, 0x14, 0x1c, 0, 0, 0, 0, 0],
            0xff => [0x1f; 8],
            _ => [0; 8],
        }
    }

    /// Whether a code is a character this draws. Those from 0x10 to 0x1F and
    /// from 0x80 to 0xA0 are empty in the chip too.
    fn draws(code: u8) -> bool {
        matches!(code, 0x00..=0xa0 | 0xdf | 0xff)
    }

    /// How many characters a line of the text has, and the place of the
    /// text behind a place of the glass.
    fn length(&self) -> u8 {
        if self.two_lines { 40 } else { 80 }
    }

    fn behind(&self, line: u8, column: u8) -> Option<u8> {
        if line > 0 && !self.two_lines {
            return None;
        }
        Some(line * 40 + (column + self.shift) % self.length())
    }

    /// Puts on the glass what it shows at `at`.
    fn show(&mut self, at: Time) {
        self.seen = at;
        let mut dots = [0_u32; Screen::WORDS];
        let mut places = [b' '; 32];
        let since = self.since.unwrap_or(at);
        let is_dark = self.blinks && (at - since).as_ps() / Self::BLINK.as_ps() % 2 == 1;
        for (place, shown) in (0_u8..).zip(&mut places) {
            let (line, column) = (place / 16, place % 16);
            let Some(behind) = self.behind(line, column).filter(|_| self.on) else {
                continue;
            };
            *shown = self.text[usize::from(behind)];
            let mut rows = self.rows(*shown);
            if !self.drawing && behind == self.at {
                if self.cursor {
                    rows[7] = 0x1f;
                }
                if is_dark {
                    rows = [0x1f; 8];
                }
            }
            for (y, row) in (usize::from(line) * 8..).zip(rows) {
                for x in 0..5 {
                    let bit = usize::from(column) * 5 + x + Screen::ACROSS * y;
                    dots[bit / 32] |= u32::from(row >> (4 - x) & 1) << (bit % 32);
                }
            }
        }
        let lit = self.since.is_some() && self.port & LIGHT != 0;
        self.screen.set(&dots, &places, lit);
    }

    /// Moves to the next place, or to the one before: the 80 of the text go
    /// around, and so do the 64 rows a program draws. Written to, the display
    /// may move along.
    fn step(&mut self, is_written: bool) {
        let size = if self.drawing { 64 } else { 80 };
        self.at = (self.at + if self.backwards { size - 1 } else { 1 }) % size;
        if self.follows && is_written && !self.drawing {
            let length = self.length();
            self.shift = (self.shift + if self.backwards { length - 1 } else { 1 }) % length;
        }
    }

    /// A whole byte arrived, with RS up or down.
    fn byte(&mut self, at: Time, byte: u8, is_data: bool) -> Result<(), EngineError> {
        let mut busy = Busy::Other;
        if is_data {
            if self.drawing {
                self.drawn[usize::from(self.at)] = byte;
            } else if Self::draws(byte) {
                self.text[usize::from(self.at)] = byte;
            } else {
                return Err(EngineError::Unsupported(format!(
                    "the character {byte:#04x} of the display: of those above 0x7F only the \
                     degree sign, 0xDF, and the full block, 0xFF, are drawn"
                )));
            }
            self.step(true);
        } else {
            match byte {
                0x80.. => {
                    let at = byte & 0x7f;
                    let line = at >= 0x40 && self.two_lines;
                    let column = (at - if line { 0x40 } else { 0 }) % self.length();
                    (self.at, self.drawing) = (u8::from(line) * 40 + column, false);
                }
                0x40.. => (self.at, self.drawing) = (byte & 0x3f, true),
                0x20.. => {
                    if byte & 0x0c == 0x04 {
                        return Err(EngineError::Unsupported(
                            "the display with characters of 5 × 10 dots".into(),
                        ));
                    }
                    (self.halves, self.two_lines) = (byte & 0x10 == 0, byte & 0x08 != 0);
                    self.half = None;
                }
                0x10.. => {
                    let length = self.length();
                    let left = byte & 0x04 == 0;
                    if byte & 0x08 == 0 {
                        // The cursor alone.
                        let backwards = std::mem::replace(&mut self.backwards, left);
                        self.step(false);
                        self.backwards = backwards;
                    } else {
                        // The text moves left as the window goes right.
                        self.shift = (self.shift + if left { 1 } else { length - 1 }) % length;
                    }
                }
                0x08.. => {
                    self.on = byte & 0x04 != 0;
                    self.cursor = byte & 0x02 != 0;
                    self.blinks = byte & 0x01 != 0;
                }
                0x04.. => (self.backwards, self.follows) = (byte & 0x02 == 0, byte & 0x01 != 0),
                0x02.. => {
                    (self.at, self.drawing, self.shift) = (0, false, 0);
                    busy = Busy::Clearing;
                }
                0x01 => {
                    self.text = [b' '; 80];
                    (self.at, self.drawing, self.shift) = (0, false, 0);
                    self.backwards = false;
                    busy = Busy::Clearing;
                }
                0x00 => {}
            }
        }
        self.busy = (busy, at + busy.lasts());
        Ok(())
    }

    /// The address, in the numbers the chip gives it: the second line starts
    /// at 0x40.
    fn address(&self) -> u8 {
        if self.drawing || !self.two_lines {
            self.at
        } else {
            self.at / 40 * 0x40 + self.at % 40
        }
    }

    /// What the display puts on the data bus when it is read.
    fn answer(&self, at: Time, is_data: bool) -> u8 {
        if !is_data {
            return u8::from(at < self.busy.1) << 7 | self.address();
        }
        if self.drawing {
            self.drawn[usize::from(self.at)]
        } else {
            self.text[usize::from(self.at)]
        }
    }

    /// E fell, with `port` on the pins of the adapter.
    fn pulse(&mut self, at: Time, port: u8) -> Result<(), EngineError> {
        let is_data = port & RS != 0;
        if port & RW != 0 {
            // A read: of a byte in halves, the address moves after the second.
            let second = self.halves && self.half.take().is_some();
            if self.halves && !second {
                self.half = Some(0);
            } else if is_data {
                self.step(false);
                self.busy = (Busy::Other, at + Busy::Other.lasts());
            }
            return Ok(());
        }
        if at < self.busy.1 {
            return Err(EngineError::Unsupported(format!(
                "the display written to while it is busy {}",
                self.busy.0.says()
            )));
        }
        let half = port >> 4;
        let byte = match (self.halves, self.half.take()) {
            // The four lines not connected read as ones.
            (false, _) => half << 4 | 0x0f,
            (true, None) => {
                self.half = Some(half);
                return Ok(());
            }
            (true, Some(first)) => first << 4 | half,
        };
        self.byte(at, byte, is_data)
    }
}

impl Device for Lcd {
    fn answers(&self, address: u8) -> bool {
        address == Self::ADDRESS
    }

    fn take(&mut self, at: Time, byte: u8) -> Result<bool, EngineError> {
        let before = std::mem::replace(&mut self.port, byte);
        if before & E != 0 && byte & E == 0 {
            self.pulse(at, before)?;
        }
        self.show(at);
        Ok(true)
    }

    fn give(&mut self, at: Time) -> Result<u8, EngineError> {
        // A pin reads low if the adapter holds it low, or the display does:
        // and the display only drives the bus while it is read, with E up.
        if self.port & (RW | E) != RW | E {
            return Ok(self.port);
        }
        let answer = self.answer(at, self.port & RS != 0);
        let half = match (self.halves, self.half) {
            (true, Some(_)) => answer & 0x0f,
            _ => answer >> 4,
        };
        Ok(self.port & (half << 4 | 0x0f))
    }

    fn next(&self) -> Option<Time> {
        // The glass changes each time the blinking turns.
        let since = self.since.filter(|_| self.on && self.blinks)?;
        let turns = (self.seen - since).as_ps() / Self::BLINK.as_ps() + 1;
        Some(since + Span::from_ps(turns * Self::BLINK.as_ps()))
    }

    fn wake(&mut self, at: Time) {
        self.show(at);
    }

    fn powered(&mut self, at: Time) {
        // The pins of the adapter start high: the backlight is on.
        self.port = 0xff;
        self.since = Some(at);
        self.busy = (Busy::Starting, at + Busy::Starting.lasts());
        self.show(at);
    }

    fn reset(&mut self) {
        *self = Self::new(self.screen.clone());
        self.show(Time::ZERO);
    }

    snapshots!();
}
