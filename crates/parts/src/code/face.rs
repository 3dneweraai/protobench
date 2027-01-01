//! What the code of a part shows, out of its memory.

use protobench_contracts::{State, Unfit, Value};
use protobench_library::Face;

use crate::{Asked, Hours, Knob, Panel, Picture, Pixels, Screen, Steps, Tone};

/// What there is of a part to look at or to listen to.
#[derive(Debug, Clone)]
pub(super) enum Shown {
    Characters(Screen),
    Dots(Panel),
    /// How many dots across and down. The dots stay in the memory of the
    /// module, and are read there by who looks.
    Picture([usize; 2]),
    Lights(Pixels),
    Tone(Tone),
    Asked(Asked),
    Knob(Knob),
    Steps(Steps),
    Hours(Hours),
}

impl Shown {
    pub(super) fn new(face: Face) -> Self {
        match face {
            Face::Characters => Self::Characters(Screen::new()),
            Face::Dots => Self::Dots(Panel::new()),
            Face::Picture { across, down } => Self::Picture([across, down].map(usize::from)),
            Face::Lights => Self::Lights(Pixels::new()),
            Face::Tone => Self::Tone(Tone::new()),
            Face::Asked => Self::Asked(Asked::default()),
            Face::Knob => Self::Knob(Knob::new(0)),
            Face::Steps => Self::Steps(Steps::default()),
            Face::Hours => Self::Hours(Hours::new()),
        }
    }

    /// How many bytes tell it. They are those its [`State`] is kept in:
    ///
    /// - `characters`: 40 `u32` of dots, 32 bytes of characters, and a byte
    ///   for the light behind it;
    /// - `dots`: 256 `u32` of dots, and a `u32` of how bright, up to 256;
    /// - `picture`: a `u32`, how bright the light behind it is, up to 256;
    ///   another, how it is shown, 1 for its dots and not all the light, 2 for
    ///   the opposite of each, 4 for red and blue swapped, 8 for all or nothing
    ///   of each of the three; and a `u16` for each dot, row after row, five
    ///   bits of red, six of green and five of blue;
    /// - `lights`: a `u32` for each of 8, `0xRRGGBB`, and three more: how many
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
            Self::Characters(_) => (Screen::WORDS + 8) * 4 + 1,
            Self::Dots(_) => (Panel::WORDS + 1) * 4,
            Self::Picture([across, down]) => Picture::size(*across, *down),
            Self::Lights(_) => (Pixels::COUNT + 3) * 4,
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
            Self::Picture(_) => Ok(()),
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
    pub(super) fn clear(&mut self, face: Face) -> Result<(), Unfit> {
        let mut blank = Vec::new();
        match Self::new(face) {
            Self::Characters(screen) => screen.save(&mut blank),
            Self::Dots(panel) => panel.save(&mut blank),
            Self::Picture(_) => {}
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
