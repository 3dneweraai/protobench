//! What a feature adds to the window, said in the file of the feature: what
//! can be asked of it, by which key, and how a report tells of it. All of
//! them are in [`FEATURES`], and what the window lists, it lists from there.
//!
//! How to add one is in `docs/adding-a-feature.md`.

use std::sync::LazyLock;

use eframe::egui::{Color32, Context, Id, Key, Modifiers, Painter, Pos2};

#[cfg(not(target_arch = "wasm32"))]
use crate::mcp::tool::Tool;
use crate::{
    app::App,
    features::FEATURES,
    text::{self, Language, tr},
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

/// One thing the window has.
#[derive(Debug)]
pub(crate) struct Feature {
    /// What its file is called. The tests keep them in order by it.
    #[cfg_attr(not(test), expect(dead_code))]
    name: &'static str,
    actions: &'static [Action],
    places: &'static [(&'static str, &'static str)],
    shows: &'static [Shows],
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

/// The ones the palette has.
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

    use super::*;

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
}
