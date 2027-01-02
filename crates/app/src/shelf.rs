//! The list of parts: a shelf to look through, to search, and to take from.
//!
//! It shows as rows or as a grid of pictures, under headings that stay while
//! what is under them goes by. A card beside it tells what a part is for and
//! what it needs, before it is on the bench; asked for, it stays, and has the
//! whole guide of the part (see [`card`]).

use std::sync::Arc;

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Galley, Id, Key, Modifiers, Rect, Response, Sense,
    Stroke, StrokeKind, TextureId, Ui, Vec2, pos2, text::LayoutJob, vec2,
};
use protobench_project::Kind;
use serde_json::{Value, json};

use crate::{
    app::{App, Carry, EDGE, NARROW},
    bars::{Bar, OnBar},
    card::{self, Page, Wish},
    feature::{Action, Feature, Section, Sign},
    files,
    guide::{self, say},
    keys::hands_free,
    library::{self, Entry, Group},
    panels::portrait,
    store,
    text::tr,
    theme::{self, Glass, Tokens, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("shelf")
    .actions(ACTIONS)
    .places(&[
        ("list", "the list of parts"),
        ("part card", "the list of parts"),
        ("part guide", "the guide of a part"),
    ])
    .shows(&[("the list of parts", |app| app.listed)])
    .bar(&[
        OnBar::new("list", Bar::Project, 20)
            .when_wide()
            .lit(|app| app.listed)
            .does(|app, _| app.listed = !app.listed),
        OnBar::new("list", Bar::Views, 90)
            .when_narrow()
            .signed(|_| Sign::Icon(icon::PLUS))
            .lit(|app| app.listed)
            .does(|app, _| {
                app.listed = !app.listed;
                app.asked = None;
                if app.listed {
                    app.clear_column();
                }
            }),
    ]);

const ACTIONS: &[Action] = &[
    Action::new(
        "list",
        Section::Panels,
        ["List of parts", "Lista de componentes"],
        "catalog library sidebar panel catalogo biblioteca pecas painel lateral",
        Sign::Icon(icon::SIDEBAR),
        |app, _| {
            let shows = app.is_listed();
            app.put_away_beside();
            app.listed = !shows;
            if app.listed && app.is_narrow() {
                app.clear_column();
                app.asked = None;
            }
        },
    )
    .on(App::is_listed)
    .at(10),
    Action::new(
        "search the parts",
        Section::Panels,
        ["Search the parts", "Buscar componentes"],
        "find add component procurar achar pecas adicionar colocar",
        Sign::Icon(icon::SEARCH),
        |app, _| {
            app.put_away_beside();
            app.seek_parts();
        },
    )
    .key(Modifiers::NONE, Key::Slash)
    .at(20)
    .when(|app, ctx| hands_free(app, ctx) && !app.has_beside())
    .suggested(70),
];

/// Between what is in the panel and its edge.
const MARGIN: f32 = 12.0;
/// How tall a heading is.
const HEADING: f32 = 26.0;
/// How tall what is under the list is, with the line over it.
const FOOTER: f32 = 41.0;
/// Between two tiles.
const GAP: f32 = 6.0;
/// The narrowest a tile is.
const TILE: f32 = 78.0;
/// How long the pointer rests on a part before its card shows, in seconds.
const REST: f64 = 0.45;
/// How wide the card is.
const CARD: f32 = 344.0;
/// How tall one that stays is, at most.
const CARD_TALL: f32 = 640.0;
/// How many of the parts used last are remembered.
const USED: usize = 10;

/// What is remembered of the list between visits.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Kept {
    /// Whether it is a grid of pictures, and not rows.
    pub(crate) grid: bool,
    /// What was put on the bench, the last first.
    pub(crate) used: Vec<Kind>,
}

impl Kept {
    pub(crate) fn write(&self) -> Value {
        json!({"grid": self.grid, "used": self.used})
    }

    /// What was kept, without what is not a part, or not any more.
    pub(crate) fn read(kept: &Value) -> Self {
        let used = kept["used"].as_array().into_iter().flatten();
        let used = used
            .filter_map(|kind| serde_json::from_value::<Kind>(kind.clone()).ok())
            .filter(|kind| kind.check().is_ok())
            .take(USED);
        Self {
            grid: kept["grid"].as_bool().unwrap_or(false),
            used: used.collect(),
        }
    }
}

/// A part whose card shows.
#[derive(Debug, Clone, Copy)]
struct Card {
    kind: Kind,
    /// Where it is told of from: the row or the tile.
    from: Rect,
    /// Whether it was asked for, and stays until it is put away.
    pinned: bool,
}

/// How the list of parts is being looked through.
#[derive(Debug, Default)]
pub(crate) struct Shelf {
    pub(crate) kept: Kept,
    /// The only group that shows, when one was picked.
    group: Option<Group>,
    /// The part the keys are at, among those that show.
    cursor: Option<usize>,
    /// Whether the arrows brought it there: it is kept in sight then, and
    /// they go sideways too.
    walked: bool,
    /// What was looked for in the last frame.
    before: String,
    /// The search is to be typed into from the next frame on.
    wanted: bool,
    card: Option<Card>,
    /// What of a part is being read, in the card and in the inspector.
    page: Page,
    pub(crate) placed: Page,
    /// The parts that were read before the one in the card, to go back to.
    trail: Vec<Kind>,
    /// Where the card that stays is, over the bench.
    stands: Option<Rect>,
    /// What the pointer rests on, and since when.
    over: Option<(Kind, f64)>,
    /// The name of each part that was drawn, its card, and the words on it.
    #[cfg(test)]
    drawn: Vec<(String, Rect, Rect)>,
    /// How wide a test asks the panel to be.
    #[cfg(test)]
    wide: Option<f32>,
}

impl Shelf {
    /// As it was left last time.
    pub(crate) fn kept() -> Self {
        Self {
            kept: store::load_parts(),
            ..Self::default()
        }
    }

    /// Whether the card that stays is over that point.
    pub(crate) fn covers(&self, at: egui::Pos2) -> bool {
        self.card.is_some_and(|card| card.pinned)
            && self.stands.is_some_and(|stands| stands.contains(at))
    }
}

/// What the keys ask of the list while its search is typed into.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Down,
    Up,
    Left,
    Right,
    Pick,
}

/// Parts under a heading.
struct Shown {
    title: String,
    entries: Vec<Entry>,
}

/// How a part is drawn.
// Each of its switches is a thing of its own that is so or not.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy)]
struct Look {
    picture: TextureId,
    /// The keys are at it.
    chosen: bool,
    /// It is in hand.
    carried: bool,
    /// Its card stays.
    pinned: bool,
    /// Under a finger: nothing waits for a pointer to pass over it.
    narrow: bool,
}

/// What came of drawing a part.
struct Drawn {
    response: Response,
    /// The small button that tells about it.
    about: Option<Response>,
    /// All its words.
    words: Rect,
}

/// Words in at most so many lines, and an ellipsis when there are more.
pub(crate) fn words(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    ink: Color32,
    (width, rows): (f32, usize),
) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text.to_owned(), font, ink, width);
    job.wrap.max_rows = rows;
    ui.painter().layout_job(job)
}

/// The same words with a number and its unit held together: `5 V` is not to
/// end a line with the 5.
pub(crate) fn held(text: &str) -> String {
    const NO_BREAK: char = '\u{A0}';
    let mut held = String::with_capacity(text.len());
    let mut after_digit = false;
    for letter in text.chars() {
        held.push(if letter == ' ' && after_digit {
            NO_BREAK
        } else {
            letter
        });
        after_digit = letter.is_ascii_digit();
    }
    held
}

/// What is behind a part, by what is being done to it.
fn ground(ui: &Ui, t: Tokens, rect: Rect, response: &Response, look: Look) {
    let fill = if look.carried {
        t.accent_soft
    } else if response.is_pointer_button_down_on() {
        t.rule_strong
    } else if response.contains_pointer() || look.pinned || look.chosen {
        t.raised
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 10.0, fill);
    if look.chosen || response.has_focus() {
        let ring = Stroke::new(1.5, t.accent);
        ui.painter()
            .rect_stroke(rect, 10.0, ring, StrokeKind::Inside);
    }
}

/// The small button that tells about a part, at the top right of it: there
/// while the pointer is over the part, and always for a finger.
fn about_button(ui: &Ui, t: Tokens, part: &Response, at: Rect, name: &str, look: Look) -> Response {
    let button = ui.interact(at, part.id.with("about"), Sense::click());
    let ink = if look.pinned || button.hovered() {
        t.accent
    } else {
        t.ink_faint
    };
    let center = Align2::CENTER_CENTER;
    ui.painter()
        .text(at.center(), center, icon::INFO, theme::icons(15.0), ink);
    let name = format!("{} {name}", tr("About:", "Sobre:"));
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    button.on_hover_cursor(CursorIcon::PointingHand)
}

