//! The palette: one field, over everything, that finds what the window can
//! do and the parts there are, and does it or takes them in hand.
//!
//! Ctrl+K opens it from anywhere, Command+K on a Mac. What can be asked for
//! is every action there is, from [`crate::feature`], and how near each is to
//! what was typed is in [`find`].

mod find;
mod places;
#[cfg(test)]
pub(crate) mod tests;

use eframe::egui::{
    self, Align, Align2, Color32, Context, CornerRadius, Event, Id, Key, Modal, Modifiers, Popup,
    Rect, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2,
    pos2, text::LayoutJob, vec2,
};
use protobench_project::{Kind, Part};
use protobench_publish::Repository;
use protobench_view::Thing;

use crate::{
    Example,
    app::{App, NARROW},
    feature::{self, Action, Feature, Heard, Section, Shortcut, Sign},
    files::one_line,
    gallery::{Sort, Whose},
    guide, library, projects, shelf, store,
    text::{self, Language, describe, tr},
    theme::{self, Glass, Tokens, icon},
};
use find::{Called, Wanted};

/// How large it is in a window with room for it, and how much of the window
/// it leaves around it.
const SIZE: Vec2 = vec2(640.0, 492.0);
const AROUND: f32 = 96.0;
/// The window is a small one under this: it goes from side to side there, at
/// the top, clear of the keyboard a phone has on its screen.
const SMALL: Vec2 = vec2(700.0, 480.0);
/// How tall the field is, and what is under the list.
const FIELD: f32 = 58.0;
const FOOTER: f32 = 36.0;
/// How wide what tells an action from a part is.
const LABEL: f32 = 76.0;
/// How many lines a search finds at most.
const MOST: usize = 40;
/// How many letters can be typed.
const LONGEST: usize = 80;
/// How many of the things done last are remembered.
const USED: usize = 12;

/// The key that opens it.
const SHORTCUT: Shortcut = Shortcut::new(Modifiers::COMMAND, Key::K);

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("palette").actions(ACTIONS);

const ACTIONS: &[Action] = &[Action::new(
    "palette",
    Section::Window,
    ["Search everything", "Buscar tudo"],
    "",
    Sign::Icon(icon::SEARCH),
    App::open_palette,
)
.key(SHORTCUT.modifiers, SHORTCUT.key)
.heard(Heard::Itself)
.unlisted()];

/// All that what is found comes from: with the same of it, the same is found.
#[derive(Debug, PartialEq)]
struct Sought {
    query: String,
    spoken: Language,
    /// How many projects of one's own came.
    projects: usize,
    /// What is on the bench, which may change under it: a project that was
    /// asked for comes, or an assistant builds.
    parts: Vec<Part>,
}

/// A menu of the title bar that is asked for from here. It opens under its
/// own button, the next time that is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Door {
    Examples,
    Github,
    Assistant,
}

/// What a line of the list does when it is chosen.
#[derive(Debug, Clone)]
enum Choice {
    Act(&'static Action),
    /// Takes a part in hand, to be put down.
    Take(Kind),
    /// Tells how a part is wired.
    Read(Kind),
    /// Goes to the part of the bench of that `id`.
    See(String),
    /// Puts an example on the bench.
    Open(&'static Example),
    /// Opens a project that is on GitHub.
    Visit(Repository),
}

impl Choice {
    /// What it is remembered by.
    fn id(&self) -> String {
        let written = |kind: &Kind| serde_json::to_string(kind).unwrap_or_default();
        match self {
            Self::Act(action) => action.id.to_owned(),
            Self::Take(kind) => format!("{PART}{}", written(kind)),
            Self::Read(kind) => format!("{GUIDE}{}", written(kind)),
            Self::See(id) => format!("{BENCH}{id}"),
            // Some have the same program: the name is what tells them apart.
            Self::Open(example) => format!("{EXAMPLE}{}", example.name[0]),
            Self::Visit(at) => format!("{PROJECT}{at}"),
        }
    }

    /// The one that was remembered so, while there still is one.
    fn read(id: &str) -> Option<Self> {
        let kind = |written: &str| {
            let kind: Kind = serde_json::from_str(written).ok()?;
            kind.check().is_ok().then_some(kind)
        };
        if let Some(part) = id.strip_prefix(PART) {
            kind(part).map(Self::Take)
        } else if let Some(part) = id.strip_prefix(GUIDE) {
            kind(part).map(Self::Read)
        } else if let Some(name) = id.strip_prefix(EXAMPLE) {
            let mut examples = places::examples().iter();
            let example = examples.find(|example| example.name[0] == name);
            example.map(Self::Open)
        } else if let Some(at) = id.strip_prefix(PROJECT) {
            Repository::parse(at).ok().map(Self::Visit)
        } else {
            feature::action(id).map(Self::Act)
        }
    }

    /// Whether it is there to be asked for again another day: a part of the
    /// bench goes with its project.
    fn is_kept(&self) -> bool {
        !matches!(self, Self::See(_))
    }

    /// What it is called.
    fn name(&self) -> String {
        match *self {
            Self::Read(kind) => places::guide_name(kind),
            Self::See(ref id) => id.clone(),
            Self::Open(example) => {
                let [english, portuguese] = example.name;
                tr(english, portuguese).to_owned()
            }
            Self::Visit(ref at) => at.name.clone(),
            Self::Act(action) => action.called().0.to_owned(),
            // The usual one is called what it is in the list of parts.
            Self::Take(kind) if library::kinds().contains(&kind) => match kind {
                Kind::Led { .. } => library::called(kind),
                kind => library::title(kind),
            },
            Self::Take(kind) => describe(kind),
        }
    }

    /// What sort of thing it is.
    fn sort(&self) -> &'static str {
        match self {
            Self::Act(_) => tr("Action", "Ação"),
            Self::Take(_) => tr("Part", "Componente"),
            Self::Read(_) => tr("Guide", "Guia"),
            Self::See(_) => tr("On the bench", "Na bancada"),
            Self::Open(_) => tr("Example", "Exemplo"),
            Self::Visit(_) => tr("Project", "Projeto"),
        }
    }

    /// Why it cannot be done now.
    fn stop(&self, app: &App) -> Option<&'static str> {
        match self {
            Self::Act(action) => (action.stop)(app),
            _ => None,
        }
    }

