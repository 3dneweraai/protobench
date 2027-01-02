//! The shopping list: what to buy to make the project on a real table, and
//! how to wire it there. A panel beside the bench, with a table for each, and
//! both as text to copy. Where to buy it is on a page of ours, which it opens:
//! no link to a store is in here.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::sync::Arc;

use eframe::egui::{
    self, Align, Color32, FontId, Galley, Key, Layout, Modifiers, OpenUrl, Pos2, Rect, RichText,
    ScrollArea, Sense, Shape, Stroke, StrokeKind, TextureId, Ui, Vec2, pos2, text::LayoutJob, vec2,
};
use protobench_project::{Both, Buy, Good, Project, WIRE_NAMES, wire_color};
use protobench_publish::shop;

use crate::{
    app::App,
    bars::{Bar, OnBar},
    column::Column,
    feature::{Action, Feature, Section, Sign, on_desk},
    files::copy_sign,
    keys::hands_free,
    library,
    panels::portrait,
    store,
    text::{Language, language, of, tr},
    theme::{self, Glass, Tokens, icon},
};

pub(crate) mod costs;

use costs::{Costs, FOOT, Told};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("shopping")
    .actions(ACTIONS)
    .tools(on_desk!(crate::mcp::shopping::TOOLS))
    .places(&[("shopping", "the shopping list")])
    .shows(&[("the shopping list", |app| app.is_in_column(&COLUMN))])
    .column(&COLUMN)
    .bar(&[OnBar::new("shopping", Bar::Project, 70)
        .lit(App::shows_shopping)
        .leaves(10)]);

/// The list, where the inspector is.
pub(crate) const COLUMN: Column = Column::new("shopping", App::shopping);

const ACTIONS: &[Action] = &[Action::new(
    "shopping",
    Section::Panels,
    ["Shopping list", "Lista de compras"],
    "buy purchase cart store kit materials bom wiring comprar carrinho loja onde materiais \
         montagem",
    Sign::Drawn(cart),
    |app, _| {
        if app.comes_forward(App::shows_shopping) {
            app.toggle_shopping();
        }
    },
)
.key(Modifiers::NONE, Key::B)
.on(|app| app.shows_shopping() && !app.is_behind())
.at(90)
.when(hands_free)];

/// The side of the picture of what is bought.
const PICTURE: f32 = 40.0;
/// The room of the box beside it, ticked for what the person has.
const TICK: f32 = 26.0;
/// For how long it is said that the list was copied, in seconds.
const COPIED: f64 = 2.0;

/// Under what name it is kept what the person has at home. In a browser it is
/// the same the page where parts are bought reads and writes.
const HAVE: &str = "shop.have";

/// Which of the two tables shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    Buy,
    Wire,
}

/// The panel, and how it was left.
#[derive(Debug, Default)]
pub(crate) struct Shopping {
    page: Page,
    pub(crate) costs: Costs,
    /// What the person said they already have, by the [`Good::id`] of each.
    have: BTreeSet<String>,
    /// Until when it is said that it was copied.
    copied: Option<f64>,
    /// Where the tables are, and every text that was drawn in them.
    #[cfg(test)]
    drawn: (Option<Rect>, Vec<Rect>),
    /// Where the sum under them is.
    #[cfg(test)]
    foot: Option<Rect>,
}

impl Shopping {
    /// What the person has, as it was kept last: by this window, or by the page
    /// where parts are bought.
    fn remember(&mut self) {
        let kept = store::load_text(HAVE);
        let kept = kept.and_then(|kept| serde_json::from_str(&kept).ok());
        self.have = kept.unwrap_or_default();
    }

    /// Says that the person has something, or takes it back.
    fn turn(&mut self, id: String) {
        if !self.have.remove(&id) {
            self.have.insert(id);
        }
        if let Ok(have) = serde_json::to_string(&self.have) {
            store::save_text(HAVE, &have);
        }
    }

    /// Of a list, what is still to be bought.
    fn left(&self, list: &[Buy]) -> Vec<Buy> {
        let left = list
            .iter()
            .filter(|buy| !self.have.contains(&buy.good.id()));
        left.cloned().collect()
    }
}

/// What the panel is called, and what opens it.
pub(crate) fn title() -> &'static str {
    tr("Shopping list", "Lista de compras")
}

/// What the button that takes the list to the stores is called.
fn buy_kit() -> &'static str {
    tr("Buy the kit", "Comprar o kit")
}

/// How many of something, and what they are, one or several.
fn some(count: usize, one: &str, more: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { more })
}

/// With no capital, to go on with a line.
fn small(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_lowercase);
    first.chain(letters).collect()
}

/// Both tables as text, for a message or a sheet of paper.
fn as_text(project: &Project, language: Language) -> String {
    let pick = move |[english, portuguese]: Both| match language {
        Language::English => english,
        Language::Portuguese => portuguese,
    };
    let say = |english, portuguese| language.pick(english, portuguese);
    let mut text = format!(
        "{}: {}\n\n",
        say("Shopping list", "Lista de compras"),
        project.name
    );
    for buy in project.shopping() {
        let _ = write!(text, "{} × {}", buy.count, pick(buy.good.name()));
        let purpose = pick(project.purpose_words(&buy));
        if !purpose.is_empty() {
            let _ = write!(text, " ({purpose})");
        }
        text.push('\n');
    }
    if !project.parts.is_empty() {
        let _ = writeln!(text, "\n{}", say("How to wire it", "Como ligar"));
    }
    for row in project.wiring() {
        let Some(part) = project.parts.get(row.part) else {
            continue;
        };
        if row.leg == 0 {
            let name = pick(Good::Part(part.kind).name());
            let _ = writeln!(text, "\n{} · {name}", part.titled());
        }
        let _ = writeln!(
            text,
            "  {}: {} → {}",
            pick(part.kind.leg_words(row.leg)),
            pick(project.plugged_words(row.at)),
            pick(project.joined_words(&row))
        );
    }
    if !project.wires.is_empty() {
        let _ = writeln!(text, "\n{}", say("Wires", "Fios"));
    }
    for wire in &project.wires {
        let (from, to) = (project.place_words(wire.from), project.place_words(wire.to));
        let _ = write!(text, "  {} → {}", pick(from), pick(to));
        if let Some((_, names)) = wire_color(&wire.color).and_then(|n| WIRE_NAMES.get(n)) {
            let _ = write!(text, " ({})", pick(names.map(str::to_owned)));
        }
        text.push('\n');
    }
    text
}

/// Text in at most that many lines, cut short where the last one ends.
fn laid(
    ui: &Ui,
    text: &str,
    font: FontId,
    ink: Color32,
    (wide, rows): (f32, usize),
) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text.to_owned(), font, ink, wide.max(24.0));
    job.wrap.max_rows = rows;
    ui.painter().layout_job(job)
}