/// The picture of a part, on a plate of its own.
pub(crate) fn plate(ui: &Ui, t: Tokens, rect: Rect, picture: TextureId) {
    ui.painter().rect_filled(rect, 9.0, t.inset);
    portrait(ui.painter(), picture, rect.shrink(1.0), Color32::WHITE);
}

/// What a part takes from the pointer. A finger that goes down on one may be
/// about to scroll, so there only a tap picks it.
fn sense(look: Look) -> Sense {
    if look.narrow {
        Sense::click()
    } else {
        Sense::click_and_drag()
    }
}

/// A part as a row: its picture, its name and what it is for.
fn row(ui: &mut Ui, entry: &Entry, look: Look) -> Drawn {
    /// Where the words start, and what is left after them.
    const LEFT: f32 = 62.0;
    const RIGHT: f32 = 10.0;
    /// The room the button that tells about it takes from the name.
    const ABOUT: f32 = 22.0;

    let t = theme::of(ui);
    let width = ui.available_width();
    let room = (width - LEFT - RIGHT).max(40.0);
    let name = (room - ABOUT, 1);
    let name = words(ui, &entry.name, theme::medium(13.0), t.ink, name);
    let hint = library::with_origin(entry.kind, entry.hint);
    let hint = words(ui, &hint, theme::regular(11.5), t.ink_dim, (room, 2));
    let tall = name.size().y + 1.0 + hint.size().y;
    let size = vec2(width, (tall + 16.0).max(56.0));
    let (rect, response) = ui.allocate_exact_size(size, sense(look));
    ground(ui, t, rect, &response, look);
    let picture = Rect::from_center_size(rect.left_center() + vec2(29.0, 0.0), Vec2::splat(44.0));
    plate(ui, t, picture, look.picture);
    let at = pos2(rect.left() + LEFT, rect.center().y - tall / 2.0);
    let under = at + vec2(0.0, name.size().y + 1.0);
    let written =
        Rect::from_min_size(at, name.size()).union(Rect::from_min_size(under, hint.size()));
    let middle = at.y + name.size().y / 2.0;
    ui.painter().galley(at, name, t.ink);
    ui.painter().galley(under, hint, t.ink_dim);
    let shows = look.narrow || look.pinned || look.chosen || response.contains_pointer();
    let about = shows.then(|| {
        let at = Rect::from_center_size(pos2(rect.right() - 17.0, middle), Vec2::splat(26.0));
        about_button(ui, t, &response, at, &entry.name, look)
    });
    Drawn {
        response,
        about,
        words: written,
    }
}

/// A part as a tile: its picture, larger, and its name under it.
fn tile(ui: &mut Ui, entry: &Entry, width: f32, look: Look) -> Drawn {
    let t = theme::of(ui);
    let room = width - 6.0;
    // A word too long for it is written smaller, and never broken in two.
    let widest = entry.name.split(' ').map(|word| {
        let font = theme::medium(11.0);
        let word = ui.painter().layout_no_wrap(word.to_owned(), font, t.ink);
        word.size().x
    });
    let widest = widest.fold(1.0, f32::max);
    let font = theme::medium((11.0 * (room - 1.0) / widest).min(11.0));
    let mut job = LayoutJob::simple(entry.name.clone(), font, t.ink, room);
    job.wrap.max_rows = 2;
    job.halign = Align::Center;
    let name = ui.painter().layout_job(job);
    // As tall as one with two lines, so that they stand in line.
    let two = ui.fonts_mut(|fonts| fonts.row_height(&theme::medium(11.0))) * 2.0;
    let side = (width - 14.0).min(84.0);
    let size = vec2(width, side + two + 15.0);
    let (rect, response) = ui.allocate_exact_size(size, sense(look));
    ground(ui, t, rect, &response, look);
    let picture = Rect::from_center_size(
        rect.center_top() + vec2(0.0, 6.0 + side / 2.0),
        Vec2::splat(side),
    );
    plate(ui, t, picture, look.picture);
    let at = pos2(rect.center().x, picture.bottom() + 4.0);
    let written = name.rect.translate(at.to_vec2());
    ui.painter().galley(at, name, t.ink);
    let shows = look.narrow || look.pinned || look.chosen || response.contains_pointer();
    let about = shows.then(|| {
        let at = picture.right_top() + vec2(-11.0, 11.0);
        let at = Rect::from_center_size(at, Vec2::splat(24.0));
        about_button(ui, t, &response, at, &entry.name, look)
    });
    Drawn {
        response,
        about,
        words: written,
    }
}

/// How many tiles stand side by side in that much room.
fn columns(width: f32) -> usize {
    // A panel is a few hundred points wide.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let many = ((width + GAP) / (TILE + GAP)).floor().max(1.0) as usize;
    many
}

/// So many of them, as a length.
fn many(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

/// Where the keys go from the part they are at. `sizes` is how many parts are
/// under each heading, each starting on a line of its own.
fn walk(sizes: &[usize], columns: usize, from: Option<usize>, step: Step) -> Option<usize> {
    let mut places = Vec::new();
    let mut line = 0;
    for size in sizes {
        places.extend((0..*size).map(|n| (line + n / columns, n % columns)));
        line += size.div_ceil(columns);
    }
    let last = places.len().checked_sub(1)?;
    let Some(at) = from.filter(|at| *at <= last) else {
        return Some(if step == Step::Up { last } else { 0 });
    };
    let (line, column) = places[at];
    // The part of another line that is under this one, or the last of it.
    let on = |line: usize| {
        places
            .iter()
            .rposition(|place| place.0 == line && place.1 <= column)
    };
    Some(match step {
        Step::Down => on(line + 1).unwrap_or(at),
        Step::Up => line.checked_sub(1).and_then(on).unwrap_or(at),
        Step::Left => at.saturating_sub(1),
        Step::Right => (at + 1).min(last),
        Step::Pick => at,
    })
}

/// A picture of the way the parts would show: four squares, or three lines.
fn draw_layout(painter: &egui::Painter, middle: egui::Pos2, ink: Color32, grid: bool) {
    let stroke = Stroke::new(1.4, ink);
    if grid {
        for (x, y) in [(-4.0, -4.0), (4.0, -4.0), (-4.0, 4.0), (4.0, 4.0)] {
            let square = Rect::from_center_size(middle + vec2(x, y), Vec2::splat(5.6));
            painter.rect_stroke(square, 1.5, stroke, StrokeKind::Middle);
        }
        return;
    }
    for y in [-5.0, 0.0, 5.0] {
        painter.circle_filled(middle + vec2(-6.0, y), 1.2, ink);
        let line = [middle + vec2(-2.5, y), middle + vec2(7.0, y)];
        painter.line_segment(line, stroke);
    }
}

/// A switch that is on or off, with a word before it.
fn switch(ui: &mut Ui, word: &str, name: &str, on: bool) -> Response {
    let t = theme::of(ui);
    let text = words(ui, word, theme::medium(11.5), t.ink_dim, (120.0, 1));
    let track = vec2(28.0, 16.0);
    let size = vec2(text.size().x + 7.0 + track.x + 12.0, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 8.0, t.raised);
    }
    if response.has_focus() {
        let ring = Stroke::new(2.0, t.accent);
        ui.painter()
            .rect_stroke(rect, 8.0, ring, StrokeKind::Inside);
    }
    let at = pos2(rect.left() + 6.0, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, t.ink_dim);
    let track = Rect::from_min_size(
        pos2(
            rect.right() - 6.0 - track.x,
            rect.center().y - track.y / 2.0,
        ),
        track,
    );
    let fill = if on { t.accent } else { t.rule_strong };
    ui.painter().rect_filled(track, 8.0, fill);
    let side = if on { 6.0 } else { -6.0 };
    let knob = track.center() + vec2(side, 0.0);
    ui.painter().circle_filled(knob, 6.0, Color32::WHITE);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    response.on_hover_text(name)
}

impl App {
    /// What was used last, of what this project can have: a part of a library
    /// goes where that library is named.
    fn used_here(&self) -> Vec<Kind> {
        let project = &self.sim.opened.project;
        let used = self.shelf.kept.used.iter().copied();
        used.filter(|kind| project.has_at_hand(*kind)).collect()
    }