    fn is_on(&self, app: &App) -> bool {
        matches!(self, Self::Act(action) if (action.on)(app))
    }
}

/// What the id of each sort of thing starts with. No action is called so.
const PART: &str = "part:";
const GUIDE: &str = "guide:";
const BENCH: &str = "bench:";
const EXAMPLE: &str = "example:";
const PROJECT: &str = "project:";

/// A line of the list that can be chosen.
#[derive(Debug, Clone)]
struct Item {
    choice: Choice,
    name: String,
    /// The letters of the name that were typed.
    marks: Vec<usize>,
}

impl Item {
    fn of(choice: Choice) -> Self {
        Self {
            name: choice.name(),
            choice,
            marks: Vec::new(),
        }
    }
}

/// A line of the list.
#[derive(Debug, Clone)]
enum Line {
    Title(&'static str),
    Item(Item),
}

/// What the keys ask of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    Choose,
    Leave,
}

impl Step {
    fn of(key: Key) -> Option<Self> {
        Some(match key {
            Key::ArrowUp => Self::Up,
            Key::ArrowDown => Self::Down,
            Key::PageUp => Self::PageUp,
            Key::PageDown => Self::PageDown,
            Key::Home => Self::First,
            Key::End => Self::Last,
            Key::Enter => Self::Choose,
            Key::Escape => Self::Leave,
            _ => return None,
        })
    }

    /// Where it goes from a line, among that many of them, of which a page
    /// shows so many. Past the end is the start again, a line at a time.
    fn from(self, at: usize, count: usize, page: usize) -> usize {
        let last = count.saturating_sub(1);
        match self {
            Self::Up => at.checked_sub(1).unwrap_or(last),
            Self::Down if at >= last => 0,
            Self::Down => at + 1,
            Self::PageUp => at.saturating_sub(page.max(1)),
            Self::PageDown => at.saturating_add(page.max(1)).min(last),
            Self::First => 0,
            Self::Last => last,
            Self::Choose | Self::Leave => at,
        }
    }
}

/// The palette, and what is typed in it.
#[derive(Debug, Default)]
pub(crate) struct Palette {
    pub(crate) open: bool,
    query: String,
    lines: Vec<Line>,
    /// What the lines are for.
    of: Option<Sought>,
    /// Which of the items the keys are at.
    cursor: usize,
    /// Whether the keys brought it there: it is kept in sight then.
    walked: bool,
    /// Whether the list is to show from its start.
    from_the_top: bool,
    /// How many items a page has.
    page: usize,
    /// What the keys asked for in this frame. It is done once what was typed
    /// with them is in.
    steps: Vec<Step>,
    /// What was being typed into before.
    before: Option<Id>,
    /// What is to have the keyboard again, now that it is closed.
    owed: Option<Id>,
    /// What was done from here, the last first.
    used: Vec<String>,
    door: Option<Door>,
}

impl Palette {
    /// As it was left last time.
    pub(crate) fn kept() -> Self {
        Self {
            used: store::load_palette(),
            ..Self::default()
        }
    }

    /// Whether the keys are its own: while it is open, and until what was
    /// being typed into has them again.
    pub(crate) fn has_the_keys(&self) -> bool {
        self.open || self.owed.is_some()
    }

    /// Asks for a menu of the title bar.
    pub(crate) fn open_door(&mut self, door: Door) {
        self.door = Some(door);
    }

    /// Whether that menu was asked for. It is only told once.
    pub(crate) fn asks_for(&mut self, door: Door) -> bool {
        let is_it = self.door == Some(door);
        if is_it {
            self.door = None;
        }
        is_it
    }

    fn items(&self) -> impl Iterator<Item = &Item> {
        self.lines.iter().filter_map(|line| match line {
            Line::Item(item) => Some(item),
            Line::Title(_) => None,
        })
    }

    /// Remembers what was done, before the others.
    fn remember(&mut self, id: String) {
        self.used.retain(|other| *other != id);
        self.used.insert(0, id);
        self.used.truncate(USED);
        store::save_palette(&self.used);
    }
}

/// What was used last, as it was kept: without what is not a list of names.
pub(crate) fn read_used(kept: &serde_json::Value) -> Vec<String> {
    let used = kept.as_array().into_iter().flatten();
    let used = used.filter_map(|id| id.as_str());
    used.take(USED).map(str::to_owned).collect()
}

/// The button of the bar of the tools that opens it. It tells of the key.
fn button_name(is_mac: bool) -> &'static str {
    if is_mac {
        tr("Search everything (⌘K)", "Buscar tudo (⌘K)")
    } else {
        tr("Search everything (Ctrl+K)", "Buscar tudo (Ctrl+K)")
    }
}