/// A shopping cart, around a point.
pub(crate) fn cart(painter: &egui::Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.4, ink);
    let basket = [
        at(-8.0, -6.5),
        at(-5.6, -6.5),
        at(-3.4, 3.0),
        at(5.2, 3.0),
        at(7.4, -3.8),
        at(-4.9, -3.8),
    ];
    painter.add(Shape::line(basket.to_vec(), stroke));
    for x in [-2.2, 4.0] {
        painter.circle_filled(at(x, 6.2), 1.5, ink);
    }
}

/// The board, seen from above.
fn board(painter: &egui::Painter, middle: Pos2) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let teal = Color32::from_rgb(0, 122, 135);
    let dark = Color32::from_rgb(28, 30, 34);
    let whole = Rect::from_min_max(at(-14.0, -10.0), at(14.0, 10.0));
    painter.rect_filled(whole, 2.5, teal);
    let usb = Rect::from_min_max(at(-16.5, -7.0), at(-8.0, -1.0));
    painter.rect_filled(usb, 1.0, Color32::from_rgb(190, 194, 200));
    painter.rect_filled(Rect::from_min_max(at(-3.0, 2.0), at(11.0, 5.5)), 1.0, dark);
    for (left, y) in [(-6.0, -9.0), (-3.0, 7.5)] {
        let row = Rect::from_min_max(at(left, y), at(12.5, y + 1.8));
        painter.rect_filled(row, 0.5, dark);
    }
}

/// One that stands on the breadboard, seen from above, with a row of pins at
/// each side.
fn small_board(painter: &egui::Painter, middle: Pos2) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let blue = Color32::from_rgb(11, 90, 138);
    let dark = Color32::from_rgb(28, 30, 34);
    let metal = Color32::from_rgb(190, 194, 200);
    painter.rect_filled(
        Rect::from_min_max(at(-15.0, -6.5), at(15.0, 6.5)),
        1.0,
        blue,
    );
    painter.rect_filled(
        Rect::from_min_max(at(-17.0, -3.0), at(-10.5, 3.0)),
        1.0,
        metal,
    );
    painter.rect_filled(Rect::from_min_max(at(-3.0, -3.0), at(3.0, 3.0)), 0.5, dark);
    for y in [-5.0, 5.0] {
        for x in -6..=6_i8 {
            let gold = Color32::from_rgb(230, 194, 106);
            painter.circle_filled(at(f32::from(x) * 2.1, y), 0.7, gold);
        }
    }
}

/// A breadboard, seen from above.
fn breadboard(painter: &egui::Painter, middle: Pos2) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let whole = Rect::from_min_max(at(-15.0, -11.0), at(15.0, 11.0));
    painter.rect_filled(whole, 2.5, Color32::from_rgb(240, 238, 230));
    let edge = Stroke::new(0.8, Color32::from_rgb(196, 192, 180));
    painter.rect_stroke(whole, 2.5, edge, StrokeKind::Inside);
    let red = Color32::from_rgb(216, 58, 52);
    let blue = Color32::from_rgb(63, 127, 217);
    for (y, ink) in [(-9.0, red), (9.0, blue)] {
        painter.line_segment([at(-12.5, y), at(12.5, y)], Stroke::new(1.0, ink));
    }
    let hole = Color32::from_rgb(92, 90, 84);
    for y in [-6.0_f32, -3.0, 3.0, 6.0] {
        for x in -4..=4_i8 {
            painter.circle_filled(at(f32::from(x) * 3.0, y), 0.8, hole);
        }
    }
}

/// Three wires that bend, of these colors.
fn wires(painter: &egui::Painter, middle: Pos2, inks: [Color32; 3]) {
    for (n, ink) in (0..3_u8).zip(inks) {
        let down = f32::from(n) * 5.0 - 3.0;
        let points = (0..=12_u8).map(|step| {
            let along = f32::from(step) / 12.0;
            let up = (along * std::f32::consts::PI).sin() * 7.0;
            middle + vec2(along * 26.0 - 13.0, down + 3.0 - up)
        });
        let points: Vec<Pos2> = points.collect();
        for end in [points.first(), points.last()].into_iter().flatten() {
            painter.circle_filled(*end, 2.0, ink);
        }
        painter.add(Shape::line(points, Stroke::new(2.0, ink)));
    }
}

fn shade([red, green, blue]: [u8; 3]) -> Color32 {
    Color32::from_rgb(red, green, blue)
}

/// The box of a line of the list, ticked when the person has it.
fn tick(ui: &Ui, middle: Pos2, is_on: bool, is_hovered: bool) {
    let t = theme::of(ui);
    let square = Rect::from_center_size(middle, vec2(16.0, 16.0));
    if is_on {
        ui.painter().rect_filled(square, 4.5, t.accent);
        let ink = if t.dark { t.deep } else { Color32::WHITE };
        let at = |x: f32, y: f32| middle + vec2(x, y);
        let line = vec![at(-3.8, 0.2), at(-1.2, 2.8), at(3.8, -2.8)];
        ui.painter().add(Shape::line(line, Stroke::new(1.7, ink)));
        return;
    }
    let edge = if is_hovered { t.ink_dim } else { t.ink_faint };
    let edge = Stroke::new(1.2, edge);
    ui.painter()
        .rect_stroke(square, 4.5, edge, StrokeKind::Inside);
}

/// The tables as they are drawn.
struct Tables<'a> {
    project: &'a Project,
    portraits: &'a [TextureId],
    /// What the person has, by the [`Good::id`] of each, and what of the list
    /// is still to be bought.
    have: &'a BTreeSet<String>,
    left: &'a [Buy],
    /// The line that was pressed, by its [`Good::id`].
    turned: Option<String>,
    /// What is told of the cost, when anything is.
    told: Option<Told>,
    /// Where every text went.
    texts: Vec<Rect>,
}

