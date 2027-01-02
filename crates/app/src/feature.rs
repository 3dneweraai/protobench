//! What a feature adds to the window, said in the file of the feature: what
//! can be asked of it, by which key, and how a report tells of it. All of
//! them are in [`FEATURES`], and what the window lists, it lists from there.
//!
//! How to add one is in `docs/adding-a-feature.md`.

use std::sync::LazyLock;

use eframe::egui::{Align2, Color32, Context, Id, Key, Modifiers, Painter, Pos2, Ui};

#[cfg(not(target_arch = "wasm32"))]
use crate::mcp::tool::Tool;
use crate::{
    app::App,
    bars::OnBar,
    column::Column,
    features::FEATURES,
    text::{self, Language, tr},
    theme::{self, Glass},
};

/// What only a desktop has, and in a browser is nothing: the tools of a
/// feature, whose server is not there.
#[cfg(not(target_arch = "wasm32"))]
macro_rules! on_desk {
    ($all:expr) => {
        $all
    };
}
#[cfg(target_arch = "wasm32")]
macro_rules! on_desk {
    ($all:expr) => {
        &[]
    };
}
pub(crate) use on_desk;

/// Something the window opens and closes, as a report calls it, and whether it
/// is open.
pub(crate) type Shows = (&'static str, fn(&App) -> bool);

/// Something that is over all of the bench, in the middle of the window. While
/// it is open it has the keyboard: no key does anything on the bench behind it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sheet {
    pub(crate) is_open: fn(&App) -> bool,
    /// Puts it away, when something else takes its place.
    pub(crate) close: fn(&mut App),
    /// Draws it when it is open.
    pub(crate) draw: Option<fn(&mut App, &Context, Glass)>,
}

impl Sheet {
    /// Open while that is so, and drawn over the panels by this.
    pub(crate) const fn new(
        is_open: fn(&App) -> bool,
        close: fn(&mut App),
        draw: fn(&mut App, &Context, Glass),
    ) -> Self {
        Self {
            is_open,
            close,
            draw: Some(draw),
        }
    }

    /// The same, for what is drawn before the bench is, by itself, and
    /// stays until it is answered.
    pub(crate) const fn to_answer(is_open: fn(&App) -> bool) -> Self {
        Self {
            is_open,
            close: |_| {},
            draw: None,
        }
    }
}

/// One thing the window has.
#[derive(Debug)]
pub(crate) struct Feature {
    /// What its file is called. The tests keep them in order by it.
    #[cfg_attr(not(test), expect(dead_code))]
    name: &'static str,
    actions: &'static [Action],
    places: &'static [(&'static str, &'static str)],
    shows: &'static [Shows],
    bar: &'static [OnBar],
    column: Option<&'static Column>,
    sheet: Option<Sheet>,
    each_frame: Option<fn(&mut App, &Context)>,
    stands_in: Option<fn(&mut App, &mut Ui) -> bool>,
    /// A browser serves no assistant.
    #[cfg(not(target_arch = "wasm32"))]
    tools: &'static [Tool],
}

impl Feature {
    /// The one of the file that is called so, which adds nothing yet.
    pub(crate) const fn new(name: &'static str) -> Self {
        Self {
            name,
            actions: &[],
            places: &[],
            shows: &[],
            bar: &[],
            column: None,
            sheet: None,
            each_frame: None,
            stands_in: None,
            #[cfg(not(target_arch = "wasm32"))]
            tools: &[],
        }
    }

    /// What can be asked of it.
    pub(crate) const fn actions(mut self, actions: &'static [Action]) -> Self {
        self.actions = actions;
        self
    }

    /// The areas a click can land on, by the name of each, and what it is
    /// called in a report.
    pub(crate) const fn places(mut self, places: &'static [(&'static str, &'static str)]) -> Self {
        self.places = places;
        self
    }

    /// What it opens and closes.
    pub(crate) const fn shows(mut self, shows: &'static [Shows]) -> Self {
        self.shows = shows;
        self
    }

    /// What it has on the bars.
    pub(crate) const fn bar(mut self, bar: &'static [OnBar]) -> Self {
        self.bar = bar;
        self
    }