impl App {
    /// The button that opens the palette.
    pub(crate) fn palette_button(&mut self, ui: &mut Ui) {
        let name = button_name(ui.ctx().os().is_mac());
        if theme::icon_button(ui, icon::SEARCH, name, false).clicked() {
            self.open_palette(ui.ctx());
        }
    }

    /// The key that opens it, whatever has the keyboard; and with it open,
    /// every key there is: what moves in the list is taken note of, what
    /// edits a line of text goes on to it, and no other key does anything.
    pub(crate) fn palette_keys(&mut self, ctx: &Context) {
        let mut asked = false;
        ctx.input_mut(|i| {
            i.events.retain(|event| {
                let Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                let is_ours = *key == SHORTCUT.key && modifiers.matches_exact(SHORTCUT.modifiers);
                asked |= is_ours && !repeat;
                !is_ours
            });
        });
        if asked && self.palette.open {
            self.close_palette(ctx, true);
        } else if asked {
            self.open_palette(ctx);
        }
        if !self.palette.open {
            self.give_back(ctx);
            return;
        }
        let steps = &mut self.palette.steps;
        ctx.input_mut(|i| {
            i.events.retain(|event| {
                let Event::Key { key, pressed, .. } = event else {
                    return true;
                };
                if let Some(step) = Step::of(*key) {
                    if *pressed {
                        steps.push(step);
                    }
                    return false;
                }
                matches!(
                    key,
                    Key::Backspace
                        | Key::Delete
                        | Key::ArrowLeft
                        | Key::ArrowRight
                        | Key::A
                        | Key::Y
                        | Key::Z
                )
            });
        });
    }

    /// Opens it with nothing typed. What was in hand goes back where it was.
    fn open_palette(&mut self, ctx: &Context) {
        Popup::close_all(ctx);
        self.projects.open = false;
        self.close_versions();
        self.held = None;
        self.grabbed = None;
        self.group.frame = None;
        if self.carry.take().is_some() {
            self.renderer.set_ghost(&self.gpu.device, None);
        }
        let palette = &mut self.palette;
        palette.open = true;
        palette.query.clear();
        palette.of = None;
        palette.steps.clear();
        palette.door = None;
        let owed = palette.owed.take();
        palette.before = owed.or_else(|| ctx.memory(egui::Memory::focused));
        self.want_own_projects();
    }

    /// Puts it away. What was being typed into has the keyboard again, when
    /// nothing was chosen.
    fn close_palette(&mut self, ctx: &Context, goes_back: bool) {
        self.palette.open = false;
        self.palette.steps.clear();
        self.palette.owed = self.palette.before.take().filter(|_| goes_back);
        ctx.memory_mut(|memory| {
            if let Some(now) = memory.focused() {
                memory.surrender_focus(now);
            }
        });
        ctx.request_repaint();
    }

    /// Gives the keyboard back to what had it. In the frame after the last
    /// one of the palette the window still counts as under it, and nothing
    /// there can be typed into: it waits for that one to pass.
    fn give_back(&mut self, ctx: &Context) {
        if self.palette.owed.is_none() {
            return;
        }
        if ctx.memory(|memory| memory.top_modal_layer().is_some()) {
            ctx.request_repaint();
        } else if let Some(owed) = self.palette.owed.take() {
            ctx.memory_mut(|memory| memory.request_focus(owed));
        }
    }

    /// Does what a line of the list is for.
    fn choose_from_palette(&mut self, ctx: &Context, choice: Choice) {
        if choice.is_kept() {
            self.palette.remember(choice.id());
        }
        self.close_palette(ctx, false);
        match choice {
            Choice::Act(action) => (action.act)(self, ctx),
            Choice::Take(kind) => {
                self.clear_the_bench();
                self.pick_up(kind, true);
            }
            Choice::Read(kind) => {
                self.clear_the_bench();
                self.tell_how_to_wire(kind);
            }
            Choice::See(id) => {
                self.make_way();
                let parts = &self.sim.opened.project.parts;
                if let Some(part) = parts.iter().position(|part| part.id == id) {
                    self.select(vec![part]);
                    self.see_up_close(Thing::Part(part));
                }
            }
            Choice::Open(example) => {
                self.make_way();
                self.open_example(example);
            }
            Choice::Visit(at) => {
                self.make_way();
                self.open_or_ask(at);
            }
        }
    }

    /// Puts away what covers the bench of a phone, for what comes on it to be
    /// seen.
    fn make_way(&mut self) {
        self.clear_the_bench();
        if self.whole_rect.width() < NARROW {
            self.listed = false;
            self.clear_column();
        }
    }

