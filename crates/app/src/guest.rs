//! The bench inside an editor, beside the code.
//!
//! The editor has the files, and this shows what they make: the project and
//! its program come from there, each time they are written, and what the
//! board says goes back. Nothing is built here by hand, so there is nothing
//! to connect an account for: it is looked at and played with, as a project
//! that came by a link is. It asks nothing of any network.

use std::cell::Cell;
#[cfg(any(test, target_arch = "wasm32"))]
use std::cell::RefCell;

#[cfg(any(test, target_arch = "wasm32"))]
use eframe::egui::Context;
use eframe::egui::{RichText, Ui};

#[cfg(any(test, target_arch = "wasm32"))]
use crate::Opened;
#[cfg(any(test, target_arch = "wasm32"))]
use crate::app::App;
#[cfg(target_arch = "wasm32")]
use crate::feature::Feature;
use crate::{text::tr, theme};

/// What it adds to the window: in a browser, the page is told what is said.
#[cfg(target_arch = "wasm32")]
pub(crate) const FEATURE: Feature = Feature::new("guest").each_frame(App::tell_editor);

/// What the editor asked for, until the window does it.
#[cfg(any(test, target_arch = "wasm32"))]
#[derive(Debug)]
enum Asked {
    /// To put a project on the bench, and turn it on again even when it is
    /// the one that is there.
    Put(Box<Opened>, bool),
    Type(String),
}

thread_local! {
    /// Whether an editor has the files of what is on the bench.
    static HOSTED: Cell<bool> = const { Cell::new(false) };
    #[cfg(any(test, target_arch = "wasm32"))]
    static ASKED: RefCell<Vec<Asked>> = const { RefCell::new(Vec::new()) };
    /// What draws the window, to be told that there is something to do.
    #[cfg(any(test, target_arch = "wasm32"))]
    static WINDOW: RefCell<Option<Context>> = const { RefCell::new(None) };
}

/// Whether the bench is inside an editor.
pub(crate) fn is_hosted() -> bool {
    HOSTED.get()
}

#[cfg(any(test, target_arch = "wasm32"))]
fn ask(asked: Asked) {
    HOSTED.set(true);
    ASKED.with_borrow_mut(|all| all.push(asked));
    WINDOW.with_borrow(|window| {
        if let Some(window) = window {
            window.request_repaint();
        }
    });
}

/// Puts a project of the editor on the bench, with its program as Intel HEX.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn put(project: &str, hex: &str, again: bool) -> Result<(), String> {
    let mut opened = Opened::read(project, |_| Ok(hex.to_owned()))?;
    // One that cannot be built is said to who wrote it, and changes nothing.
    opened.build()?;
    // Where it is published is nothing to the page of an editor.
    opened.project.repository = None;
    ask(Asked::Put(Box::new(opened), again));
    Ok(())
}

/// Types a line to the board.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn type_line(line: &str) {
    ask(Asked::Type(line.to_owned()));
}

#[cfg(any(test, target_arch = "wasm32"))]
impl App {
    /// Does what the editor asked for, and answers what the board said since
    /// the last time.
    pub(crate) fn guest_frame(&mut self, ctx: &Context) -> String {
        WINDOW.with_borrow_mut(|window| {
            if window.is_none() {
                *window = Some(ctx.clone());
            }
        });
        if !is_hosted() {
            return String::new();
        }
        let mut said = self.sim.heard.tapped();
        for asked in ASKED.take() {
            match asked {
                Asked::Type(line) => self.sim.type_line(&line),
                Asked::Put(opened, again) => {
                    let is_first = self.visit.linked.is_none();
                    self.visit.linked = Some(opened.project.clone());
                    let is_other = *opened != self.sim.opened;
                    if is_other {
                        self.exchange(*opened);
                    } else if again || is_first {
                        self.sim.restart();
                        self.keep();
                    }
                    if is_first {
                        self.see_all();
                    }
                    if is_other || again || is_first {
                        // Said by the board that is not there any more.
                        said.clear();
                    }
                }
            }
        }
        // Another board begins with nothing said, and with nobody listening.
        self.sim.heard.tap();
        said
    }
}

/// In place of the way to connect an account, which nothing here needs.
pub(crate) fn hosted(ui: &mut Ui) {
    let follows = tr(
        "The bench follows the files of this folder: save them, and it changes. Turn it \
         around, press its buttons, flip its switches.",
        "A bancada segue os arquivos desta pasta: salve, e ela muda. Gire, aperte os \
         botões, vire as chaves.",
    );
    ui.label(RichText::new(follows).color(theme::of(ui).ink_dim));
}

