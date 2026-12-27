//! Behaviour of the parts on the bench.

mod button;
mod dial;
mod load;
mod modules;

pub use button::Button;
pub use dial::Dial;
pub use load::Load;
pub use modules::{Motion, Ranger, ServoEar};