    /// What it shows in the place of the inspector.
    pub(crate) const fn column(mut self, column: &'static Column) -> Self {
        self.column = Some(column);
        self
    }

    /// What it shows over all of the bench.
    pub(crate) const fn sheet(mut self, sheet: Sheet) -> Self {
        self.sheet = Some(sheet);
        self
    }

    /// What it does in every frame, before the bench is drawn.
    pub(crate) const fn each_frame(mut self, does: fn(&mut App, &Context)) -> Self {
        self.each_frame = Some(does);
        self
    }

    /// What it draws in the place of the bench and of the bars, with a bench
    /// that is only shown. It answers whether it did: when it has nothing to
    /// show, the window is as always.
    pub(crate) const fn stands_in(mut self, draws: fn(&mut App, &mut Ui) -> bool) -> Self {
        self.stands_in = Some(draws);
        self
    }

    /// What an assistant can ask of it, inside of [`on_desk`].
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) const fn tools(mut self, tools: &'static [Tool]) -> Self {
        self.tools = tools;
        self
    }

    /// A browser serves no assistant.
    #[cfg(target_arch = "wasm32")]
    pub(crate) const fn tools(self, _: &'static [()]) -> Self {
        self
    }
}

/// What an action is kept with when all of them show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Section {
    Run,
    Bench,
    Selected,
    Panels,
    Project,
    Window,
}

impl Section {
    pub(crate) const ALL: [Self; 6] = [
        Self::Run,
        Self::Bench,
        Self::Selected,
        Self::Panels,
        Self::Project,
        Self::Window,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Run => tr("Running", "Execução"),
            Self::Bench => tr("The bench", "A bancada"),
            Self::Selected => tr("What is selected", "O que está selecionado"),
            Self::Panels => tr("Panels", "Painéis"),
            Self::Project => tr("The project", "O projeto"),
            Self::Window => tr("The window", "A janela"),
        }
    }
}

/// What stands before the name of an action.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Sign {
    Icon(char),
    /// Painted around a point, in the ink it is given.
    Drawn(fn(&Painter, Pos2, Color32)),
    Word(&'static str),
}

impl Sign {
    /// Paints it on a bar, around that point.
    pub(crate) fn paint(self, painter: &Painter, middle: Pos2, ink: Color32) {
        let center = Align2::CENTER_CENTER;
        match self {
            Self::Icon(icon) => {
                painter.text(middle, center, icon, theme::icons(17.0), ink);
            }
            Self::Drawn(draw) => draw(painter, middle, ink),
            Self::Word(word) => {
                painter.text(middle, center, word, theme::bold(11.5), ink);
            }
        }
    }
}

/// The keys that do the same as an action.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Shortcut {
    pub(crate) modifiers: Modifiers,
    pub(crate) key: Key,
}

impl Shortcut {
    pub(crate) const fn new(modifiers: Modifiers, key: Key) -> Self {
        Self { modifiers, key }
    }

    /// What is written on each of the keys, in the order they go down.
    pub(crate) fn caps(self, is_mac: bool) -> Vec<&'static str> {
        let mut caps = Vec::new();
        if self.modifiers.command {
            caps.push(if is_mac { "⌘" } else { "Ctrl" });
        }
        if self.modifiers.shift {
            caps.push(if is_mac { "⇧" } else { "Shift" });
        }
        caps.push(match self.key {
            Key::Space => tr("Space", "Espaço"),
            Key::Escape => "Esc",
            Key::Slash => "/",
            Key::ArrowLeft => "←",
            Key::ArrowRight => "→",
            Key::ArrowUp => "↑",
            Key::ArrowDown => "↓",
            other => other.name(),
        });
        caps
    }

    /// How many keys are held with it: of two that a press is, the one with
    /// more is meant.
    pub(crate) fn held(self) -> u8 {
        let Modifiers {
            alt,
            ctrl,
            shift,
            command,
            ..
        } = self.modifiers;
        u8::from(alt) + u8::from(shift) + u8::from(ctrl || command)
    }
}

