//! What Protobench tells its makers when it goes wrong, and what it never
//! tells.
//!
//! A [`Recorder`] is told what the app runs on and what the person does, by
//! names that are written in the code and so can hold nothing of theirs. When
//! something breaks it makes a [`Report`], with whatever is private taken out
//! of it by then: there is no other way to make one. A report leaves only as
//! an [`Agreed`], which whoever asks the person makes of it, by a [`Post`],
//! which needs an address to send to and sends nothing without one.
//!
//! Reports go to Sentry, by its envelope endpoint. Nothing here opens a
//! connection: a [`Line`] does, and a test has one that keeps what it is
//! given. `docs/privacy.md` tells people the same as this.

mod envelope;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod post;
mod report;
mod scrub;
mod trail;

pub use envelope::{Address, Agreed, Attachment};
pub use post::{Line, Outcome, Parcel, Post};
pub use report::{Broke, Did, Facts, Fault, Frame, Place, Report, SAW, What};
pub use trail::Recorder;