    /// The palette over the window, while it is open.
    pub(crate) fn palette(&mut self, ctx: &Context, glass: Glass) {
        if !self.palette.open {
            return;
        }
        let whole = self.whole_rect.size();
        let is_small = whole.x < SMALL.x || whole.y < SMALL.y;
        let (size, anchor) = if is_small {
            let tall = (whole.y * 0.56).max(260.0).min(whole.y);
            (vec2(whole.x, tall), Align2::CENTER_TOP)
        } else {
            let tall = (whole.y - AROUND).min(SIZE.y);
            (vec2(SIZE.x, tall), Align2::CENTER_CENTER)
        };
        let id = Id::unique("palette");
        let shown = Modal::new(id)
            .area(Modal::default_area(id).anchor(anchor, Vec2::ZERO))
            .backdrop_color(Color32::from_black_alpha(90))
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let (sheet, _) = ui.allocate_exact_size(size, Sense::hover());
                let mut pane = sheet;
                if is_small {
                    // It comes from above: its corners up there are out of
                    // the window.
                    pane.min.y -= 24.0;
                }
                glass.sheet(ui, pane, 20);
                self.palette_sheet(ui, sheet, is_small)
            });
        if let Some(choice) = shown.inner {
            self.choose_from_palette(ctx, choice);
        } else if self.palette.open && shown.backdrop_response.clicked() {
            self.close_palette(ctx, true);
        }
    }

    /// The field and the list. Answers what was chosen.
    fn palette_sheet(&mut self, ui: &mut Ui, sheet: Rect, is_small: bool) -> Option<Choice> {
        let t = theme::of(ui);
        let field = Rect::from_min_size(sheet.min, vec2(sheet.width(), FIELD));
        if self.palette_field(ui, field) {
            self.close_palette(ui.ctx(), true);
            return None;
        }
        self.look_up();
        let line = Stroke::new(1.0, t.rule);
        ui.painter().hline(sheet.x_range(), field.bottom(), line);

        let count = self.palette.items().count();
        for step in std::mem::take(&mut self.palette.steps) {
            let at = self.palette.cursor;
            match step {
                Step::Leave => {
                    self.close_palette(ui.ctx(), true);
                    return None;
                }
                Step::Choose => {
                    let choice = self.palette.items().nth(at).map(|item| item.choice.clone());
                    let choice = choice.filter(|choice| choice.stop(self).is_none());
                    if choice.is_some() {
                        return choice;
                    }
                }
                step => {
                    self.palette.cursor = step.from(at, count, self.palette.page);
                    self.palette.walked = true;
                }
            }
        }

        let footer = if is_small { 0.0 } else { FOOTER };
        let bottom = sheet.bottom() - footer;
        let room = Rect::from_min_max(
            pos2(sheet.left(), field.bottom() + 1.0),
            pos2(sheet.right(), bottom),
        );
        let builder = UiBuilder::new().max_rect(room);
        let chosen = ui.scope_builder(builder, |ui| {
            ui.set_clip_rect(room.intersect(ui.clip_rect()));
            self.palette_list(ui, room, is_small)
        });
        if !is_small {
            ui.painter().hline(sheet.x_range(), bottom, line);
            let foot = Rect::from_min_max(pos2(sheet.left(), bottom), sheet.max);
            keys_told(ui, t, foot);
        }
        chosen.inner
    }

    /// Where it is typed, and the button that closes it. Answers whether
    /// that was pressed.
    fn palette_field(&mut self, ui: &mut Ui, rect: Rect) -> bool {
        let t = theme::of(ui);
        let sign = rect.left_center() + vec2(27.0, 0.0);
        let (middle, font) = (Align2::CENTER_CENTER, theme::icons(19.0));
        ui.painter()
            .text(sign, middle, icon::SEARCH, font, t.ink_dim);
        let inside = Rect::from_min_max(
            pos2(rect.left() + 50.0, rect.top()),
            pos2(rect.right() - 52.0, rect.bottom()),
        );
        let hint = if rect.width() > 460.0 {
            tr(
                "Search for a part, a project, or anything to do",
                "Busque um componente, um projeto ou o que quiser fazer",
            )
        } else {
            tr("A part, or anything to do", "Componente ou ação")
        };
        let id = Id::unique("search everything");
        let hint = RichText::new(hint).color(t.ink_faint);
        let text = TextEdit::singleline(&mut self.palette.query)
            .id(id)
            .font(theme::regular(17.0))
            .char_limit(LONGEST)
            .hint_text(hint)
            .align(Align2::LEFT_CENTER)
            .desired_width(inside.width())
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO);
        // Nothing else here takes the keyboard. It is asked for before the
        // field is drawn, for what is typed in this very frame to go in it.
        if !ui.memory(|memory| memory.has_focus(id)) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        let edit = ui.put(inside, text);
        let name = tr("Search everything", "Buscar tudo");
        edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
        let at = pos2(rect.right() - 29.0, rect.center().y);
        let place = Rect::from_center_size(at, Vec2::splat(30.0));
        let builder = UiBuilder::new().max_rect(place);
        let close = ui.scope_builder(builder, |ui| {
            theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false)
        });
        close.inner.clicked()
    }

    /// Finds what was typed, when that changed since the last time.
    fn look_up(&mut self) {
        let query = self.palette.query.trim();
        let spoken = text::language();
        // The projects come from GitHub while it is open.
        let mine = self.github.shelf.view(Whose::Mine, "", Sort::Recent);
        let mine = mine
            .cards
            .iter()
            .filter(|card| card.sheet.is_some())
            .count();
        let parts = &self.sim.opened.project.parts;
        let of = self.palette.of.as_ref();
        let is_same = of.is_some_and(|of| of.query == query && of.spoken == spoken);
        if is_same && of.is_some_and(|of| of.projects == mine && of.parts == *parts) {
            return;
        }
        let at = self.palette.items().nth(self.palette.cursor);
        let at = at.map(|item| item.choice.id()).filter(|_| is_same);
        let query = query.to_owned();
        let parts = parts.clone();
        let wanted = Wanted::of(&query);
        self.palette.lines = if wanted.is_empty() {
            self.lines_of_all()
        } else {
            self.lines_found(&query, &wanted)
        };
        self.palette.of = Some(Sought {
            query,
            spoken,
            projects: mine,
            parts,
        });
        if let Some(at) = at {
            // More of the same: the keys stay at what they were at, and it
            // stays in sight.
            let place = self.palette.items().position(|item| item.choice.id() == at);
            let place = place.unwrap_or(0);
            self.palette.walked |= place != self.palette.cursor;
            self.palette.cursor = place;
            return;
        }
        self.palette.cursor = 0;
        self.palette.walked = false;
        self.palette.from_the_top = true;
    }

    /// What there is before anything is typed: what was used last, what is
    /// likely to be wanted now, and then every action, with its key.
    fn lines_of_all(&self) -> Vec<Line> {
        let can = |choice: &Choice| choice.stop(self).is_none();
        let used = self.palette.used.iter();
        let used = used.filter_map(|id| Choice::read(id)).filter(can);
        let used: Vec<Choice> = used.take(4).collect();
        let is_used = |choice: &Choice| {
            let id = choice.id();
            used.iter().any(|other| other.id() == id)
        };
        // What can be done to a part is only there with one selected.
        let likely = feature::suggested().iter().copied().map(Choice::Act);
        let likely = likely.filter(|choice| can(choice) && !is_used(choice));
        let likely: Vec<Choice> = likely.take(6).collect();

        let mut lines = Vec::new();
        let mut told = Vec::new();
        for (title, choices) in [
            (tr("Used last", "Usados por último"), used),
            (tr("Suggested", "Sugestões"), likely),
        ] {
            if !choices.is_empty() {
                lines.push(Line::Title(title));
            }
            for choice in choices {
                told.push(choice.id());
                lines.push(Line::Item(self.item_of(choice)));
            }
        }
        for section in Section::ALL {
            let of = feature::listed().filter(|action| action.section == section);
            let of = of.filter(|action| !told.iter().any(|id| id == action.id));
            let mut of = of.peekable();
            if of.peek().is_some() {
                lines.push(Line::Title(section.title()));
            }
            lines.extend(of.map(|action| Line::Item(Item::of(Choice::Act(action)))));
        }
        lines
    }

    /// What is found by what was typed, the nearest first; or what is called
    /// something like it.
    fn lines_found(&self, query: &str, wanted: &Wanted) -> Vec<Line> {
        let mut found = actions_found(wanted);
        found.extend(parts_found(query, wanted));
        found.extend(places::bench_found(self, query, wanted));
        found.extend(places::examples_found(wanted));
        found.extend(places::projects_found(self, wanted));
        found.extend(places::guides_found(query));
        for (score, item) in &mut found {
            let id = item.choice.id();
            let mut used = self.palette.used.iter().take(8);
            if let Some(ago) = used.position(|used| *used == id) {
                // The last one of all counts the most.
                *score += 8 - i32::try_from(ago).unwrap_or(8);
            }
            if item.choice.stop(self).is_some() {
                *score -= 4;
            }
        }
        // With a part that is surely the one, how to wire it.
        let nearest = |(score, item): &&(i32, Item)| (-score, item.name.chars().count());
        let best = found.iter().min_by_key(nearest);
        if let Some((score, item)) = best
            && let Choice::Take(kind) = item.choice
            && *score >= 80
        {
            let guide = (score - 1, places::guide_of(kind, wanted));
            found.push(guide);
        }
        let mut lines: Vec<Line> = ranked(found).into_iter().map(Line::Item).collect();
        if lines.is_empty() {
            let near = library::nearest(query).into_iter();
            let near = near.map(|entry| Line::Item(Item::of(Choice::Take(entry.kind))));
            lines.extend(near);
            if !lines.is_empty() {
                let title = tr("Perhaps one of these", "Talvez um destes");
                lines.insert(0, Line::Title(title));
            }
        }
        lines
    }

    /// The part of the bench a line is of.
    fn part_of(&self, choice: &Choice) -> Option<&Part> {
        let Choice::See(id) = choice else {
            return None;
        };
        let mut parts = self.sim.opened.project.parts.iter();
        parts.find(|part| part.id == *id)
    }

    /// A line of something, by the name it has now.
    fn item_of(&self, choice: Choice) -> Item {
        let mut item = Item::of(choice);
        if let Choice::Visit(at) = &item.choice {
            let mine = self.github.shelf.view(Whose::Mine, "", Sort::Recent);
            let mut cards = mine.cards.into_iter();
            let sheet = cards.find(|card| card.found.repository == *at);
            if let Some(sheet) = sheet.and_then(|card| card.sheet) {
                item.name = sheet.name;
            }
        }
        item
    }

    /// The lines, to go through and to choose from.
    fn palette_list(&mut self, ui: &mut Ui, room: Rect, is_small: bool) -> Option<Choice> {
        let t = theme::of(ui);
        let tall = if is_small { 54.0 } else { 40.0 };
        let palette = &mut self.palette;
        let is_from_the_top = std::mem::take(&mut palette.from_the_top);
        let walked = std::mem::take(&mut palette.walked);
        // As many as show whole, but one, which is where the next page starts.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let whole = (room.height() / tall).floor().max(1.0) as usize;
        palette.page = whole.saturating_sub(1).max(1);
        let lines = std::mem::take(&mut palette.lines);
        if lines.is_empty() {
            nothing_found(ui, room, self.palette.query.trim());
            return None;
        }
        let mut scroll = ScrollArea::vertical()
            .id_salt("palette lines")
            .max_height(room.height())
            .auto_shrink(false);
        if is_from_the_top {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        let moved = ui.input(|i| i.pointer.delta() != Vec2::ZERO);
        let mut chosen = None;
        scroll.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(8.0);
            let mut n = 0;
            for line in &lines {
                let item = match line {
                    Line::Title(title) => {
                        titled(ui, t, title);
                        continue;
                    }
                    Line::Item(item) => item,
                };
                let row = Row {
                    item,
                    stop: item.choice.stop(self),
                    is_on: item.choice.is_on(self),
                    is_at: self.palette.cursor == n,
                    is_small,
                };
                let response = self.palette_row(ui, t, &row, tall);
                if response.hovered() && moved {
                    self.palette.cursor = n;
                }
                if walked && row.is_at {
                    // With the title over it, for the first one.
                    let over = if n == 0 { 40.0 } else { 8.0 };
                    let mut rect = response.rect;
                    rect.min.y -= over;
                    rect.max.y += 8.0;
                    let at_once = egui::style::ScrollAnimation::none();
                    ui.scroll_to_rect_animation(rect, None, at_once);
                }
                if response.clicked() {
                    self.palette.cursor = n;
                    if row.stop.is_none() {
                        chosen = Some(item.choice.clone());
                    }
                }
                n += 1;
            }
            ui.add_space(8.0);
        });
        self.palette.lines = lines;
        chosen
    }

    /// One line that can be chosen.
    fn palette_row(&self, ui: &mut Ui, t: Tokens, row: &Row<'_>, tall: f32) -> egui::Response {
        let Row { item, stop, .. } = *row;
        let size = vec2(ui.available_width(), tall);
        // It takes no focus: that stays in the field.
        let (whole, response) = ui.allocate_exact_size(size, Sense::CLICK);
        let sort = item.choice.sort();
        response.widget_info(|| {
            let name = match stop {
                Some(why) => format!("{}, {sort}, {why}", item.name),
                None => format!("{}, {sort}", item.name),
            };
            egui::WidgetInfo::selected(egui::Role::Button, stop.is_none(), row.is_at, name)
        });
        if !ui.is_rect_visible(whole) {
            return response;
        }
        let rect = whole.shrink2(vec2(8.0, 0.0));
        let fill = if row.is_at {
            t.accent_soft
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 10.0, fill);

        // Its sign, or its picture.
        let side = if row.is_small { 34.0 } else { 28.0 };
        let middle = pos2(rect.left() + 10.0 + side / 2.0, rect.center().y);
        let plate = Rect::from_center_size(middle, Vec2::splat(side));
        let ink = match (stop, row.is_at) {
            (Some(_), _) => t.ink_faint,
            (None, true) => t.accent,
            (None, false) => t.ink_dim,
        };
        let part = self.part_of(&item.choice);
        let sign = match item.choice {
            Choice::Act(action) => Ok(action.sign),
            Choice::Read(_) => Ok(Sign::Icon(icon::WIRE)),
            Choice::Open(_) => Ok(Sign::Icon(icon::EXAMPLE)),
            Choice::Visit(_) => Ok(Sign::Drawn(projects::tiles)),
            Choice::Take(kind) => Err(Some(kind)),
            Choice::See(_) => Err(part.map(|part| part.kind)),
        };
        match sign {
            Ok(sign) => {
                ui.painter().rect_filled(plate, 8.0, t.inset);
                signed(ui, sign, middle, ink);
            }
            Err(kind) => {
                let picture = kind.map(library::picture_of);
                let picture = picture.and_then(|picture| self.portraits.get(picture));
                if let Some(picture) = picture {
                    shelf::plate(ui, t, plate, *picture);
                }
            }
        }
        let left = plate.right() + 12.0;
        let mut right = rect.right() - 12.0;
        let detail = match (stop, &item.choice) {
            (Some(why), _) => why.to_owned(),
            (None, Choice::Take(kind)) => library::entry(*kind).hint.to_owned(),
            (None, Choice::Open(example)) => {
                let [english, portuguese] = example.about;
                tr(english, portuguese).to_owned()
            }
            (None, Choice::Visit(at)) => at.to_string(),
            // One with no name of its own is called what it is already.
            (None, Choice::See(_)) => part
                .filter(|part| part.name.is_some())
                .map_or_else(String::new, |part| describe(part.kind)),
            (None, Choice::Act(_) | Choice::Read(_)) => String::new(),
        };

        if row.is_small {
            if row.is_on {
                check(ui, pos2(right - 8.0, rect.center().y), t.accent);
                right -= 26.0;
            }
            let name = named(ui, t, row, 14.5, right - left);
            let under = if detail.is_empty() {
                sort.to_owned()
            } else {
                format!("{sort} · {detail}")
            };
            let font = theme::regular(11.5);
            let under = one_line(ui, &under, font, t.ink_dim, right - left);
            let both = name.size().y + 2.0 + under.size().y;
            let top = rect.center().y - both / 2.0;
            let second = top + name.size().y + 2.0;
            ui.painter().galley(pos2(left, top), name, t.ink);
            ui.painter().galley(pos2(left, second), under, t.ink_dim);
            return response;
        }

        let font = theme::regular(11.5);
        let at = pos2(right, rect.center().y);
        ui.painter()
            .text(at, Align2::RIGHT_CENTER, sort, font, t.ink_faint);
        right -= LABEL;
        if let Choice::Act(action) = item.choice
            && let Some(shortcut) = action.shortcut()
        {
            let keys = shortcut.caps(ui.ctx().os().is_mac());
            right = caps(ui, t, &keys, right, rect.center().y) - 10.0;
        }
        if row.is_on {
            check(ui, pos2(right - 8.0, rect.center().y), t.accent);
            right -= 26.0;
        }
        let name = named(ui, t, row, 13.5, right - left);
        let top = rect.center().y - name.size().y / 2.0;
        let after = left + name.size().x + 12.0;
        ui.painter().galley(pos2(left, top), name, t.ink);
        if !detail.is_empty() && right - after > 60.0 {
            let font = theme::regular(12.0);
            let detail = one_line(ui, &detail, font, t.ink_dim, right - after);
            let top = rect.center().y - detail.size().y / 2.0 + 0.5;
            ui.painter().galley(pos2(after, top), detail, t.ink_dim);
        }
        response
    }
}