    /// A part was put on the bench: it is the first of those used last.
    pub(crate) fn used(&mut self, kind: Kind) {
        let used = &mut self.shelf.kept.used;
        // An LED of another color is the same LED.
        let package = kind.package();
        let is_chosen = !package.choices.is_empty();
        used.retain(|other| {
            let is_same = is_chosen && std::ptr::eq(other.package(), package);
            !is_same && *other != kind
        });
        used.insert(0, kind);
        used.truncate(USED);
        store::save_parts(&self.shelf.kept);
    }

    /// Puts away the card of a part that stays, where it shows. Whether there
    /// was one.
    pub(crate) fn leave_card(&mut self) -> bool {
        let is_there = !self.has_beside() && self.shelf.card.is_some_and(|card| card.pinned);
        if is_there {
            self.shelf.card = None;
        }
        is_there
    }

    /// Shows the list of parts, with its search ready to be typed into.
    pub(crate) fn seek_parts(&mut self) {
        if self.whole_rect.width() < NARROW {
            self.clear_column();
        }
        self.listed = true;
        self.shelf.wanted = true;
        self.shelf.card = None;
    }

    /// What there is to show, for what is looked for and the group picked;
    /// and whether anything was found.
    fn shown(&self) -> (Vec<Shown>, bool) {
        let picked = self.shelf.group;
        if self.query.trim().is_empty() {
            let all = library::all().into_iter();
            let all = all.filter(|(group, _)| picked.is_none_or(|picked| picked == *group));
            let all = all.map(|(group, entries)| Shown {
                title: group.title().to_owned(),
                entries,
            });
            return (all.collect(), true);
        }
        let mut entries = library::find(&self.query);
        entries.retain(|entry| picked.is_none_or(|picked| picked == library::group(entry.kind)));
        if entries.is_empty() {
            let entries = library::nearest(&self.query);
            let title = tr("Perhaps one of these", "Talvez seja um destes").to_owned();
            return (vec![Shown { title, entries }], false);
        }
        let title = match entries.len() {
            1 => tr("1 part", "1 componente").to_owned(),
            n => format!("{n} {}", tr("parts", "componentes")),
        };
        (vec![Shown { title, entries }], true)
    }

    /// The parts there are, to put on the bench.
    pub(crate) fn list(&mut self, ui: &mut Ui, glass: Glass, size: Vec2, narrow: bool) {
        // An area offers only the height it last had: what it shows may be
        // taller now.
        ui.set_max_height(size.y);
        #[cfg(test)]
        let size = {
            self.shelf.drawn.clear();
            vec2(self.shelf.wide.unwrap_or(size.x), size.y)
        };
        let told = self.shelf.card.filter(|card| card.pinned && narrow);
        glass.panel(ui, 16, MARGIN, |ui| {
            ui.set_width(size.x - 2.0 * MARGIN);
            if let Some(card) = told {
                // There is nowhere beside the list: it gives its place.
                self.shelf.stands = None;
                self.guide(ui, card, size.y - 2.0 * MARGIN);
                return;
            }
            let top = ui.cursor().top();
            ui.spacing_mut().item_spacing.y = 0.0;
            let step = self.search(ui, narrow);
            // Where there is hardly room for the list, it has all of it.
            if size.y > 280.0 {
                ui.add_space(8.0);
                self.groups(ui);
            }
            ui.add_space(6.0);
            let above = ui.cursor().top() - top;
            let room = (size.y - 2.0 * MARGIN - above - FOOTER).max(80.0);
            self.parts(ui, glass, room, step, narrow);
            self.under_the_list(ui);
        });
        if !narrow {
            let beside = ui.min_rect().right() + 8.0;
            self.card_beside(ui, glass, beside);
        }
    }

