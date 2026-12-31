//! The history of the project: a sheet over the bench with every version of
//! it, by the day it was saved, and what changed in each.

use eframe::egui::{
    self, Align, Align2, Color32, Context, EventFilter, Galley, Id, Key, Layout, Modal, Modifiers,
    Pos2, Rect, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, UiBuilder,
    Vec2, pos2, vec2,
};
use protobench_project::Story;
use protobench_publish::{Fetched, LONGEST_NAME, Problem, tidy};

use crate::{
    Opened,
    app::App,
    feature::{self, Feature, Section, Sign, on_desk},
    history::{About, Place, Reader, Row, Which, side},
    keys::hands_free,
    past::clock,
    projects::{answers, lines, notice, ring, wrong},
    sharing,
    text::tr,
    theme::{self, Glass, Tokens, icon},
    when::{self, Moment},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("versions")
    .actions(ACTIONS)
    .tools(on_desk!(crate::mcp::past::TOOLS))
    .sheet(feature::Sheet::new(
        |app| app.history.sheet.open,
        App::close_versions,
        App::versions,
    ))
    .places(&[
        ("versions", "the history"),
        ("asking the name of a version", "the history"),
    ])
    .shows(&[("the history", |app| app.history.sheet.open)]);

const ACTIONS: &[feature::Action] = &[feature::Action::new(
    "history",
    Section::Project,
    ["History", "Histórico"],
    "versions version before go back restore undo saves older versao versoes antes voltar \
         restaurar anterior antigo",
    Sign::Drawn(clock),
    |app, _| app.browse_versions(),
)
.key(Modifiers::NONE, Key::H)
.at(40)
.when(hands_free)];

/// How round a line of the list is.
const ROUND: u8 = 12;
/// The room between two of them.
const GAP: f32 = 8.0;
/// How wide the hour is, with the room around it.
const HOUR: f32 = 68.0;
/// How large the button that gives a name is.
const TAG: f32 = 32.0;
/// How many lines the summary of a version takes at most.
const LINES: usize = 3;

/// The name that is being given to a version.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Asking {
    which: Which,
    /// What it is called now.
    was: Option<String>,
    name: String,
    /// Whether the field still has to take the keyboard.
    is_new: bool,
}

/// The sheet, and how it was left.
#[derive(Debug, Default)]
pub(crate) struct Sheet {
    pub(crate) open: bool,
    asking: Option<Asking>,
    /// What the bench has that the last version has not, and of which two it
    /// is told.
    ahead: Option<(Which, Opened, Story)>,
    /// Every text on a line, and the line it is on.
    #[cfg(test)]
    texts: Vec<(Rect, Rect)>,
}

impl Sheet {
    /// Whether a version is being given a name.
    pub(crate) fn is_asking(&self) -> bool {
        self.asking.is_some()
    }

    /// The name that is being typed, or nothing.
    pub(crate) fn naming(&self) -> &str {
        self.asking.as_ref().map_or("", |asking| &asking.name)
    }
}

/// What was asked of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Look,
    Name,
}

/// What a version changed, in one text.
fn summary(row: &Row, about: &About<'_>) -> String {
    match about {
        About::Coming => String::new(),
        About::Failed => tr(
            "What changed could not be read.",
            "Não deu para ler o que mudou.",
        )
        .to_owned(),
        About::Broken => tr("This version cannot be opened.", "Esta versão não abre.").to_owned(),
        About::First => tr("The first version", "A primeira versão").to_owned(),
        About::Changed(story) if !story.is_empty() => sentence(story),
        // Nothing was built. Whoever saved it may have said why.
        About::Changed(_) | About::Unknown if !row.said.is_empty() && !is_ours(&row.said) => {
            row.said.clone()
        }
        About::Changed(_) => tr("Saved again as it was", "Salva de novo como estava").to_owned(),
        About::Unknown => tr("Another project", "Outro projeto").to_owned(),
    }
}

/// Whether this is what Protobench says of every save.
fn is_ours(said: &str) -> bool {
    let ends = [", from Protobench", ", changed in Protobench"];
    ends.iter().any(|end| said.ends_with(end)) || back(said).is_some()
}

/// The version that a version is again, when that is what it is.
fn back(said: &str) -> Option<&str> {
    let (before, id) = said.rsplit_once("back to ")?;
    let is_id = !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit());
    (is_id && (before.is_empty() || before.ends_with(", "))).then_some(id)
}

/// What changed, as one sentence that begins with a capital. No line of it ends
/// between a value and its unit.
fn sentence(story: &Story) -> String {
    let told = story.told(tr).join(", ");
    let units = ["Ω", "kΩ", "MΩ", "pF", "nF", "µF"];
    let told = units.iter().fold(told, |told, unit| {
        told.replace(&format!(" {unit}"), &format!("\u{a0}{unit}"))
    });
    let mut letters = told.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// The hour of a version, or a line when nobody knows it.
fn hour(row: &Row) -> String {
    row.when
        .map_or_else(|| "–".to_owned(), |when| when::here(when).time())
}

/// What a line says to whoever cannot see it.
fn label(row: &Row, about: &About<'_>) -> String {
    let mut label = hour(row);
    if let Some(name) = &row.name {
        label = format!("{label} · {name}");
    }
    let told = match about {
        About::Coming => tr("Reading…", "Lendo…").to_owned(),
        about => summary(row, about),
    };
    format!("{label} · {told}")
}

fn row_id(which: &Which) -> Id {
    Id::unique(("a version", which.place, &which.id))
}

/// A tag with its hole, for a name.
fn tag(painter: &egui::Painter, middle: Pos2, ink: Color32, is_filled: bool) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let shape = vec![
        at(-6.0, -6.0),
        at(0.4, -6.0),
        at(6.4, 0.0),
        at(0.0, 6.4),
        at(-6.0, 0.4),
    ];
    let stroke = Stroke::new(1.5, ink);
    if is_filled {
        painter.add(Shape::convex_polygon(
            shape,
            ink.gamma_multiply(0.25),
            stroke,
        ));
    } else {
        painter.add(Shape::closed_line(shape, stroke));
    }
    painter.circle_filled(at(-2.8, -2.8), 1.3, ink);
}