/// Where the key of an action is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Heard {
    /// On the bench: with nothing being typed, and nothing over it.
    Bench,
    /// The same, and while something is being typed too.
    Typing,
    /// Whatever is over the bench, and with no account too.
    Anywhere,
    /// Where the action is drawn, which asks for it by
    /// [`crate::keys::is_pressed`].
    Itself,
    /// By the action of this id, which does what is meant of the two.
    By(&'static str),
}

/// Something the window can be asked to do.
#[derive(Debug)]
pub(crate) struct Action {
    /// What it is remembered by, whatever it comes to be called.
    pub(crate) id: &'static str,
    pub(crate) section: Section,
    /// Its place in the section.
    order: u16,
    /// In English and in Portuguese.
    pub(crate) names: [&'static str; 2],
    /// Other words for it, in both.
    pub(crate) more: &'static str,
    pub(crate) sign: Sign,
    /// Whether the palette has it.
    pub(crate) listed: bool,
    /// Its place among what the palette offers before anything is typed.
    suggested: Option<u16>,
    /// The key that is told beside it, and another that does the same.
    keys: [Option<Shortcut>; 2],
    /// Whether a browser has a use of its own for its key.
    only_on_desk: bool,
    /// Whether a report says that its key was pressed.
    told: bool,
    pub(crate) heard: Heard,
    /// Whether there is such a thing with the bench as it is. When there is
    /// not, it is on no bar, the palette has it not, and its key does nothing.
    pub(crate) there: fn(&App) -> bool,
    /// Whether its key means something now.
    pub(crate) when: fn(&App, &Context) -> bool,
    /// Why it cannot be done now, when it cannot.
    pub(crate) stop: fn(&App) -> Option<&'static str>,
    /// Whether it is on now, for what is on or off.
    pub(crate) on: fn(&App) -> bool,
    pub(crate) act: fn(&mut App, &Context),
}

impl Action {
    /// One that can always be done, is never on, and has no key.
    pub(crate) const fn new(
        id: &'static str,
        section: Section,
        names: [&'static str; 2],
        more: &'static str,
        sign: Sign,
        act: fn(&mut App, &Context),
    ) -> Self {
        Self {
            id,
            section,
            order: u16::MAX,
            names,
            more,
            sign,
            listed: true,
            suggested: None,
            keys: [None, None],
            only_on_desk: false,
            told: true,
            heard: Heard::Bench,
            there: |_| true,
            when: |_, _| true,
            stop: |_| None,
            on: |_| false,
            act,
        }
    }

    /// Its place in its section: the lower, the sooner. One that does not say
    /// comes after those that do, by its id.
    pub(crate) const fn at(mut self, order: u16) -> Self {
        self.order = order;
        self
    }

    /// The key that does the same.
    pub(crate) const fn key(mut self, modifiers: Modifiers, key: Key) -> Self {
        self.keys[0] = Some(Shortcut::new(modifiers, key));
        self
    }

    /// The same for a key that a browser has a use of its own for.
    pub(crate) const fn desk_key(mut self, modifiers: Modifiers, key: Key) -> Self {
        self.only_on_desk = true;
        self.key(modifiers, key)
    }

    /// Another key that does the same, and is not told beside it.
    pub(crate) const fn or_key(mut self, modifiers: Modifiers, key: Key) -> Self {
        self.keys[1] = Some(Shortcut::new(modifiers, key));
        self
    }

    /// Where its key is heard, when it is not only on the bench.
    pub(crate) const fn heard(mut self, heard: Heard) -> Self {
        self.heard = heard;
        self
    }

    /// It is there only on a bench of which this is so: the inside of a chip,
    /// for one that can be looked into. What is always there and cannot be
    /// done now says why instead, by [`Action::unless`].
    pub(crate) const fn only(mut self, there: fn(&App) -> bool) -> Self {
        self.there = there;
        self
    }

    /// When its key means something. The rest of the time it is left for
    /// whoever else may want it.
    pub(crate) const fn when(mut self, when: fn(&App, &Context) -> bool) -> Self {
        self.when = when;
        self
    }

    /// No report says that its key was pressed.
    pub(crate) const fn untold(mut self) -> Self {
        self.told = false;
        self
    }

    /// It is offered before anything is typed, in this place among the others.
    pub(crate) const fn suggested(mut self, order: u16) -> Self {
        self.suggested = Some(order);
        self
    }

    /// It is only a key: the palette does not have it.
    pub(crate) const fn unlisted(mut self) -> Self {
        self.listed = false;
        self
    }

    pub(crate) const fn unless(mut self, stop: fn(&App) -> Option<&'static str>) -> Self {
        self.stop = stop;
        self
    }

    pub(crate) const fn on(mut self, on: fn(&App) -> bool) -> Self {
        self.on = on;
        self
    }

    /// What it is called in the language being spoken, and in the other.
    pub(crate) fn called(&self) -> (&'static str, &'static str) {
        let [english, portuguese] = self.names;
        match text::language() {
            Language::English => (english, portuguese),
            Language::Portuguese => (portuguese, english),
        }
    }

    /// The key to tell beside it, where there is one.
    pub(crate) fn shortcut(&self) -> Option<Shortcut> {
        self.keys[0].filter(|_| self.has_keys())
    }

    /// All the keys that do it here.
    pub(crate) fn shortcuts(&self) -> impl Iterator<Item = Shortcut> {
        let keys = if self.has_keys() {
            self.keys
        } else {
            [None, None]
        };
        keys.into_iter().flatten()
    }

    fn has_keys(&self) -> bool {
        !(self.only_on_desk && cfg!(target_arch = "wasm32"))
    }
}

/// The tools of all of them.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn tools() -> impl Iterator<Item = &'static Tool> {
    FEATURES.iter().flat_map(|feature| feature.tools)
}

/// Every action there is, by its section and its place there.
pub(crate) fn actions() -> &'static [&'static Action] {
    static ACTIONS: LazyLock<Vec<&'static Action>> = LazyLock::new(|| {
        let all = FEATURES.iter().flat_map(|feature| feature.actions);
        let mut all: Vec<&Action> = all.collect();
        all.sort_by_key(|action| (action.section, action.order, action.id));
        all
    });
    &ACTIONS
}

