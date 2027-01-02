//! What the code of a part shows, out of its memory.

use protobench_contracts::{State, Unfit, Value};
use protobench_library::Face;

use crate::{Asked, Hours, Knob, Panel, Pixels, Screen, Steps, Tone};

/// What there is of a part to look at or to listen to.
#[derive(Debug, Clone)]
pub(super) enum Shown {
    Characters(Screen),
    Dots(Panel),
    Lights(Pixels),
    Tone(Tone),
    Asked(Asked),
    Knob(Knob),
    Steps(Steps),
    Hours(Hours),
}

impl Shown {
    /// `size` is of a glass alone, and `lights` is how many there are where it
    /// is lights that it shows.
    pub(super) fn new(face: Face, size: Option<[usize; 2]>, lights: usize) -> Self {
        let size = size.or(face.usual()).unwrap_or_default();
        match face {
            Face::Characters => Self::Characters(Screen::new(size)),
            Face::Dots => Self::Dots(Panel::new(size)),
            Face::Lights => Self::Lights(Pixels::new(lights)),
            Face::Tone => Self::Tone(Tone::new()),
            Face::Asked => Self::Asked(Asked::default()),
            Face::Knob => Self::Knob(Knob::new(0)),
            Face::Steps => Self::Steps(Steps::default()),
            Face::Hours => Self::Hours(Hours::new()),
        }
    }

    /// How many bytes tell it. They are those its [`State`] is kept in:
    ///
    /// - `characters`: the dots, 40 to a character, in as many `u32` as they
    ///   take; a byte for each character, in fours; and one for the light behind
    ///   it. Of two lines of 16 that is 40 `u32` and 32 bytes;
    /// - `dots`: 256 `u32` of dots, and a `u32` of how bright, up to 256;
    /// - `lights`: a `u32` for each, `0xRRGGBB`, and three more: how many
    ///   times they were shown, the pulses that were neither bit, and how long
    ///   the last of those was, in nanoseconds;
    /// - `tone`: three `u64`, how many times it went up, when it last did and
    ///   how long after the time before, in picoseconds, and a `u32`, by how
    ///   many millivolts;
    /// - `asked`: three `u32`, how many times it answered, was asked too
    ///   shortly, and too soon;
    /// - `knob`: two `i64`, where it is in quarters of a click and the click it
    ///   is turned to, and a `u64`, for how long it waited;
    /// - `steps`: an `f64`, how many steps it did not take, and a `u32`, whether
    ///   coils that undo each other are on together;
    /// - `hours`: an `f64`, the seconds since 2000 it shows, below 0 while it
    ///   stands still, and then the three of `asked`.
    pub(super) fn size(&self) -> usize {
        match self {
            Self::Characters(screen) => {
                let [dots, places] = Screen::words(screen.size());
                (dots + places) * 4 + 1
            }
            Self::Dots(_) => (Panel::WORDS + 1) * 4,
            Self::Lights(pixels) => (pixels.count() + 3) * 4,
            Self::Tone(_) => 28,
            Self::Asked(_) | Self::Steps(_) => 12,
            Self::Knob(_) => 24,
            Self::Hours(_) => 20,
        }
    }

    /// Shows what these bytes tell.
    pub(super) fn show(&mut self, mut from: &[u8]) -> Result<(), Unfit> {
        let from = &mut from;
        match self {
            Self::Characters(screen) => screen.restore(from),
            Self::Dots(panel) => panel.restore(from),
            Self::Lights(pixels) => pixels.restore(from),
            Self::Tone(tone) => tone.restore(from),
            Self::Asked(asked) => asked.restore(from),
            Self::Knob(knob) => {
                *knob = Knob::from_state(from)?;
                Ok(())
            }
            Self::Steps(steps) => {
                *steps = Steps::from_state(from)?;
                Ok(())
            }
            Self::Hours(hours) => hours.restore(from),
        }
    }

    /// Goes back to what it is before anything is shown.
    pub(super) fn clear(
        &mut self,
        face: Face,
        size: Option<[usize; 2]>,
        lights: usize,
    ) -> Result<(), Unfit> {
        let mut blank = Vec::new();
        match Self::new(face, size, lights) {
            Self::Characters(screen) => screen.save(&mut blank),
            Self::Dots(panel) => panel.save(&mut blank),
            Self::Lights(pixels) => pixels.save(&mut blank),
            Self::Tone(tone) => tone.save(&mut blank),
            Self::Asked(asked) => asked.save(&mut blank),
            Self::Knob(knob) => knob.to_state(&mut blank),
            Self::Steps(steps) => steps.to_state(&mut blank),
            Self::Hours(hours) => hours.save(&mut blank),
        }
        self.show(&blank)
    }
}