impl Tables<'_> {
    fn text(&mut self, ui: &Ui, at: Pos2, galley: Arc<Galley>, ink: Color32) {
        self.texts.push(Rect::from_min_size(at, galley.size()));
        ui.painter().galley(at, galley, ink);
    }

    /// The picture of what is bought, on a tile of its own.
    fn picture(&self, ui: &Ui, tile: Rect, buy: &Buy) {
        let t = theme::of(ui);
        let painter = ui.painter();
        painter.rect_filled(tile, 9.0, t.inset);
        match buy.good {
            Good::Board(own) if own.is_on_breadboard() => small_board(painter, tile.center()),
            Good::Board(_) => board(painter, tile.center()),
            Good::Breadboard => breadboard(painter, tile.center()),
            Good::Jumpers(_) => {
                // The colors there are most of; the usual three without any.
                let mut inks = [3, 1, 2].map(|n: usize| shade(WIRE_NAMES[n].0));
                for (ink, (color, _)) in inks.iter_mut().zip(&buy.colors) {
                    if let Some((named, _)) = WIRE_NAMES.get(*color) {
                        *ink = shade(*named);
                    }
                }
                wires(painter, tile.center(), inks);
            }
            Good::Part(kind) => {
                if let Some(id) = self.portraits.get(library::picture_of(kind)) {
                    portrait(painter, *id, tile.shrink(2.0), Color32::WHITE);
                }
            }
        }
    }

    /// What to buy: a line for each thing.
    fn buying(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let list = self.project.shopping();
        for (n, buy) in list.iter().enumerate() {
            let wide = ui.available_width();
            let count = format!("{} ×", buy.count);
            let font = theme::medium(14.0);
            let count = laid(ui, &count, font, t.ink, (80.0, 1));
            let id = buy.good.id();
            let has = self.have.contains(&id);
            let left = TICK + PICTURE + 14.0;
            let room = wide - left - count.size().x - 16.0;
            let name = of(buy.good.name());
            let purpose = of(self.project.purpose_words(buy));
            let cost = self.told.as_ref().and_then(|told| told.line(n));
            let label = match &cost {
                Some(cost) => format!("{} × {name}, {}", buy.count, small(cost)),
                None => format!("{} × {name}", buy.count),
            };
            let (ink, dim) = if has {
                (t.ink_faint, t.ink_faint)
            } else {
                (t.ink, t.ink_dim)
            };
            let name = laid(ui, &name, theme::medium(13.5), ink, (room, 3));
            let under = [Some(purpose).filter(|text| !text.is_empty()), cost];
            let under = under.into_iter().flatten();
            let under = under.map(|text| {
                let font = theme::regular(11.5);
                laid(ui, &text, font, dim, (room, 3))
            });
            let under: Vec<Arc<Galley>> = under.collect();
            let more: f32 = under.iter().map(|text| text.size().y + 3.0).sum();
            let words = name.size().y + more;
            let tall = (words + 18.0).max(PICTURE + 14.0);
            let (rect, response) = ui.allocate_exact_size(vec2(wide, tall), Sense::click());
            let about = tr("Tick what you already have", "Marque o que você já tem");
            let response = response.on_hover_text(about);
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::CheckBox, true, has, &label)
            });
            if response.clicked() {
                self.turned = Some(id);
            }
            let box_at = pos2(rect.left() + 8.0, rect.center().y);
            tick(ui, box_at, has, response.hovered());
            if n > 0 {
                let line = Stroke::new(1.0, t.rule);
                let across = rect.left() + left..=rect.right();
                ui.painter().hline(across, rect.top(), line);
            }
            let tile = pos2(rect.left() + TICK, rect.center().y - PICTURE / 2.0);
            let tile = Rect::from_min_size(tile, vec2(PICTURE, PICTURE));
            self.picture(ui, tile, buy);
            let mut at = pos2(rect.left() + left, rect.center().y - words / 2.0);
            let mut down = name.size().y + 3.0;
            self.text(ui, at, name, ink);
            for under in under {
                at.y += down;
                down = under.size().y + 3.0;
                self.text(ui, at, under, dim);
            }
            let at = pos2(
                rect.right() - count.size().x,
                rect.center().y - count.size().y / 2.0,
            );
            self.text(ui, at, count, ink);
        }
        let left = self.left;
        self.notes(ui, left);
    }

    /// A line of the wiring: each text in a column of its own, as wide as
    /// its share of the room.
    fn cells(&mut self, ui: &mut Ui, indent: f32, cells: &[(f32, &str, Color32)], said: &str) {
        const APART: f32 = 8.0;
        let wide = ui.available_width() - indent;
        let font = theme::regular(12.5);
        let mut left = indent;
        let mut all = Vec::new();
        for (share, text, ink) in cells {
            let room = wide * share;
            let galley = laid(ui, text, font.clone(), *ink, (room - APART, 4));
            all.push((left, galley, *ink));
            left += room;
        }
        let tall = all.iter().map(|(_, text, _)| text.size().y);
        let tall = tall.fold(0.0, f32::max) + 9.0;
        let size = vec2(ui.available_width(), tall);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        for (left, galley, ink) in all {
            self.text(ui, rect.min + vec2(left, 4.5), galley, ink);
        }
        if !said.is_empty() {
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, said));
        }
    }

    /// How to wire it: where each leg goes, and then each wire.
    fn wiring(&mut self, ui: &mut Ui) {
        const SHARES: [f32; 3] = [0.34, 0.32, 0.34];
        let t = theme::of(ui);
        // In the column every point goes to the words.
        let indent = if ui.available_width() < 320.0 {
            0.0
        } else {
            36.0
        };
        let project = self.project;
        if project.parts.is_empty() && project.wires.is_empty() {
            ui.add_space(48.0);
            ui.vertical_centered(|ui| {
                let nothing = tr(
                    "Nothing to wire yet. Put parts on the bench and they show here.",
                    "Nada pra ligar ainda. Ponha componentes na bancada e eles aparecem aqui.",
                );
                ui.label(RichText::new(nothing).color(t.ink_dim));
            });
            // Clear of the line over the buttons.
            ui.add_space(48.0);
            return;
        }
        let note = tr(
            "Leave the USB cable out of the board until everything is wired. The letters of the \
             rows and the numbers of the columns are printed on the breadboard.",
            "Deixe o cabo USB fora da placa até terminar de ligar tudo. As letras das linhas e os \
             números das colunas estão impressos na protoboard.",
        );
        let wide = ui.available_width();
        let note = laid(ui, note, theme::regular(12.0), t.ink_dim, (wide, 6));
        let (rect, _) = ui.allocate_exact_size(vec2(wide, note.size().y), Sense::hover());
        self.text(ui, rect.min, note, t.ink_dim);
        ui.add_space(14.0);
        let heads = [
            tr("Leg", "Perna"),
            tr("Goes in", "Encaixa em"),
            tr("Joined to", "Ligada a"),
        ];
        for row in project.wiring() {
            let Some(part) = project.parts.get(row.part) else {
                continue;
            };
            if row.leg == 0 {
                self.heading(ui, row.part);
            }
            // What each column is, once: further down it speaks for itself.
            if row.leg == 0 && row.part == 0 {
                let [one, two, three] = heads;
                let [a, b, c] = SHARES;
                let ink = t.ink_faint;
                let cells = [(a, one, ink), (b, two, ink), (c, three, ink)];
                self.cells(ui, indent, &cells, "");
            }
            let leg = of(part.kind.leg_words(row.leg));
            let at = of(project.plugged_words(row.at));
            let to = of(project.joined_words(&row));
            let ink = if row.joined.is_empty() {
                t.ink_faint
            } else {
                t.ink
            };
            let [a, b, c] = SHARES;
            let said = format!("{} {leg}: {at}, {to}", part.titled());
            let cells = [(a, &*leg, t.ink), (b, &*at, t.ink), (c, &*to, ink)];
            self.cells(ui, indent, &cells, &said);
        }
        if project.wires.is_empty() {
            return;
        }
        ui.add_space(18.0);
        ui.label(theme::section(t, tr("WIRES", "FIOS")));
        ui.add_space(4.0);
        for wire in &project.wires {
            let color = wire_color(&wire.color).and_then(|n| WIRE_NAMES.get(n));
            let name = color.map_or("", |(_, [english, portuguese])| tr(english, portuguese));
            let from = of(project.place_words(wire.from));
            let to = format!("→ {}", of(project.place_words(wire.to)));
            let top = ui.cursor().top();
            let left = ui.cursor().left();
            let said = format!("{from} {to} {name}");
            let cells = [
                (0.34, &*from, t.ink),
                (0.36, &*to, t.ink),
                (0.30, name, t.ink_dim),
            ];
            self.cells(ui, 24.0, &cells, said.trim_end());
            let ink = Color32::from_hex(&wire.color).unwrap_or(t.ink_faint);
            let middle = pos2(left + 9.0, top + 12.5);
            ui.painter().circle_filled(middle, 5.0, ink);
            // Black by night and white by day are seen by their edge.
            let edge = Stroke::new(1.0, t.rule_strong);
            ui.painter().circle_stroke(middle, 5.0, edge);
        }
    }

    /// Over the legs of a part: its picture, what it is called and what it is.
    fn heading(&mut self, ui: &mut Ui, part: usize) {
        let t = theme::of(ui);
        let Some(its) = self.project.parts.get(part) else {
            return;
        };
        if part > 0 {
            ui.add_space(12.0);
        }
        let name = of(Good::Part(its.kind).name());
        let title = format!("{} · {name}", its.titled());
        let wide = ui.available_width();
        let words = laid(ui, &title, theme::medium(13.5), t.ink, (wide - 36.0, 2));
        let size = vec2(wide, words.size().y.max(28.0));
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &title));
        let tile = pos2(rect.left(), rect.center().y - 14.0);
        let tile = Rect::from_min_size(tile, vec2(28.0, 28.0));
        ui.painter().rect_filled(tile, 7.0, t.inset);
        if let Some(id) = self.portraits.get(library::picture_of(its.kind)) {
            portrait(ui.painter(), *id, tile.shrink(1.0), Color32::WHITE);
        }
        let at = pos2(rect.left() + 36.0, rect.center().y - words.size().y / 2.0);
        self.text(ui, at, words, t.ink);
    }
}