/// What there is to write on a line, laid out.
struct Laid {
    hour: std::sync::Arc<Galley>,
    name: Option<std::sync::Arc<Galley>>,
    told: Option<std::sync::Arc<Galley>>,
    about: Option<std::sync::Arc<Galley>>,
    tall: f32,
}

impl App {
    /// Shows the versions of the project over the bench.
    pub(crate) fn browse_versions(&mut self) {
        self.history.sheet.open = true;
        self.history.sheet.asking = None;
        self.projects.open = false;
        self.asked = None;
        self.read_versions();
    }

    pub(crate) fn close_versions(&mut self) {
        self.history.sheet.open = false;
        self.history.sheet.asking = None;
        self.history.opening = None;
    }

    /// The sheet, while it is open.
    pub(crate) fn versions(&mut self, ctx: &Context, glass: Glass) {
        if !self.history.sheet.open {
            return;
        }
        let whole = ctx.content_rect();
        let narrow = whole.width() < 700.0;
        let size = if narrow {
            whole.size()
        } else {
            let room = whole.size() - vec2(64.0, 64.0);
            vec2(room.x.min(720.0), room.y.min(800.0))
        };
        let shown = Modal::new(Id::unique("versions"))
            .backdrop_color(Color32::from_black_alpha(130))
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let (sheet, _) = ui.allocate_exact_size(size, Sense::hover());
                glass.sheet(ui, sheet, if narrow { 0 } else { 20 });
                let pad = if narrow { 16.0 } else { 24.0 };
                self.versions_sheet(ui, sheet, pad, narrow);
            });
        // What is asked is asked over it, and takes the keys first.
        let is_asking = self.history.sheet.asking.is_some();
        self.ask_name_of_version(ctx, whole);
        if !is_asking && shown.should_close() {
            self.close_versions();
        }
    }

    fn versions_sheet(&mut self, ui: &mut Ui, sheet: Rect, pad: f32, narrow: bool) {
        let t = theme::of(ui);
        #[cfg(test)]
        self.history.sheet.texts.clear();
        let left = sheet.left() + pad;
        let wide = sheet.width() - 2.0 * pad;
        let line = |top: f32, tall: f32| Rect::from_min_size(pos2(left, top), vec2(wide, tall));
        let top = sheet.top() + if narrow { 12.0 } else { 20.0 };
        let head = UiBuilder::new()
            .max_rect(line(top, 44.0))
            .layout(Layout::left_to_right(Align::Center));
        ui.scope_builder(head, |ui| self.versions_heading(ui));
        let top = top + 44.0 + 12.0;
        let across = Stroke::new(1.0, t.rule);
        ui.painter().hline(sheet.x_range(), top, across);
        let foot = if narrow { 0.0 } else { 40.0 };
        let body = Rect::from_min_max(
            pos2(left, top + 1.0),
            pos2(sheet.right() - pad, sheet.bottom() - foot),
        );
        self.versions_body(ui, body);
        if !narrow {
            ui.painter().hline(sheet.x_range(), body.bottom(), across);
            let foot = line(body.bottom(), foot);
            let keys = if self.history.reader.rows().is_empty() {
                tr("Esc closes", "Esc fecha")
            } else {
                tr(
                    "arrows move   ·   Enter looks at it   ·   Esc closes",
                    "setas movem   ·   Enter mostra   ·   Esc fecha",
                )
            };
            let (right, font) = (Align2::RIGHT_CENTER, theme::regular(12.0));
            ui.painter()
                .text(foot.right_center(), right, keys, font, t.ink_dim);
        }
        self.said_over(ui, body);
    }

    fn versions_heading(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let close = tr("Close the history", "Fechar o histórico");
            if theme::icon_button(ui, icon::CLOSE, close, false).clicked() {
                self.close_versions();
            }
            if self.history.reader.is_on_github() {
                let refresh = tr("Look on GitHub again", "Procurar de novo no GitHub");
                if theme::icon_button(ui, icon::TURN, refresh, false).clicked() {
                    self.read_versions();
                }
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let title = RichText::new(tr("History", "Histórico"));
                ui.label(title.font(theme::bold(20.0)).color(t.ink));
                let name = RichText::new(&self.sim.opened.project.name);
                let name = name.font(theme::regular(12.5)).color(t.ink_dim);
                ui.add(egui::Label::new(name).truncate());
            });
        });
    }

    fn versions_body(&mut self, ui: &mut Ui, body: Rect) {
        let reader = &mut self.history.reader;
        // From here on what shows is what is read, the first ones first.
        reader.want_nothing();
        if let Some(which) = &self.history.opening {
            reader.want(which);
        }
        let rows = reader.rows();
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            let area = ScrollArea::vertical()
                .id_salt("versions")
                .auto_shrink(false);
            area.show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.add_space(16.0);
                self.version_rows(ui, &rows);
                self.versions_end(ui, &rows);
                ui.add_space(24.0);
            });
        });
        self.history.reader.want_the_first();
    }

    fn version_rows(&mut self, ui: &mut Ui, rows: &[Row]) {
        self.version_arrows(ui, rows);
        let now = when::here(when::clock());
        let newest = rows.first();
        let is_ahead = newest.is_some_and(|row| self.find_ahead(row));
        let mut day: Option<Moment> = None;
        if is_ahead {
            Self::day(ui, &now.day(now), true);
            self.unsaved(ui);
            ui.add_space(GAP);
            day = Some(now);
        }
        let mut asked = None;
        for (n, row) in rows.iter().enumerate() {
            let when = row.when.map(when::here);
            if let Some(when) = when
                && day.is_none_or(|day| !day.is_same_day(when))
            {
                Self::day(ui, &when.day(now), day.is_none());
                day = Some(when);
            }
            // On the bench is the last one, when nothing was built since.
            let is_here = n == 0 && !is_ahead && self.history.sheet.ahead.is_some();
            if let Some(action) = self.version_row(ui, row, rows, is_here) {
                asked = Some((action, row));
            }
            ui.add_space(GAP);
        }
        match asked {
            Some((Action::Look, row)) => self.look_at(&row.which),
            Some((Action::Name, row)) => {
                self.history.sheet.asking = Some(Asking {
                    which: row.which.clone(),
                    was: row.name.clone(),
                    name: row.name.clone().unwrap_or_default(),
                    is_new: true,
                });
            }
            None => {}
        }
    }

    /// The day, over what was saved on it.
    fn day(ui: &mut Ui, text: &str, is_first: bool) {
        let t = theme::of(ui);
        ui.add_space(if is_first { 0.0 } else { 16.0 });
        ui.label(RichText::new(text).font(theme::bold(13.0)).color(t.ink_dim));
        ui.add_space(8.0);
    }

    /// Works out what the bench has that the last version has not. Whether
    /// it has something.
    fn find_ahead(&mut self, newest: &Row) -> bool {
        self.history.reader.want(&newest.which);
        let opened = &self.sim.opened;
        let sheet = &mut self.history.sheet;
        let is_it =
            |(which, was, _): &(Which, Opened, Story)| *which == newest.which && was == opened;
        if !sheet.ahead.as_ref().is_some_and(is_it) {
            let Some(Ok(work)) = self.history.reader.work(&newest.which) else {
                sheet.ahead = None;
                return false;
            };
            let source = self.github.source_of(&opened.project, &opened.program);
            let bench = Fetched {
                project: opened.project.clone(),
                program: opened.program.clone(),
                source: source.map(|(_, text)| text),
            };
            let story = Story::between(side(work), side(&bench));
            sheet.ahead = Some((newest.which.clone(), opened.clone(), story));
        }
        let ahead = sheet.ahead.as_ref();
        ahead.is_some_and(|(_, _, story)| !story.is_empty())
    }

    /// The bench, when it has what no version has.
    fn unsaved(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let Some((_, _, story)) = &self.history.sheet.ahead else {
            return;
        };
        let wide = ui.available_width();
        let told = lines(
            ui,
            &sentence(story),
            theme::regular(13.0),
            t.ink,
            (wide - HOUR - 16.0, LINES),
        );
        let about = tr(
            "On the bench, and not saved yet: it is, by itself, in a moment.",
            "Na bancada, e ainda não salvo: vai ser, sozinho, daqui a pouco.",
        );
        let room = (wide - HOUR - 16.0, 2);
        let about = lines(ui, about, theme::regular(12.0), t.ink_dim, room);
        let tall = told.size().y + about.size().y + 4.0 + 24.0;
        let (rect, response) = ui.allocate_exact_size(vec2(wide, tall), Sense::hover());
        let edge = Stroke::new(1.0, t.accent.gamma_multiply(0.5));
        ui.painter().rect_filled(rect, ROUND, t.accent_soft);
        ui.painter()
            .rect_stroke(rect, ROUND, edge, StrokeKind::Inside);
        let (corner, font) = (Align2::LEFT_TOP, theme::bold(13.0));
        let now = tr("Now", "Agora");
        ui.painter()
            .text(rect.min + vec2(16.0, 12.0), corner, now, font, t.accent);
        let at = rect.min + vec2(HOUR, 12.0);
        let below = at + vec2(0.0, told.size().y + 4.0);
        #[cfg(test)]
        for (at, text) in [(at, &told), (below, &about)] {
            let text = Rect::from_min_size(at, text.size());
            self.history.sheet.texts.push((text, rect));
        }
        let label = format!("{now} · {}", told.text());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &label));
        ui.painter().galley(at, told, t.ink);
        ui.painter().galley(below, about, t.ink_dim);
    }

    /// Lays a line out in the room there is for it.
    fn lay_version(&self, ui: &Ui, row: &Row, about: &About<'_>, rows: &[Row], wide: f32) -> Laid {
        let t = theme::of(ui);
        let named = row.name.is_some();
        let hour = lines(ui, &hour(row), theme::medium(13.0), t.ink, (HOUR, 1));
        let name = row.name.as_deref();
        let name = name.map(|name| lines(ui, name, theme::bold(13.5), t.ink, (wide, 2)));
        let told = summary(row, about);
        let ink = if named { t.ink_dim } else { t.ink };
        let told = Some(told).filter(|told| !told.is_empty());
        let told = told.map(|told| lines(ui, &told, theme::regular(13.0), ink, (wide, LINES)));
        let login = self.github.account.as_ref().map(|a| a.login.as_str());
        let by = row.by.as_deref().filter(|by| {
            // One's own are not signed: they nearly all are.
            login.is_none_or(|login| !login.eq_ignore_ascii_case(by))
        });
        let by = by.map(|by| format!("{} {by}", tr("by", "por")));
        let went = back(&row.said).map(|id| {
            // GitHub's are told by the start of their name.
            let older = rows.iter().find(|older| match older.which.place {
                Place::GitHub => older.which.id.starts_with(id),
                Place::Computer => older.which.id == id,
            });
            let older = older.filter(|older| older.when <= row.when);
            let now = when::here(when::clock());
            match older.and_then(|older| Some((older, older.when?))) {
                Some((
                    Row {
                        name: Some(name), ..
                    },
                    _,
                )) => {
                    format!("{} “{name}”", tr("the version", "a versão"))
                }
                Some((_, when)) => {
                    let of = tr("the version of ", "a versão ");
                    format!("{of}{}", when::here(when).told(now))
                }
                None => tr("an older version", "uma versão mais antiga").to_owned(),
            }
        });
        let went = went.map(|older| format!("{} {older}", tr("Went back to", "Voltou para")));
        let place = (row.which.place == Place::Computer && self.history.reader.is_on_github())
            .then(|| tr("only on this computer", "só neste computador").to_owned());
        let about: Vec<String> = [went, by, place].into_iter().flatten().collect();
        let about = Some(about.join("  ·  ")).filter(|about| !about.is_empty());
        let about =
            about.map(|about| lines(ui, &about, theme::regular(12.0), t.ink_dim, (wide, 2)));
        let texts = [name.as_ref(), told.as_ref(), about.as_ref()];
        let texts: Vec<f32> = texts.into_iter().flatten().map(|g| g.size().y).collect();
        // While it is being read it is as tall as most are.
        let inner = if told.is_none() { 18.0 } else { 0.0 };
        #[allow(clippy::cast_precision_loss)]
        let between = 3.0 * texts.len().saturating_sub(1) as f32;
        let tall = texts.iter().sum::<f32>() + between + inner;
        Laid {
            hour,
            name,
            told,
            about,
            tall: (tall + 24.0).max(TAG + 16.0).round(),
        }
    }

    /// One version. What was asked of it, if anything was.
    fn version_row(
        &mut self,
        ui: &mut Ui,
        row: &Row,
        rows: &[Row],
        is_here: bool,
    ) -> Option<Action> {
        let t = theme::of(ui);
        let wide = ui.available_width();
        let here = is_here.then(|| {
            let here = tr("On the bench", "Na bancada").to_owned();
            let ink = t.accent;
            ui.painter().layout_no_wrap(here, theme::medium(11.5), ink)
        });
        let pill = here.as_ref().map_or(0.0, |here| here.size().x + 24.0);
        let room = wide - HOUR - TAG - 16.0 - pill;
        let (laid, label) = {
            let about = self.history.reader.about(row);
            let laid = self.lay_version(ui, row, &about, rows, room);
            (laid, label(row, &about))
        };
        let (rect, _) = ui.allocate_exact_size(vec2(wide, laid.tall), Sense::hover());
        let id = row_id(&row.which);
        let response = ui.interact(rect, id, Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        if response.has_focus() {
            // The arrows are the list's, and not for whatever is nearest.
            let filter = EventFilter {
                vertical_arrows: true,
                ..EventFilter::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        }
        if response.gained_focus() {
            ui.scroll_to_rect(rect.expand(GAP), None);
        }
        let mut chosen = response.clicked().then_some(Action::Look);
        let place = pos2(rect.right() - 8.0 - TAG / 2.0, rect.top() + 8.0 + TAG / 2.0);
        let place = Rect::from_center_size(place, Vec2::splat(TAG));
        let naming = self.owns_versions().then(|| {
            let button = ui.interact(place, id.with("name"), Sense::click());
            let called = match &row.name {
                Some(name) => format!("{} “{name}”", tr("Change the name", "Mudar o nome")),
                None => format!(
                    "{} {}",
                    tr("Give a name to the version of", "Dar um nome à versão das"),
                    hour(row)
                ),
            };
            button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &called));
            button
        });
        if naming.as_ref().is_some_and(egui::Response::clicked) && !self.history.reader.is_naming()
        {
            chosen = Some(Action::Name);
        }
        if !ui.is_rect_visible(rect) {
            return chosen;
        }
        self.history.reader.want_story(row);

        let is_over = response.hovered() || naming.as_ref().is_some_and(egui::Response::hovered);
        let is_looked_at = self.history.looked_at() == Some(&row.which);
        let fill = if response.is_pointer_button_down_on() {
            t.rule_strong
        } else {
            t.raised
        };
        ui.painter().rect_filled(rect, ROUND, fill);
        let edge = match (is_looked_at, is_over) {
            (true, _) => t.accent,
            (_, true) => t.rule_strong,
            _ => t.rule,
        };
        let edge = Stroke::new(1.0, edge);
        ui.painter()
            .rect_stroke(rect, ROUND, edge, StrokeKind::Inside);
        if response.has_focus() {
            ring(ui, rect, ROUND);
        }
        let mut texts = Vec::new();
        let mut write = |at: Pos2, text: std::sync::Arc<Galley>| {
            texts.push(Rect::from_min_size(at, text.size()));
            ui.painter().galley(at, text, t.ink);
        };
        write(rect.min + vec2(16.0, 12.0), laid.hour);
        let left = rect.left() + HOUR;
        let mut y = rect.top() + 12.0;
        let is_coming = laid.told.is_none();
        for text in [laid.name, laid.told, laid.about].into_iter().flatten() {
            let tall = text.size().y;
            write(pos2(left, y), text);
            y += tall + 3.0;
        }
        if let Some(here) = here {
            let size = here.size() + vec2(16.0, 6.0);
            let middle = pos2(place.left() - 4.0 - size.x / 2.0, place.center().y);
            let pill = Rect::from_center_size(middle, size);
            ui.painter().rect_filled(pill, 10.0, t.accent_soft);
            write(pill.min + vec2(8.0, 3.0), here);
        }
        #[cfg(test)]
        let drawn = texts.iter().map(|text| (*text, rect));
        #[cfg(test)]
        self.history.sheet.texts.extend(drawn);
        if self.history.opening.as_ref() == Some(&row.which) {
            let at = Rect::from_center_size(pos2(rect.left() + 26.0, y + 4.0), Vec2::splat(12.0));
            let at = at.translate(vec2(0.0, (rect.bottom() - 14.0 - at.center().y).min(0.0)));
            egui::Spinner::new().color(t.accent).paint_at(ui, at);
        } else if is_coming {
            coming(
                ui,
                Rect::from_min_size(pos2(left, y + 3.0), vec2(room, 12.0)),
            );
        }
        if let Some(button) = naming {
            let fill = if button.is_pointer_button_down_on() || button.hovered() {
                t.rule_strong
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(place, 8.0, fill);
            if button.has_focus() {
                ring(ui, place, 8);
            }
            let named = row.name.is_some();
            let ink = if named { t.accent } else { t.ink_dim };
            tag(ui.painter(), place.center(), ink, named);
            button.on_hover_text(if named {
                tr("Change its name", "Mudar o nome")
            } else {
                tr("Give it a name", "Dar um nome")
            });
        }
        chosen
    }

    /// The arrows go from version to version.
    fn version_arrows(&self, ui: &Ui, rows: &[Row]) {
        if self.history.sheet.is_asking() || self.offers.is_asking() || rows.is_empty() {
            return;
        }
        let hit = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        let focused = ui.memory(egui::Memory::focused);
        let at = rows
            .iter()
            .position(|row| Some(row_id(&row.which)) == focused);
        let to = match at {
            _ if hit(Key::ArrowDown) => at.map_or(0, |at| (at + 1).min(rows.len() - 1)),
            Some(at) if hit(Key::ArrowUp) => at.saturating_sub(1),
            _ => return,
        };
        if let Some(row) = rows.get(to) {
            ui.memory_mut(|memory| {
                // The arrow was egui's too, which would go on from there.
                memory.move_focus(egui::FocusDirection::None);
                memory.request_focus(row_id(&row.which));
            });
        }
    }

    /// After the last one: more to ask for, or why there is none.
    fn versions_end(&mut self, ui: &mut Ui, rows: &[Row]) {
        let t = theme::of(ui);
        let reader = &self.history.reader;
        if let Some(problem) = reader.problem().cloned() {
            self.no_versions(ui, &problem, rows.is_empty());
            return;
        }
        let is_waiting = reader.is_listing() || !reader.is_known();
        if rows.is_empty() && !is_waiting && !reader.is_waiting() {
            let title = tr("No versions yet", "Nenhuma versão ainda");
            let text = tr(
                "Build something. Each time you stop for a moment, how it was is kept here by \
                 itself, to look at and to go back to.",
                "Monte alguma coisa. Cada vez que você para um pouco, o jeito que estava fica \
                 guardado aqui sozinho, para olhar e para voltar.",
            );
            notice(ui, icon::UNDO, title, text, |ui| {
                let build = tr("Go to the bench", "Ir para a bancada");
                if theme::main_button(ui, icon::NEXT, build).clicked() {
                    self.close_versions();
                }
            });
            return;
        }
        if is_waiting && rows.is_empty() {
            let looking = tr("Looking for the versions…", "Procurando as versões…");
            for n in 0..4 {
                let size = vec2(ui.available_width(), 56.0);
                let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
                if n == 0 {
                    let info = || egui::WidgetInfo::labeled(egui::Role::Label, true, looking);
                    response.widget_info(info);
                }
                ui.painter().rect_filled(rect, ROUND, t.raised);
                let bar = Rect::from_min_size(
                    rect.min + vec2(HOUR, 22.0),
                    vec2(rect.width() - HOUR - 48.0, 12.0),
                );
                coming(ui, bar);
                ui.add_space(GAP);
            }
            return;
        }
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            if self.history.reader.is_listing() {
                ui.add(egui::Spinner::new().size(20.0).color(t.ink_dim));
            } else if self.history.reader.goes_on() {
                let more = tr("Show older ones", "Mostrar mais antigas");
                if theme::button(ui, icon::PLUS, more, t.ink).clicked() {
                    self.history.reader.more();
                }
            } else if !rows.is_empty() {
                let text = tr("That is where it began.", "Foi aí que começou.");
                ui.label(RichText::new(text).color(t.ink_faint));
            }
        });
    }

    /// Why the versions on GitHub did not come: in the middle when there is
    /// nothing else, and after the ones that are here when there are some.
    fn no_versions(&mut self, ui: &mut Ui, problem: &Problem, is_empty: bool) {
        let t = theme::of(ui);
        let (sign, title, text) = match problem {
            Problem::Offline(_) => (
                icon::WARNING,
                tr("No connection to GitHub", "Sem conexão com o GitHub").to_owned(),
                tr(
                    "The versions that are there show once there is a network again.",
                    "As versões que estão lá aparecem quando a rede voltar.",
                )
                .to_owned(),
            ),
            other => wrong(other),
        };
        let retry = tr("Try again", "Tentar de novo");
        if is_empty {
            notice(ui, sign, &title, &text, |ui| {
                if theme::main_button(ui, icon::RESTART, retry).clicked() {
                    self.read_versions();
                }
            });
            return;
        }
        ui.add_space(8.0);
        let frame = egui::Frame::new()
            .fill(t.raised)
            .corner_radius(ROUND)
            .inner_margin(egui::Margin::symmetric(16, 12));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(RichText::new(title).font(theme::medium(13.0)).color(t.warn));
            ui.label(RichText::new(text).color(t.ink_dim));
            ui.add_space(4.0);
            if theme::button(ui, icon::RESTART, retry, t.ink).clicked() {
                self.read_versions();
            }
        });
    }

    /// Asks what a version is to be called, over the list.
    fn ask_name_of_version(&mut self, ctx: &Context, whole: Rect) {
        let Some(mut asking) = self.history.sheet.asking.clone() else {
            return;
        };
        let t = theme::tokens(ctx.global_style().visuals.dark_mode);
        let frame = egui::Frame::new()
            .fill(t.surface)
            .stroke(Stroke::new(1.0, t.rule_strong))
            .corner_radius(16)
            .inner_margin(20);
        let wide = (whole.width() - 72.0).min(400.0);
        let shown = Modal::new(Id::unique("asking the name of a version"))
            .backdrop_color(Color32::from_black_alpha(90))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(wide);
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                self.name_of_version(ui, t, &mut asking)
            });
        let is_done = shown.inner || shown.should_close();
        self.history.sheet.asking = (!is_done).then_some(asking);
    }

    fn name_of_version(&mut self, ui: &mut Ui, t: Tokens, asking: &mut Asking) -> bool {
        let title = tr("Name this version", "Dar um nome a esta versão");
        ui.label(RichText::new(title).font(theme::bold(16.0)).color(t.ink));
        let hint = tr("works with the sensor", "funciona com o sensor");
        let field = TextEdit::singleline(&mut asking.name)
            .char_limit(LONGEST_NAME)
            .hint_text(RichText::new(hint).color(t.ink_faint));
        let edit = sharing::field(ui, field);
        let called = tr("Name of the version", "Nome da versão");
        edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, called));
        if std::mem::take(&mut asking.is_new) {
            edit.request_focus();
        }
        let name = tidy(&asking.name);
        let is_taken = self.history.reader.is_taken(&name, &asking.which);
        let (text, ink) = if is_taken {
            let taken = tr(
                "Another version is called that already.",
                "Outra versão já tem esse nome.",
            );
            (taken, t.warn)
        } else if asking.was.is_some() {
            let clear = tr(
                "With nothing written, it has no name any more.",
                "Sem nada escrito, ela fica sem nome.",
            );
            (clear, t.ink_dim)
        } else {
            let about = tr(
                "To find it again later. The version stays as it is.",
                "Para achar depois. A versão continua como está.",
            );
            (about, t.ink_dim)
        };
        ui.label(RichText::new(text).color(ink));
        ui.add_space(8.0);
        let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let is_good = !is_taken && (!name.is_empty() || asking.was.is_some());
        answers(ui, |ui| {
            let save = tr("Save the name", "Salvar o nome");
            let button = ui.add_enabled_ui(is_good, |ui| theme::main_button(ui, icon::NEXT, save));
            let is_done = is_good && (button.inner.clicked() || entered);
            if is_done {
                let account = self.github.account.as_ref();
                let saves = self.saves.saves_mut();
                let reader: &mut Reader = &mut self.history.reader;
                if let Err(problem) = reader.name(&asking.which, &name, account, saves) {
                    self.tell(&sharing::say(&problem));
                }
            }
            let cancel = tr("Cancel", "Cancelar");
            is_done || theme::button(ui, icon::CLOSE, cancel, t.ink).clicked()
        })
    }
}