/// What is told of a line where it is drawn.
#[derive(Debug, Clone, Copy)]
struct Row<'a> {
    item: &'a Item,
    /// Why it cannot be done now.
    stop: Option<&'static str>,
    is_on: bool,
    /// Whether the keys are at it.
    is_at: bool,
    is_small: bool,
}

/// What was found, the nearest first, without what is only faintly like it
/// when there is better.
fn ranked(mut found: Vec<(i32, Item)>) -> Vec<Item> {
    find::sift(&mut found, |(score, _)| *score);
    // Of two that are as near, the one that says no more than was asked; and
    // then the order they come in.
    found.sort_by_key(|(score, item)| (-score, item.name.chars().count()));
    found.truncate(MOST);
    found.into_iter().map(|(_, item)| item).collect()
}

/// The actions that were typed, and how near each one is.
fn actions_found(wanted: &Wanted) -> Vec<(i32, Item)> {
    let near = |action: &'static Action| {
        let (name, other) = action.called();
        let near = wanted.near(Called {
            name,
            other,
            more: action.more,
            hint: "",
            about: "",
        })?;
        let mut item = Item::of(Choice::Act(action));
        item.marks = near.marks;
        Some((near.score, item))
    };
    feature::listed().filter_map(near).collect()
}

/// The parts that were typed: by name, by other words for them, by what they
/// do, and by value and color as the list of parts finds them.
fn parts_found(query: &str, wanted: &Wanted) -> Vec<(i32, Item)> {
    let mut found: Vec<(i32, Item)> = Vec::new();
    let all = library::all();
    for entry in all.iter().flat_map(|(_, entries)| entries) {
        let hint = library::hints(entry.kind).join(" ");
        let about = guide::what(entry.kind).join(" ");
        let near = wanted.near(Called {
            name: &entry.name,
            other: "",
            more: library::words(entry.kind),
            hint: &hint,
            about: &about,
        });
        if let Some(near) = near {
            let mut item = Item::of(Choice::Take(entry.kind));
            item.marks = near.marks;
            found.push((near.score, item));
        }
    }
    let named = found.iter().any(|(score, _)| *score >= 70);
    // `470` alone may be many things: `470 Ω` is not.
    let is_bare = query.bytes().all(|byte| byte.is_ascii_digit());
    for entry in library::find(query) {
        let is_it = |item: &Item| matches!(item.choice, Choice::Take(kind) if kind == entry.kind);
        let known = found.iter_mut().find(|(_, item)| is_it(item));
        let is_valued = entry.name != library::entry(entry.kind).name;
        let score = match entry.kind {
            _ if !is_valued => 45,
            Kind::Led { .. } => 88,
            _ if named || is_bare => 56,
            _ => 92,
        };
        // It says which one it is.
        let name = entry.name;
        let marks = wanted.near(Called {
            name: &name,
            other: "",
            more: "",
            hint: "",
            about: "",
        });
        let marks = marks.map(|near| near.marks).unwrap_or_default();
        if let Some((before, item)) = known {
            *before = score.max(*before);
            if is_valued {
                (item.name, item.marks) = (name, marks);
            }
        } else {
            let choice = Choice::Take(entry.kind);
            let item = Item {
                choice,
                name,
                marks,
            };
            found.push((score, item));
        }
    }
    if found.is_empty() {
        found = parts_of_a_value(wanted);
    }
    found
}