impl App {
    /// Shows the shopping list, from what to buy, in the place of what is
    /// asked about, of the problems and of the chip.
    pub(crate) fn open_shopping(&mut self) {
        self.open_in_column(&COLUMN);
        let shopping = self.states.get_mut::<Shopping>();
        shopping.page = Page::Buy;
        shopping.copied = None;
        shopping.remember();
        shopping.costs.want();
    }

    /// Whether it is what shows: something that is asked about comes over it,
    /// until that is closed.
    pub(crate) fn shows_shopping(&self) -> bool {
        self.shows_in_column(&COLUMN)
    }

    /// Shows it, or puts it away when it is what shows.
    pub(crate) fn toggle_shopping(&mut self) {
        if self.shows_shopping() {
            self.clear_column();
        } else {
            self.open_shopping();
        }
    }

    /// The list, in the column of the inspector, or from below on a phone.
    pub(crate) fn shopping(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        /// What is over and under the tables, with the edges of the panel.
        const AROUND: f32 = 170.0;
        let t = theme::of(ui);
        ui.set_max_height(size.y);
        glass.panel(ui, 16, 14, |ui| {
            ui.set_width(size.x - 28.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.horizontal(|ui| {
                ui.set_height(28.0);
                let name = RichText::new(title()).font(theme::bold(14.0));
                ui.label(name.color(t.ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let close = tr("Close the shopping list", "Fechar a lista de compras");
                    if theme::icon_button(ui, icon::CLOSE, close, false).clicked() {
                        self.clear_column();
                    }
                });
            });
            let sum = self.how_much();
            ui.label(RichText::new(sum).size(12.0).color(t.ink_dim));
            ui.add_space(10.0);
            let pages = [
                (Page::Buy, tr("What to buy", "O que comprar")),
                (Page::Wire, tr("How to wire it", "Como ligar")),
            ];
            if let Some(page) = theme::segmented(ui, &pages, self.states.get::<Shopping>().page) {
                self.states.get_mut::<Shopping>().page = page;
            }
            ui.add_space(8.0);
            let project = &self.sim.opened.project;
            let shopping = self.states.get::<Shopping>();
            let page = shopping.page;
            let list = project.shopping();
            let left = shopping.left(&list);
            let told = shopping.costs.of(&list, &left);
            let told = told.filter(|_| page == Page::Buy);
            let foot = told.as_ref().map_or(0.0, |_| FOOT);
            let mut tables = Tables {
                project,
                portraits: &self.portraits,
                have: &shopping.have,
                left: &left,
                turned: None,
                told,
                texts: Vec::new(),
            };
            let shown = ScrollArea::vertical()
                .id_salt((page == Page::Buy, "shopping list"))
                .max_height((size.y - AROUND - foot).max(60.0))
                .auto_shrink([false, true])
                .show(ui, |ui| match page {
                    Page::Buy => tables.buying(ui),
                    Page::Wire => tables.wiring(ui),
                });
            // What it is given is all the room there is: a short list ends
            // where its last line does.
            let mut body = shown.inner_rect;
            body.max.y = body.max.y.min(body.min.y + shown.content_size.y);
            let (told, turned) = (tables.told.take(), tables.turned.take());
            #[cfg(test)]
            {
                let texts = std::mem::take(&mut tables.texts);
                self.states.get_mut::<Shopping>().drawn = (Some(body), texts);
            }
            if let Some(id) = turned {
                self.states.get_mut::<Shopping>().turn(id);
            }
            let across = Stroke::new(1.0, t.rule);
            ui.painter().hline(body.x_range(), body.bottom(), across);
            #[cfg(test)]
            {
                self.states.get_mut::<Shopping>().foot = None;
            }
            if let Some(told) = told {
                self.states.get_mut::<Shopping>().costs.foot(ui, &told);
                #[cfg(test)]
                {
                    let below = Rect::from_x_y_ranges(
                        body.x_range(),
                        body.bottom()..=ui.min_rect().bottom(),
                    );
                    self.states.get_mut::<Shopping>().foot = Some(below);
                }
            }
            ui.add_space(12.0);
            self.shopping_foot(ui, t);
        });
    }

    /// How many parts and wires there are, in words.
    fn how_much(&self) -> String {
        let project = &self.sim.opened.project;
        let parts = some(
            project.parts.len(),
            tr("part", "componente"),
            tr("parts", "componentes"),
        );
        let wires = some(project.wires.len(), tr("wire", "fio"), tr("wires", "fios"));
        format!("{parts} · {wires}")
    }

    /// Under the tables: what can be done with them.
    fn shopping_foot(&mut self, ui: &mut Ui, t: Tokens) {
        let size = vec2(ui.available_width(), 32.0);
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            // With nothing left to buy, the page has the whole list to look at.
            let list = self.sim.opened.project.shopping();
            let left = self.states.get::<Shopping>().left(&list);
            let kit = theme::main_button_with(ui, buy_kit(), cart).on_hover_text(tr(
                "Opens our page, with what is left to buy: there one click fills the cart of the \
                 store you pick",
                "Abre a nossa página com o que falta comprar: lá, um clique enche o carrinho da \
                 loja que você escolher",
            ));
            if kit.clicked() {
                let page = shop(if left.is_empty() { &list } else { &left });
                ui.ctx().open_url(OpenUrl::new_tab(page));
            }
            let is_copied = self
                .states
                .get::<Shopping>()
                .copied
                .is_some_and(|until| until > self.now);
            let (name, ink) = if is_copied {
                (tr("Copied", "Copiado"), t.ok)
            } else {
                (tr("Copy", "Copiar"), t.ink)
            };
            // A little off the words, for it is wider than a letter.
            let sign = |painter: &egui::Painter, middle: Pos2, ink| {
                copy_sign(painter, middle - vec2(3.0, 0.0), ink);
            };
            let about = tr(
                "Copy both tables as text",
                "Copiar as duas tabelas como texto",
            );
            let copy = theme::button_with(ui, name, ink, sign).on_hover_text(about);
            if copy.clicked() {
                let text = as_text(&self.sim.opened.project, language());
                ui.ctx().copy_text(text);
                self.states.get_mut::<Shopping>().copied = Some(self.now + COPIED);
                let after = std::time::Duration::from_secs_f64(COPIED);
                ui.ctx().request_repaint_after(after);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use protobench_project::{Board, Jumper};

    use super::*;

    fn example(name: &str) -> Project {
        let example = crate::EXAMPLES.iter().find(|e| e.name[0] == name);
        Project::read(example.unwrap().project).unwrap()
    }

    #[test]
    fn the_shopping_list_is_found_by_its_words() {
        use crate::palette::tests::finds;
        finds(&[
            ("lista de compras", "shopping"),
            ("shopping list", "shopping"),
            ("comprar", "shopping"),
            ("onde comprar", "shopping"),
            ("comprar kit", "shopping"),
        ]);
    }

    #[test]
    fn the_text_has_both_tables_in_either_language() {
        let mut project = example("Crossing");
        project.parts[1].name = Some("Stop".to_owned());
        let text = as_text(&project, Language::English);
        for line in [
            "Shopping list: Crossing",
            "1 × Arduino Uno R3, with its USB cable",
            "5 × Resistor 220 Ω (R1, R2, R3, R4, R5)",
            "2 × Red LED, 5 mm (Stop (D1), D4)",
            "How to wire it",
            "Stop (D1) · Red LED, 5 mm",
            "  + (long leg): hole c3 → R1 leg 2",
            "  − (short leg): hole c4 → GND",
            "  pin D2 → hole j3 (orange)",
        ] {
            assert!(text.lines().any(|l| l == line), "{line:?} is not in {text}");
        }
        let text = as_text(&project, Language::Portuguese);
        for line in [
            "Lista de compras: Crossing",
            "2 × LED vermelho de 5 mm (Stop (D1), D4)",
            "21 × Fios jumper macho-macho (9 pretos, 3 vermelhos, 2 amarelos, 2 roxos, 1 azul, \
             1 verde, 1 laranja, 1 verde-água, 1 rosa)",
            "Como ligar",
            "  + (perna comprida): furo c3 → R1 perna 2",
            "  pino D2 → furo j3 (laranja)",
        ] {
            assert!(text.lines().any(|l| l == line), "{line:?} is not in {text}");
        }
    }

    /// Where the page where parts are bought is.
    pub(super) const SHOP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/shop");

    #[test]
    fn the_page_calls_every_part_what_the_list_does_and_has_its_picture() {
        let shop = std::path::Path::new(SHOP);
        let text = std::fs::read_to_string(shop.join("parts.json")).unwrap();
        let told: serde_json::Value = serde_json::from_str(&text).unwrap();
        let mut goods = vec![Good::Breadboard];
        goods.extend(Board::all().map(Good::Board));
        goods.extend(library::kinds().into_iter().map(Good::Part));
        goods.extend(
            [
                Jumper::MaleMale,
                Jumper::MaleFemale,
                Jumper::FemaleFemale,
                Jumper::MaleClip,
                Jumper::ClipClip,
            ]
            .map(Good::Jumpers),
        );
        for good in goods {
            let value = good.value().unwrap_or_default();
            let of = &told[good.key()];
            let of = of.get("values").map_or(of, |values| &values[&value]);
            for (n, name) in good.name().into_iter().enumerate() {
                let called = of["name"][n].as_str().unwrap_or_default();
                assert_eq!(called.replace("{value}", &value), name, "{good:?}");
                let search = of["search"][n].as_str().unwrap_or_default();
                assert!(!search.is_empty(), "{good:?}");
                // One that comes in values is looked for by its value.
                let valued = called.contains("{value}");
                assert_eq!(search.contains("{value}"), valued, "{good:?}");
            }
            let picture = shop.join("pictures").join(of["picture"].as_str().unwrap());
            assert!(picture.is_file(), "{} is not there", picture.display());
        }
    }

    /// Stores do not want links to them inside a program, and take the account
    /// of who puts one there. They are on the page, and nowhere in here.
    #[test]
    fn no_program_has_a_link_to_a_store_in_it() {
        fn look(folder: &std::path::Path, seen: &mut usize) {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    look(&path, seen);
                } else if path.extension().is_some_and(|kind| kind == "rs") {
                    *seen += 1;
                    let text = std::fs::read_to_string(&path).unwrap();
                    for store in ["amazon", "mercadolivre", "shopee", "aliexpress"] {
                        let link = format!("{store}.com");
                        assert!(!text.contains(&link), "{link} is in {}", path.display());
                    }
                }
            }
        }
        let mut seen = 0;
        let crates = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
        look(std::path::Path::new(crates), &mut seen);
        assert!(seen > 50, "only {seen} files were looked at");
    }

    #[test]
    fn what_is_left_to_buy_is_what_was_not_ticked() {
        let list = example("Crossing").shopping();
        let mut shopping = Shopping::default();
        assert_eq!(shopping.left(&list), list);
        shopping.turn("uno".to_owned());
        shopping.turn("resistor:220 Ω".to_owned());
        let left = shopping.left(&list);
        assert_eq!(left.len(), list.len() - 2);
        assert!(
            left.iter()
                .all(|buy| buy.good != Good::Board(Board::default()))
        );
        assert!(left.iter().any(|buy| buy.good.id() == "resistor:10 kΩ"));
        // As the page where parts are bought reads it.
        let kept = store::load_text(HAVE).unwrap();
        assert_eq!(kept, r#"["resistor:220 Ω","uno"]"#);
        shopping.turn("uno".to_owned());
        let mut other = Shopping::default();
        other.remember();
        assert_eq!(other.left(&list).len(), list.len() - 1);
        // What cannot be read is as nothing.
        for broken in ["", "{", "7", "[7]"] {
            store::save_text(HAVE, broken);
            other.remember();
            assert_eq!(other.left(&list), list, "{broken}");
        }
    }

    #[test]
    fn an_empty_bench_has_a_list_and_nothing_to_wire() {
        let project = Project::empty("New", "a.hex");
        let text = as_text(&project, Language::English);
        let list = "Shopping list: New\n\n1 × Arduino Uno R3, with its USB cable\n";
        assert_eq!(text, list);
        let nano = project.on(Board::named("nano").unwrap());
        let text = as_text(&nano, Language::Portuguese);
        assert!(
            text.contains("1 × Arduino Nano com os pinos soldados"),
            "{text}"
        );
    }
}

// A test runner on a pull request may have no GPU, so these wait to be asked
// for, like the others that open a window.
#[cfg(test)]
mod window_tests {
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_project::Kind;

    use super::{tests::SHOP, *};
    use crate::{
        app::tests::{picture, window},
        bars::tests::press,
        sharing::tests::shows,
        text,
    };

    type Window = Harness<'static, App>;

    fn turn_to(harness: &mut Window, example: &str) {
        let example = crate::EXAMPLES.iter().find(|e| e.name[0] == example);
        harness.state_mut().open_example(example.unwrap());
        harness.run_steps(3);
    }

    fn click(harness: &mut Window, label: &str) {
        harness.get_by_label(label).click();
        harness.run_steps(4);
    }

    /// Every text is inside the panel from side to side, and none is over
    /// another; the panel is inside the window, down to its buttons.
    fn nothing_collides(harness: &Window, tag: &str) {
        let (body, texts) = &harness.state().states.get::<Shopping>().drawn;
        let body = body.unwrap();
        assert!(!texts.is_empty(), "{tag}");
        assert!(body.height() > 150.0, "{tag}: {body:?}");
        let whole = harness.ctx.content_rect().shrink(crate::app::EDGE);
        let buy = harness.get_by_label(buy_kit());
        let copy = harness.get_by_label(tr("Copy", "Copiar"));
        for button in [buy.rect(), copy.rect()] {
            assert!(whole.contains_rect(button), "{tag}: {button:?}");
            assert!(button.left() >= body.left() - 0.5, "{tag}: {button:?}");
            assert!(button.top() > body.bottom(), "{tag}: {button:?}");
        }
        assert!(!buy.rect().intersects(copy.rect()), "{tag}");
        // The sum is all under the list and over the buttons.
        if let Some(foot) = harness.state().states.get::<Shopping>().foot {
            assert!(foot.height() <= FOOT + 0.5, "{tag}: {foot:?}");
            assert!(foot.bottom() <= buy.rect().top(), "{tag}: {foot:?}");
        }
        for (n, text) in texts.iter().enumerate() {
            let is_in = text.left() >= body.left() - 0.5 && text.right() <= body.right() + 0.5;
            assert!(is_in, "{tag}: {text:?} leaves {body:?}");
            let over = texts[..n].iter().find(|other| {
                let shared = other.intersect(*text);
                shared.width() > 0.5 && shared.height() > 0.5
            });
            assert_eq!(over, None, "{tag}: {text:?}");
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_shopping_list_fits_every_window_in_either_language() {
        let system = text::language();
        costs::pretend::serve(Some((200, costs::pretend::PRICES)));
        for (size, theme, tag) in [
            (vec2(1360.0, 860.0), egui::Theme::Dark, "1360-night"),
            (vec2(1360.0, 860.0), egui::Theme::Light, "1360-day"),
            (vec2(1000.0, 760.0), egui::Theme::Light, "1000-day"),
            (vec2(390.0, 760.0), egui::Theme::Dark, "phone-night"),
            (vec2(390.0, 760.0), egui::Theme::Light, "phone-day"),
        ] {
            for language in Language::ALL {
                text::speak(language);
                let tag = format!("{tag}-{}", language.code());
                let mut harness = window(size, theme);
                harness.run_steps(4);
                for example in ["Crossing", "Weather", "Safe"] {
                    turn_to(&mut harness, example);
                    let parts = &mut harness.state_mut().sim.opened.project.parts;
                    // As long as a name may be, of a word that does not break.
                    parts[0].name = Some("W".repeat(protobench_project::NAME_LIMIT));
                    let called = example.replace(' ', "-").to_lowercase();
                    harness.state_mut().open_shopping();
                    harness.run_steps(4);
                    nothing_collides(&harness, &tag);
                    assert!(
                        harness.state().states.get::<Shopping>().foot.is_some(),
                        "{tag}"
                    );
                    picture(&mut harness, &format!("shopping-{called}-{tag}.png"));
                    click(&mut harness, tr("How to wire it", "Como ligar"));
                    nothing_collides(&harness, &tag);
                    picture(&mut harness, &format!("shopping-{called}-wiring-{tag}.png"));
                    click(
                        &mut harness,
                        tr("Close the shopping list", "Fechar a lista de compras"),
                    );
                    assert!(!harness.state().is_in_column(&COLUMN));
                }
            }
        }
        text::speak(system);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_list_opens_from_the_title_is_copied_and_is_put_away() {
        for (size, tag) in [
            (vec2(1360.0, 860.0), "1360"),
            (vec2(1000.0, 760.0), "1000"),
            (vec2(390.0, 760.0), "phone"),
        ] {
            let mut harness = window(size, egui::Theme::Dark);
            harness.run_steps(4);
            turn_to(&mut harness, "Crossing");
            // On the bar, or with what has no room there.
            press(&mut harness, &format!("{} (B)", title()));
            assert!(harness.state().is_in_column(&COLUMN), "{tag}");
            harness.run_steps(2);
            let resistors = "5 × Resistor 220 Ω";
            assert!(shows(&harness, resistors), "{tag}");
            let sum = format!(
                "14 {} · 21 {}",
                tr("parts", "componentes"),
                tr("wires", "fios")
            );
            assert!(shows(&harness, &sum), "{tag}");

            harness.get_by_label(tr("Copy", "Copiar")).click();
            harness.step();
            let project = harness.state().sim.opened.project.clone();
            let copied = egui::OutputCommand::CopyText(as_text(&project, language()));
            let commands = &harness.output().platform_output.commands;
            assert!(commands.contains(&copied), "{commands:?}");
            harness.run_steps(2);
            assert!(shows(&harness, tr("Copied", "Copiado")));
            picture(&mut harness, &format!("shopping-copied-{tag}.png"));

            // The kit opens the page, with the list in it, and nothing else.
            harness.get_by_label(buy_kit()).click();
            harness.step();
            let page = OpenUrl::new_tab(shop(&project.shopping()));
            assert!(page.url.ends_with("&jumper:male-male=21"), "{}", page.url);
            let opened = egui::OutputCommand::OpenUrl(page);
            let commands = &harness.output().platform_output.commands;
            assert_eq!(*commands, [opened]);

            // The bench is still at hand: its keys do what they do.
            let labels = harness.state().shown.labels;
            harness.key_press(Key::L);
            harness.run_steps(2);
            assert_ne!(harness.state().shown.labels, labels);
            harness.key_press(Key::Escape);
            harness.run_steps(2);
            assert!(!harness.state().is_in_column(&COLUMN), "{tag}");
            for is_open in [true, false] {
                harness.key_press(Key::B);
                harness.run_steps(2);
                assert_eq!(harness.state().is_in_column(&COLUMN), is_open, "{tag}");
            }
        }
    }

    /// What the person ticks goes neither to the sum nor to the store, and is
    /// still ticked in another window.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_the_person_has_is_left_out_of_the_kit() {
        for (size, tag) in [(vec2(1360.0, 860.0), "1360"), (vec2(390.0, 760.0), "phone")] {
            store::save_text(HAVE, "[]");
            costs::pretend::serve(Some((200, costs::pretend::PRICES)));
            store::save_region(protobench_project::Region::Brazil);
            let mut harness = window(size, egui::Theme::Dark);
            harness.run_steps(4);
            harness.state_mut().open_shopping();
            harness.run_steps(4);
            let list = harness.state().sim.opened.project.shopping();
            // Each line has its price in what it is called: by how it begins.
            let board = tr("1 × Arduino Uno R3, with", "1 × Arduino Uno R3, com");
            let sum = |harness: &Window, [english, portuguese]: [&'static str; 2]| {
                shows(harness, tr(english, portuguese))
            };
            let whole = [
                "About R$\u{a0}97 to R$\u{a0}184",
                "Cerca de R$\u{a0}97 a R$\u{a0}184",
            ];
            let less = [
                "About R$\u{a0}37 to R$\u{a0}74",
                "Cerca de R$\u{a0}37 a R$\u{a0}74",
            ];
            assert!(sum(&harness, whole), "{tag}");
            harness.get_by_label_contains(board).click();
            harness.run_steps(4);
            assert!(sum(&harness, less), "{tag}");
            nothing_collides(&harness, tag);
            picture(&mut harness, &format!("shopping-have-{tag}.png"));
            harness.get_by_label(buy_kit()).click();
            harness.step();
            let page = OpenUrl::new_tab(shop(&list[1..]));
            assert!(!page.url.contains("uno="), "{}", page.url);
            let opened = egui::OutputCommand::OpenUrl(page);
            assert_eq!(harness.output().platform_output.commands, [opened]);

            let mut other = window(size, egui::Theme::Dark);
            other.run_steps(4);
            other.state_mut().open_shopping();
            other.run_steps(4);
            assert!(sum(&other, less), "{tag}: in another window");
            // Taken back, it is to be bought again.
            other.get_by_label_contains(board).click();
            other.run_steps(4);
            assert!(sum(&other, whole), "{tag}: taken back");
            assert_eq!(store::load_text(HAVE).as_deref(), Some("[]"), "{tag}");
        }
    }

    /// One thing at a time in the column: a part that is selected comes over
    /// the list, which is there again after it, and the chip and the problems
    /// take its place.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_list_shares_its_place_with_all_that_stands_beside_the_bench() {
        for (size, tag) in [(vec2(1360.0, 860.0), "1360"), (vec2(390.0, 760.0), "phone")] {
            let mut harness = window(size, egui::Theme::Dark);
            harness.run_steps(4);
            turn_to(&mut harness, "Crossing");
            let close = tr("Close the shopping list", "Fechar a lista de compras");
            harness.key_press(Key::B);
            harness.run_steps(3);
            assert!(shows(&harness, close), "{tag}");
            harness.state_mut().asked = Some(protobench_view::Thing::Part(1));
            harness.run_steps(3);
            assert!(!shows(&harness, close), "{tag}");
            harness.key_press(Key::Escape);
            harness.run_steps(3);
            assert!(shows(&harness, close), "{tag}");
            harness.key_press(Key::I);
            harness.run_steps(3);
            assert!(!shows(&harness, close), "{tag}");
            assert!(shows(&harness, tr("Inside the chip", "Dentro do chip")));
            harness.key_press(Key::B);
            harness.run_steps(3);
            assert!(shows(&harness, close), "{tag}");
            assert!(
                !harness.state().is_in_column(&crate::inspect::COLUMN),
                "{tag}"
            );
            harness.key_press(Key::P);
            harness.run_steps(3);
            assert!(!shows(&harness, close), "{tag}");
            assert!(harness.state().shows_problems(), "{tag}");
            harness.key_press(Key::B);
            harness.run_steps(3);
            assert!(shows(&harness, close), "{tag}");
            assert!(
                !harness.state().is_in_column(&crate::problems::COLUMN),
                "{tag}"
            );
        }
    }

    /// A part by itself over one color, for its picture on the page.
    struct Alone {
        app: App,
        picture: usize,
        over: Color32,
    }

    impl eframe::App for Alone {
        fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
            let whole = ui.ctx().content_rect();
            ui.painter().rect_filled(whole, 0.0, self.over);
            let id = self.app.portraits[self.picture];
            portrait(ui.painter(), id, whole, Color32::WHITE);
        }
    }

    /// What a part that is new to the page is looked for by: its name, in
    /// small letters and without what only parts its words.
    fn words(name: &str) -> String {
        // The comma of a number stays: 2,2 inches are not two of them.
        let name = name.to_lowercase().replace(", ", " ");
        let name = name.replace(['(', ')'], " ");
        let name = name.replace(" × ", "x").replace('²', "2");
        name.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// What its picture is called: one that is picked among a few, such as an
    /// LED by its color, has a picture for each.
    fn picture_name(kind: Kind) -> String {
        let good = Good::Part(kind);
        match good.value() {
            Some(value) if !kind.package().shopping.names.is_empty() => {
                format!("{}-{value}", good.key())
            }
            _ => good.key(),
        }
    }

    /// Gives a line in `web/shop/parts.json` to each part that has none, and
    /// leaves the others as they are, for a person may have mended them.
    fn tell_the_shop() {
        let pair = |both: &[String; 2]| {
            let [english, portuguese] = both
                .each_ref()
                .map(|text| serde_json::to_string(text).unwrap());
            format!("[{english}, {portuguese}]")
        };
        let of = |kind: Kind| {
            let good = Good::Part(kind);
            let value = good.value().unwrap_or_default();
            let name = good.name().map(|name| {
                if value.is_empty() {
                    name
                } else {
                    name.replace(&value, "{value}")
                }
            });
            let search = name.each_ref().map(|name| words(name));
            format!(
                r#"{{"name": {}, "search": {}, "picture": "{}.png"}}"#,
                pair(&name),
                pair(&search),
                picture_name(kind)
            )
        };
        let path = std::path::Path::new(SHOP).join("parts.json");
        let mut text = std::fs::read_to_string(&path).unwrap();
        let told: serde_json::Value = serde_json::from_str(&text).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for kind in library::kinds() {
            let key = Good::Part(kind).key();
            if told.get(&key).is_some() || !seen.insert(key.clone()) {
                continue;
            }
            let package = kind.package();
            let choice = package.choices.first();
            let line = match choice.filter(|_| !package.shopping.names.is_empty()) {
                Some(choice) => {
                    let all = choice.of.iter().map(|one| {
                        let line = of(kind.with_chosen(&choice.name, &one.is));
                        format!("    \"{}\": {line}", one.is)
                    });
                    let all = all.collect::<Vec<_>>().join(",\n");
                    format!("{{ \"values\": {{\n{all}\n  }} }}")
                }
                None => of(kind),
            };
            // What only joins the parts goes last.
            let last = text.find("  \"jumper\": ").unwrap();
            text.insert_str(last, &format!("  \"{key}\": {line},\n"));
        }
        std::fs::write(path, text).unwrap();
    }

    /// Draws the pictures in `web/shop/pictures`, each over nothing: what is
    /// behind it is what changes from one color to the other. With
    /// `PROTOBENCH_SHOP` it gives the page what it lacks of a new part, and the
    /// guide of the parts its list.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn each_part_has_a_picture_for_the_page() {
        let mut harness = Harness::builder()
            .with_size(vec2(160.0, 160.0))
            .wgpu()
            .build_eframe(|cc| Alone {
                app: App::new(cc, crate::Opened::blink().unwrap()).unwrap(),
                picture: 0,
                over: Color32::BLACK,
            });
        if std::env::var_os("PROTOBENCH_SHOP").is_some() {
            tell_the_shop();
            let guide = library::tests::GUIDE;
            let text = std::fs::read_to_string(guide).unwrap();
            std::fs::write(guide, library::tests::listed(&text)).unwrap();
        }
        for (n, kind) in library::kinds().into_iter().enumerate() {
            harness.state_mut().picture = n;
            let [black, white] = [Color32::BLACK, Color32::WHITE].map(|over| {
                harness.state_mut().over = over;
                harness.run_steps(2);
                harness.render().unwrap()
            });
            let mut alone = black.clone();
            for (pixel, white) in alone.pixels_mut().zip(white.pixels()) {
                let [red, green, blue, _] = pixel.0;
                let behind = white.0[1].saturating_sub(green);
                let alpha = 255 - behind;
                let full = |value: u8| {
                    let full = u32::from(value) * 255 / u32::from(alpha.max(1));
                    u8::try_from(full).unwrap_or(255)
                };
                pixel.0 = [full(red), full(green), full(blue), alpha];
            }
            let good = Good::Part(kind);
            let drawn = alone.enumerate_pixels().filter(|(.., p)| p.0[3] > 8);
            let drawn: Vec<(u32, u32)> = drawn.map(|(x, y, _)| (x, y)).collect();
            let count = drawn.len();
            assert!((400..24_000).contains(&count), "{good:?}: {count} pixels");
            // As large as it can be in a square, and in the middle of it.
            let span = |of: fn(&(u32, u32)) -> u32| {
                let ends = drawn.iter().map(of);
                let (low, high) = ends.fold((160, 0), |(l, h), n| (l.min(n), h.max(n)));
                (low, high + 1 - low)
            };
            let ((left, wide), (top, tall)) = (span(|p| p.0), span(|p| p.1));
            let side = wide.max(tall);
            let mut square = image::RgbaImage::new(side, side);
            for (x, y) in &drawn {
                let to = (x - left + (side - wide) / 2, y - top + (side - tall) / 2);
                square.put_pixel(to.0, to.1, *alone.get_pixel(*x, *y));
            }
            if std::env::var_os("PROTOBENCH_SHOP").is_some() {
                let shop = std::path::Path::new(SHOP);
                let path = shop
                    .join("pictures")
                    .join(format!("{}.png", picture_name(kind)));
                if !path.exists() {
                    square.save(path).unwrap();
                }
            }
            if let Some(folder) = std::env::var_os("PROTOBENCH_PICTURES") {
                let name = format!("part-{}.png", picture_name(kind));
                let path = std::path::Path::new(&folder).join(name);
                square.save(path).unwrap();
            }
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn an_empty_bench_says_that_there_is_nothing_to_wire() {
        let mut harness = window(vec2(1360.0, 860.0), egui::Theme::Light);
        harness.run_steps(4);
        let empty = Project::empty("New", crate::code::START);
        harness.state_mut().turn_to(empty);
        harness.state_mut().open_shopping();
        harness.run_steps(4);
        let board = tr(
            "1 × Arduino Uno R3, with its USB cable",
            "1 × Arduino Uno R3, com o cabo USB",
        );
        assert!(shows(&harness, board));
        assert!(!shows(
            &harness,
            tr("1 × Breadboard, 400 points", "1 × Protoboard de 400 furos")
        ));
        click(&mut harness, tr("How to wire it", "Como ligar"));
        let nothing = tr(
            "Nothing to wire yet. Put parts on the bench and they show here.",
            "Nada pra ligar ainda. Ponha componentes na bancada e eles aparecem aqui.",
        );
        let said = harness.get_by_label(nothing).rect();
        let copy = harness.get_by_label(tr("Copy", "Copiar")).rect();
        assert!(said.bottom() + 40.0 <= copy.top(), "{said:?} {copy:?}");
        picture(&mut harness, "shopping-empty.png");
    }
}
