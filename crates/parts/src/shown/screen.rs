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
    /// Characters in a line, and lines.
    size: [usize; 2],
    /// The dots, a bit each, row after row from the top left.
    dots: Vec<AtomicU32>,
    /// The character in each place, a byte each, line after line.
    places: Vec<AtomicU32>,
    lit: AtomicBool,
}

impl Default for Screen {
    fn default() -> Self {
        Self::new([16, 2])
    }
}

impl Screen {
    /// A glass with nothing on it, of so many characters in a line and so many
    /// lines.
    pub fn new(size: [usize; 2]) -> Self {
        let [dots, places] = Self::words(size);
        let words = |count, word| (0..count).map(|_| AtomicU32::new(word)).collect();
        Self(Arc::new(Shown {
            size,
            dots: words(dots, 0),
            places: words(places, 0x2020_2020),
            lit: AtomicBool::new(false),
        }))
    }

    /// Words of 32 bits that hold the dots of one of this size, and those that
    /// hold its characters. Each character is 5 dots by 8, the last row being
    /// where the cursor goes.
    pub(crate) fn words([columns, lines]: [usize; 2]) -> [usize; 2] {
        let places = columns * lines;
        [(places * 40).div_ceil(32), places.div_ceil(4)]
    }

    /// Characters in a line, and lines.
    pub fn size(&self) -> [usize; 2] {
        self.0.size
    }

    /// Every dot: bit `x + y × 5 × characters in a line`, counting from the
    /// lowest bit of the first word, is the one `x` from the left and `y` from
    /// the top. Set where the dot is dark.
    pub fn dots(&self) -> Vec<u32> {
        self.0.dots.iter().map(|word| word.load(Relaxed)).collect()
    }

    /// Whether one dot is dark.
    pub fn dot(&self, x: usize, y: usize) -> bool {
        let [across, down] = [5 * self.0.size[0], 8 * self.0.size[1]];
        let bit = x + across * y;
        x < across && y < down && self.0.dots[bit / 32].load(Relaxed) >> (bit % 32) & 1 == 1
    }

    /// Whether the light behind the glass is on.
    pub fn is_lit(&self) -> bool {
        self.0.lit.load(Relaxed)
    }

    /// What is written on each line. A character the program drew itself
    /// reads as `�`.
    pub fn lines(&self) -> Vec<String> {
        let [columns, lines] = self.0.size;
        let line = |line: usize| {
            let places = (0..columns).map(|column| line * columns + column);
            let written = places.map(|place| {
                let word = self.0.places[place / 4].load(Relaxed);
                written(word.to_le_bytes()[place % 4])
            });
            written.collect()
        };
        (0..lines).map(line).collect()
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