/// The parts that are told by a value and by other words, in any order:
/// `resistor 10k`, `100n ceramic`.
fn parts_of_a_value(wanted: &Wanted) -> Vec<(i32, Item)> {
    let mut found = Vec::new();
    for (value, others) in wanted.apart() {
        for entry in library::find(&value) {
            if entry.name == library::entry(entry.kind).name {
                continue;
            }
            let near = others.near(Called {
                name: &entry.name,
                other: "",
                more: library::words(entry.kind),
                hint: "",
                about: "",
            });
            if let Some(near) = near {
                let choice = Choice::Take(entry.kind);
                let item = Item {
                    choice,
                    name: entry.name,
                    marks: near.marks,
                };
                found.push((near.score, item));
            }
        }
    }
    found
}

/// The title of what comes under it.
fn titled(ui: &mut Ui, t: Tokens, title: &str) {
    let size = vec2(ui.available_width(), 30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let at = rect.left_bottom() + vec2(20.0, -7.0);
    let font = theme::bold(11.0);
    ui.painter()
        .text(at, Align2::LEFT_BOTTOM, title, font, t.ink_faint);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, title));
}

/// The name of a line, with the letters that were typed told from the
/// others.
fn named(ui: &Ui, t: Tokens, row: &Row<'_>, size: f32, wide: f32) -> std::sync::Arc<egui::Galley> {
    let plain = if row.stop.is_some() {
        t.ink_faint
    } else {
        t.ink
    };
    let marked = if row.stop.is_some() {
        t.ink_dim
    } else {
        t.accent
    };
    let mut job = LayoutJob::default();
    for (n, letter) in row.item.name.chars().enumerate() {
        let is_marked = row.item.marks.binary_search(&n).is_ok();
        let (font, ink) = if is_marked {
            (theme::bold(size), marked)
        } else {
            (theme::medium(size), plain)
        };
        let mut text = [0; 4];
        let text = letter.encode_utf8(&mut text);
        job.append(text, 0.0, egui::TextFormat::simple(font, ink));
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(wide.max(20.0));
    ui.painter().layout_job(job)
}

/// The sign of an action, around a point.
fn signed(ui: &Ui, sign: Sign, middle: egui::Pos2, ink: Color32) {
    let center = Align2::CENTER_CENTER;
    match sign {
        Sign::Icon(icon) => {
            ui.painter()
                .text(middle, center, icon, theme::icons(16.0), ink);
        }
        Sign::Drawn(draw) => {
            // Drawn for the buttons of the bars, which are a little larger.
            draw(ui.painter(), middle, ink);
        }
        Sign::Word(word) => {
            let size = match word.chars().count() {
                0..=2 => 11.0,
                3 => 10.0,
                _ => 8.5,
            };
            ui.painter()
                .text(middle, center, word, theme::bold(size), ink);
        }
    }
}

/// What tells that something is on.
fn check(ui: &Ui, middle: egui::Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let line = vec![at(-5.0, 0.2), at(-1.6, 3.6), at(5.0, -3.6)];
    ui.painter().add(Shape::line(line, Stroke::new(1.8, ink)));
}

/// Keys as they are on a keyboard, side by side, the last one ending at
/// `right`. Answers where the first one starts.
fn caps(ui: &Ui, t: Tokens, caps: &[&str], right: f32, middle: f32) -> f32 {
    let mut right = right;
    for cap in caps.iter().rev() {
        let font = theme::medium(11.0);
        let text = ui
            .painter()
            .layout_no_wrap((*cap).to_owned(), font, t.ink_dim);
        let wide = (text.size().x + 12.0).max(22.0);
        let center = pos2(right - wide / 2.0, middle);
        let place = Rect::from_center_size(center, vec2(wide, 20.0));
        let edge = Stroke::new(1.0, t.rule_strong);
        ui.painter().rect(
            place,
            CornerRadius::same(5),
            t.raised,
            edge,
            StrokeKind::Inside,
        );
        ui.painter()
            .galley(center - text.size() / 2.0, text, t.ink_dim);
        right -= wide + 4.0;
    }
    right + 4.0
}

/// What the keys do, under the list.
fn keys_told(ui: &Ui, t: Tokens, rect: Rect) {
    let is_mac = ui.ctx().os().is_mac();
    let middle = rect.center().y;
    // The last one first, for they are drawn from the right.
    let told: [(&[&str], &str); 3] = [
        (&["Esc"], tr("closes", "fecha")),
        (&["Enter"], tr("chooses", "escolhe")),
        (&["↑", "↓"], tr("move", "andam")),
    ];
    let word = |right: f32, text: &str| {
        let font = theme::regular(11.5);
        let at = pos2(right, middle);
        let align = Align2::RIGHT_CENTER;
        ui.painter().text(at, align, text, font, t.ink_faint).left()
    };
    let mut right = rect.right() - 20.0;
    for (keys, does) in told {
        let left = word(right, does);
        right = caps(ui, t, keys, left - 6.0, middle) - 16.0;
    }
    // And on the other side, where it is opened from.
    let keys = SHORTCUT.caps(is_mac);
    let font = theme::medium(11.0);
    let wide = |cap: &&str| {
        let text = (**cap).to_owned();
        let text = ui.painter().layout_no_wrap(text, font.clone(), t.ink_dim);
        (text.size().x + 12.0).max(22.0) + 4.0
    };
    let end = rect.left() + 20.0 + keys.iter().map(wide).sum::<f32>() - 4.0;
    caps(ui, t, &keys, end, middle);
    let text = tr("opens this from anywhere", "abre isto de qualquer lugar");
    let font = theme::regular(11.5);
    let at = pos2(end + 7.0, middle);
    ui.painter()
        .text(at, Align2::LEFT_CENTER, text, font, t.ink_faint);
}

/// Nothing is called what was typed, or anything like it.
fn nothing_found(ui: &mut Ui, room: Rect, query: &str) {
    let t = theme::of(ui);
    let wide = (room.width() - 48.0).min(420.0);
    let place = Rect::from_center_size(room.center(), vec2(wide, 64.0));
    let builder = UiBuilder::new()
        .max_rect(place)
        .layout(egui::Layout::top_down(Align::Center));
    ui.scope_builder(builder, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let title = format!("{} “{query}”", tr("Nothing for", "Nada para"));
        let title = RichText::new(title).font(theme::bold(14.0)).color(t.ink);
        ui.add(egui::Label::new(title).truncate());
        let text = tr(
            "Try another word: what a part does, or what you want to do.",
            "Tente outra palavra: o que o componente faz, ou o que você quer fazer.",
        );
        let text = RichText::new(text).color(t.ink_dim);
        ui.add(egui::Label::new(text).wrap());
    });
}
