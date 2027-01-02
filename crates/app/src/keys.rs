//! The keys of the window, all read here: each one is the shortcut of an
//! action, which says when it means something, and does that action.

use eframe::egui::{Context, Event, InputState, Key, Modifiers, Popup};

use crate::{
    app::App,
    feature::{self, Action, Heard, Shortcut},
};

/// Whether nothing is held: no part, no wire and no frame around parts.
/// Nothing changes under a hand that holds something.
pub(crate) fn hands_free(app: &App, _: &Context) -> bool {
    app.carry.is_none() && app.grabbed.is_none() && app.group.frame.is_none()
}

/// The same, with no menu open: one that is has the keys.
pub(crate) fn no_menu(app: &App, ctx: &Context) -> bool {
    hands_free(app, ctx) && !Popup::is_any_open(ctx)
}

/// Whether something is over all of the bench, and has its keys.
pub(crate) fn is_under_a_sheet(app: &App) -> bool {
    feature::sheets().any(|sheet| (sheet.is_open)(app))
}

/// Whether the key of that action was pressed: for a [`Heard::Itself`], asked
/// where it is drawn. It is only told once, and not at all to what a sheet is
/// over: that has the keyboard.
pub(crate) fn is_pressed(app: &App, ctx: &Context, id: &str) -> bool {
    if is_under_a_sheet(app) {
        return false;
    }
    let shortcuts = feature::action(id).map(Action::shortcuts);
    let mut shortcuts = shortcuts.into_iter().flatten();
    shortcuts.any(|Shortcut { modifiers, key }| ctx.input_mut(|i| i.consume_key(modifiers, key)))
}

/// What is pressed now. A slash is one by what is written, for the key it is
/// on is not the same on every keyboard.
fn pressed(input: &InputState) -> Vec<(Modifiers, Key)> {
    let pressed = input.events.iter().filter_map(|event| match event {
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => Some((*modifiers, *key)),
        Event::Text(text) if text == "/" => Some((Modifiers::NONE, Key::Slash)),
        _ => None,
    });
    pressed.collect()
}

/// Takes that press from what is still to be read, and whether it was there.
fn take(input: &mut InputState, held: Modifiers, wanted: Key) -> bool {
    let before = input.events.len();
    input.events.retain(|event| match event {
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => *key != wanted || wanted != Key::Slash && *modifiers != held,
        // Or it would be the first letter typed.
        Event::Text(text) => wanted != Key::Slash || text != "/",
        _ => true,
    });
    input.events.len() != before
}

/// The action that is meant by a press: the one whose shortcut has more keys
/// held, for one with none is also a press with Shift.
fn meant(held: Modifiers, key: Key) -> Option<&'static Action> {
    let all = feature::actions().iter().copied();
    let all = all.filter(|action| !matches!(action.heard, Heard::By(_)));
    let hit = all.flat_map(|action| action.shortcuts().map(move |shortcut| (shortcut, action)));
    let hit = hit
        .filter(|(shortcut, _)| shortcut.key == key && held.matches_logically(shortcut.modifiers));
    let meant = hit.max_by_key(|(shortcut, _)| shortcut.held());
    meant.map(|(_, action)| action)
}

impl App {
    /// The keys of the bench, with nothing over it.
    pub(crate) fn bench_keys(&mut self, ctx: &Context) {
        // Escape leaves a field before this is asked: what was being typed
        // into a frame ago took the key.
        let is_typing = self.typing || ctx.egui_wants_keyboard_input();
        self.hear_keys(ctx, |heard| match heard {
            Heard::Bench => !is_typing,
            Heard::Typing => true,
            _ => false,
        });
        if !is_typing && hands_free(self, ctx) {
            self.clipboard_keys(ctx);
        }
    }

    /// The keys that are heard whatever is over the bench. With the palette
    /// there, the keys are its own.
    pub(crate) fn keys_anywhere(&mut self, ctx: &Context) {
        if !self.palette.has_the_keys() {
            self.hear_keys(ctx, |heard| heard == Heard::Anywhere);
        }
    }