/// The place of a text that is on its way, which breathes while it waits.
fn coming(ui: &Ui, rect: Rect) {
    let t = theme::of(ui);
    let time = ui.input(|i| i.time);
    // Between two thirds and all of it, slowly.
    #[allow(clippy::cast_possible_truncation)]
    let breath = (0.82 + 0.18 * (time * 3.0 + f64::from(rect.top()) * 0.01).sin()) as f32;
    let bar = Rect::from_min_size(rect.min, vec2(rect.width() * 0.62, rect.height()));
    let ink = t.rule_strong.gamma_multiply(0.6 * breath);
    ui.painter().rect_filled(bar, 4.0, ink);
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(40));
}

/// The sign of the history, before its name on a button.
pub(crate) fn button(ui: &mut Ui) -> egui::Response {
    let t = theme::of(ui);
    let name = tr("History", "Histórico");
    theme::button_with(ui, name, t.ink, clock)
}

// A test runner on a pull request may have no GPU, so these wait to be asked
// for, like the others that open a window.
#[cfg(test)]
mod tests {
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_project::Kind;
    use protobench_publish::Fetched;
    use protobench_report::{Broke, What};

    use super::*;
    use crate::{
        app::tests::{picture, window},
        github::Standing,
        marks::Sign,
        sharing::tests::{github, offline, shows},
        text::{self, Language},
    };

