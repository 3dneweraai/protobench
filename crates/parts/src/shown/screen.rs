//! The glass of a display of characters.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

use protobench_contracts::{State, Unfit, Value};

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