    /// Does what is meant by the keys that are heard here now, and leaves the
    /// others where they are.
    fn hear_keys(&mut self, ctx: &Context, is_heard: impl Fn(Heard) -> bool) {
        for (held, key) in ctx.input(pressed) {
            let Some(action) = meant(held, key) else {
                continue;
            };
            if is_heard(action.heard)
                && (action.there)(self)
                && (action.when)(self, ctx)
                && ctx.input_mut(|i| take(i, held, key))
            {
                (action.act)(self, ctx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Theme, vec2};

    use super::*;
    use crate::app::tests::window;

    #[test]
    fn of_two_that_a_press_is_the_one_with_more_keys_held_is_meant() {
        let id = |held, key| meant(held, key).map(|action| action.id);
        // As the keyboard says it: Ctrl is also the key of commands there.
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        for action in feature::actions() {
            for shortcut in action.shortcuts() {
                let meant = id(shortcut.modifiers, shortcut.key);
                let by = match action.heard {
                    Heard::By(other) => other,
                    _ => action.id,
                };
                assert_eq!(meant, Some(by), "{shortcut:?}");
            }
        }
        assert_eq!(id(Modifiers::SHIFT, Key::L), Some("lock"));
        assert_eq!(id(ctrl, Key::Z), Some("undo"));
        assert_eq!(id(ctrl | Modifiers::SHIFT, Key::Z), Some("redo"));
        assert_eq!(id(Modifiers::NONE, Key::F24), None);
        // A key alone is itself with Shift held too, and with Ctrl it is not,
        // where no other action is by the two.
        let all = || feature::actions().iter().flat_map(|one| one.shortcuts());
        for alone in all().filter(|shortcut| shortcut.modifiers == Modifiers::NONE) {
            let has = |held: fn(Modifiers) -> bool| {
                all().any(|other| other.key == alone.key && held(other.modifiers))
            };
            if !has(|held| held.shift) {
                let meant = id(Modifiers::NONE, alone.key);
                assert_eq!(id(Modifiers::SHIFT, alone.key), meant, "{alone:?}");
            }
            if !has(|held| held.command || held.ctrl) {
                assert_eq!(id(ctrl, alone.key), None, "{alone:?}");
            }
        }
    }

    #[test]
    fn a_slash_is_one_by_its_key_or_by_what_it_writes_and_is_taken_whole() {
        let key = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let written = || Event::Text("/".to_owned());
        for events in [
            vec![written()],
            vec![key(Key::Slash, Modifiers::NONE), written()],
            vec![key(Key::Slash, Modifiers::SHIFT), written()],
        ] {
            let mut input = InputState::default();
            input.events = events;
            let found = pressed(&input);
            assert!(found.iter().all(|(_, key)| *key == Key::Slash));
            assert!(take(&mut input, found[0].0, Key::Slash));
            assert_eq!(input.events, []);
            assert!(!take(&mut input, Modifiers::NONE, Key::Slash));
        }
    }

    /// A key does what its action does, and so what its button does.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_key_brings_a_panel_from_under_the_files_and_starts_again_after_an_error() {
        let mut harness = window(vec2(390.0, 760.0), Theme::Dark);
        harness.run_steps(4);
        harness.key_press(Key::I);
        harness.run_steps(3);
        assert!(harness.state().is_in_column(&crate::inspect::COLUMN));
        // On a phone the files are over it, and the key puts them away.
        harness.state_mut().toggle_files();
        harness.run_steps(3);
        harness.key_press(Key::I);
        harness.run_steps(3);
        let app = harness.state();
        assert!(app.is_in_column(&crate::inspect::COLUMN) && !app.files.open);
        harness.key_press(Key::I);
        harness.run_steps(3);
        assert!(!harness.state().is_in_column(&crate::inspect::COLUMN));

        harness.state_mut().sim.error = Some("it broke".to_owned());
        harness.run_steps(2);
        // It is asked about first, and has the keys until it is answered.
        assert!(harness.state().offers.is_asking());
        harness.key_press(Key::Space);
        harness.run_steps(2);
        assert!(harness.state().sim.error.is_some());
        harness.key_press(Key::Escape);
        harness.run_steps(2);
        harness.key_press(Key::Space);
        harness.run_steps(2);
        let sim = &harness.state().sim;
        assert!(sim.running && sim.error.is_none());
    }
}