    /// The search, and the button that changes how the parts show. Answers
    /// what the keys asked of the list.
    fn search(&mut self, ui: &mut Ui, narrow: bool) -> Option<Step> {
        let t = theme::of(ui);
        let id = Id::unique("search the parts");
        let typed = ui.memory(|memory| memory.has_focus(id));
        // Before the field has them: there they move what is written.
        let sideways = self.shelf.kept.grid && (self.query.is_empty() || self.shelf.walked);
        let step = ui.input_mut(|i| {
            let mut hit = |key, step| i.consume_key(Modifiers::NONE, key).then_some(step);
            if !typed {
                return None;
            }
            hit(Key::ArrowDown, Step::Down)
                .or_else(|| hit(Key::ArrowUp, Step::Up))
                .or_else(|| hit(Key::Enter, Step::Pick))
                .or_else(|| hit(Key::ArrowLeft, Step::Left).filter(|_| sideways))
                .or_else(|| hit(Key::ArrowRight, Step::Right).filter(|_| sideways))
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let size = vec2(ui.available_width() - 36.0, 34.0);
            let (field, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(field, 10.0, t.inset);
            let center = Align2::CENTER_CENTER;
            let at = field.left_center() + vec2(17.0, 0.0);
            let ink = if typed { t.accent } else { t.ink_faint };
            ui.painter()
                .text(at, center, icon::SEARCH, theme::icons(15.0), ink);
            let mut inside = field.shrink2(vec2(0.0, 8.0));
            inside.min.x += 31.0;
            inside.max.x -= 32.0;
            let hint = tr("LED, 10k, button…", "LED, 10k, botão…");
            let hint = egui::RichText::new(hint).color(t.ink_faint);
            let text = egui::TextEdit::singleline(&mut self.query)
                .id(id)
                .hint_text(hint)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO);
            let edit = ui.place(inside, text);
            let label = tr("Search the parts", "Buscar componentes");
            edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, label));
            if std::mem::take(&mut self.shelf.wanted) {
                edit.request_focus();
            }
            if edit.has_focus() {
                let ring = Stroke::new(1.5, t.accent);
                ui.painter()
                    .rect_stroke(field, 10.0, ring, StrokeKind::Inside);
            }
            // Escape leaves the field before it is asked here.
            if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                self.query.clear();
                self.shelf.group = None;
            }
            let at =
                Rect::from_center_size(field.right_center() - vec2(17.0, 0.0), Vec2::splat(24.0));
            if !self.query.is_empty() {
                let clear = ui.interact(at, Id::unique("clear"), Sense::click());
                let name = tr("Clear the search", "Limpar a busca");
                clear.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                let clear = clear.on_hover_text(name);
                let ink = if clear.hovered() { t.ink } else { t.ink_faint };
                ui.painter()
                    .text(at.center(), center, icon::CLOSE, theme::icons(13.0), ink);
                if clear.clicked() {
                    self.query.clear();
                    self.shelf.wanted = true;
                }
            } else if !narrow && !edit.has_focus() {
                // The key that comes here.
                let cap = Rect::from_center_size(at.center(), vec2(18.0, 18.0));
                let edge = Stroke::new(1.0, t.rule_strong);
                ui.painter().rect_stroke(cap, 5.0, edge, StrokeKind::Inside);
                let font = theme::medium(11.0);
                ui.painter()
                    .text(cap.center(), center, "/", font, t.ink_faint);
            }
            let grid = self.shelf.kept.grid;
            let name = if grid {
                tr("Show as a list", "Ver em lista")
            } else {
                tr("Show as a grid", "Ver em grade")
            };
            let draw = |painter: &egui::Painter, middle, ink| {
                draw_layout(painter, middle, ink, !grid);
            };
            if theme::drawn_button(ui, name, false, draw).clicked() {
                self.shelf.kept.grid = !grid;
                store::save_parts(&self.shelf.kept);
                let top = Id::unique("parts from the top");
                ui.data_mut(|data| data.insert_temp(top, true));
            }
        });
        step
    }

    /// The groups of parts, to look at one of them alone.
    fn groups(&mut self, ui: &mut Ui) {
        const TALL: f32 = 48.0;
        let t = theme::of(ui);
        let found = library::find(&self.query);
        let searched = !self.query.trim().is_empty();
        let mut all: Vec<(Option<Group>, &str, &str, bool)> = vec![(
            None,
            tr("All", "Tudo"),
            tr("All the parts", "Todos os componentes"),
            true,
        )];
        all.extend(Group::ALL.map(|group| {
            let mut found = found.iter();
            let has = !searched || found.any(|entry| library::group(entry.kind) == group);
            (Some(group), group.short(), group.title(), has)
        }));
        let font = theme::medium(10.5);
        let names: Vec<_> = all
            .iter()
            .map(|(_, short, ..)| words(ui, short, font.clone(), t.ink_dim, (90.0, 1)))
            .collect();
        // Each as wide as its name, and what is left over shared out.
        let written: f32 = names.iter().map(|name| name.size().x).sum();
        let spare = (ui.available_width() - written) / many(names.len());
        let size = vec2(ui.available_width(), TALL);
        let (track, _) = ui.allocate_exact_size(size, Sense::hover());
        let mut left = track.left();
        for ((group, short, title, has), name) in all.into_iter().zip(names) {
            let width = name.size().x + spare;
            let place = Rect::from_min_size(pos2(left, track.top()), vec2(width, TALL));
            left += width;
            let id = ui.scope_id().with(("group", short));
            let sense = if has { Sense::click() } else { Sense::hover() };
            let response = ui.interact(place, id, sense);
            let on = self.shelf.group == group;
            let place = place.shrink2(vec2(1.0, 0.0));
            let (fill, ink) = match (on, response.hovered() && has) {
                (true, _) => (t.accent_soft, t.accent),
                (false, true) => (t.raised, t.ink),
                (false, false) => (Color32::TRANSPARENT, t.ink_dim),
            };
            ui.painter().rect_filled(place, 9.0, fill);
            if response.has_focus() {
                let ring = Stroke::new(2.0, t.accent);
                ui.painter()
                    .rect_stroke(place, 9.0, ring, StrokeKind::Inside);
            }
            let dim = if has { 1.0 } else { 0.35 };
            let ink = ink.gamma_multiply(dim);
            let middle = place.center_top() + vec2(0.0, 17.0);
            if let Some(group) = group {
                let picture = Rect::from_center_size(middle, Vec2::splat(28.0));
                let tint = Color32::WHITE.gamma_multiply(dim);
                let id = self.portraits[group.picture()];
                portrait(ui.painter(), id, picture, tint);
            } else {
                // One of everything.
                for n in 0..9_u8 {
                    let dot = vec2(f32::from(n % 3) - 1.0, f32::from(n / 3) - 1.0) * 6.0;
                    ui.painter().circle_filled(middle + dot, 1.8, ink);
                }
            }
            let at = pos2(place.center().x - name.size().x / 2.0, place.top() + 31.0);
            ui.painter().galley_with_override_text_color(at, name, ink);
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, has, on, title));
            if response.on_hover_text(title).clicked() {
                // The one that shows, picked again, shows them all.
                self.shelf.group = group.filter(|_| !on);
                self.shelf.cursor = None;
                self.shelf.walked = false;
                self.shelf.card = None;
                let top = Id::unique("parts from the top");
                ui.data_mut(|data| data.insert_temp(top, true));
            }
        }
    }

    /// The parts themselves, under their headings.
    fn parts(&mut self, ui: &mut Ui, glass: Glass, room: f32, step: Option<Step>, narrow: bool) {
        let top = Id::unique("parts from the top");
        let mut from_top = ui.data_mut(|data| data.remove_temp::<bool>(top)).is_some();
        if self.shelf.before != self.query {
            // Something else is looked for: in every group, from the top.
            self.shelf.before.clone_from(&self.query);
            self.shelf.group = None;
            self.shelf.cursor = None;
            self.shelf.walked = false;
            self.shelf.card = None;
            from_top = true;
        }
        let (shown, found) = self.shown();
        let grid = self.shelf.kept.grid;
        let side = if grid {
            columns(ui.available_width())
        } else {
            1
        };
        let sizes: Vec<usize> = shown.iter().map(|shown| shown.entries.len()).collect();
        let searched = !self.query.trim().is_empty();
        // What Enter takes when the arrows went nowhere: the best that was
        // found, and nothing when nothing was looked for or found.
        if self.shelf.cursor.is_none() && searched && found {
            self.shelf.cursor = Some(0);
        }
        match step {
            Some(Step::Pick) => {
                let mut all = shown.iter().flat_map(|shown| &shown.entries);
                let entry = self.shelf.cursor.and_then(|at| all.nth(at));
                if let Some(kind) = entry.map(|entry| entry.kind) {
                    ui.memory_mut(|memory| memory.surrender_focus(Id::unique("search the parts")));
                    self.shelf.card = None;
                    self.pick_up(kind, true);
                }
            }
            Some(step) => {
                self.shelf.cursor = walk(&sizes, side, self.shelf.cursor, step);
                self.shelf.walked = true;
            }
            None => {}
        }
        let mut area = egui::ScrollArea::vertical()
            .id_salt("parts")
            .max_height(room)
            // A sheet from below would jump under the finger that types.
            .auto_shrink([false, !narrow]);
        if from_top {
            area = area.vertical_scroll_offset(0.0);
        }
        area.show(ui, |ui| {
            // It clips only the way it scrolls.
            let view = ui.clip_rect();
            let view = Rect::from_x_y_ranges(ui.max_rect().x_range(), view.y_range());
            let start = ui.cursor().top();
            ui.spacing_mut().item_spacing = Vec2::splat(if grid { GAP } else { 2.0 });
            if !found {
                self.nothing(ui, sizes == [0]);
            }
            if !searched && self.shelf.group.is_none() && !self.used_here().is_empty() {
                let title = tr("Used last", "Usados por último");
                under(ui, view, (title, ""), |ui| self.used_last(ui, narrow));
            }
            let mut first = 0;
            for shown in &shown {
                if shown.entries.is_empty() {
                    continue;
                }
                let aside = if searched && found && !narrow {
                    tr("Enter picks it", "Enter pega")
                } else {
                    ""
                };
                under(ui, view, (&shown.title, aside), |ui| {
                    self.entries(ui, &shown.entries, first, narrow);
                });
                first += shown.entries.len();
            }
            if searched && found {
                self.relatives(ui, view, &shown);
            }
            // What is cut by the edges fades there, for it to be seen that
            // the list goes on.
            let end = ui.min_rect().bottom();
            let above = ((view.top() - start) / 12.0).clamp(0.0, 1.0);
            let below = ((end - view.bottom()) / 12.0).clamp(0.0, 1.0);
            let headed = view.top() + HEADING;
            let edge =
                Rect::from_min_max(pos2(view.left(), headed), pos2(view.right(), headed + 10.0));
            if above > 0.0 {
                glass.fade(ui, edge, above, 0.0);
            }
            let edge =
                Rect::from_min_max(pos2(view.left(), view.bottom() - 26.0), view.right_bottom());
            if below > 0.0 {
                glass.fade(ui, edge, 0.0, below);
            }
        });
    }

    /// The parts under one heading. `first` is the place of the first of them
    /// among all that show.
    fn entries(&mut self, ui: &mut Ui, entries: &[Entry], first: usize, narrow: bool) {
        if !self.shelf.kept.grid {
            for (n, entry) in entries.iter().enumerate() {
                let look = self.seen(entry, first + n, narrow);
                let drawn = row(ui, entry, look);
                self.taken(ui, entry, drawn, look);
            }
            return;
        }
        let side = columns(ui.available_width());
        let width = (ui.available_width() - GAP * many(side - 1)) / many(side);
        for (line, entries) in entries.chunks(side).enumerate() {
            ui.horizontal(|ui| {
                for (n, entry) in entries.iter().enumerate() {
                    let look = self.seen(entry, first + line * side + n, narrow);
                    let drawn = tile(ui, entry, width, look);
                    self.taken(ui, entry, drawn, look);
                }
            });
        }
    }

    /// The parts that go with the best of those found, when they are not among
    /// them already.
    fn relatives(&mut self, ui: &mut Ui, view: Rect, shown: &[Shown]) {
        let found = || shown.iter().flat_map(|shown| &shown.entries);
        let Some(best) = found().next() else {
            return;
        };
        let mut related = guide::related(best.kind);
        related.retain(|related| !found().any(|entry| guide::alike(entry.kind, related.kind)));
        if related.is_empty() {
            return;
        }
        let title = format!("{} {}", tr("Goes with", "Vai junto com"), best.name);
        let mut wanted = None;
        under(ui, view, (&title, ""), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for related in related {
                    let picture = self.portraits[library::picture_of(related.kind)];
                    let name = library::called(related.kind);
                    let label = format!("{} {name}", tr("Goes with it:", "Vai junto:"));
                    if card::chip(ui, picture, related, &label).clicked() {
                        wanted = Some(related.kind);
                    }
                }
            });
        });
        if let Some(kind) = wanted {
            self.shelf.trail.clear();
            self.tell_of(kind);
        }
    }

    /// Opens the guide of a part, in the card that stays.
    pub(crate) fn tell_of(&mut self, kind: Kind) {
        if self.whole_rect.width() < NARROW {
            // There the list has its place, and what was asked about is in it.
            self.asked = None;
            self.clear_column();
            self.listed = true;
        }
        self.shelf.page = Page::About;
        self.shelf.card = Some(Card {
            kind,
            from: Rect::NOTHING,
            pinned: true,
        });
    }

    /// Opens the guide of a part where it tells how to wire it.
    pub(crate) fn tell_how_to_wire(&mut self, kind: Kind) {
        self.shelf.trail.clear();
        self.tell_of(kind);
        self.shelf.page = Page::Wiring;
    }

    /// What is read of which part in the card that stays.
    #[cfg(test)]
    pub(crate) fn is_told(&self) -> Option<(Kind, Page)> {
        let card = self.shelf.card.filter(|card| card.pinned)?;
        Some((card.kind, self.shelf.page))
    }

    /// Does what was asked for in a guide.
    pub(crate) fn grant(&mut self, wish: Wish) {
        match wish {
            Wish::Go(kind) => {
                match self.shelf.card.filter(|card| card.pinned) {
                    Some(card) => self.shelf.trail.push(card.kind),
                    None => self.shelf.trail.clear(),
                }
                self.tell_of(kind);
            }
            Wish::Open(example) => {
                self.shelf.card = None;
                if self.whole_rect.width() < NARROW {
                    self.listed = false;
                }
                self.open_example(example);
            }
            Wish::Copied => self.tell(tr("Copied.", "Copiado.")),
        }
    }

    fn seen(&self, entry: &Entry, place: usize, narrow: bool) -> Look {
        let carried = matches!(&self.carry, Some(Carry::Part { kind, moving: None, .. })
            if *kind == entry.kind);
        let card = self.shelf.card.filter(|card| card.pinned);
        Look {
            picture: self.portraits[entry.picture],
            chosen: self.shelf.cursor == Some(place),
            carried,
            pinned: card.is_some_and(|card| card.kind == entry.kind),
            narrow,
        }
    }

    /// What is done to a part of the list.
    fn taken(&mut self, ui: &Ui, entry: &Entry, drawn: Drawn, look: Look) {
        let Drawn {
            response,
            about,
            words,
        } = drawn;
        let rect = response.rect;
        #[cfg(test)]
        self.shelf.drawn.push((entry.name.clone(), rect, words));
        #[cfg(not(test))]
        let _ = words;
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &entry.name));
        if look.chosen && self.shelf.walked && !ui.clip_rect().contains_rect(rect) {
            ui.scroll_to_rect(rect.expand2(vec2(0.0, 12.0)), None);
        }
        let card = Card {
            kind: entry.kind,
            from: rect,
            pinned: false,
        };
        let mut wanted = false;
        if let Some(about) = about {
            wanted = about.hovered();
            if about.clicked() {
                let card = Card {
                    pinned: true,
                    ..card
                };
                self.shelf.card = (!look.pinned).then_some(card);
                self.shelf.page = Page::About;
                self.shelf.trail.clear();
                return;
            }
        }
        let response = response.on_hover_cursor(CursorIcon::Grab);
        // Dragged, it goes down where it is let go; clicked, it follows the
        // pointer until the next click.
        if response.drag_started() || response.clicked() {
            self.shelf.card = None;
            self.shelf.over = None;
            self.pick_up(entry.kind, response.clicked());
            return;
        }
        let stays = self.shelf.card.is_some_and(|card| card.pinned);
        if look.narrow || stays || self.carry.is_some() {
            return;
        }
        if response.hovered() || wanted {
            let now = self.now;
            let since = match self.shelf.over {
                Some((kind, since)) if kind == entry.kind => since,
                // Going from one to the next, there is nothing to wait for.
                _ if self.shelf.card.is_some() => now - REST,
                _ => now,
            };
            self.shelf.over = Some((entry.kind, since));
            let left = REST - (now - since);
            if wanted || left <= 0.0 {
                self.shelf.card = Some(card);
            } else {
                let left = std::time::Duration::from_secs_f64(left);
                ui.ctx().request_repaint_after(left);
            }
        } else if look.chosen && self.shelf.walked && self.shelf.over.is_none() {
            self.shelf.card = Some(card);
        }
    }

    /// The parts used last, small, in one line.
    fn used_last(&mut self, ui: &mut Ui, narrow: bool) {
        const SIDE: f32 = 42.0;
        let t = theme::of(ui);
        // A finger's width each, and as many as there is room for.
        let width = ui.available_width();
        let fit = columns(width + (TILE - 50.0) * 5.0).clamp(5, 7);
        let each = (width - 4.0 * many(fit - 1)) / many(fit);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for kind in self.used_here().into_iter().take(fit) {
                let entry = library::entry(kind);
                let name = library::short(kind);
                let font = theme::regular(10.5);
                let name = words(ui, &name, font, t.ink_dim, (each, 1));
                let look = Look {
                    picture: self.portraits[entry.picture],
                    chosen: false,
                    carried: false,
                    pinned: false,
                    narrow,
                };
                let size = vec2(each, SIDE + name.size().y + 5.0);
                let (rect, response) = ui.allocate_exact_size(size, sense(look));
                let plate_at = rect.center_top() + vec2(0.0, SIDE / 2.0);
                let plate_at = Rect::from_center_size(plate_at, Vec2::splat(SIDE));
                plate(ui, t, plate_at, look.picture);
                ground(ui, t, plate_at, &response, look);
                let at = pos2(
                    rect.center().x - name.size().x / 2.0,
                    plate_at.bottom() + 3.0,
                );
                let words = Rect::from_min_size(at, name.size());
                ui.painter().galley(at, name, t.ink_dim);
                let entry = Entry {
                    name: format!(
                        "{} {}",
                        tr("Used last:", "Usado por último:"),
                        crate::text::describe(kind)
                    ),
                    ..entry
                };
                let drawn = Drawn {
                    response,
                    about: None,
                    words,
                };
                self.taken(ui, &entry, drawn, look);
            }
        });
        ui.add_space(4.0);
    }

    /// Nothing has the name that was typed.
    fn nothing(&mut self, ui: &mut Ui, none_near: bool) {
        let t = theme::of(ui);
        ui.add_space(18.0);
        ui.vertical_centered(|ui| {
            let sign = egui::RichText::new(icon::SEARCH).font(theme::icons(24.0));
            ui.label(sign.color(t.ink_faint));
            ui.add_space(6.0);
            let asked = words(
                ui,
                self.query.trim(),
                theme::medium(13.0),
                t.ink,
                (ui.available_width() - 90.0, 1),
            );
            // As much of it as there is room for.
            let mut seen: String = self.query.trim().chars().take(24).collect();
            if asked.elided || seen.len() < self.query.trim().len() {
                seen = seen.chars().take(18).collect::<String>() + "…";
            }
            let text = match tr("en", "pt") {
                "pt" => format!("Nada chamado “{seen}”"),
                _ => format!("Nothing called “{seen}”"),
            };
            let text = egui::RichText::new(text).font(theme::medium(13.0));
            ui.add(egui::Label::new(text.color(t.ink)).wrap());
            ui.add_space(3.0);
            let text = if none_near {
                tr(
                    "Try what it does, such as “light” or “sound”.",
                    "Tente pelo que ele faz, como “luz” ou “som”.",
                )
            } else {
                tr("These come close.", "Estes chegam perto.")
            };
            let text = egui::RichText::new(text).small().color(t.ink_dim);
            ui.add(egui::Label::new(text).wrap());
            if none_near {
                ui.add_space(10.0);
                let text = tr("Show all the parts", "Ver todos os componentes");
                if theme::button(ui, icon::SIDEBAR, text, t.ink).clicked() {
                    self.query.clear();
                }
            }
        });
        ui.add_space(14.0);
    }

    /// How to wire, and the breadboard: at hand, and out of the way.
    fn under_the_list(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        ui.add_space(4.0);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        let rule = Stroke::new(1.0, t.rule);
        ui.painter().hline(line.x_range(), line.center().y, rule);
        ui.add_space(FOOTER - 5.0 - 28.0 - 2.0);
        ui.horizontal(|ui| {
            ui.set_height(28.0);
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let has = self.sim.scene.has_breadboard();
                let name = if has {
                    tr("Remove the breadboard", "Tirar a protoboard")
                } else {
                    tr("Add a breadboard", "Pôr a protoboard")
                };
                if switch(ui, tr("Breadboard", "Protoboard"), name, has).clicked() {
                    self.toggle_breadboard();
                }
                let size = vec2(ui.available_width(), 28.0);
                let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
                let sign = rect.left_center() + vec2(9.0, 0.0);
                let center = Align2::CENTER_CENTER;
                ui.painter()
                    .text(sign, center, icon::WIRE, theme::icons(16.0), t.accent);
                let short = tr("Drag to wire", "Puxe pra ligar");
                let text = words(
                    ui,
                    short,
                    theme::regular(11.5),
                    t.ink_dim,
                    (rect.width() - 24.0, 1),
                );
                let at = pos2(rect.left() + 22.0, rect.center().y - text.size().y / 2.0);
                ui.painter().galley(at, text, t.ink_dim);
                let tip = tr(
                    "To add a wire, drag from any hole, pin or leg to another.",
                    "Pra ligar um fio, puxe de um furo, pino ou perna até outro.",
                );
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, tip));
                response.on_hover_text(tip);
            });
        });
    }

    /// The card of a part beside the list, level with the part.
    fn card_beside(&mut self, ui: &Ui, glass: Glass, left: f32) {
        // It goes with what it tells of: when the pointer leaves the list, or
        // something is taken from it.
        let over = ui.ctx().pointer_latest_pos();
        let on_list = over.is_some_and(|at| ui.min_rect().contains(at));
        if !on_list {
            self.shelf.over = None;
        }
        let Some(card) = self.shelf.card else {
            return;
        };
        let walked = self.shelf.walked && self.shelf.cursor.is_some();
        // The keys keep it where they are, while they are in the search. One
        // that was asked for goes by Escape or by its button.
        let typed = ui.memory(|m| m.has_focus(Id::unique("search the parts")));
        let left_alone = !(card.pinned || on_list || walked && typed);
        if left_alone || self.carry.is_some() {
            self.shelf.card = None;
            return;
        }
        if card.pinned {
            let at = pos2(left, ui.min_rect().top());
            self.card_that_stays(ui.ctx(), glass, at);
            return;
        }
        egui::Area::new(Id::unique("part card"))
            .order(egui::Order::Foreground)
            .interactable(false)
            .fixed_pos(pos2(left, card.from.top() - 8.0))
            .constrain_to(ui.ctx().content_rect().shrink(EDGE))
            .show(ui.ctx(), |ui| {
                glass.panel(ui, 16, 14, |ui| {
                    ui.set_width(CARD - 28.0);
                    self.glance(ui, card);
                });
            });
    }

    /// The card that was asked for, with its corner there. It keeps its place
    /// and its size while its pages are turned.
    pub(crate) fn card_that_stays(&mut self, ctx: &egui::Context, glass: Glass, at: egui::Pos2) {
        let Some(card) = self.shelf.card.filter(|card| card.pinned) else {
            return;
        };
        let free = ctx.content_rect().bottom() - EDGE - at.y;
        let room = free.min(CARD_TALL) - 28.0;
        let shown = egui::Area::new(Id::unique("part guide"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .constrain_to(ctx.content_rect().shrink(EDGE))
            .show(ctx, |ui| {
                ui.set_max_height(room + 28.0);
                glass.panel(ui, 16, 14, |ui| {
                    ui.set_width(CARD - 28.0);
                    self.guide(ui, card, room);
                });
            });
        self.shelf.stands = Some(shown.response.rect);
    }

    /// The picture of a part, its name and its group. On a card that stays,
    /// the way back and the way out as well.
    fn head(&mut self, ui: &mut Ui, card: Card) {
        const TALL: f32 = 56.0;
        let t = theme::of(ui);
        let name = library::called(card.kind);
        let before = self.shelf.trail.last().copied().filter(|_| card.pinned);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(TALL), Sense::hover());
            plate(ui, t, rect, self.portraits[library::picture_of(card.kind)]);
            let each = |there: bool| if there { 38.0 } else { 0.0 };
            let buttons = each(card.pinned) + each(before.is_some());
            let wide = ui.available_width() - buttons;
            let name = words(ui, &name, theme::bold(14.0), t.ink, (wide, 2));
            let group = library::group(card.kind).title();
            let group = library::with_origin(card.kind, group);
            let group = words(ui, &group, theme::regular(11.5), t.ink_faint, (wide, 1));
            let (rect, _) = ui.allocate_exact_size(vec2(wide, TALL), Sense::hover());
            let tall = name.size().y + 1.0 + group.size().y;
            let at = rect.left_center() - vec2(0.0, tall / 2.0);
            let under = at + vec2(0.0, name.size().y + 1.0);
            ui.painter().galley(at, name, t.ink);
            ui.painter().galley(under, group, t.ink_faint);
            if let Some(before) = before {
                let name = library::called(before);
                let name = format!("{} {name}", tr("Back to", "Voltar pra"));
                if files::back(ui, &name).clicked() {
                    self.shelf.trail.pop();
                    self.tell_of(before);
                }
            }
            if card.pinned
                && theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false).clicked()
            {
                self.shelf.card = None;
                self.shelf.trail.clear();
            }
        });
    }

    /// What a part is for, its numbers and what it needs, at a glance.
    fn glance(&mut self, ui: &mut Ui, card: Card) {
        let t = theme::of(ui);
        ui.spacing_mut().item_spacing.y = 6.0;
        self.head(ui, card);
        let what = egui::RichText::new(held(say(guide::what(card.kind))));
        ui.add(egui::Label::new(what.color(t.ink)).wrap());
        card::facts(ui, card.kind);
        card::needs(ui, card.kind);
        ui.add_space(4.0);
        let more = tr(
            "Click the “i” for the wiring, a sketch and more.",
            "Clique no “i” pra ver a ligação, um sketch e mais.",
        );
        let more = egui::RichText::new(more).small().color(t.ink_faint);
        ui.add(egui::Label::new(more).wrap());
    }

    /// The whole guide of a part, a page at a time, in that much height.
    fn guide(&mut self, ui: &mut Ui, card: Card, room: f32) {
        let t = theme::of(ui);
        let top = ui.cursor().top();
        ui.spacing_mut().item_spacing.y = 8.0;
        self.head(ui, card);
        card::tabs(ui, &mut self.shelf.page);
        let above = ui.cursor().top() - top;
        // The button under it, and the space between them.
        let room = (room - above - 28.0 - 8.0).max(60.0);
        let page = self.shelf.page;
        // Each page of each part from its own top.
        let salt = (
            "guide of a part",
            page.title(),
            library::picture_of(card.kind),
        );
        let wish = egui::ScrollArea::vertical()
            .id_salt(salt)
            .max_height(room)
            .min_scrolled_height(room)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Clear of the bar that scrolls it.
                ui.set_width(ui.available_width() - 6.0);
                card::show(ui, card.kind, &self.portraits, false, &mut self.shelf.page)
            })
            .inner;
        let text = tr("Put it on the bench", "Pôr na bancada");
        if theme::button(ui, icon::PLUS, text, t.accent).clicked() {
            self.shelf.card = None;
            self.pick_up(card.kind, true);
        }
        if let Some(wish) = wish {
            self.grant(wish);
        }
    }
}

