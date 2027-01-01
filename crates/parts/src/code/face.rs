//! What the code of a part shows, out of its memory.

use protobench_contracts::{State, Unfit, Value};
use protobench_library::Face;

use crate::{Asked, Knob, Panel, Pixels, Screen, Tone};

/// What there is of a part to look at or to listen to.
#[derive(Debug, Clone)]
pub(super) enum Shown {
    Characters(Screen),
    Dots(Panel),
    Lights(Pixels),
    Tone(Tone),
    Asked(Asked),
    Knob(Knob),
}

impl Shown {
    pub(super) fn new(face: Face) -> Self {
        match face {
            Face::Characters => Self::Characters(Screen::new()),
            Face::Dots => Self::Dots(Panel::new()),
            Face::Lights => Self::Lights(Pixels::new()),
            Face::Tone => Self::Tone(Tone::new()),
            Face::Asked => Self::Asked(Asked::default()),
            Face::Knob => Self::Knob(Knob::new(0)),
        }
    }

    /// How many bytes tell it. They are those its [`State`] is kept in:
    ///
    /// - `characters`: 40 `u32` of dots, 32 bytes of characters, and a byte
    ///   for the light behind it;
    /// - `dots`: 256 `u32` of dots, and a `u32` of how bright, up to 256;
    /// - `lights`: a `u32` for each of 8, `0xRRGGBB`, and three more: how many
    ///   times they were shown, the pulses that were neither bit, and how long
    ///   the last of those was, in nanoseconds;
    /// - `tone`: three `u64`, how many times it went up, when it last did and
    ///   how long after the time before, in picoseconds, and a `u32`, by how
    ///   many millivolts;
    /// - `asked`: three `u32`, how many times it answered, was asked too
    ///   shortly, and too soon;
    /// - `knob`: two `i64`, where it is in quarters of a click and the click it
    ///   is turned to, and a `u64`, for how long it waited.
    pub(super) fn size(&self) -> usize {
        match self {
            Self::Characters(_) => (Screen::WORDS + 8) * 4 + 1,
            Self::Dots(_) => (Panel::WORDS + 1) * 4,
            Self::Lights(_) => (Pixels::COUNT + 3) * 4,
            Self::Tone(_) => 28,
            Self::Asked(_) => 12,
            Self::Knob(_) => 24,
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
        }
    }

    /// Goes back to what it is before anything is shown.
    pub(super) fn clear(&mut self, face: Face) -> Result<(), Unfit> {
        let mut blank = Vec::new();
        match Self::new(face) {
            Self::Characters(screen) => screen.save(&mut blank),
            Self::Dots(panel) => panel.save(&mut blank),
            Self::Lights(pixels) => pixels.save(&mut blank),
            Self::Tone(tone) => tone.save(&mut blank),
            Self::Asked(asked) => asked.save(&mut blank),
            Self::Knob(knob) => knob.to_state(&mut blank),
        }
        self.show(&blank)
    }
}
