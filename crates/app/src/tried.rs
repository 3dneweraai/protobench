//! What a test of the page sees of the window, which is one picture to a
//! browser: the light of a part as time goes by on the bench, the source and
//! what the compiler said of it. The page itself never asks.

use std::cell::RefCell;

use eframe::wasm_bindgen::{self, prelude::*};

use crate::app::App;

/// How many pictures the light of a part is remembered for, before it begins
/// again.
const MOST: usize = 2_000;

#[derive(Default)]
struct Seen {
    /// The part that is looked at, by its name in the project.
    part: String,
    /// The seconds of the bench and the amperes, at each picture.
    light: Vec<(f64, f64)>,
    text: String,
    said: String,
    is_building: bool,
}

thread_local! {
    static SEEN: RefCell<Seen> = RefCell::default();
}

/// What there is to see, as JSON, since the last time it was asked of the same
/// part. The first time it only begins to look.
#[wasm_bindgen]
#[allow(unreachable_pub)] // The test calls it, by way of the macro.
pub fn seen_by_a_test(part: &str) -> String {
    SEEN.with_borrow_mut(|seen| {
        if seen.part != part {
            *seen = Seen {
                part: part.to_owned(),
                ..Seen::default()
            };
        }
        let light = std::mem::take(&mut seen.light);
        serde_json::json!({
            "light": light,
            "text": seen.text,
            "said": seen.said,
            "building": seen.is_building,
        })
        .to_string()
    })
}

impl App {
    /// Looks at the window for a test, if one asked.
    pub(crate) fn show_a_test(&self) {
        SEEN.with_borrow_mut(|seen| {
            if seen.part.is_empty() {
                return;
            }
            let parts = &self.sim.opened.project.parts;
            if let Some(part) = parts.iter().position(|part| part.id == seen.part) {
                if seen.light.len() == MOST {
                    seen.light.clear();
                }
                let now = (self.sim.seconds(), self.sim.current(part));
                seen.light.push(now);
            }
            (seen.text, seen.said, seen.is_building) = self.code.told();
        });
    }
}