/// What is under a heading, which stays at the top of the view while any of
/// it shows, until the next one pushes it out. What goes by does not pass
/// under it: it ends where the heading does.
fn under<R>(
    ui: &mut Ui,
    view: Rect,
    (title, aside): (&str, &str),
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let t = theme::of(ui);
    let size = vec2(ui.available_width(), HEADING);
    let spacing = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    let (place, _) = ui.allocate_exact_size(size, Sense::hover());
    let shown = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = spacing;
        ui.set_clip_rect(ui.clip_rect().with_min_y(view.top() + HEADING));
        add(ui)
    });
    ui.add_space(6.0);
    ui.spacing_mut().item_spacing.y = spacing;
    let end = shown.response.rect.bottom();
    let top = place
        .top()
        .max(view.top())
        .min(end.max(place.bottom()) - HEADING);
    let middle = top + HEADING / 2.0;
    let left = pos2(place.left() + 4.0, middle);
    let font = theme::bold(12.0);
    ui.painter()
        .text(left, Align2::LEFT_CENTER, title, font, t.ink_dim);
    let right = pos2(place.right() - 4.0, middle);
    let font = theme::regular(11.0);
    ui.painter()
        .text(right, Align2::RIGHT_CENTER, aside, font, t.ink_faint);
    shown.inner
}