    const SIZE: Vec2 = vec2(1360.0, 860.0);
    const PHONE: Vec2 = vec2(390.0, 760.0);
    const HOURS: u64 = 3_600;

    type Window = Harness<'static, App>;

    fn resistor(harness: &mut Window, ohms: f64) {
        harness
            .state_mut()
            .change(|project| project.parts[0].kind = Kind::ours("resistor").with("ohms", ohms));
    }

    fn ohms(app: &App) -> Kind {
        app.sim.opened.project.parts[0].kind
    }

    /// The person changes the resistor, and it goes to GitHub, that many
    /// seconds ago.
    fn saves(harness: &mut Window, ohms: f64, ago: u64) {
        github().borrow_mut().clock = when::clock() - ago;
        resistor(harness, ohms);
        harness.run_steps(1);
        harness.state_mut().github.send_now();
        for _ in 0..60 {
            harness.run_steps(2);
            let app = harness.state();
            let standing = app.github.standing(&app.sim.opened.project);
            if matches!(standing, Standing::Kept(_)) {
                return;
            }
        }
        panic!("it did not get to GitHub");
    }

    /// The same with no GitHub there: it is kept on this computer.
    fn keeps(harness: &mut Window, ohms: f64, ago: u64) {
        resistor(harness, ohms);
        harness.run_steps(1);
        let clock = when::clock() - ago;
        harness.state_mut().saves.put_away(clock);
    }

