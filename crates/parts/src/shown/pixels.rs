//! The lights of a strip, each of its own color.

use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use protobench_contracts::{Span, State, Unfit, Value};

/// What the lights of a strip show, for whoever draws them or reads them.
#[derive(Debug, Clone, Default)]
pub struct Pixels(Arc<Lit>);

#[derive(Debug, Default)]
struct Lit {
    /// The color of each, as `0xRRGGBB`.
    colors: [AtomicU32; Pixels::COUNT],
    /// How many times it was told to show.
    shows: AtomicU32,
    /// The pulses that were neither a 0 nor a 1 by the datasheet, and how
    /// long the last of them was, in nanoseconds.
    strays: AtomicU32,
    stray: AtomicU32,
}

impl Lit {
    fn all(&self) -> impl Iterator<Item = &AtomicU32> {
        let counts = [&self.shows, &self.strays, &self.stray];
        self.colors.iter().chain(counts)
    }
}

impl Pixels {
    /// Lights on the strip.
    pub const COUNT: usize = 8;
    /// What each light takes with nothing lit, in amperes: its chip.
    pub const ASLEEP: f64 = 1e-3;
    /// What each color of a light takes at its brightest, in amperes.
    pub const EACH: f64 = 20e-3;

    /// A strip that is dark.
    pub fn new() -> Self {
        Self::default()
    }

    /// The red, the green and the blue of each light, from the one the wire
    /// comes to.
    pub fn colors(&self) -> [[u8; 3]; Self::COUNT] {
        std::array::from_fn(|light| {
            let [_, red, green, blue] = self.0.colors[light].load(Ordering::Relaxed).to_be_bytes();
            [red, green, blue]
        })
    }

    /// How many times it was told to show what it was sent.
    pub fn shows(&self) -> u32 {
        self.0.shows.load(Ordering::Relaxed)
    }

    /// How many pulses were neither a 0 nor a 1 by the datasheet.
    pub fn strays(&self) -> u32 {
        self.0.strays.load(Ordering::Relaxed)
    }

    /// How long the wire was high in the last of those.
    pub fn stray(&self) -> Option<Span> {
        let nanoseconds = self.0.stray.load(Ordering::Relaxed);
        (self.strays() > 0).then(|| Span::from_ns(u64::from(nanoseconds)))
    }

    /// What the strip takes from its supply as it is lit, in amperes.
    pub fn amperes(&self) -> f64 {
        let lit: u32 = self
            .colors()
            .as_flattened()
            .iter()
            .map(|c| u32::from(*c))
            .sum();
        #[allow(clippy::cast_precision_loss)]
        let chips = Self::COUNT as f64 * Self::ASLEEP;
        chips + f64::from(lit) / 255.0 * Self::EACH
    }
}

/// Kept and put back in place: whoever holds one goes on seeing this.
impl State for Pixels {
    fn save(&self, to: &mut Vec<u8>) {
        for kept in self.0.all() {
            kept.load(Ordering::Relaxed).to_state(to);
        }
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        for kept in self.0.all() {
            kept.store(u32::from_state(from)?, Ordering::Relaxed);
        }
        Ok(())
    }
}