#[cfg(test)]
mod tests {
    use eframe::egui::Event;
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::{
        app::tests::{at, drag, picture, window},
        text::{self, Language},
    };

    const LARGE: Vec2 = vec2(1360.0, 860.0);
    const PHONE: Vec2 = vec2(390.0, 760.0);

    #[test]
    fn a_number_stays_with_its_unit() {
        assert_eq!(held("At 5 V, 10 kΩ or so"), "At 5\u{A0}V, 10\u{A0}kΩ or so");
    }

    #[test]
    fn the_arrows_go_through_the_parts_line_by_line() {
        // Five and two under two headings, three to a line.
        let go = |from, step| walk(&[5, 2], 3, from, step);
        assert_eq!(go(None, Step::Down), Some(0));
        assert_eq!(go(None, Step::Up), Some(6));
        assert_eq!(go(Some(1), Step::Down), Some(4));
        // The line under it is shorter: the last of it.
        assert_eq!(go(Some(2), Step::Down), Some(4));
        assert_eq!(go(Some(3), Step::Down), Some(5));
        assert_eq!(go(Some(6), Step::Down), Some(6));
        assert_eq!(go(Some(6), Step::Up), Some(4));
        assert_eq!(go(Some(1), Step::Up), Some(1));
        assert_eq!(go(Some(4), Step::Right), Some(5));
        assert_eq!(go(Some(0), Step::Left), Some(0));
        // One to a line, and none at all.
        assert_eq!(walk(&[2, 2], 1, Some(1), Step::Down), Some(2));
        assert_eq!(walk(&[0], 1, None, Step::Down), None);
    }