    fn open(harness: &mut Window) {
        harness.key_press(Key::H);
        harness.run_steps(40);
        assert!(harness.state().history.sheet.open);
    }

    /// What the line of a version is called.
    fn called(harness: &Window, n: usize) -> String {
        let reader = &harness.state().history.reader;
        let row = &reader.rows()[n];
        label(row, &reader.about(row))
    }

    fn click(harness: &mut Window, label: &str) {
        harness.get_by_label(label).click();
        harness.run_steps(8);
    }

    fn nothing_changes() -> &'static str {
        tr(
            "Nothing here changes your project.",
            "Nada aqui muda o seu projeto.",
        )
    }

    fn at() -> String {
        github().borrow().repositories()[0].to_owned()
    }

    #[test]
    fn a_value_and_its_unit_are_told_on_the_same_line() {
        let Opened {
            project, program, ..
        } = Opened::blink().unwrap();
        let then = Fetched {
            project,
            program,
            source: None,
        };
        let mut now = then.clone();
        now.project.parts[0].kind = Kind::ours("resistor").with("ohms", 1_000.0);
        let told = sentence(&Story::between(side(&then), side(&now)));
        assert!(told.contains("220\u{a0}Ω"), "{told}");
        assert!(told.ends_with("1\u{a0}kΩ"), "{told}");
        assert!(told.starts_with("R1 "), "{told}");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_version_is_looked_at_and_gone_back_to_and_nothing_is_lost() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        saves(&mut harness, 330.0, 50 * HOURS);
        saves(&mut harness, 470.0, 26 * HOURS);
        saves(&mut harness, 680.0, HOURS);
        // And something more, that is in no version yet.
        github().borrow_mut().clock = when::clock();
        resistor(&mut harness, 1_000.0);
        harness.run_steps(2);
        let commits = github().borrow().history(&at()).len();
        let bench = harness.state().sim.opened.clone();
        open(&mut harness);
        assert_eq!(harness.state().history.reader.rows().len(), 3);
        assert!(called(&harness, 0).contains("680"));
        assert!(shows(&harness, tr("Today", "Hoje")));

        // The keyboard is enough.
        for _ in 0..3 {
            harness.key_press(Key::ArrowDown);
            harness.run_steps(2);
        }
        assert!(harness.get_by_label(&called(&harness, 2)).is_focused());
        harness.key_press(Key::Enter);
        harness.run_steps(60);
        let app = harness.state();
        assert!(app.history.looked_at().is_some() && !app.history.sheet.open);
        assert!(shows(&harness, nothing_changes()));
        // The bench is the person's all the while, and what was in no
        // version is in one now.
        let app = harness.state();
        assert_eq!(app.sim.opened.project.parts, bench.project.parts);
        assert_eq!(github().borrow().history(&at()).len(), commits + 1);
        let kept = crate::store::kept::project().unwrap();
        assert_eq!(kept.parts, bench.project.parts);
        // Nothing of what builds is there.
        assert!(!shows(&harness, tr("Undo", "Desfazer")));
        assert!(!shows(&harness, real_board()));

        harness.key_press(Key::Escape);
        harness.run_steps(4);
        assert!(!shows(&harness, nothing_changes()));
        assert_eq!(harness.state().history.looked_at(), None);
        assert!(shows(&harness, tr("Undo", "Desfazer")));
        assert!(shows(&harness, real_board()));

        // Again, and this time to stay.
        open(&mut harness);
        let first = called(&harness, 3);
        click(&mut harness, &first);
        click(
            &mut harness,
            tr("Restore this version", "Restaurar esta versão"),
        );
        harness.run_steps(60);
        let app = harness.state();
        assert_eq!(app.history.looked_at(), None);
        assert_eq!(ohms(app), Kind::ours("resistor").with("ohms", 330.0));
        assert_eq!(app.sim.opened.project.repository, Some(at()));
        let history = github().borrow().history(&at()).to_vec();
        assert_eq!(history.len(), commits + 2);
        assert!(back(history.last().unwrap()).is_some(), "{history:?}");
        // One undo brings back what was there.
        harness.state_mut().undo();
        assert_eq!(
            ohms(harness.state()),
            Kind::ours("resistor").with("ohms", 1_000.0)
        );
        // The list tells what it was.
        open(&mut harness);
        picture(&mut harness, "history-restored.png");
        assert_eq!(harness.state().history.reader.rows().len(), 5);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_project_that_is_only_here_has_its_history_too() {
        let mut harness = window(SIZE, egui::Theme::Light);
        harness.run_steps(4);
        *offline().borrow_mut() = true;
        open(&mut harness);
        assert!(shows(
            &harness,
            tr("No versions yet", "Nenhuma versão ainda")
        ));
        picture(&mut harness, "history-empty.png");
        harness.key_press(Key::Escape);
        harness.run_steps(4);
        assert!(!harness.state().history.sheet.open);

        keeps(&mut harness, 330.0, 30 * HOURS);
        keeps(&mut harness, 470.0, 2 * HOURS);
        open(&mut harness);
        assert_eq!(harness.state().history.reader.rows().len(), 2);
        // A report asked for over it has the keys, and leaves it as it was.
        #[cfg(not(target_arch = "wasm32"))]
        {
            harness.key_press(Key::F1);
            harness.run_steps(4);
            assert!(harness.state().offers.is_asking());
            harness.key_press(Key::Escape);
            harness.run_steps(4);
            let app = harness.state();
            assert!(!app.offers.is_asking() && app.history.sheet.open);
        }
        // The older one gets a name.
        let hour = hour(&harness.state().history.reader.rows()[1]);
        let name = tr("Give a name to the version of", "Dar um nome à versão das");
        click(&mut harness, &format!("{name} {hour}"));
        let field = tr("Name of the version", "Nome da versão");
        harness.get_by_label(field).type_text("It blinks");
        harness.run_steps(2);
        picture(&mut harness, "history-naming.png");
        harness.key_press(Key::Enter);
        harness.run_steps(6);
        assert!(!shows(&harness, field));
        assert!(called(&harness, 1).contains("It blinks"));

        // A report of what breaks tells of the sheet, and not what it says.
        let broke = Broke {
            what: What::Stopped,
            message: "It blinks is not there",
            is_written: false,
            place: None,
            trace: None,
        };
        let told = harness.state().trail.recorder.report([1; 16], &broke);
        let told = told.text();
        assert!(told.contains("opened: the history"), "{told}");
        assert!(!told.contains("It blinks"), "{told}");

        let named = called(&harness, 1);
        click(&mut harness, &named);
        click(
            &mut harness,
            tr("Restore this version", "Restaurar esta versão"),
        );
        harness.run_steps(20);
        assert_eq!(
            ohms(harness.state()),
            Kind::ours("resistor").with("ohms", 330.0)
        );
        open(&mut harness);
        let rows = harness.state().history.reader.rows();
        assert_eq!(rows.len(), 3);
        assert!(back(&rows[0].said).is_some(), "{}", rows[0].said);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn no_text_of_the_history_leaves_its_line_at_any_width_in_either_language() {
        let system = text::language();
        let layouts = [
            ("1360", SIZE),
            ("1000", vec2(1000.0, 760.0)),
            ("phone", PHONE),
        ];
        let themes = [("day", egui::Theme::Light), ("night", egui::Theme::Dark)];
        for (tag, size) in layouts {
            for (light, theme) in themes {
                for language in Language::ALL {
                    text::speak(language);
                    let tag = format!("{tag}-{light}-{}", language.code());
                    let mut harness = window(size, theme);
                    harness.run_steps(4);
                    a_long_history(&mut harness);
                    open(&mut harness);
                    picture(&mut harness, &format!("history-{tag}.png"));
                    let texts = &harness.state().history.sheet.texts;
                    assert!(texts.len() > 8, "{tag}: {}", texts.len());
                    for (n, (one, line)) in texts.iter().enumerate() {
                        let inside = line.shrink(6.0);
                        assert!(inside.contains_rect(*one), "{tag}: {one:?} in {line:?}");
                        assert!(line.left() >= 0.0 && line.right() <= size.x);
                        for (other, _) in &texts[..n] {
                            let over = one.intersect(*other);
                            let apart = over.width() <= 0.5 || over.height() <= 0.5;
                            assert!(apart, "{tag}: {one:?} over {other:?}");
                        }
                    }
                    let named = called(&harness, 1);
                    click(&mut harness, &named);
                    harness.run_steps(20);
                    assert!(shows(&harness, nothing_changes()), "{tag}");
                    picture(&mut harness, &format!("history-looking-{tag}.png"));
                    // With a long program beside it, or under it.
                    let was: Vec<String> = (1..90)
                        .map(|n| format!("  digitalWrite({n}, analogRead(A0) > {n} ? HIGH : LOW);"))
                        .collect();
                    let now = was.join("\n").replace("(4", "(14").replace("(60,", "(61,");
                    harness
                        .state_mut()
                        .history
                        .as_if_from(&was.join("\n"), &now);
                    harness.run_steps(2);
                    click(&mut harness, what_changed());
                    harness.run_steps(60);
                    picture(&mut harness, &format!("history-program-{tag}.png"));
                    let whole = Rect::from_min_size(egui::Pos2::ZERO, size);
                    let marks = harness.state().history.marks().unwrap();
                    let told = Sign::ALL.map(|sign| (marks.count(sign), sign));
                    let told = told.into_iter().filter(|(count, _)| *count > 0);
                    let mut told: Vec<String> =
                        told.map(|(count, sign)| sign.told(count)).collect();
                    assert_eq!(told.len(), 3, "{tag}: {told:?}");
                    told.push(tr("Hide the marks", "Esconder as marcas").to_owned());
                    told.push(tr("Hide the program", "Esconder o programa").to_owned());
                    told.push(tr("Close the program", "Fechar o programa").to_owned());
                    for label in &told {
                        let at = harness.get_by_label(label).rect();
                        assert!(whole.contains_rect(at), "{tag}: {label} at {at:?}");
                    }
                }
            }
        }
        text::speak(system);
    }

    fn real_board() -> &'static str {
        tr("Real board (U)", "Placa de verdade (U)")
    }

    fn what_changed() -> &'static str {
        tr("What changed in the program", "O que mudou no programa")
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_is_different_since_is_marked_and_the_program_told_by_its_lines() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        *offline().borrow_mut() = true;
        // How it was: another value, a button that is gone, and one more line.
        let app = harness.state_mut();
        let key = app.whose_versions().unwrap().key();
        let opened = app.sim.opened.clone();
        let source = app.github.source_of(&opened.project, &opened.program);
        let (_, source) = source.unwrap();
        let mut project = opened.project;
        project.parts[0].kind = Kind::ours("resistor").with("ohms", 330.0);
        let legs = project.loose(2);
        project.add_part(Kind::ours("button"), legs);
        let was = Fetched {
            project,
            program: opened.program,
            source: Some(format!("// As it was.\n{source}")),
        };
        let clock = when::clock() - 30 * HOURS;
        app.saves.saves_mut().save(&key, &was, clock);
        // And how it is: a wire less, and that value.
        app.change(|project| {
            project.parts[0].kind = Kind::ours("resistor").with("ohms", 1_000.0);
            project.wires.pop();
        });
        harness.run_steps(2);
        open(&mut harness);
        let last = harness.state().history.reader.rows().len() - 1;
        let first = called(&harness, last);
        click(&mut harness, &first);
        harness.run_steps(20);

        let marks = harness.state().history.marks().unwrap();
        // The button and the wire of then, and the resistor.
        assert_eq!(Sign::ALL.map(|sign| marks.count(sign)), [0, 2, 1]);
        assert!(shows(&harness, &Sign::Removed.told(2)));
        assert!(shows(&harness, &Sign::Changed.told(1)));
        assert!(!shows(&harness, &Sign::Added.told(0)));
        picture(&mut harness, "history-marks.png");

        assert!(!shows(&harness, "- // As it was."));
        let camera = harness.state().camera.unwrap();
        click(&mut harness, what_changed());
        assert!(shows(&harness, "- // As it was."));
        // The bench moves out from under it, and back when it is closed.
        harness.run_steps(60);
        let aside = harness.state().camera.unwrap();
        assert!(aside.target.x > camera.target.x + 5.0, "{aside:?}");
        picture(&mut harness, "history-program.png");
        click(&mut harness, tr("Close the program", "Fechar o programa"));
        assert!(!shows(&harness, "- // As it was."));
        harness.run_steps(60);
        let back = harness.state().camera.unwrap();
        assert!(back.target.distance(camera.target) < 1.0, "{back:?}");

        // The bench of then with nothing over it, and with the marks again.
        click(&mut harness, tr("Hide the marks", "Esconder as marcas"));
        picture(&mut harness, "history-plain.png");
        click(&mut harness, tr("Show the marks", "Mostrar as marcas"));
        assert!(shows(&harness, tr("Hide the marks", "Esconder as marcas")));
    }

    /// Versions with little to tell and with much, with names and without,
    /// one by somebody else, and a bench that went on since.
    fn a_long_history(harness: &mut Window) {
        saves(harness, 330.0, 400 * 24 * HOURS);
        saves(harness, 470.0, 50 * HOURS);
        harness.state_mut().change(|project| {
            for _ in 0..4 {
                let legs = project.loose(2);
                project.add_part(Kind::ours("button"), legs);
            }
            project.wires.truncate(1);
        });
        saves(harness, 680.0, 26 * HOURS);
        {
            let github = github();
            let mut github = github.borrow_mut();
            github.clock = when::clock() - 2 * HOURS;
            let at = github.repositories()[0].to_owned();
            github.push(&at, "notes.txt", "Nothing of the bench.");
        }
        open(harness);
        for (n, name) in [
            (0, "works"),
            (
                1,
                "the one that works with the sensor by the window and the lamp",
            ),
        ] {
            let name = tidy(&name.chars().take(LONGEST_NAME).collect::<String>());
            let app = harness.state_mut();
            let which = app.history.reader.rows()[n].which.clone();
            let account = app.github.account.as_ref();
            let saves = app.saves.saves_mut();
            app.history
                .reader
                .name(&which, &name, account, saves)
                .unwrap();
            harness.run_steps(6);
        }
        harness.key_press(Key::Escape);
        harness.run_steps(4);
        // One thing of each sort: something new, something gone, another value.
        harness.state_mut().change(|project| {
            project.parts.pop();
            let legs = project.loose(2);
            project.add_part(Kind::ours("led").with_chosen("color", "green"), legs);
        });
        resistor(harness, 1_000.0);
        harness.run_steps(2);
    }
}
