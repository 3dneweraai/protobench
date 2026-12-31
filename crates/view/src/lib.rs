//! The bench in 3D.
//!
//! It only looks: it takes a project and how brightly each LED shines, and
//! draws. What happens on the bench is the core's business.
//!
//! Lengths are in millimeters, with x to the right, y up and z toward the
//! person.

mod board;
mod camera;
mod chip;
mod decal;
mod desk;
mod encoder;
mod glass;
mod harm;
mod keypad;
mod lcd;
mod mesh;
mod oled;
mod parts;
mod place;
mod render;
mod route;
mod scene;
mod snap;
mod standing;
mod strip;
mod together;

pub use camera::{Camera, Ray};
pub use desk::{Foot, have_room, slide, stand_near, turned_at};
pub use harm::Suffering;
pub use lcd::Dots;
pub use oled::Glow;
pub use place::{fit, fit_across, is_over_breadboard, legs, pins, terminal as place};
pub use render::{Frame, Look, Renderer, Snapshot};
#[cfg(not(target_arch = "wasm32"))]
pub use render::{Gpu, gpu, headless, headless_suffering};
pub use scene::{BAND_COLORS, Body, Ghost, Lamp, Scene, Thing, shown_color};
pub use snap::{Blocked, End, Landing, Snap};
pub use standing::standing;
pub use together::{Shift, shift_along, shift_to, shifts};