    fn shows(harness: &Harness<'static, App>, label: &str) -> bool {
        harness.query_all_by_label(label).next().is_some()
    }

    fn write(harness: &mut Harness<'static, App>, text: &str) {
        harness.event(Event::Text(text.to_owned()));
        harness.run_steps(2);
    }

    /// The parts that show, by name, from the top.
    fn names(harness: &Harness<'static, App>) -> Vec<String> {
        let drawn = harness.state().shelf.drawn.iter();
        drawn.map(|(name, ..)| name.clone()).collect()
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn no_words_leave_the_card_of_a_part() {
        let system = text::language();
        for language in Language::ALL {
            text::speak(language);
            let mut harness = window(LARGE, egui::Theme::Light);
            harness.run_steps(3);
            let used = [
                Kind::ours("keypad"),
                Kind::ours("seven_segment"),
                Kind::ours("servo"),
            ];
            harness.state_mut().shelf.kept.used = used.into();
            for grid in [false, true] {
                harness.state_mut().shelf.kept.grid = grid;
                for wide in [280.0, 320.0, 390.0] {
                    harness.state_mut().shelf.wide = Some(wide);
                    harness.run_steps(3);
                    let shelf = &harness.state().shelf;
                    assert_eq!(shelf.drawn.len(), library::all_of_them() + used.len());
                    for (name, card, words) in &shelf.drawn {
                        let told = format!("{name} at {wide}: {words:?} in {card:?}");
                        assert!(card.expand(0.5).contains_rect(*words), "{told}");
                        assert!(card.width() <= wide - 2.0 * MARGIN + 0.5, "{told}");
                        let (left, right) = (crate::app::EDGE + MARGIN, wide - MARGIN);
                        let right = right + crate::app::EDGE + 0.5;
                        assert!(card.left() >= left - 0.5 && card.right() <= right, "{told}");
                    }
                    let kind = if grid { "grid" } else { "rows" };
                    let name = format!("parts-{kind}-{wide}-{}.png", language.code());
                    picture(&mut harness, &name);
                }
            }
        }
        text::speak(system);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_part_is_searched_for_and_picked_with_the_keys_alone() {
        let mut harness = window(LARGE, egui::Theme::Dark);
        harness.run_steps(3);
        write(&mut harness, "/");
        assert_eq!(harness.state().query, "");
        write(&mut harness, "10k");
        assert_eq!(harness.state().query, "10k");
        // The resistor of that value first, then what else comes in it.
        assert_eq!(names(&harness).len(), library::find("10k").len());
        assert_eq!(names(&harness)[0], "Resistor 10 kΩ");
        assert_eq!(harness.state().shelf.cursor, Some(0));
        picture(&mut harness, "parts-value.png");
        harness.key_press(Key::ArrowDown);
        harness.run_steps(2);
        assert_eq!(harness.state().shelf.cursor, Some(1));
        // The keys bring the card of what they are at.
        harness.run_steps(2);
        assert!(harness.state().shelf.card.is_some());
        picture(&mut harness, "parts-walked.png");
        harness.key_press(Key::ArrowUp);
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(2);
        let carried = |harness: &Harness<'static, App>| match harness.state().carry {
            Some(Carry::Part { kind, follows, .. }) => Some((kind, follows)),
            _ => None,
        };
        let ten = Kind::ours("resistor").with("ohms", 10e3);
        assert_eq!(carried(&harness), Some((ten, true)));

        // Put down with a click, it is the first of those used last.
        let hole = at(&harness, "c20", LARGE);
        harness.hover_at(hole);
        harness.run_steps(2);
        harness.drag_at(hole);
        harness.run_steps(1);
        harness.drop_at(hole);
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened.project.parts.len(), 4);
        assert_eq!(harness.state().shelf.kept.used, [ten]);
        assert_eq!(store::kept::parts().unwrap().used, [ten]);
        let label = format!("{} Resistor 10 kΩ", tr("Used last:", "Usado por último:"));
        assert!(!shows(&harness, &label));
        harness.state_mut().query.clear();
        harness.run_steps(3);
        assert!(shows(&harness, &label));

        // A synonym in the other language, and `/` from the bench again.
        write(&mut harness, "/");
        write(&mut harness, "interruptor");
        assert_eq!(
            names(&harness)[0],
            library::title(Kind::ours("switch").with("closed", 0.0))
        );
        harness.key_press(Key::Escape);
        harness.run_steps(2);
        assert_eq!(harness.state().query, "");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_name_nothing_has_offers_what_is_near_it() {
        let mut harness = window(LARGE, egui::Theme::Light);
        harness.run_steps(3);
        harness.state_mut().query = "servvo".to_owned();
        harness.run_steps(3);
        assert_eq!(names(&harness)[0], "Servo");
        // Nothing was found, so Enter would take nothing.
        assert_eq!(harness.state().shelf.cursor, None);
        picture(&mut harness, "parts-near.png");
        harness.state_mut().query = "zzzzzz".to_owned();
        harness.run_steps(3);
        assert_eq!(names(&harness), [""; 0]);
        picture(&mut harness, "parts-nothing.png");
        let all = tr("Show all the parts", "Ver todos os componentes");
        harness.get_by_label(all).click();
        harness.run_steps(3);
        assert_eq!(harness.state().query, "");
        assert!(names(&harness).len() > 20);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_parts_show_as_rows_or_as_a_grid_and_one_group_at_a_time() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            store::save_parts(&Kept::default());
            let night = if theme == egui::Theme::Dark {
                "night"
            } else {
                "day"
            };
            let mut harness = window(LARGE, theme);
            harness.run_steps(3);
            let used = [
                Kind::ours("resistor").with("ohms", 10e3),
                Kind::ours("led").with_chosen("color", "blue"),
                Kind::ours("servo"),
                Kind::ours("oled"),
                Kind::ours("button"),
            ];
            harness.state_mut().shelf.kept.used = used.into();
            harness.run_steps(2);
            picture(&mut harness, &format!("parts-rows-{night}.png"));
            // Scrolled, the heading stays and the edges fade.
            harness.hover_at(pos2(150.0, 400.0));
            harness.run_steps(1);
            harness.event(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -260.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            });
            harness.run_steps(30);
            picture(&mut harness, &format!("parts-scrolled-{night}.png"));
            let grid = tr("Show as a grid", "Ver em grade");
            harness.get_by_label(grid).click();
            harness.run_steps(3);
            assert!(store::kept::parts().unwrap().grid);
            harness.hover_at(pos2(700.0, 840.0));
            harness.run_steps(2);
            picture(&mut harness, &format!("parts-grid-{night}.png"));
            // Another window starts the way this one was left.
            let mut other = window(LARGE, theme);
            other.run_steps(2);
            assert!(other.state().shelf.kept.grid);

            harness.get_by_label(Group::Power.title()).click();
            harness.run_steps(3);
            let power: Vec<Kind> = library::kinds()
                .into_iter()
                .filter(|kind| library::group(*kind) == Group::Power)
                .collect();
            for id in ["servo", "motor", "relay"] {
                assert!(power.contains(&Kind::ours(id)), "{id}");
            }
            let power: Vec<String> = power.into_iter().map(library::title).collect();
            assert_eq!(names(&harness), power);
            picture(&mut harness, &format!("parts-group-{night}.png"));
            // Something looked for is looked for everywhere.
            harness.state_mut().query = "led".to_owned();
            harness.run_steps(3);
            let found = names(&harness);
            assert_eq!(found.len(), library::find("led").len());
            assert!(found.contains(&library::title(Kind::ours("oled"))));
        }
        store::save_parts(&Kept::default());
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_card_tells_of_a_part_before_it_is_placed() {
        for size in [LARGE, vec2(1000.0, 700.0)] {
            let mut harness = window(size, egui::Theme::Dark);
            harness.run_steps(3);
            harness.state_mut().query = "led".to_owned();
            harness.run_steps(3);
            let row = harness.get_by_label("LED").rect();
            harness.hover_at(row.center());
            harness.run_steps(3);
            // Only passing over it, nothing comes up.
            assert!(harness.state().shelf.card.is_none());
            harness.run_steps(34);
            assert!(harness.state().shelf.card.is_some());
            let need = library::needs(Kind::ours("led").with_chosen("color", "red"))[0];
            assert!(shows(&harness, need));
            picture(&mut harness, &format!("parts-card-{}.png", size.x));
            // Asked for, it stays when the pointer goes away.
            let about = format!("{} LED", tr("About:", "Sobre:"));
            harness.get_by_label(&about).click();
            harness.run_steps(2);
            harness.hover_at(size.to_pos2() - vec2(400.0, 30.0));
            harness.run_steps(4);
            let put = tr("Put it on the bench", "Pôr na bancada");
            assert!(shows(&harness, put));
            // Escape puts it away, and what is selected stays so.
            harness.state_mut().asked = Some(protobench_view::Thing::Chip);
            harness.key_press(Key::Escape);
            harness.run_steps(2);
            assert!(!shows(&harness, put));
            assert!(harness.state().asked.is_some());
            harness.hover_at(row.center());
            harness.run_steps(3);
            harness.get_by_label(&about).click();
            harness.run_steps(3);
            harness.get_by_label(put).click();
            harness.run_steps(2);
            assert!(!shows(&harness, put));
            assert!(harness.state().carry.is_some());
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn on_a_phone_the_parts_come_from_below_and_a_tap_picks_one() {
        for (theme, night) in [(egui::Theme::Dark, "night"), (egui::Theme::Light, "day")] {
            let mut harness = window(PHONE, theme);
            harness.run_steps(4);
            harness
                .get_by_label(tr("List of parts", "Lista de componentes"))
                .click();
            harness.run_steps(3);
            picture(&mut harness, &format!("parts-phone-{night}.png"));
            // A finger that slides over the parts scrolls them.
            let top = |harness: &Harness<'static, App>| harness.state().shelf.drawn[0].1.top();
            let first = top(&harness);
            let middle = pos2(195.0, 560.0);
            harness.event(Event::Touch {
                device_id: egui::TouchDeviceId(1),
                id: egui::TouchId(1),
                phase: egui::TouchPhase::Start,
                pos: middle,
                force: None,
            });
            drag(&mut harness, middle, middle - vec2(0.0, 90.0));
            assert!(harness.state().carry.is_none());
            harness.drop_at(middle - vec2(0.0, 90.0));
            harness.run_steps(3);
            assert!(harness.state().carry.is_none());
            assert!(top(&harness) < first - 40.0);

            harness.state_mut().query = "servo".to_owned();
            harness.run_steps(3);
            let about = format!("{} Servo", tr("About:", "Sobre:"));
            harness.get_by_label(&about).click();
            harness.run_steps(3);
            picture(&mut harness, &format!("parts-phone-card-{night}.png"));
            harness.get_by_label(Page::Wiring.title()).click();
            harness.run_steps(3);
            assert!(shows(
                &harness,
                &held(library::needs(Kind::ours("servo"))[0])
            ));
            picture(&mut harness, &format!("guide-phone-{night}.png"));
            harness.get_by_label(tr("Close", "Fechar")).click();
            harness.run_steps(3);
            harness.get_by_label("Servo").click();
            harness.run_steps(2);
            assert!(matches!(
                harness.state().carry,
                Some(Carry::Part {
                    kind,
                    follows: true,
                    ..
                }) if kind.is("servo")
            ));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_guide_of_a_part_shows_how_it_is_wired() {
        let parts = [
            ("led", Kind::ours("led").with_chosen("color", "red")),
            (
                "dht22",
                Kind::ours("dht22")
                    .with("celsius", 24.0)
                    .with("humidity", 50.0),
            ),
            ("servo", Kind::ours("servo")),
            ("oled", Kind::ours("oled")),
            ("keypad", Kind::ours("keypad")),
            ("transistor", Kind::ours("transistor")),
            ("ws2812", Kind::ours("ws2812")),
            ("motor", Kind::ours("motor")),
            ("relay", Kind::ours("relay")),
            ("shift", Kind::ours("shift_register")),
        ];
        for (theme, night) in [(egui::Theme::Dark, "night"), (egui::Theme::Light, "day")] {
            let mut harness = window(LARGE, theme);
            harness.run_steps(3);
            for (name, kind) in parts {
                harness.state_mut().tell_of(kind);
                harness.run_steps(3);
                harness.get_by_label(Page::Wiring.title()).click();
                harness.run_steps(3);
                assert!(shows(&harness, &crate::wiring::told(kind)), "{name}");
                picture(&mut harness, &format!("guide-{name}-{night}.png"));
            }
            for page in Page::ALL {
                harness.state_mut().tell_of(parts[0].1);
                harness.state_mut().shelf.page = page;
                harness.run_steps(3);
                let page = format!("{page:?}").to_lowercase();
                picture(&mut harness, &format!("guide-page-{page}-{night}.png"));
            }
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_part_that_goes_with_another_is_one_click_away() {
        let mut harness = window(LARGE, egui::Theme::Light);
        harness.run_steps(3);
        harness.state_mut().query = "dht11".to_owned();
        harness.run_steps(3);
        // The search offers what goes with what it found, and does not count
        // it as found.
        assert_eq!(names(&harness).len(), 1);
        let dht22 = Kind::ours("dht22")
            .with("celsius", 24.0)
            .with("humidity", 50.0);
        let name = library::called(dht22);
        let label = format!("{} {name}", tr("Goes with it:", "Vai junto:"));
        picture(&mut harness, "guide-related.png");
        harness.get_by_label(&label).click();
        harness.run_steps(3);
        let told = |harness: &Harness<'static, App>| harness.state().shelf.card.map(|c| c.kind);
        assert!(guide::alike(told(&harness).unwrap(), dht22));
        // From its card to another, and back.
        let oled = library::called(Kind::ours("oled"));
        let label = format!("{} {oled}", tr("Related:", "Relacionado:"));
        harness.get_by_label(Page::Related.title()).click();
        harness.run_steps(3);
        picture(&mut harness, "guide-related-card.png");
        harness.get_by_label(&label).click();
        harness.run_steps(3);
        assert_eq!(told(&harness), Some(Kind::ours("oled")));
        let back = format!("{} {name}", tr("Back to", "Voltar pra"));
        harness.get_by_label(&back).click();
        harness.run_steps(3);
        assert!(guide::alike(told(&harness).unwrap(), dht22));
        assert!(!shows(&harness, &back));
        // The card is over the bench: what is let go on it is not let go there.
        let stands = harness.state().shelf.stands.unwrap();
        assert!(harness.state().is_covered(stands.center()));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_guide_opens_an_example_that_has_the_part() {
        for size in [LARGE, PHONE] {
            let mut harness = window(size, egui::Theme::Dark);
            harness.run_steps(3);
            harness.state_mut().tell_of(Kind::ours("ws2812"));
            harness.state_mut().shelf.page = Page::Example;
            harness.run_steps(3);
            let example = guide::practice(Kind::ours("ws2812")).example().unwrap();
            let name = tr(example.name[0], example.name[1]);
            let open = format!("{} {name}", tr("Open the example", "Abrir o exemplo"));
            let button = harness.get_by_label(&open);
            button.scroll_to_me();
            harness.run_steps(20);
            harness.get_by_label(&open).click();
            harness.run_steps(3);
            assert_eq!(harness.state().sim.opened.project.name, name);
            assert!(harness.state().shelf.card.is_none());
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_part_on_the_bench_has_the_same_guide_in_the_inspector() {
        let mut harness = window(LARGE, egui::Theme::Light);
        harness.run_steps(3);
        let parts = &harness.state().sim.opened.project.parts;
        let led = parts.iter().position(|p| p.kind.is("led"));
        harness.state_mut().asked = Some(protobench_view::Thing::Part(led.unwrap()));
        harness.state_mut().shelf.placed = Page::Wiring;
        harness.run_steps(4);
        picture(&mut harness, "guide-inspector.png");
        let red = Kind::ours("led").with_chosen("color", "red");
        assert!(shows(&harness, &crate::wiring::told(red)));
        // With the list away, the guide of another part shows by itself.
        harness.state_mut().listed = false;
        harness.state_mut().tell_of(Kind::ours("rgb_led"));
        harness.run_steps(4);
        assert!(shows(&harness, tr("Put it on the bench", "Pôr na bancada")));
        picture(&mut harness, "guide-alone.png");
    }
}
