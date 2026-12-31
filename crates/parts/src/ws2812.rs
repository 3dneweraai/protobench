//! A strip of WS2812 lights, the ones sold as `NeoPixel`: each has a chip
//! of its own, which takes 24 bits off one wire and passes the rest along.
//!
//! A bit is the wire high and then low, 1.25 µs in all: high for 0.4 µs is a
//! 0, high for 0.8 µs is a 1. The wire low for 50 µs shows what was sent, and
//! what comes next is for the first light again.

use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use protobench_contracts::{
    Descriptor, Engine, EngineError, Input, Output, PinId, Span, State, Stop, Time, Unfit, Value,
    snapshots, state,
};

use crate::modules::{describe, hear};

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

    fn show(&self, colors: &[[u8; 3]; Self::COUNT]) {
        for (kept, [red, green, blue]) in self.0.colors.iter().zip(colors) {
            kept.store(
                u32::from_be_bytes([0, *red, *green, *blue]),
                Ordering::Relaxed,
            );
        }
        self.0.shows.fetch_add(1, Ordering::Relaxed);
    }

    fn stray_of(&self, high: Span) {
        let nanoseconds = u32::try_from(high.as_ps() / 1_000).unwrap_or(u32::MAX);
        self.0.stray.store(nanoseconds, Ordering::Relaxed);
        self.0.strays.fetch_add(1, Ordering::Relaxed);
    }

    fn forget(&self) {
        for kept in self.0.all() {
            kept.store(0, Ordering::Relaxed);
        }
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

/// The strip: eight WS2812B in a row, fed together, the wire going into the
/// first.
#[derive(Debug)]
pub struct Strip {
    descriptor: Descriptor,
    pixels: Pixels,
    volts: [f64; 3],
    /// Whether the wire counts as high, and since when it is as it is.
    high: bool,
    since: Time,
    /// The bits of the light being sent, and how many there are of them.
    word: u32,
    bits: usize,
    /// The lights that have their 24 bits since it last showed, and what
    /// each will show: the ones past them keep what they had.
    sent: usize,
    next: [[u8; 3]; Pixels::COUNT],
    now: Time,
}
state!(struct Strip {
    pixels, volts, high, since, word, bits, sent, next, now,
} leaves { descriptor });

impl Strip {
    /// Supply, 3.5 to 5.3 V.
    pub const VCC: PinId = PinId(0);
    /// The wire the bits come on.
    pub const DIN: PinId = PinId(1);
    /// Ground.
    pub const GND: PinId = PinId(2);

    /// How long the wire is high for a 0, and for a 1.
    pub const ZERO: Span = Span::from_ns(400);
    /// See [`Strip::ZERO`].
    pub const ONE: Span = Span::from_ns(800);
    /// How far from those a pulse may be, by the datasheet.
    pub const SLACK: Span = Span::from_ns(150);
    /// The wire low for this long shows what was sent.
    pub const SHOWS: Span = Span::from_us(50);
    /// The least it works with, in volts.
    pub const LEAST: f64 = 3.5;

    /// A strip that tells `pixels` what it shows.
    pub fn new(pixels: Pixels) -> Self {
        Self {
            descriptor: describe("ws2812b x 8", &["VCC", "DIN", "GND"]),
            pixels,
            volts: [0.0; 3],
            high: false,
            since: Time::ZERO,
            word: 0,
            bits: 0,
            sent: 0,
            next: [[0; 3]; Pixels::COUNT],
            now: Time::ZERO,
        }
    }

    fn supply(&self) -> f64 {
        self.volts[0] - self.volts[2]
    }

    /// When it shows what it was sent, if the wire stays as it is.
    fn shows_at(&self) -> Option<Time> {
        (!self.high && self.sent + self.bits > 0).then(|| self.since + Self::SHOWS)
    }

    /// The wire has rested: the lights that got their 24 bits show them, and
    /// bits that were short of a light are forgotten.
    fn show(&mut self) {
        if self.sent > 0 {
            self.pixels.show(&self.next);
        }
        (self.word, self.bits, self.sent) = (0, 0, 0);
    }

    /// The wire came down after being high this long: a bit.
    fn take(&mut self, high: Span) {
        let within = |bit: Span| {
            let ps = high.as_ps();
            ps + Self::SLACK.as_ps() >= bit.as_ps() && ps <= bit.as_ps() + Self::SLACK.as_ps()
        };
        if !within(Self::ZERO) && !within(Self::ONE) {
            self.pixels.stray_of(high);
        }
        // The chip itself only tells a short pulse from a long one.
        let is_one = high.as_ps() * 2 > Self::ZERO.as_ps() + Self::ONE.as_ps();
        self.word = self.word << 1 | u32::from(is_one);
        self.bits += 1;
        if self.bits < 24 {
            return;
        }
        // Green comes first, then red, then blue. The ninth color on goes
        // out of the other end, to a strip that is not there.
        let [_, green, red, blue] = self.word.to_be_bytes();
        if let Some(light) = self.next.get_mut(self.sent) {
            *light = [red, green, blue];
        }
        (self.word, self.bits) = (0, 0);
        self.sent = self.sent.saturating_add(1);
    }
}

impl Engine for Strip {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        self.shows_at()
    }

    fn advance(&mut self, deadline: Time, _: &mut Vec<Output>) -> Result<Stop, EngineError> {
        if self.shows_at().is_some_and(|at| at <= deadline) {
            self.show();
        }
        self.now = deadline;
        Ok(Stop::Deadline)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        if self.shows_at().is_some_and(|shows| shows <= at) {
            self.show();
        }
        self.now = at;
        hear(&mut self.volts, input)?;
        let supply = self.supply();
        if supply < Self::LEAST {
            // With nothing to feed them the lights go out and forget.
            self.pixels.forget();
            self.next = [[0; 3]; Pixels::COUNT];
            (self.word, self.bits, self.sent) = (0, 0, 0);
            (self.high, self.since) = (false, at);
            return Ok(());
        }
        // High from 0.7 of the supply, low up to 0.3 of it: in between it
        // stays as it was.
        let wire = self.volts[1] - self.volts[2];
        let high = if self.high {
            wire > 0.3 * supply
        } else {
            wire >= 0.7 * supply
        };
        if high == self.high {
            return Ok(());
        }
        if !high {
            self.take(at - self.since);
        }
        (self.high, self.since) = (high, at);
        Ok(())
    }

    fn reset(&mut self) {
        let pixels = self.pixels.clone();
        pixels.forget();
        *self = Self::new(pixels);
    }

    snapshots!();
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Volt;

    use super::*;

    /// A strip that is fed, and the time on its wire.
    struct Desk {
        strip: Strip,
        pixels: Pixels,
        at: Time,
    }

    impl Desk {
        fn new() -> Self {
            let pixels = Pixels::new();
            let mut desk = Self {
                strip: Strip::new(pixels.clone()),
                pixels,
                at: Time::ZERO,
            };
            desk.pin(Strip::GND, 0.0);
            desk.pin(Strip::VCC, 5.0);
            desk.pin(Strip::DIN, 0.0);
            desk
        }

        fn pin(&mut self, pin: PinId, volts: f64) {
            let voltage = Some(Volt(volts));
            self.strip
                .apply(self.at, Input::Pin { pin, voltage })
                .unwrap();
        }

        /// The wire high for `high` nanoseconds and low for `low`.
        fn pulse(&mut self, high: u64, low: u64) {
            self.pin(Strip::DIN, 5.0);
            self.at = self.at + Span::from_ns(high);
            self.pin(Strip::DIN, 0.0);
            self.at = self.at + Span::from_ns(low);
        }

        /// Bytes as the datasheet has them, the first bit first.
        fn send(&mut self, bytes: &[u8]) {
            for byte in bytes {
                for bit in (0..8).rev() {
                    if byte >> bit & 1 == 1 {
                        self.pulse(800, 450);
                    } else {
                        self.pulse(400, 850);
                    }
                }
            }
        }

        /// Time goes by with the wire as it is.
        fn rest(&mut self, us: u64) {
            self.at = self.at + Span::from_us(us);
            let mut out = Vec::new();
            let stop = self.strip.advance(self.at, &mut out).unwrap();
            assert_eq!((stop, out.len()), (Stop::Deadline, 0));
        }
    }

    #[test]
    fn a_bit_is_how_long_the_wire_is_high_and_green_comes_first() {
        let mut desk = Desk::new();
        desk.send(&[0x12, 0xa5, 0xff]);
        desk.rest(60);
        let mut colors = [[0; 3]; 8];
        colors[0] = [0xa5, 0x12, 0xff];
        assert_eq!(desk.pixels.colors(), colors);
        assert_eq!((desk.pixels.shows(), desk.pixels.strays()), (1, 0));
    }

    #[test]
    fn nothing_shows_until_the_wire_rests_for_fifty_microseconds() {
        let mut desk = Desk::new();
        desk.send(&[1, 2, 3, 4, 5, 6]);
        desk.rest(48);
        assert_eq!(desk.pixels.colors(), [[0; 3]; 8]);
        assert_eq!(
            desk.strip.next_event(),
            Some(desk.at + Span::from_ns(1_150))
        );
        desk.rest(2);
        assert_eq!(desk.pixels.colors()[..2], [[2, 1, 3], [5, 4, 6]]);
        // And then it has nothing left to do.
        assert_eq!(desk.strip.next_event(), None);
        // A wire that goes up again in time shows nothing either.
        desk.send(&[9, 9, 9]);
        desk.rest(40);
        desk.send(&[7, 7, 7]);
        desk.rest(40);
        assert_eq!(
            (desk.pixels.colors()[0], desk.pixels.shows()),
            ([2, 1, 3], 1)
        );
        desk.rest(10);
        assert_eq!(desk.pixels.colors()[..2], [[9, 9, 9], [7, 7, 7]]);
    }

    #[test]
    fn the_ninth_color_goes_out_of_the_other_end() {
        let mut desk = Desk::new();
        let sent: Vec<u8> = (1..=27).collect();
        desk.send(&sent);
        desk.rest(60);
        let colors = desk.pixels.colors();
        assert_eq!((colors[0], colors[7]), ([2, 1, 3], [23, 22, 24]));
    }

    #[test]
    fn what_comes_after_it_showed_is_for_the_first_light_and_the_rest_keep_theirs() {
        let mut desk = Desk::new();
        // A third of a color and a rest: nothing to show, and none of it kept.
        desk.send(&[0xff]);
        desk.rest(60);
        assert_eq!((desk.pixels.shows(), desk.strip.next_event()), (0, None));
        desk.send(&[10, 20, 30, 40, 50, 60]);
        desk.rest(60);
        assert_eq!(desk.pixels.colors()[0], [20, 10, 30]);
        desk.send(&[1, 2, 3]);
        // A light with fewer than its 24 bits keeps what it had.
        desk.send(&[0xff, 0xff]);
        desk.rest(60);
        assert_eq!(desk.pixels.colors()[..3], [[2, 1, 3], [50, 40, 60], [0; 3]]);
        assert_eq!(desk.pixels.shows(), 2);
        // And those 16 bits are not the start of what comes next.
        desk.send(&[4, 5, 6]);
        desk.rest(60);
        assert_eq!(desk.pixels.colors()[0], [5, 4, 6]);
    }

    #[test]
    fn a_pulse_within_150_nanoseconds_of_the_datasheet_counts_and_past_that_is_a_stray() {
        // The first light is green by its top bit alone.
        let green = |highs: [u64; 2]| {
            let mut desk = Desk::new();
            desk.pulse(highs[0], 1_250 - highs[0]);
            for _ in 1..24 {
                desk.pulse(highs[1], 1_250 - highs[1]);
            }
            desk.rest(60);
            let [red, green, blue] = desk.pixels.colors()[0];
            assert_eq!((red, blue & 0xfe), (0, 0), "{highs:?}");
            (green >> 7, desk.pixels.strays(), desk.pixels.stray())
        };
        assert_eq!(green([650, 250]), (1, 0, None));
        assert_eq!(green([950, 550]), (1, 0, None));
        assert_eq!(green([250, 400]), (0, 0, None));
        assert_eq!(green([550, 400]), (0, 0, None));
        // Past them the chip still takes a short pulse for a 0 and a long
        // one for a 1, and it is told.
        assert_eq!(green([625, 400]), (1, 1, Some(Span::from_ns(625))));
        assert_eq!(green([575, 400]), (0, 1, Some(Span::from_ns(575))));
        assert_eq!(green([187, 400]), (0, 1, Some(Span::from_ns(187))));
        // What a program that takes 4 µs to turn a pin does: all ones.
        let mut desk = Desk::new();
        for _ in 0..24 {
            desk.pulse(4_000, 4_000);
        }
        desk.rest(60);
        assert_eq!(desk.pixels.colors()[0], [255; 3]);
        assert_eq!(desk.pixels.strays(), 24);
        assert_eq!(desk.pixels.stray(), Some(Span::from_us(4)));
    }

    #[test]
    fn a_wire_that_does_not_reach_seven_tenths_of_the_supply_is_not_high() {
        let mut desk = Desk::new();
        // A pin of 3.3 V, with the strip fed from 5 V.
        for _ in 0..24 {
            desk.pin(Strip::DIN, 3.3);
            desk.at = desk.at + Span::from_ns(800);
            desk.pin(Strip::DIN, 0.0);
            desk.at = desk.at + Span::from_ns(450);
        }
        desk.rest(60);
        assert_eq!((desk.pixels.colors()[0], desk.pixels.shows()), ([0; 3], 0));
        // Once high, it is high until it is under three tenths.
        desk.pin(Strip::DIN, 3.5);
        desk.at = desk.at + Span::from_ns(400);
        desk.pin(Strip::DIN, 2.0);
        desk.at = desk.at + Span::from_ns(400);
        desk.pin(Strip::DIN, 1.5);
        desk.at = desk.at + Span::from_ns(450);
        for _ in 1..24 {
            desk.pulse(400, 850);
        }
        desk.rest(60);
        assert_eq!(desk.pixels.colors()[0], [0, 0x80, 0]);
    }

    #[test]
    fn it_goes_dark_and_forgets_when_its_supply_goes() {
        let mut desk = Desk::new();
        desk.send(&[255; 24]);
        desk.rest(60);
        assert_eq!(desk.pixels.colors(), [[255; 3]; 8]);
        desk.send(&[1, 1, 1]);
        desk.pin(Strip::VCC, 3.0);
        assert_eq!(desk.pixels.colors(), [[0; 3]; 8]);
        assert_eq!(desk.strip.next_event(), None);
        desk.pin(Strip::VCC, 5.0);
        desk.rest(100);
        assert_eq!(
            (desk.pixels.colors(), desk.pixels.shows()),
            ([[0; 3]; 8], 0)
        );
        desk.send(&[0, 9, 0]);
        desk.rest(60);
        assert_eq!(desk.pixels.colors()[0], [9, 0, 0]);
    }

    #[test]
    fn it_takes_a_milliampere_a_light_asleep_and_sixty_more_for_each_that_is_white() {
        let mut desk = Desk::new();
        assert!((desk.pixels.amperes() - 0.008).abs() < 1e-9);
        desk.send(&[255, 255, 255, 0, 255, 0]);
        desk.rest(60);
        assert!((desk.pixels.amperes() - 0.088).abs() < 1e-9);
        desk.strip.reset();
        assert!((desk.pixels.amperes() - 0.008).abs() < 1e-9);
        assert_eq!(desk.pixels.shows(), 0);
    }
}