/// The ones the palette has, on one bench or another: each says by its `there`
/// whether it has it on this one.
pub(crate) fn listed() -> impl Iterator<Item = &'static Action> {
    actions().iter().copied().filter(|action| action.listed)
}

/// The action of that id.
pub(crate) fn action(id: &str) -> Option<&'static Action> {
    actions().iter().copied().find(|action| action.id == id)
}

/// What the palette offers before anything is typed.
pub(crate) fn suggested() -> &'static [&'static Action] {
    static SUGGESTED: LazyLock<Vec<&'static Action>> = LazyLock::new(|| {
        let offered = listed().filter(|action| action.suggested.is_some());
        let mut offered: Vec<&Action> = offered.collect();
        offered.sort_by_key(|action| action.suggested);
        offered
    });
    &SUGGESTED
}

/// What is on the bars, by the bar and its place there.
pub(crate) fn entries() -> &'static [&'static OnBar] {
    static ENTRIES: LazyLock<Vec<&'static OnBar>> = LazyLock::new(|| {
        let all = FEATURES.iter().flat_map(|feature| feature.bar);
        let mut all: Vec<&OnBar> = all.collect();
        all.sort_by_key(|entry| (entry.bar, entry.order));
        all
    });
    &ENTRIES
}

/// What can stand over all of the bench.
pub(crate) fn sheets() -> impl Iterator<Item = Sheet> {
    FEATURES.iter().filter_map(|feature| feature.sheet)
}

/// Does what each of them does in every frame.
pub(crate) fn each_frame(app: &mut App, ctx: &Context) {
    for does in FEATURES.iter().filter_map(|feature| feature.each_frame) {
        does(app, ctx);
    }
}

/// Draws what stands in the place of the bench now, if anything does.
pub(crate) fn stands_in(app: &mut App, ui: &mut Ui) -> bool {
    let mut all = FEATURES.iter().filter_map(|feature| feature.stands_in);
    all.any(|draws| draws(app, ui))
}

