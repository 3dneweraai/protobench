//! The glass of a display of dots that shine by themselves.

use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering::Relaxed},
};

use protobench_contracts::{State, Unfit, Value};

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
