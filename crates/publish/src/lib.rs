//! Keeping a project in a public repository on GitHub, and opening one from
//! there.
//!
//! Every Protobench project is open, and this is how it gets to be seen: it
//! lives in a repository of whoever made it, with the parts and wires in
//! `project.json`, the program next to it, and what the program was made from
//! when that is known. The repository carries the topic `protobench`, so
//! GitHub's own search lists what was published, and anyone opens one by its
//! address, `owner/name`.
//!
//! Every save of a project is a version of it that can be looked at and gone
//! back to, and be given a name: [`versions`], [`Fetch::at`], [`Restore`] and
//! [`Naming`] do that with what is on GitHub, and [`Saves`] with what is only on
//! this computer.
//!
//! Nothing here opens a connection by itself. [`Publish`] and [`Fetch`] hand
//! out a [`Request`] and are given its [`Response`], so the same code runs
//! on a thread, in a browser and in a test. On a desktop, [`native::send`]
//! sends one.

mod account;
mod address;
pub mod base64;
pub mod device;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod files;
mod gallery;
mod github;
mod hex;
mod history;
mod http;
mod libraries;
mod names;
#[cfg(not(target_arch = "wasm32"))]
pub mod native;
mod newest;
mod problem;
mod saves;
mod scenarios;
mod shop;

pub use account::Account;
pub use address::{PAGE, Repository, slug};
pub use files::{File, LARGEST_PICTURE, PREVIEW, PROJECT, SCHEMATIC, TOPIC, Work};
pub use gallery::{GALLERY, InGallery};
pub use github::{
    Fetch, Fetched, Found, Listing, PER_PAGE, Publish, Published, Release, Rename, Search, Sheet,
    explore, preview, read_found, read_preview, read_sheet, read_who, sheet, who,
};
pub use hex::write_hex;
pub use history::{History, Leaf, Restore, VERSIONS, Version, read_versions, versions};
pub use http::{Body, Method, Request, Response, Step, VERSION, answers_again};
pub use libraries::{Bring, Brought};
pub use names::{LONGEST_NAME, Named, Naming, names, read_names, tidy};
pub use newest::{RELEASES, is_after, newest, read_newest};
pub use problem::Problem;
pub use saves::{Drawer, Limits, Memory, Put, Saved, Saves};
pub use scenarios::Scenarios;
pub use shop::{SHOP, board_shop, shop};
