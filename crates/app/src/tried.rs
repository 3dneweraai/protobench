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
    /// The seconds of the bench and how much it shines, of one, at each
    /// picture.
    light: Vec<(f64, f32)>,
    text: String,
    said: String,
    /// How many builds came to an end.
    built: u32,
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
            "built": seen.built,
        })
        .to_string()
    })
}

/// A build came to an end. It can begin and end between two pictures.
pub(crate) fn a_build_ended() {
    SEEN.with_borrow_mut(|seen| seen.built += 1);
}

impl App {
    /// Looks at the window for a test, if one asked.
    pub(crate) fn show_a_test(&self) {
        SEEN.with_borrow_mut(|seen| {
            if seen.part.is_empty() {
                return;
            }
            let parts = &self.sim.opened.project.parts;
            let part = parts.iter().position(|part| part.id == seen.part);
            let lamp = part.and_then(|part| self.sim.scene.lamp_of.get(part)?.first().copied());
            if let Some(shines) = lamp.and_then(|lamp| self.sim.lamps.get(lamp)) {
                if seen.light.len() == MOST {
                    seen.light.clear();
                }
                seen.light.push((self.sim.seconds(), *shines));
            }
            (seen.text, seen.said) = self.code.told();
        });
    }
}
