//! The switch between the languages the window speaks.

use eframe::egui::{self, Ui};

use crate::{
    App,
    bars::{Bar, Menu, OnBar},
    feature::{Action, Feature, Section, Sign},
    text::{self, Language, tr},
    theme::{self, Glass},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature =
    Feature::new("language")
        .actions(ACTIONS)
        .bar(&[OnBar::new("language", Bar::Views, 40)
            .called(|_| tr("Language", "Idioma"))
            .signed(|_| Sign::Word(code()))
            .menu(Menu::new(8, |app, ui, _, _| {
                choices(ui, |ui| app.under_the_languages(ui));
            }))]);

const ACTIONS: &[Action] = &[
    Action::new(
        "english",
        Section::Window,
        ["Speak English", "Falar inglês (English)"],
        LANGUAGE,
        Sign::Word("EN"),
        |_, _| text::speak(Language::English),
    )
    .on(|_| text::language() == Language::English)
    .at(20),
    Action::new(
        "portuguese",
        Section::Window,
        ["Speak Portuguese (Português)", "Falar português"],
        LANGUAGE,
        Sign::Word("PT"),
        |_, _| text::speak(Language::Portuguese),
    )
    .on(|_| text::language() == Language::Portuguese)
    .at(30),
];

const LANGUAGE: &str = "language idioma lingua translate traduzir";

impl App {
    /// What is under the languages wherever they are picked, with an account
    /// or with none: what is asked and told of this computer is in it, and can
    /// be turned off before anything else.
    pub(crate) fn under_the_languages(&mut self, ui: &mut Ui) {
        self.offers.choice(ui);
        self.which_this_is(ui);
    }
}

/// The language being spoken, as its button says it.
fn code() -> &'static str {
    match text::language() {
        Language::English => "EN",
        Language::Portuguese => "PT",
    }
}

/// The languages, to pick from. What is picked is spoken at once, and the
/// next time too. What `more` adds is under them.
fn choices(ui: &mut Ui, more: impl FnOnce(&mut Ui)) {
    let choices = Language::ALL.map(|language| (language, language.name()));
    if let Some(language) = theme::segmented(ui, &choices, text::language()) {
        text::speak(language);
        ui.close();
    }
    more(ui);
}

/// A button that says the language being spoken, and offers the other, where
/// there are no bars.
pub(crate) fn button(ui: &mut Ui, glass: Glass, more: impl FnOnce(&mut Ui)) {
    let name = tr("Language", "Idioma");
    let open = theme::drawn_button(ui, name, false, |painter, middle, ink| {
        Sign::Word(code()).paint(painter, middle, ink);
    });
    egui::Popup::menu(&open)
        .gap(14.0)
        .frame(egui::Frame::NONE)
        .show(|ui| glass.panel(ui, 14, 8, |ui| choices(ui, more)));
}

// A test runner on a pull request may have no GPU, so this waits to be asked
// for, like the others that open a window.
#[cfg(test)]
mod tests {
    use eframe::egui::{self, vec2};
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::{
        app::tests::{picture, window},
        store,
    };

    fn shows(harness: &Harness<'static, App>, label: &str) -> bool {
        harness.query_all_by_label(label).next().is_some()
    }

    /// Picks a language in the window, from the button that names the one
    /// being spoken.
    fn pick(harness: &mut Harness<'static, App>, language: Language) {
        harness.get_by_label(tr("Language", "Idioma")).click();
        harness.run_steps(3);
        harness.get_by_label(language.name()).click();
        harness.run_steps(3);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_window_speaks_the_language_that_is_picked_and_remembers_it() {
        // Whatever the system speaks, it is spoken again when this is over.
        let system = text::language();
        for size in [vec2(1360.0, 860.0), vec2(390.0, 760.0)] {
            let mut harness = window(size, egui::Theme::Dark);
            harness.run_steps(4);
            pick(&mut harness, Language::Portuguese);
            picture(&mut harness, &format!("language-pt-{}.png", size.x));
            assert_eq!(text::language(), Language::Portuguese);
            assert_eq!(store::kept::language(), Some(Language::Portuguese));
            assert!(shows(&harness, "Pausar") && !shows(&harness, "Pause"));
            assert!(shows(&harness, "Idioma") && !shows(&harness, "Language"));
            // The choice is put away once made.
            assert!(!shows(&harness, "English"));

            pick(&mut harness, Language::English);
            picture(&mut harness, &format!("language-en-{}.png", size.x));
            assert_eq!(text::language(), Language::English);
            assert_eq!(store::kept::language(), Some(Language::English));
            assert!(shows(&harness, "Pause") && !shows(&harness, "Pausar"));
            // What a part is called follows it too, where it is asked.
            assert!(shows(&harness, "Measurements") || size.x < 980.0);

            // With nobody connected it can be picked as well, before
            // anything else is read.
            harness.state_mut().github.disconnect();
            harness.run_steps(4);
            assert!(shows(&harness, "Connect your GitHub"));
            pick(&mut harness, Language::Portuguese);
            picture(&mut harness, &format!("language-gate-{}.png", size.x));
            assert!(shows(&harness, "Conecte seu GitHub"));
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let button = harness.get_by_label("Idioma").rect();
            assert!(screen.contains_rect(button), "{button:?}");
        }
        text::speak(system);
    }
}