#[cfg(target_arch = "wasm32")]
mod page {
    use eframe::wasm_bindgen::{self, JsCast, JsValue, prelude::*};

    use crate::app::App;

    /// Puts a project on the bench: the text of its file and its program as
    /// Intel HEX. With `again` it is turned on again even when nothing of it
    /// changed. It fails with why, when that is no project.
    #[wasm_bindgen]
    #[allow(unreachable_pub)] // The page calls it, by way of the macro.
    pub fn put(project: &str, hex: &str, again: bool) -> Result<(), JsValue> {
        super::put(project, hex, again).map_err(|why| JsValue::from_str(&why))
    }

    /// Types a line to the board, and ends it.
    #[wasm_bindgen]
    #[allow(unreachable_pub)]
    pub fn type_line(line: &str) {
        super::type_line(line);
    }

    impl App {
        /// Gives the page what the board said, by the function it has for
        /// that, `protobenchSaid`.
        pub(crate) fn tell_editor(&mut self, ctx: &eframe::egui::Context) {
            let said = self.guest_frame(ctx);
            if said.is_empty() {
                return;
            }
            let tell = || {
                let page = web_sys::window()?;
                let tell = js_sys::Reflect::get(&page, &"protobenchSaid".into()).ok()?;
                tell.dyn_into::<js_sys::Function>().ok()
            };
            if let Some(tell) = tell() {
                let _ = tell.call1(&JsValue::NULL, &said.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, vec2};
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::app::tests::{picture, window};

    const TALK: [&str; 2] = [
        include_str!("../../../examples/talk/talk.json"),
        include_str!("../../../examples/talk/talk.hex"),
    ];

    #[test]
    fn what_is_no_project_is_refused_and_asks_for_nothing() {
        assert!(put("{", TALK[1], false).is_err());
        assert!(put(TALK[0], "not a program", false).is_err());
        assert!(!is_hosted());
        put(TALK[0], TALK[1], false).unwrap();
        assert!(is_hosted());
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_bench_of_an_editor_shows_its_files_and_says_what_the_board_says() {
        for (size, theme, name) in [
            (vec2(1360.0, 860.0), egui::Theme::Dark, "guest-1360.png"),
            (vec2(1000.0, 800.0), egui::Theme::Light, "guest-1000.png"),
            (vec2(390.0, 780.0), egui::Theme::Light, "guest-390.png"),
        ] {
            let mut harness = window(size, theme);
            harness.run_steps(2);
            harness.state_mut().github.disconnect();
            put(TALK[0], TALK[1], false).unwrap();
            let mut said = String::new();
            let mut go = |harness: &mut egui_kittest::Harness<'static, App>, frames: usize| {
                for _ in 0..frames {
                    let ctx = harness.ctx.clone();
                    said += &harness.state_mut().guest_frame(&ctx);
                    harness.run_steps(1);
                }
                std::mem::take(&mut said)
            };
            assert!(go(&mut harness, 40).starts_with("Hello."), "{name}");
            assert_eq!(harness.state().sim.opened.project.name, "Talk");
            picture(&mut harness, name);
            // There is no account to ask for.
            let connect = tr("Connect to build", "Conectar para montar");
            assert!(harness.query_by_label(connect).is_none(), "{name}");

            type_line("on");
            assert!(go(&mut harness, 40).contains("The light is on."), "{name}");

            // The same again changes nothing, and turned on again it begins.
            let seconds = harness.state().sim.seconds();
            put(TALK[0], TALK[1], false).unwrap();
            assert_eq!(go(&mut harness, 2), "", "{name}");
            assert!(harness.state().sim.seconds() > seconds, "{name}");
            put(TALK[0], TALK[1], true).unwrap();
            assert!(go(&mut harness, 40).starts_with("Hello."), "{name}");
            assert!(harness.state().sim.seconds() < seconds, "{name}");

            // An editor that gives the same files in each frame takes away
            // nothing of what is said meanwhile.
            put(TALK[0], TALK[1], true).unwrap();
            let mut all = String::new();
            for _ in 0..40 {
                all += &go(&mut harness, 1);
                put(TALK[0], TALK[1], false).unwrap();
            }
            assert!(all.starts_with("Hello."), "{name}: {all:?}");

            // Nor is there with the monitor in the place of what says so.
            harness.state_mut().talk.open = true;
            go(&mut harness, 2);
            assert!(harness.query_by_label(connect).is_none(), "{name}");
        }
    }
}