/// The keys that do something in the window, on this computer or on another.
/// No other is told of in a report.
pub(crate) fn told_keys() -> &'static [Key] {
    static KEYS: LazyLock<Vec<Key>> = LazyLock::new(|| {
        let told = actions().iter().filter(|action| action.told);
        let keys = told.flat_map(|action| action.keys.into_iter().flatten());
        let mut keys: Vec<Key> = keys.map(|shortcut| shortcut.key).collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    });
    &KEYS
}

/// What the area of that id is called in a report.
pub(crate) fn place(area: Id) -> Option<&'static str> {
    let mut places = FEATURES.iter().flat_map(|feature| feature.places);
    let place = places.find(|(name, _)| Id::unique(*name) == area);
    place.map(|(_, called)| *called)
}

/// What opens and closes, as a report calls it, and whether it is open now.
pub(crate) fn shows(app: &App) -> impl Iterator<Item = (&'static str, bool)> {
    let shows = FEATURES.iter().flat_map(|feature| feature.shows);
    shows.map(|(name, is_open)| (*name, is_open(app)))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use eframe::egui::{self, vec2};
    use egui_kittest::Harness;

    use super::*;
    use crate::app::tests::{picture, window};

    /// How many times each of them is there, for what is there more than once.
    fn repeated<T: Ord + Copy + std::fmt::Debug>(all: impl IntoIterator<Item = T>) -> Vec<T> {
        let mut seen = BTreeSet::new();
        all.into_iter().filter(|one| !seen.insert(*one)).collect()
    }

    #[test]
    fn the_features_are_in_the_order_of_the_alphabet_and_each_is_there_once() {
        let names: Vec<&str> = FEATURES.iter().map(|feature| feature.name).collect();
        assert!(names.iter().all(|name| !name.is_empty()), "{names:?}");
        assert!(names.is_sorted(), "{names:?}");
        assert_eq!(repeated(names), [""; 0]);
    }

    #[test]
    fn every_action_has_an_id_of_its_own_and_a_name_in_both_languages() {
        assert_eq!(repeated(actions().iter().map(|action| action.id)), [""; 0]);
        for language in [0, 1] {
            let names = actions().iter().map(|action| action.names[language]);
            assert!(names.clone().all(|name| !name.trim().is_empty()));
            assert_eq!(repeated(names), [""; 0], "the name of two");
        }
        for action in listed() {
            let words = action.more;
            assert!(!words.trim().is_empty(), "{} has no other words", action.id);
            assert!(words.is_ascii(), "{} has accents in {words}", action.id);
        }
        let offered = suggested().iter().map(|action| action.suggested);
        assert_eq!(repeated(offered), [], "two in one place");
    }

    #[test]
    fn no_two_actions_have_the_same_key() {
        let mut seen: Vec<(Shortcut, &Action)> = Vec::new();
        for action in actions() {
            for key in action.shortcuts() {
                let same = |(other, _): &&(Shortcut, &Action)| {
                    other.key == key.key && other.modifiers == key.modifiers
                };
                // Of two that are never to be done at once, one does both.
                let by = |other: &Action, action: &Action| action.heard == Heard::By(other.id);
                if let Some((_, other)) = seen.iter().find(same) {
                    let is_shared = by(other, action) || by(action, other);
                    assert!(is_shared, "{} and {}: {key:?}", action.id, other.id);
                }
                seen.push((key, action));
            }
            if let Heard::By(other) = action.heard {
                let other = super::action(other).expect(other);
                let (one, two) = (action.shortcut().unwrap(), other.shortcut().unwrap());
                assert_eq!((one.key, one.modifiers), (two.key, two.modifiers));
            }
        }
    }

    #[test]
    fn what_a_report_calls_things_is_said_once_and_every_key_in_it_does_something() {
        let places = FEATURES.iter().flat_map(|feature| feature.places);
        assert_eq!(repeated(places.map(|(area, _)| *area)), [""; 0]);
        let shows = FEATURES.iter().flat_map(|feature| feature.shows);
        assert_eq!(repeated(shows.map(|(name, _)| *name)), [""; 0]);
        for key in told_keys() {
            let mut keys = actions().iter().flat_map(|action| action.shortcuts());
            assert!(keys.any(|shortcut| shortcut.key == *key), "{key:?}");
        }
    }

    /// What the bench is and what shows over it, all that a key changes.
    fn behind(app: &App) -> impl PartialEq + std::fmt::Debug + use<> {
        let shows = FEATURES.iter().flat_map(|feature| feature.shows);
        let shows = shows.filter(|(_, is_open)| is_open(app));
        let shows: Vec<&str> = shows.map(|(name, _)| *name).collect();
        let column = app.column.map(|column| column.name);
        let run = (app.sim.running, app.sim.speed.to_bits());
        let project = app.sim.opened.project.clone();
        (
            (shows, column, run),
            (
                app.asked,
                app.palette.open,
                app.code.built == crate::code::Built::Not,
            ),
            project,
        )
    }

    /// The window with that sheet open, by one of the actions of its feature,
    /// or by the file that opens it.
    fn with_sheet(feature: &Feature, is_open: fn(&App) -> bool) -> Harness<'static, App> {
        let by_a_file: [fn(&mut App, &egui::Context); 1] =
            [|app, _| crate::again::tests::open_an_hour(app)];
        let ways: Vec<_> = if feature.name == "again" {
            by_a_file.to_vec()
        } else {
            feature.actions.iter().map(|action| action.act).collect()
        };
        for open in ways {
            let mut harness = window(vec2(1360.0, 860.0), egui::Theme::Light);
            harness.run_steps(3);
            // The files are heard where they are drawn, and are behind it.
            harness.state_mut().toggle_files();
            harness.state_mut().open_in_column(&crate::inspect::COLUMN);
            harness.run_steps(3);
            let ctx = harness.ctx.clone();
            open(harness.state_mut(), &ctx);
            harness.run_steps(3);
            if is_open(harness.state()) {
                return harness;
            }
        }
        panic!("nothing opens the sheet of {}", feature.name);
    }

    /// With no field that is typed into, a letter is still the sheet's.
    fn is_heard_behind(harness: &mut Harness<'static, App>, key: Shortcut) -> bool {
        harness.ctx.memory_mut(|memory| {
            if let Some(focused) = memory.focused() {
                memory.surrender_focus(focused);
            }
        });
        let before = behind(harness.state());
        harness.key_press_modifiers(key.modifiers, key.key);
        harness.run_steps(2);
        behind(harness.state()) != before
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn no_key_does_anything_behind_a_sheet() {
        let with_one = FEATURES.iter().filter_map(|feature| {
            let sheet = feature.sheet?;
            Some((feature, sheet.is_open))
        });
        for (feature, is_open) in with_one {
            let mut harness = with_sheet(feature, is_open);
            let mut heard = Vec::new();
            for action in actions() {
                // Two are for anywhere: what searches everything, which has
                // its own place over a sheet, and what tells of a problem.
                let is_for_anywhere = action.heard == Heard::Anywhere || action.id == "palette";
                for key in action.shortcuts() {
                    if is_for_anywhere || key.key == Key::Escape {
                        continue;
                    }
                    if is_heard_behind(&mut harness, key) {
                        heard.push(action.id);
                    }
                    assert!(is_open(harness.state()), "{} closed it", action.id);
                }
            }
            assert_eq!(heard, [""; 0], "heard behind {}", feature.name);
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn escape_closes_what_is_on_top_and_nothing_else() {
        let mut harness = window(vec2(1360.0, 860.0), egui::Theme::Dark);
        harness.run_steps(3);
        harness.state_mut().open_in_column(&crate::inspect::COLUMN);
        harness.state_mut().browse_projects();
        harness.run_steps(4);
        harness.key_press(Key::F1);
        harness.run_steps(4);
        let is_open = |harness: &Harness<'static, App>| {
            let app = harness.state();
            let column = app.column.is_some();
            [app.offers.is_asking(), app.projects.open, column]
        };
        let all = [
            [true, true, true],
            [false, true, true],
            [false, false, true],
            [false, false, false],
        ];
        for (n, open) in all.into_iter().enumerate() {
            assert_eq!(is_open(&harness), open, "after {n}");
            picture(&mut harness, &format!("escape-{n}.png"));
            harness.key_press(Key::Escape);
            harness.run_steps(4);
        }
    }
}
