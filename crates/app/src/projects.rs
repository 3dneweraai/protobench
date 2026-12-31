//! The projects on GitHub, one's own and everyone's: a sheet over the bench
//! to look through them, search them, open one, and look after one's own.

use eframe::egui::{
    self, Align, Align2, Color32, Context, CornerRadius, EventFilter, Id, Key, Layout, Modal,
    Modifiers, OpenUrl, Painter, Pos2, Rect, RichText, ScrollArea, Sense, Shape, Stroke,
    StrokeKind, TextEdit, Ui, UiBuilder, Vec2, epaint::CubicBezierShape, pos2, vec2,
};
use protobench_project::WIRE_COLORS;
use protobench_publish::{Problem, Published, Repository};
use web_time::{SystemTime, UNIX_EPOCH};

use crate::{
    app::{App, NARROW},
    bars::{Bar, Menu, OnBar},
    feature::{self, Feature, Section, Sheet, Sign},
    gallery::{Card, Sort, View, Whose},
    github::{Doing, Standing},
    kept, sharing,
    text::tr,
    theme::{self, Glass, Tokens, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("projects")
    .actions(ACTIONS)
    .shows(&[("the projects", |app| app.projects.open)])
    .sheet(Sheet::new(
        |app| app.projects.open,
        |app| app.projects.open = false,
        App::projects,
    ))
    .bar(&[
        // Where it has no room it is in the menu of the examples.
        OnBar::new("new", Bar::Project, 50).leaves_to_another(10),
        OnBar::new("examples", Bar::Project, 60)
            .called(|app| {
                if app.has_left("new") {
                    tr("New project or an example", "Projeto novo ou um exemplo")
                } else {
                    tr("Examples", "Exemplos")
                }
            })
            .signed(|app| {
                let both = app.has_left("new");
                Sign::Icon(if both { icon::NEW } else { icon::EXAMPLE })
            })
            .menu(Menu::new(8, App::examples)),
    ]);

const ACTIONS: &[feature::Action] = &[
    feature::Action::new(
        "new",
        Section::Project,
        ["New project", "Projeto novo"],
        "empty blank create criar vazio bancada limpar",
        Sign::Icon(icon::NEW),
        |app, _| app.start_empty(),
    )
    .at(10),
    feature::Action::new(
        "examples",
        Section::Project,
        ["Examples", "Exemplos"],
        "samples demo learn projects aprender prontos projetos",
        Sign::Icon(icon::EXAMPLE),
        |app, _| app.open_menu("examples"),
    )
    .at(20)
    .suggested(80),
    feature::Action::new(
        "projects",
        Section::Project,
        ["Browse projects", "Ver projetos"],
        "open my mine community gallery github load abrir meus comunidade galeria carregar",
        Sign::Drawn(tiles),
        |app, _| app.browse_projects(),
    )
    .at(30)
    .suggested(110),
];

/// Cards side by side.
pub(crate) fn tiles(painter: &Painter, middle: Pos2, ink: Color32) {
    for (x, y) in [(-4.0, -4.0), (4.0, -4.0), (-4.0, 4.0), (4.0, 4.0)] {
        let tile = Rect::from_center_size(middle + vec2(x, y), vec2(5.6, 5.6));
        painter.rect_stroke(tile, 1.4, Stroke::new(1.4, ink), StrokeKind::Middle);
    }
}

/// How narrow a card may be: as many go side by side as fit.
const CARD: f32 = 240.0;
/// The room between two cards.
const GAP: f32 = 16.0;
/// How round a card is.
const ROUND: u8 = 12;
/// Between the edge of a card and what is written on it.
const PAD: f32 = 12.0;
/// How large the button of a card's menu is.
const DOTS: f32 = 28.0;
/// How wide a picture is for its height, as the one that is drawn.
const ASPECT: f32 = 1.6;
/// How long nothing has to be typed before GitHub is asked for the words, in
/// seconds.
const PAUSE: f64 = 0.4;

/// What the person is asked before it is done.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asking {
    /// To open this, over work that is not on GitHub.
    Open(Repository),
    /// What this one is to be called.
    Rename(Repository, String),
    /// To unlink this one.
    Unlink(Repository),
}

/// What was asked of a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Open,
    Rename,
    CopyLink,
    Page,
    Unlink,
}

/// The browser, and how it was left.
#[derive(Debug)]
pub(crate) struct Browser {
    pub(crate) open: bool,
    whose: Whose,
    sort: Sort,
    query: String,
    /// When the query last changed.
    typed: f64,
    asking: Option<Asking>,
    /// Whether what was just asked still has to take the keyboard.
    asked: bool,
    /// Whether the field of the search is to take the keyboard.
    seek: bool,
    /// Every text on a card, and the card it is on.
    #[cfg(test)]
    texts: Vec<(Rect, Rect)>,
}

impl Default for Browser {
    fn default() -> Self {
        Self {
            open: false,
            whose: Whose::Mine,
            sort: Sort::Recent,
            query: String::new(),
            typed: 0.0,
            asking: None,
            asked: false,
            seek: false,
            #[cfg(test)]
            texts: Vec::new(),
        }
    }
}

impl Browser {
    /// Whether the person is being asked something before it is done.
    pub(crate) fn is_asking(&self) -> bool {
        self.asking.is_some()
    }
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

/// How many of something, and what they are, one or several.
fn several(n: u64, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// How long ago something was, in words.
fn ago(then: u64, now: u64) -> String {
    let past = now.saturating_sub(then);
    let (minutes, hours, days) = (past / 60, past / 3_600, past / 86_400);
    let long = match (minutes, hours, days) {
        (0, ..) => return tr("just now", "agora há pouco").to_owned(),
        (_, 0, _) => several(minutes, "min", "min"),
        (_, _, 0) => several(hours, tr("hour", "hora"), tr("hours", "horas")),
        (_, _, 1) => return tr("yesterday", "ontem").to_owned(),
        (_, _, 2..30) => several(days, tr("day", "dia"), tr("days", "dias")),
        (_, _, 30..365) => several(days / 30, tr("month", "mês"), tr("months", "meses")),
        _ => several(days / 365, tr("year", "ano"), tr("years", "anos")),
    };
    // One goes after the words and the other before them.
    let (before, after) = (tr("", "há "), tr(" ago", ""));
    format!("{before}{long}{after}")
}

/// When GitHub answers again, in words.
pub(crate) fn again(until: Option<u64>) -> String {
    let left = until.map(|until| until.saturating_sub(now()));
    match left {
        None => tr("in a few minutes", "daqui a alguns minutos").to_owned(),
        Some(0..60) => tr("in less than a minute", "em menos de um minuto").to_owned(),
        Some(left) => {
            let minutes = left.div_ceil(60);
            let long = several(minutes, tr("minute", "minuto"), tr("minutes", "minutos"));
            format!("{} {long}", tr("in", "em"))
        }
    }
}

/// A number that is always the same for the same text.
fn seed(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

/// A part of the color wheel, from a text.
fn hue(text: &str) -> f32 {
    // The low bits alone are much the same for short names.
    let seed = seed(text);
    f32::from(u8::try_from((seed ^ (seed >> 15)) % 24).unwrap_or(0)) / 24.0
}

fn hsv(hue: f32, saturation: f32, value: f32) -> Color32 {
    egui::ecolor::Hsva::new(hue, saturation, value, 1.0).into()
}

/// Text in at most that many lines, cut short where the last one ends.
pub(crate) fn lines(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    ink: Color32,
    (wide, rows): (f32, usize),
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, ink, wide);
    job.wrap.max_rows = rows;
    ui.painter().layout_job(job)
}

/// A bench drawn from nothing but the name of its project: the same name is
/// always the same drawing. It stands in for the picture of one that has
/// none.
fn drawing(ui: &Ui, rect: Rect, name: &str, round: CornerRadius) {
    let t = theme::of(ui);
    let color = hue(name);
    let (paper, board, holes) = if t.dark {
        (hsv(color, 0.42, 0.26), hsv(color, 0.10, 0.72), 0.45)
    } else {
        (hsv(color, 0.20, 0.90), hsv(color, 0.03, 1.0), 0.72)
    };
    ui.painter().rect_filled(rect, round, paper);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * rect.size();
    let unit = rect.width() / 100.0;

    // The board that runs the program, and the breadboard beside it.
    let uno = Rect::from_min_max(at(0.08, 0.27), at(0.36, 0.73));
    painter.rect_filled(
        uno,
        2.0 * unit,
        hsv(0.52, 0.85, if t.dark { 0.50 } else { 0.62 }),
    );
    let port = Rect::from_min_size(uno.min + vec2(-2.0, 5.0) * unit, vec2(9.0, 7.0) * unit);
    painter.rect_filled(port, 0.6 * unit, Color32::from_gray(190));
    let chip = Rect::from_min_size(uno.min + vec2(9.0, 18.0) * unit, vec2(16.0, 5.0) * unit);
    painter.rect_filled(chip, 0.6 * unit, Color32::from_gray(38));
    let bread = Rect::from_min_max(at(0.46, 0.17), at(0.93, 0.83));
    painter.rect_filled(bread, 2.0 * unit, board);
    let ditch = Rect::from_center_size(bread.center(), vec2(bread.width(), 1.6 * unit));
    painter.rect_filled(ditch, 0.0, board.gamma_multiply(0.82));
    let hole = |column: u32, row: u32| {
        // A dozen columns and eight rows: a float holds both.
        #[allow(clippy::cast_precision_loss)]
        let (column, row) = (column as f32, row as f32);
        let ditch = if row >= 4.0 { 3.0 } else { 0.0 };
        bread.min + vec2(4.3 + column * 3.5, 4.8 + row * 4.0 + ditch) * unit
    };
    let dark = hsv(color, 0.2, holes);
    for column in 0..12 {
        for row in 0..8 {
            painter.circle_filled(hole(column, row), 0.62 * unit, dark);
        }
    }

    // Three wires, a resistor and a lamp, where the name puts them.
    let seed = seed(name);
    let pick = |shift: u32, of: u32| (seed >> shift) % of;
    for wire in 0..3_u32 {
        let color = WIRE_COLORS[((pick(3, 7) + wire * 2) % 7) as usize];
        let color = Color32::from_hex(color).unwrap_or(Color32::GOLD);
        #[allow(clippy::cast_precision_loss)]
        let from = uno.min + vec2(12.0 + 6.0 * wire as f32, 2.0) * unit;
        let to = hole(wire * 4 + pick(6 + 2 * wire, 4), pick(9 + wire, 3));
        let up = vec2(0.0, -14.0 * unit);
        painter.add(CubicBezierShape::from_points_stroke(
            [from, from + up, to + up, to],
            false,
            Color32::TRANSPARENT,
            Stroke::new(1.3 * unit, color),
        ));
    }
    let (start, row) = (pick(14, 5), 5 + pick(17, 2));
    let (from, to) = (hole(start, row), hole(start + 4, row));
    painter.line_segment([from, to], Stroke::new(0.7 * unit, Color32::from_gray(150)));
    let body = Rect::from_center_size(from.lerp(to, 0.5), vec2(7.5, 2.8) * unit);
    painter.rect_filled(body, 1.2 * unit, Color32::from_rgb(214, 184, 136));
    let lamp = hole(7 + pick(20, 4), 5) + vec2(0.0, 1.0) * unit;
    let glow = hsv([0.0, 0.1, 0.33, 0.58][pick(24, 4) as usize], 0.80, 1.0);
    painter.circle_filled(lamp, 5.5 * unit, glow.gamma_multiply(0.22));
    painter.circle_filled(lamp, 2.7 * unit, glow);
    let shine = lamp - Vec2::splat(0.9 * unit);
    painter.circle_filled(shine, 0.8 * unit, Color32::from_white_alpha(190));
}

/// The first letter of an account, on a color of its own.
pub(crate) fn initial(ui: &Ui, middle: Pos2, login: &str) {
    let first = login.chars().next().unwrap_or('?').to_ascii_uppercase();
    ui.painter()
        .circle_filled(middle, 10.0, hsv(hue(login), 0.62, 0.52));
    let (font, white) = (theme::bold(11.0), Color32::WHITE);
    ui.painter()
        .text(middle, Align2::CENTER_CENTER, first, font, white);
}

fn star(painter: &egui::Painter, middle: Pos2, radius: f32, ink: Color32) {
    let points = (0..10_u8).map(|n| {
        let angle = std::f32::consts::PI * (f32::from(n) / 5.0 - 0.5);
        let far = if n % 2 == 0 { radius } else { radius * 0.45 };
        middle + far * Vec2::angled(angle)
    });
    let points: Vec<Pos2> = points.collect();
    // It is not convex, so it is filled a point at a time.
    for n in (0..10).step_by(2) {
        let corner = vec![
            points[n],
            points[(n + 1) % 10],
            middle,
            points[(n + 9) % 10],
        ];
        painter.add(Shape::convex_polygon(corner, ink, Stroke::NONE));
    }
}

/// A ring around what has the keyboard.
pub(crate) fn ring(ui: &Ui, rect: Rect, round: u8) {
    let t = theme::of(ui);
    let stroke = Stroke::new(2.0, t.accent);
    ui.painter()
        .rect_stroke(rect, CornerRadius::same(round), stroke, StrokeKind::Outside);
}

/// A line of a menu. Whether it was clicked.
fn item(ui: &mut Ui, name: &str, ink: Color32) -> bool {
    let t = theme::of(ui);
    let size = vec2(ui.available_width(), 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if response.is_pointer_button_down_on() {
        t.rule_strong
    } else if response.hovered() || response.has_focus() {
        t.raised
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    let at = rect.left_center() + vec2(12.0, 0.0);
    let font = theme::medium(13.0);
    ui.painter().text(at, Align2::LEFT_CENTER, name, font, ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    response.clicked()
}

/// What a card may be asked, one line for each.
fn menu(ui: &mut Ui, is_mine: bool, chosen: &mut Option<Action>) {
    let t = theme::of(ui);
    ui.set_width(216.0);
    ui.spacing_mut().item_spacing.y = 0.0;
    let open = if is_mine {
        tr("Open", "Abrir")
    } else {
        tr("Open a copy", "Abrir uma cópia")
    };
    let mut line = |ui: &mut Ui, action, name, ink| {
        if item(ui, name, ink) {
            *chosen = Some(action);
            ui.close();
        }
    };
    line(ui, Action::Open, open, t.ink);
    if is_mine {
        line(ui, Action::Rename, tr("Rename…", "Renomear…"), t.ink);
    }
    let copy = tr("Copy the link", "Copiar o link");
    line(ui, Action::CopyLink, copy, t.ink);
    let page = tr("See it on GitHub", "Ver no GitHub");
    line(ui, Action::Page, page, t.ink);
    if is_mine {
        theme::rule(ui);
        let unlink = tr("Unlink from Protobench…", "Desvincular do Protobench…");
        line(ui, Action::Unlink, unlink, t.danger);
    }
}

/// How a card is laid out, before it is known how tall its row is.
struct Laid {
    name: std::sync::Arc<egui::Galley>,
    about: Option<std::sync::Arc<egui::Galley>>,
    owner: std::sync::Arc<egui::Galley>,
    facts: std::sync::Arc<egui::Galley>,
    tall: f32,
}

fn lay(ui: &Ui, card: &Card, wide: f32, clock: u64) -> Laid {
    let t = theme::of(ui);
    let inner = wide - 2.0 * PAD;
    let name = card.sheet.as_ref().map(|sheet| sheet.name.trim());
    let name = name.filter(|name| !name.is_empty());
    let name = name.unwrap_or(&card.found.repository.name);
    let name = lines(ui, name, theme::bold(14.0), t.ink, (inner - DOTS - 4.0, 2));
    let small = |text: &str, wide, rows| {
        let font = theme::regular(12.0);
        lines(ui, text, font, t.ink_dim, (wide, rows))
    };
    let about = card.found.words().map(|about| small(about, inner, 2));
    let stars = if card.found.stars > 0 { 56.0 } else { 0.0 };
    let owner = small(&card.found.repository.owner, inner - 28.0 - stars, 1);
    let mut facts = Vec::new();
    if let Some(changed) = card.found.changed {
        facts.push(ago(changed, clock));
    }
    if let Some(sheet) = &card.sheet {
        let (part, parts) = (tr("part", "peça"), tr("parts", "peças"));
        facts.push(several(sheet.parts as u64, part, parts));
        if sheet.has_code {
            facts.push(tr("with code", "com código").to_owned());
        }
    }
    // A line ends between two of them, and not in the middle of one.
    let facts = facts.iter().map(|fact| fact.replace(' ', "\u{a0}"));
    let facts = facts.collect::<Vec<_>>().join("\u{a0}· ");
    let facts = small(&facts, inner, 2);
    let written = about.as_ref().map_or(0.0, |about| about.size().y + 4.0);
    // At least as tall as the button beside it.
    let tall = PAD + name.size().y.max(DOTS - 6.0) + 4.0 + written + 4.0 + 20.0 + 8.0;
    Laid {
        tall: tall + facts.size().y + PAD,
        name,
        about,
        owner,
        facts,
    }
}

/// The name a card goes by for whoever cannot see it, and its id.
fn label(card: &Card) -> String {
    let at = &card.found.repository;
    let name = card.sheet.as_ref().map(|sheet| sheet.name.as_str());
    name.map_or_else(|| at.to_string(), |name| format!("{name} · {at}"))
}

fn card_id(at: &Repository) -> Id {
    Id::unique(("project card", at.to_string().to_lowercase()))
}

/// A card with nothing on it yet, that breathes while it waits.
fn skeleton(ui: &Ui, rect: Rect) {
    let t = theme::of(ui);
    let time = ui.input(|i| i.time);
    // Between two thirds and all of it, slowly.
    #[allow(clippy::cast_possible_truncation)]
    let breath = (0.82 + 0.18 * (time * 3.0 + f64::from(rect.left()) * 0.004).sin()) as f32;
    ui.painter().rect_filled(rect, ROUND, t.raised);
    let ink = t.rule_strong.gamma_multiply(0.6 * breath);
    let picture = Rect::from_min_size(rect.min, vec2(rect.width(), rect.width() / ASPECT));
    let top = CornerRadius {
        nw: ROUND,
        ne: ROUND,
        sw: 0,
        se: 0,
    };
    ui.painter().rect_filled(picture, top, ink);
    let mut y = picture.bottom() + 16.0;
    for (part, tall) in [(0.62, 12.0), (0.40, 10.0), (0.76, 10.0)] {
        let size = vec2((rect.width() - 2.0 * PAD) * part, tall);
        if y + tall < rect.bottom() - 4.0 {
            let bar = Rect::from_min_size(pos2(rect.left() + PAD, y), size);
            ui.painter().rect_filled(bar, 4.0, ink);
        }
        y += tall + 12.0;
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(40));
}

/// Something said in the middle of the sheet, when there is no card to show.
pub(crate) fn notice(ui: &mut Ui, sign: char, title: &str, text: &str, add: impl FnOnce(&mut Ui)) {
    let t = theme::of(ui);
    let above = ((ui.available_height() - 232.0) * 0.42).max(16.0);
    ui.add_space(above);
    ui.vertical_centered(|ui| {
        ui.set_max_width(400.0_f32.min(ui.available_width()));
        ui.spacing_mut().item_spacing.y = 8.0;
        let (place, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
        ui.painter().circle_filled(place.center(), 28.0, t.raised);
        let (middle, font) = (Align2::CENTER_CENTER, theme::icons(24.0));
        ui.painter()
            .text(place.center(), middle, sign, font, t.ink_dim);
        ui.add_space(4.0);
        ui.label(RichText::new(title).font(theme::bold(16.0)).color(t.ink));
        ui.label(RichText::new(text).color(t.ink_dim));
        ui.add_space(8.0);
        add(ui);
    });
}

/// What went wrong with a list: its sign, its title, and what to make of it.
pub(crate) fn wrong(problem: &Problem) -> (char, String, String) {
    match problem {
        Problem::Offline(_) => (
            icon::WARNING,
            tr("No connection to GitHub", "Sem conexão com o GitHub").to_owned(),
            tr(
                "Your bench goes on working. The projects show once there is a network again.",
                "Sua bancada continua funcionando. Os projetos aparecem quando a rede voltar.",
            )
            .to_owned(),
        ),
        Problem::Busy(until) => (
            icon::INFO,
            tr("GitHub asked to wait", "O GitHub pediu para esperar").to_owned(),
            format!(
                "{} {}.",
                tr(
                    "It takes only so many requests at a time, and this account reached the \
                     limit. It answers again",
                    "Ele aceita só um tanto de pedidos por vez, e esta conta chegou no limite. \
                     Volta a responder",
                ),
                again(*until)
            ),
        ),
        other => (
            icon::WARNING,
            tr("The list did not come", "A lista não veio").to_owned(),
            sharing::say(other),
        ),
    }
}

impl App {
    /// Shows the projects on GitHub over the bench.
    pub(crate) fn browse_projects(&mut self) {
        let wide = self.whole_rect.width() >= NARROW;
        self.projects.open = true;
        self.projects.asking = None;
        // On a phone that would bring up the keyboard, over the projects.
        self.projects.seek = wide;
        self.asked = None;
    }

    /// A project was given another name from its card: what can be taken
    /// back has it too, wherever it names that repository.
    pub(crate) fn renamed_there(&mut self, published: &Published, from: &str) {
        let name = &published.project.name;
        for step in self.past.iter_mut().chain(&mut self.future) {
            if kept::names(&step.project, from) {
                step.project.name.clone_from(name);
            }
        }
        self.tell(&format!(
            "{} {name}.",
            tr("The project is now called", "O projeto agora se chama")
        ));
        self.moved(published, Some(from));
    }

    /// Whether the bench has work that is nowhere but here.
    fn is_unsaved(&self) -> bool {
        let project = &self.sim.opened.project;
        let is_empty = project.parts.is_empty() && project.wires.is_empty();
        match self.github.standing(project) {
            Standing::Owed | Standing::Sending | Standing::Failed(_) => true,
            Standing::Apart => !is_empty,
            _ => false,
        }
    }

    /// Opens a project, and asks first when that takes the place of work
    /// that is not on GitHub.
    fn open_project(&mut self, at: Repository) {
        if self.is_unsaved() {
            (self.projects.asking, self.projects.asked) = (Some(Asking::Open(at)), true);
        } else {
            self.open_now(&at);
        }
    }

    /// Opens a project from outside the browser. When it has to ask first,
    /// it asks over the projects, as it does from there.
    pub(crate) fn open_or_ask(&mut self, at: Repository) {
        if self.is_unsaved() {
            self.browse_projects();
        }
        self.open_project(at);
    }

    /// Asks GitHub for the projects of who is connected, if it was not asked
    /// yet.
    pub(crate) fn want_own_projects(&mut self) {
        let shelf = &mut self.github.shelf;
        shelf.want(shelf.key(Whose::Mine, "", Sort::Recent));
    }

    fn open_now(&mut self, at: &Repository) {
        if let Err(problem) = self.github.open(&at.to_string()) {
            self.tell(&sharing::say(&problem));
        }
    }

    fn act(&mut self, ctx: &Context, action: Action, card: &Card) {
        let at = card.found.repository.clone();
        let asking = match action {
            Action::Open => return self.open_project(at),
            Action::CopyLink => return self.copy_link(ctx, &at),
            Action::Page => return ctx.open_url(OpenUrl::new_tab(at.page())),
            Action::Rename => {
                let name = card.sheet.as_ref().map(|sheet| sheet.name.clone());
                Asking::Rename(at, name.unwrap_or_default())
            }
            Action::Unlink => Asking::Unlink(at),
        };
        (self.projects.asking, self.projects.asked) = (Some(asking), true);
    }

    /// The sheet, while it is open.
    pub(crate) fn projects(&mut self, ctx: &Context, glass: Glass) {
        if !self.projects.open {
            return;
        }
        let whole = ctx.content_rect();
        let narrow = whole.width() < 700.0;
        let size = if narrow {
            whole.size()
        } else {
            let room = whole.size() - vec2(64.0, 64.0);
            vec2(room.x.min(1_096.0), room.y.min(800.0))
        };
        self.github.shelf.show(self.projects.whose);
        let shown = Modal::new(Id::unique("projects"))
            .backdrop_color(Color32::from_black_alpha(130))
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let (sheet, _) = ui.allocate_exact_size(size, Sense::hover());
                glass.sheet(ui, sheet, if narrow { 0 } else { 20 });
                let pad = if narrow { 16.0 } else { 24.0 };
                self.sheet(ui, sheet, pad, narrow);
            });
        // What is asked is asked over it, and takes the keys first.
        let is_asking = self.projects.asking.is_some();
        self.ask(ctx, whole);
        if !is_asking && shown.should_close() {
            self.projects.open = false;
        }
    }

    fn sheet(&mut self, ui: &mut Ui, sheet: Rect, pad: f32, narrow: bool) {
        let t = theme::of(ui);
        #[cfg(test)]
        self.projects.texts.clear();
        let search = Id::unique("search the projects");
        // Takes away the slash that a key wrote, and says whether there was one.
        let unwrite = |ui: &Ui| {
            ui.input_mut(|i| {
                let before = i.events.len();
                i.events
                    .retain(|event| !matches!(event, egui::Event::Text(text) if text == "/"));
                before != i.events.len()
            })
        };
        // What the key writes may come a frame after the key: until then, or
        // until the key is let go, a slash is still owed.
        let owed = Id::unique("a slash owed to the projects");
        let keep = |ui: &Ui, is_owed: bool| ui.data_mut(|data| data.insert_temp(owed, is_owed));
        if ui.data(|data| data.get_temp::<bool>(owed)) == Some(true) {
            let written = unwrite(ui);
            let held = ui.input(|i| i.key_down(Key::Slash));
            keep(ui, held && !written);
        }
        if ui.memory(egui::Memory::focused) != Some(search)
            && self.projects.asking.is_none()
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Slash))
        {
            // The key goes to the field, and what it writes does not.
            let written = unwrite(ui);
            keep(ui, !written);
            self.projects.seek = true;
        }

        let left = sheet.left() + pad;
        let wide = sheet.width() - 2.0 * pad;
        let line = |top: f32, tall: f32| Rect::from_min_size(pos2(left, top), vec2(wide, tall));
        let mut top = sheet.top() + if narrow { 12.0 } else { 20.0 };
        let row = |ui: &mut Ui, rect: Rect, add: &mut dyn FnMut(&mut Ui)| {
            let layout = Layout::left_to_right(Align::Center);
            ui.scope_builder(UiBuilder::new().max_rect(rect).layout(layout), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                add(ui);
            });
        };
        row(ui, line(top, 32.0), &mut |ui| self.heading(ui));
        top += 32.0 + 12.0;
        if narrow {
            row(ui, line(top, 40.0), &mut |ui| {
                self.project_search(ui, search);
            });
            top += 40.0 + 12.0;
            row(ui, line(top, 32.0), &mut |ui| {
                self.whose(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.sorting(ui));
            });
            top += 32.0 + 12.0;
        } else {
            row(ui, line(top, 40.0), &mut |ui| {
                self.whose(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.sorting(ui);
                    self.project_search(ui, search);
                });
            });
            top += 40.0 + 16.0;
        }
        let across = Stroke::new(1.0, t.rule);
        ui.painter().hline(sheet.x_range(), top, across);

        let words = self.projects.query.clone();
        let (whose, sort) = (self.projects.whose, self.projects.sort);
        // An address is opened, not looked for.
        let address = Repository::parse(&words).ok();
        let key = self.github.shelf.key(whose, &words, sort);
        let is_still = words.is_empty() || self.now - self.projects.typed >= PAUSE;
        if address.is_none() {
            if is_still {
                self.github.shelf.want(key);
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        let mut view = self.github.shelf.view(whose, &words, sort);
        view.is_asking |= !is_still && address.is_none() && !view.is_known;
        let foot = if narrow { 0.0 } else { 40.0 };
        let body = Rect::from_min_max(
            pos2(left, top + 1.0),
            pos2(sheet.right() - pad, sheet.bottom() - foot),
        );
        self.body(ui, body, &view, address, search);
        if !narrow {
            let across = Stroke::new(1.0, t.rule);
            ui.painter().hline(sheet.x_range(), body.bottom(), across);
            Self::foot(ui, line(body.bottom(), foot), &view);
        }
        self.said_over(ui, body);
    }

    fn heading(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let title = tr("Projects", "Projetos");
        ui.label(RichText::new(title).font(theme::bold(20.0)).color(t.ink));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let close = tr("Close the projects", "Fechar os projetos");
            if theme::icon_button(ui, icon::CLOSE, close, false).clicked() {
                self.projects.open = false;
            }
            let refresh = tr("Look on GitHub again", "Procurar de novo no GitHub");
            if theme::icon_button(ui, icon::TURN, refresh, false).clicked() {
                self.refresh_projects();
            }
        });
    }

    fn refresh_projects(&mut self) {
        let Browser {
            whose, sort, query, ..
        } = &self.projects;
        let key = self.github.shelf.key(*whose, query, *sort);
        self.github.shelf.refresh(&key);
    }

    /// Whose projects show, and how many there are.
    fn whose(&mut self, ui: &mut Ui) {
        let shelf = &self.github.shelf;
        let called = |whose, name: &str| match shelf.count(whose) {
            Some((n, true)) => format!("{name}  {n}+"),
            Some((n, false)) => format!("{name}  {n}"),
            None => name.to_owned(),
        };
        let mine = called(Whose::Mine, tr("Mine", "Meus"));
        let everyone = called(Whose::Everyone, tr("Everyone's", "De todos"));
        let choices = [
            (Whose::Mine, mine.as_str()),
            (Whose::Everyone, everyone.as_str()),
        ];
        if let Some(whose) = theme::segmented(ui, &choices, self.projects.whose) {
            self.projects.whose = whose;
        }
    }

    /// Which come first.
    fn sorting(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let choices = [
            (Sort::Recent, tr("Recent", "Recentes")),
            (Sort::Name, tr("Name", "Nome")),
            (Sort::Stars, tr("Stars", "Estrelas")),
        ];
        let chosen = choices.iter().find(|(sort, _)| *sort == self.projects.sort);
        let chosen = chosen.map_or("", |(_, name)| *name);
        let font = theme::medium(12.5);
        let text = ui.painter().layout_no_wrap(chosen.to_owned(), font, t.ink);
        let size = vec2(text.size().x + 40.0, 32.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let fill = if response.is_pointer_button_down_on() || response.hovered() {
            t.rule_strong
        } else {
            t.raised
        };
        ui.painter().rect_filled(rect, 8.0, fill);
        if response.has_focus() {
            ring(ui, rect, 8);
        }
        let at = pos2(rect.left() + 12.0, rect.center().y - text.size().y / 2.0);
        ui.painter().galley(at, text, t.ink);
        let tip = pos2(rect.right() - 16.0, rect.center().y + 2.0);
        let caret = vec![tip + vec2(-4.0, -4.0), tip, tip + vec2(4.0, -4.0)];
        ui.painter()
            .add(Shape::line(caret, Stroke::new(1.5, t.ink_dim)));
        let name = format!("{} {chosen}", tr("Sort by:", "Ordenar por:"));
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        let response = response.on_hover_text(name);
        egui::Popup::menu(&response).gap(8.0).show(|ui| {
            ui.set_width(152.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            for (sort, name) in choices {
                let ink = if sort == self.projects.sort {
                    t.accent
                } else {
                    t.ink
                };
                if item(ui, name, ink) {
                    self.projects.sort = sort;
                    ui.close();
                }
            }
        });
    }

    /// The field to search in, or to paste an address.
    fn project_search(&mut self, ui: &mut Ui, id: Id) {
        let t = theme::of(ui);
        let size = vec2(ui.available_width(), 40.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect_filled(rect, 10.0, t.inset);
        let sign = rect.left_center() + vec2(20.0, 0.0);
        let (middle, font) = (Align2::CENTER_CENTER, theme::icons(16.0));
        ui.painter()
            .text(sign, middle, icon::SEARCH, font, t.ink_dim);
        let has_words = !self.projects.query.is_empty();
        let field = Rect::from_min_max(
            pos2(rect.left() + 36.0, rect.top()),
            pos2(
                rect.right() - if has_words { 40.0 } else { 12.0 },
                rect.bottom(),
            ),
        );
        let hint = if rect.width() > 320.0 {
            tr(
                "Search, or paste owner/name",
                "Procurar, ou colar dono/nome",
            )
        } else {
            tr("Search", "Procurar")
        };
        let hint = RichText::new(hint).color(t.ink_faint);
        let text = TextEdit::singleline(&mut self.projects.query)
            .id(id)
            .font(theme::regular(14.0))
            .hint_text(hint)
            .align(Align2::LEFT_CENTER)
            .desired_width(field.width())
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO);
        let edit = ui.put(field, text);
        let name = tr("Search the projects", "Procurar projetos");
        edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
        if edit.has_focus() {
            let stroke = Stroke::new(2.0, t.accent);
            ui.painter()
                .rect_stroke(rect, 10.0, stroke, StrokeKind::Inside);
        }
        if std::mem::take(&mut self.projects.seek) {
            edit.request_focus();
        }
        let address = Repository::parse(&self.projects.query).ok();
        if edit.changed() {
            self.projects.typed = self.now;
            let pasted =
                |i: &egui::InputState| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)));
            if let Some(at) = address.clone().filter(|_| ui.input(pasted)) {
                self.open_project(at);
            }
        }
        if edit.lost_focus()
            && ui.input(|i| i.key_pressed(Key::Enter))
            && let Some(at) = address
        {
            self.open_project(at);
        }
        if has_words {
            let at = rect.right_center() - vec2(20.0, 0.0);
            let place = Rect::from_center_size(at, Vec2::splat(30.0));
            let clear = tr("Clear the search", "Limpar a procura");
            let builder = UiBuilder::new().max_rect(place);
            let button = ui.scope_builder(builder, |ui| {
                theme::icon_button(ui, icon::CLOSE, clear, false)
            });
            if button.inner.clicked() {
                self.projects.query.clear();
                self.projects.seek = true;
            }
        }
    }

    /// What the search found, or why there is nothing to show.
    fn body(
        &mut self,
        ui: &mut Ui,
        body: Rect,
        view: &View,
        address: Option<Repository>,
        search: Id,
    ) {
        let builder = UiBuilder::new().max_rect(body);
        ui.scope_builder(builder, |ui| {
            // The bar is beside the cards and not over them.
            let area = ScrollArea::vertical()
                .id_salt((self.projects.whose == Whose::Mine, "projects"))
                .auto_shrink(false);
            area.show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.add_space(16.0);
                if let Some(at) = address {
                    self.offer(ui, &at);
                    ui.add_space(GAP);
                    if view.cards.is_empty() {
                        return;
                    }
                }
                if view.cards.is_empty() && !view.is_asking {
                    self.no_projects(ui, view);
                    return;
                }
                if let Some(problem) = view.problem.as_ref().filter(|_| !view.is_asking) {
                    self.banner(ui, problem);
                    ui.add_space(GAP);
                }
                self.cards(ui, view, search);
                self.end(ui, view);
                ui.add_space(24.0);
            });
        });
    }

    /// The project at the address that was typed.
    fn offer(&mut self, ui: &mut Ui, at: &Repository) {
        let t = theme::of(ui);
        let size = vec2(ui.available_width(), 64.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let is_opening = self.github.doing(at) == Some(Doing::Opening);
        let fill = if response.is_pointer_button_down_on() {
            t.accent_soft.gamma_multiply(1.5)
        } else {
            t.accent_soft
        };
        ui.painter().rect_filled(rect, ROUND, fill);
        let edge = Stroke::new(1.0, t.accent.gamma_multiply(0.5));
        ui.painter()
            .rect_stroke(rect, ROUND, edge, StrokeKind::Inside);
        if response.has_focus() {
            ring(ui, rect, ROUND);
        }
        let title = if is_opening {
            tr("Opening…", "Abrindo…")
        } else {
            tr("Open this repository", "Abrir este repositório")
        };
        let wide = rect.width() - 32.0 - 24.0;
        let title = lines(ui, title, theme::bold(14.0), t.ink, (wide, 1));
        ui.painter()
            .galley(rect.min + vec2(16.0, 13.0), title, t.ink);
        let address = lines(
            ui,
            &at.to_string(),
            theme::regular(12.5),
            t.ink_dim,
            (wide, 1),
        );
        ui.painter()
            .galley(rect.min + vec2(16.0, 34.0), address, t.ink_dim);
        let (middle, font) = (Align2::CENTER_CENTER, theme::icons(16.0));
        let sign = rect.right_center() - vec2(24.0, 0.0);
        ui.painter().text(sign, middle, icon::NEXT, font, t.accent);
        let name = format!("{} {at}", tr("Open", "Abrir"));
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        if response.on_hover_text(at.page()).clicked() {
            self.open_project(at.clone());
        }
    }

    /// Why the last answer did not come, over what came before.
    fn banner(&mut self, ui: &mut Ui, problem: &Problem) {
        let t = theme::of(ui);
        let (_, title, text) = wrong(problem);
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
            let retry = tr("Try again", "Tentar de novo");
            if theme::button(ui, icon::RESTART, retry, t.ink).clicked() {
                self.refresh_projects();
            }
        });
    }

    /// What to say, and what can be done, when there is no card to show.
    fn no_projects(&mut self, ui: &mut Ui, view: &View) {
        let t = theme::of(ui);
        if let Some(problem) = &view.problem {
            let (sign, title, text) = wrong(problem);
            notice(ui, sign, &title, &text, |ui| {
                let retry = tr("Try again", "Tentar de novo");
                if theme::main_button(ui, icon::RESTART, retry).clicked() {
                    self.refresh_projects();
                }
            });
            return;
        }
        if view.unread > 0 {
            self.end(ui, view);
            return;
        }
        if !self.projects.query.trim().is_empty() {
            let query = self.projects.query.trim();
            let title = format!("{} “{query}”", tr("Nothing for", "Nada para"));
            let text = tr(
                "The search looks at names, owners and descriptions. An address, owner/name, \
                 opens the project that is there.",
                "A procura olha nomes, donos e descrições. Um endereço, dono/nome, abre o \
                 projeto que está lá.",
            );
            notice(ui, icon::SEARCH, &title, text, |ui| {
                let clear = tr("Show all of them", "Mostrar todos");
                if theme::button(ui, icon::CLOSE, clear, t.ink).clicked() {
                    self.projects.query.clear();
                    self.projects.seek = true;
                }
            });
            return;
        }
        if self.projects.whose == Whose::Everyone {
            let title = tr("Nobody published one yet", "Ninguém publicou nenhum ainda");
            let text = tr(
                "What anyone builds with Protobench shows here.",
                "O que qualquer pessoa monta com o Protobench aparece aqui.",
            );
            notice(ui, icon::EXAMPLE, title, text, |_| {});
            return;
        }
        let project = &self.sim.opened.project;
        let is_empty = project.parts.is_empty() && project.wires.is_empty();
        let name = project.name.clone();
        let title = tr(
            "You have no projects yet",
            "Você ainda não tem nenhum projeto",
        );
        let text = if is_empty {
            tr(
                "Build something, and it is kept by itself in a public repository on your \
                 GitHub, and shows here.",
                "Monte alguma coisa, e ela fica guardada sozinha num repositório público no seu \
                 GitHub, e aparece aqui.",
            )
            .to_owned()
        } else {
            format!(
                "{} “{name}”. {}",
                tr("On the bench now is", "Na bancada agora está"),
                tr(
                    "Keep it, and it goes to a public repository on your GitHub. What you build \
                     goes by itself.",
                    "Guarde, e ele vai para um repositório público no seu GitHub. O que você \
                     monta vai sozinho.",
                ),
            )
        };
        notice(ui, icon::EXAMPLE, title, &text, |ui| {
            if is_empty {
                let build = tr("Go to the bench", "Ir para a bancada");
                if theme::main_button(ui, icon::NEXT, build).clicked() {
                    self.projects.open = false;
                }
                return;
            }
            if self.github.is_sending() {
                let going = tr("Going to your GitHub…", "Indo para o seu GitHub…");
                ui.label(RichText::new(going).color(t.ink_dim));
                return;
            }
            let keep = tr("Keep the current one", "Guardar o atual");
            if theme::main_button(ui, icon::SHARE, keep).clicked() {
                if self.sim.opened.project.apart {
                    self.keep_again();
                } else {
                    let project = self.sim.opened.project.clone();
                    self.github.keep_it(&project, self.now);
                }
            }
        });
    }

    /// The cards, as many side by side as fit.
    fn cards(&mut self, ui: &mut Ui, view: &View, search: Id) {
        let wide = ui.available_width();
        // A window is a few thousand points wide at most.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let columns = (((wide + GAP) / (CARD + GAP)).floor() as usize).max(1);
        #[allow(clippy::cast_precision_loss)]
        let each = (wide - GAP * (columns - 1) as f32) / columns as f32;
        let first_time = view.cards.is_empty();
        self.arrows(ui, view, columns, search);
        let (picture, clock) = (each / ASPECT, now());
        let mut asked = None;
        for (n, row) in view.cards.chunks(columns).enumerate() {
            if n > 0 {
                ui.add_space(GAP);
            }
            let laid: Vec<Laid> = row.iter().map(|card| lay(ui, card, each, clock)).collect();
            let tall = laid.iter().map(|laid| laid.tall).fold(0.0, f32::max);
            let (place, _) =
                ui.allocate_exact_size(vec2(wide, (picture + tall).round()), Sense::hover());
            let mut left = place.left();
            for (card, laid) in row.iter().zip(laid) {
                let rect = Rect::from_min_size(pos2(left, place.top()), vec2(each, place.height()));
                left += each + GAP;
                if card.sheet.is_none() {
                    if ui.is_rect_visible(rect) {
                        skeleton(ui, rect);
                    }
                } else if let Some(action) = self.project_card(ui, rect, card, laid) {
                    asked = Some((action, card));
                }
            }
        }
        if first_time {
            // Nothing came yet: as many as there is room for.
            let looking = tr("Looking on GitHub…", "Procurando no GitHub…");
            let size = vec2(each, picture + 108.0);
            for row in 0..2 {
                if row > 0 {
                    ui.add_space(GAP);
                }
                let (place, response) = ui.allocate_exact_size(vec2(wide, size.y), Sense::hover());
                if row == 0 {
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Label, true, looking)
                    });
                }
                let mut left = place.left();
                for _ in 0..columns {
                    skeleton(ui, Rect::from_min_size(pos2(left, place.top()), size));
                    left += each + GAP;
                }
            }
        }
        if let Some((action, card)) = asked {
            self.act(ui.ctx(), action, card);
        }
    }

    /// The arrows go from card to card, and from the search to the first.
    fn arrows(&mut self, ui: &Ui, view: &View, columns: usize, search: Id) {
        let cards: Vec<Id> = view
            .cards
            .iter()
            .filter(|card| card.sheet.is_some())
            .map(|card| card_id(&card.found.repository))
            .collect();
        let Some(focused) = ui.memory(egui::Memory::focused) else {
            return;
        };
        let hit = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if focused == search {
            if let Some(first) = cards.first()
                && hit(Key::ArrowDown)
            {
                ui.memory_mut(|memory| memory.request_focus(*first));
            }
            return;
        }
        let Some(at) = cards.iter().position(|id| *id == focused) else {
            return;
        };
        let to = if hit(Key::ArrowRight) {
            at + 1
        } else if hit(Key::ArrowDown) {
            // From the last row but one, to the end of the last.
            if at / columns < (cards.len() - 1) / columns {
                (at + columns).min(cards.len() - 1)
            } else {
                at
            }
        } else if hit(Key::ArrowLeft) {
            at.saturating_sub(1)
        } else if hit(Key::ArrowUp) {
            let Some(above) = at.checked_sub(columns) else {
                self.projects.seek = true;
                return;
            };
            above
        } else {
            return;
        };
        if let Some(to) = cards.get(to) {
            ui.memory_mut(|memory| memory.request_focus(*to));
        }
    }

    /// One project. What was asked of it, if anything was.
    fn project_card(&mut self, ui: &mut Ui, rect: Rect, card: &Card, laid: Laid) -> Option<Action> {
        let t = theme::of(ui);
        let at = &card.found.repository;
        let login = self.github.account.as_ref().map(|a| a.login.as_str());
        let is_mine = login.is_some_and(|login| at.is_of(login));
        let id = card_id(at);
        let response = ui.interact(rect, id, Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label(card)));
        if response.has_focus() {
            // The arrows are the browser's, and not for looking for whatever
            // is nearest.
            let filter = EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..EventFilter::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        }
        if response.gained_focus() {
            ui.scroll_to_rect(rect.expand(GAP), None);
        }
        let mut chosen = response.clicked().then_some(Action::Open);
        let dots = Rect::from_min_size(
            pos2(
                rect.right() - DOTS - 6.0,
                rect.top() + rect.width() / ASPECT + 6.0,
            ),
            Vec2::splat(DOTS),
        );
        let more = ui.interact(dots, id.with("menu"), Sense::click());
        let name = card.sheet.as_ref().map_or("", |sheet| sheet.name.as_str());
        let called = format!("{} {name}", tr("Options of", "Opções de"));
        more.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &called));
        egui::Popup::menu(&more)
            .gap(4.0)
            .show(|ui| menu(ui, is_mine, &mut chosen));
        egui::Popup::context_menu(&response).show(|ui| menu(ui, is_mine, &mut chosen));
        if !ui.is_rect_visible(rect) {
            return chosen;
        }

        let is_over = response.hovered() || more.hovered();
        let fill = if response.is_pointer_button_down_on() {
            t.rule_strong
        } else {
            t.raised
        };
        ui.painter().rect_filled(rect, ROUND, fill);
        let picture = Rect::from_min_size(rect.min, vec2(rect.width(), rect.width() / ASPECT));
        let top = CornerRadius {
            nw: ROUND,
            ne: ROUND,
            sw: 0,
            se: 0,
        };
        if let Some(texture) = self.thumb(ui, at) {
            // All of the room, whatever its shape: what is over is cut.
            let size = texture.resolution_vec2();
            let scale = (picture.width() / size.x).max(picture.height() / size.y);
            let seen = picture.size() / (size * scale);
            egui::Image::from_texture(&texture)
                .uv(Rect::from_center_size(pos2(0.5, 0.5), seen))
                .corner_radius(top)
                .paint_at(ui, picture);
        } else {
            drawing(ui, picture, name, top);
        }
        let edge = if is_over { t.rule_strong } else { t.rule };
        ui.painter()
            .rect_stroke(rect, ROUND, Stroke::new(1.0, edge), StrokeKind::Inside);
        if response.has_focus() {
            ring(ui, rect, ROUND);
        }
        self.badge(ui, picture, at);

        let mut texts = Vec::new();
        let mut write = |ui: &Ui, at: Pos2, text: std::sync::Arc<egui::Galley>| {
            texts.push(Rect::from_min_size(at, text.size()));
            ui.painter().galley(at, text, t.ink);
        };
        let is_cut = laid.name.elided
            || laid.owner.elided
            || laid.facts.elided
            || laid.about.as_ref().is_some_and(|about| about.elided);
        let left = rect.left() + PAD;
        let mut y = picture.bottom() + PAD;
        let tall = laid.name.size().y.max(DOTS - 6.0);
        write(ui, pos2(left, y), laid.name);
        y += tall + 4.0;
        if let Some(about) = laid.about {
            let tall = about.size().y;
            write(ui, pos2(left, y), about);
            y += tall + 4.0;
        }
        y += 4.0;
        initial(ui, pos2(left + 10.0, y + 10.0), &at.owner);
        let half = laid.owner.size().y / 2.0;
        write(ui, pos2(left + 28.0, y + 10.0 - half), laid.owner);
        if card.found.stars > 0 {
            let stars = card.found.stars.to_string();
            let stars = lines(ui, &stars, theme::medium(12.0), t.ink_dim, (40.0, 1));
            let at = pos2(rect.right() - PAD - stars.size().x, y + 10.0 - half);
            let sign = pos2(at.x - 9.0, y + 10.0);
            star(ui.painter(), sign, 5.5, t.warn);
            write(ui, at, stars);
        }
        write(ui, pos2(left, y + 28.0), laid.facts);
        #[cfg(test)]
        let drawn = texts.iter().map(|text| (*text, rect));
        #[cfg(test)]
        self.projects.texts.extend(drawn);

        let fill = if more.is_pointer_button_down_on() {
            t.rule_strong
        } else if more.hovered() {
            t.raised
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(dots, 8.0, fill);
        if more.has_focus() {
            ring(ui, dots, 8);
        }
        for x in [-5.0, 0.0, 5.0] {
            let dot = dots.center() + vec2(x, 0.0);
            ui.painter().circle_filled(dot, 1.6, t.ink_dim);
        }
        more.on_hover_text(tr("Options", "Opções"));
        let mut about = format!("{name}\n{at}");
        if let Some(words) = card.found.words() {
            about = format!("{about}\n{words}");
        }
        if is_cut {
            response.on_hover_text(about);
        }
        chosen
    }

    /// Over the picture of a card: what is being done to it, or that it is
    /// the one on the bench.
    fn badge(&self, ui: &mut Ui, picture: Rect, at: &Repository) {
        let t = theme::of(ui);
        let doing = self.github.doing(at).map(|doing| match doing {
            Doing::Opening => tr("Opening…", "Abrindo…"),
            Doing::Renaming => tr("Renaming…", "Renomeando…"),
            Doing::Unlinking => tr("Unlinking…", "Desvinculando…"),
        });
        let is_here = kept::names(&self.sim.opened.project, &at.to_string());
        let here = is_here.then(|| tr("On the bench", "Na bancada"));
        let Some(word) = doing.or(here) else {
            return;
        };
        let ink = if t.dark { t.ink } else { Color32::WHITE };
        let font = theme::medium(11.5);
        let text = ui.painter().layout_no_wrap(word.to_owned(), font, ink);
        let spare = if doing.is_some() { 20.0 } else { 0.0 };
        let size = vec2(text.size().x + 16.0 + spare, 24.0);
        let pill = Rect::from_min_size(picture.min + vec2(8.0, 8.0), size);
        ui.painter()
            .rect_filled(pill, 12.0, Color32::from_black_alpha(190));
        let from = pos2(
            pill.left() + 8.0 + spare,
            pill.center().y - text.size().y / 2.0,
        );
        ui.painter().galley(from, text, ink);
        if doing.is_some() {
            let place = pos2(pill.left() + 16.0, pill.center().y);
            let place = Rect::from_center_size(place, Vec2::splat(12.0));
            egui::Spinner::new().color(ink).paint_at(ui, place);
        }
    }

    /// After the last card: what could not be read, and more to ask for.
    fn end(&mut self, ui: &mut Ui, view: &View) {
        let t = theme::of(ui);
        if view.unread > 0 {
            ui.add_space(GAP);
            ui.vertical_centered(|ui| {
                let (one, more) = (
                    tr("project could not be read.", "projeto não pôde ser lido."),
                    tr(
                        "projects could not be read.",
                        "projetos não puderam ser lidos.",
                    ),
                );
                let text = several(view.unread as u64, one, more);
                ui.label(RichText::new(text).color(t.ink_dim));
                ui.add_space(8.0);
                let retry = tr("Read again", "Ler de novo");
                if theme::button(ui, icon::RESTART, retry, t.ink).clicked() {
                    self.github.shelf.read_again();
                }
            });
        }
        if view.cards.is_empty() || !(view.goes_on || view.is_asking) || view.problem.is_some() {
            return;
        }
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            if view.is_asking {
                ui.add(egui::Spinner::new().size(20.0).color(t.ink_dim));
                return;
            }
            let more = tr("Show more", "Mostrar mais");
            if theme::button(ui, icon::PLUS, more, t.ink).clicked() {
                let Browser {
                    whose, sort, query, ..
                } = &self.projects;
                let key = self.github.shelf.key(*whose, query, *sort);
                self.github.shelf.more(&key);
            }
        });
    }

    /// How many show, and what the keys do.
    fn foot(ui: &Ui, rect: Rect, view: &View) {
        let t = theme::of(ui);
        let shown = view
            .cards
            .iter()
            .filter(|card| card.sheet.is_some())
            .count();
        let count = several(
            shown as u64,
            tr("project", "projeto"),
            tr("projects", "projetos"),
        );
        let font = theme::regular(12.0);
        let ink = t.ink_dim;
        if shown > 0 {
            ui.painter().text(
                rect.left_center(),
                Align2::LEFT_CENTER,
                count,
                font.clone(),
                ink,
            );
        }
        let keys = tr(
            "/ search   ·   arrows move   ·   Enter opens   ·   Esc closes",
            "/ procura   ·   setas movem   ·   Enter abre   ·   Esc fecha",
        );
        ui.painter()
            .text(rect.right_center(), Align2::RIGHT_CENTER, keys, font, ink);
    }

    /// What was just said, over the projects: the bench is behind them.
    pub(crate) fn said_over(&self, ui: &mut Ui, body: Rect) {
        let said = self.said.as_ref().filter(|(_, until)| *until > self.now);
        let Some((text, _)) = said else {
            return;
        };
        let t = theme::of(ui);
        let wide = (body.width() - 48.0).min(560.0);
        let laid = lines(ui, text, theme::medium(12.5), t.ink, (wide, 4));
        let size = laid.size() + vec2(32.0, 20.0);
        let middle = pos2(body.center().x, body.bottom() - 16.0 - size.y / 2.0);
        let rect = Rect::from_center_size(middle, size);
        let shadow = egui::epaint::Shadow {
            offset: [0, 6],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(110),
        };
        ui.painter().add(shadow.as_shape(rect, ROUND));
        ui.painter().rect_filled(rect, ROUND, t.surface);
        let edge = Stroke::new(1.0, t.rule_strong);
        ui.painter()
            .rect_stroke(rect, ROUND, edge, StrokeKind::Inside);
        ui.painter()
            .galley(rect.min + vec2(16.0, 10.0), laid, t.ink);
        let response = ui.interact(rect, Id::unique("said over the projects"), Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    }

    /// What is asked before it is done, over everything else.
    fn ask(&mut self, ctx: &Context, whole: Rect) {
        let Some(mut asking) = self.projects.asking.clone() else {
            return;
        };
        let is_new = std::mem::take(&mut self.projects.asked);
        let t = theme::tokens(ctx.global_style().visuals.dark_mode);
        let frame = egui::Frame::new()
            .fill(t.surface)
            .stroke(Stroke::new(1.0, t.rule_strong))
            .corner_radius(16)
            .inner_margin(20);
        let wide = (whole.width() - 72.0).min(400.0);
        let shown = Modal::new(Id::unique("asking about a project"))
            .backdrop_color(Color32::from_black_alpha(90))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(wide);
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                match &mut asking {
                    Asking::Open(at) => self.ask_to_open(ui, t, at, is_new),
                    Asking::Rename(at, name) => self.ask_name(ui, t, at, name, is_new),
                    Asking::Unlink(at) => self.ask_to_unlink(ui, t, at, is_new),
                }
            });
        let is_done = shown.inner || shown.should_close();
        self.projects.asking = (!is_done).then_some(asking);
    }

    fn ask_to_open(&mut self, ui: &mut Ui, t: Tokens, at: &Repository, is_new: bool) -> bool {
        let title = tr(
            "Leave what is on the bench?",
            "Deixar o que está na bancada?",
        );
        ui.label(RichText::new(title).font(theme::bold(16.0)).color(t.ink));
        let name = &self.sim.opened.project.name;
        let text = format!(
            "“{name}” {} {at} {}",
            tr(
                "has work that is not on your GitHub yet. Opening",
                "tem trabalho que ainda não está no seu GitHub. Abrir"
            ),
            tr(
                "takes its place. Undo brings it back while this window is open.",
                "toma o lugar dele. Desfazer traz de volta enquanto esta janela estiver aberta.",
            )
        );
        ui.label(RichText::new(text).color(t.ink_dim));
        ui.add_space(8.0);
        answers(ui, |ui| {
            let open = tr("Open anyway", "Abrir mesmo assim");
            let opened = theme::main_button(ui, icon::NEXT, open).clicked();
            if opened {
                self.open_now(at);
            }
            let stay = tr("Stay here", "Ficar aqui");
            let stay = theme::button(ui, icon::CLOSE, stay, t.ink);
            if is_new {
                stay.request_focus();
            }
            opened || stay.clicked()
        })
    }

    fn ask_name(
        &mut self,
        ui: &mut Ui,
        t: Tokens,
        at: &Repository,
        name: &mut String,
        is_new: bool,
    ) -> bool {
        let title = tr("Rename the project", "Renomear o projeto");
        ui.label(RichText::new(title).font(theme::bold(16.0)).color(t.ink));
        let edit = sharing::field(ui, TextEdit::singleline(name).char_limit(80));
        let called = tr("New name", "Nome novo");
        edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, called));
        if is_new {
            edit.request_focus();
        }
        let text = format!(
            "{} {at} {}",
            tr("Its repository,", "O repositório dele,"),
            tr(
                "is renamed after it. Links to the old address still open it.",
                "ganha o nome novo também. Os links para o endereço antigo continuam abrindo.",
            )
        );
        ui.label(RichText::new(text).color(t.ink_dim));
        ui.add_space(8.0);
        let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let good = !name.trim().is_empty();
        answers(ui, |ui| {
            let rename = tr("Rename", "Renomear");
            let button = ui.add_enabled_ui(good, |ui| theme::main_button(ui, icon::NEXT, rename));
            let done = good && (button.inner.clicked() || entered);
            if done {
                self.give_name(at, name.trim());
            }
            let cancel = tr("Cancel", "Cancelar");
            done || theme::button(ui, icon::CLOSE, cancel, t.ink).clicked()
        })
    }

    /// Renames a project of the person's: the one on the bench there, and
    /// any other where it is kept.
    fn give_name(&mut self, at: &Repository, name: &str) {
        if kept::names(&self.sim.opened.project, &at.to_string()) {
            self.rename(name);
            self.github.send_now();
        } else {
            self.github.retitle(at.clone(), name);
        }
    }

    fn ask_to_unlink(&mut self, ui: &mut Ui, t: Tokens, at: &Repository, is_new: bool) -> bool {
        let is_here = kept::names(&self.sim.opened.project, &at.to_string());
        let (title, stays, changes) = kept::unlink_words(at, is_here);
        ui.label(RichText::new(title).font(theme::bold(16.0)).color(t.ink));
        ui.label(RichText::new(stays).color(t.ink_dim));
        ui.label(RichText::new(changes).color(t.ink_dim));
        ui.add_space(8.0);
        answers(ui, |ui| {
            let unlink = tr("Unlink", "Desvincular");
            let gone = theme::button(ui, icon::CLOSE, unlink, t.danger).clicked();
            if gone {
                self.github.release(at.clone());
            }
            let stay = tr("Keep it linked", "Manter vinculado");
            let stay = theme::button(ui, icon::NEXT, stay, t.ink);
            if is_new {
                stay.request_focus();
            }
            gone || stay.clicked()
        })
    }
}

/// The buttons that answer a question, at its right. Whether one did.
pub(crate) fn answers(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> bool) -> bool {
    let size = vec2(ui.available_width(), 32.0);
    let layout = Layout::right_to_left(Align::Center);
    ui.allocate_ui_with_layout(size, layout, add).inner
}

// A test runner on a pull request may have no GPU, so these wait to be asked
// for, like the others that open a window.
#[cfg(test)]
pub(crate) mod tests {
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_project::Project;
    use protobench_publish::{Account, Publish, Work};

    use super::*;
    use crate::{
        EXAMPLES, Opened,
        app::tests::{picture, window},
        sharing::tests::{github, offline, shows},
        text::{self, Language},
    };

    const SIZE: Vec2 = vec2(1360.0, 860.0);
    const PHONE: Vec2 = vec2(390.0, 760.0);

    type Window = Harness<'static, App>;

    fn account(login: &str) -> Account {
        Account {
            login: login.to_owned(),
            token: github().borrow_mut().connect(login),
            refresh: None,
            expires: None,
        }
    }

    /// Someone publishes an example under a name of theirs, that many hours
    /// ago.
    pub(crate) fn publishes(login: &str, name: &str, example: usize, hours: u64) -> String {
        let account = account(login);
        let mut project = Project::read(EXAMPLES[example].project).unwrap();
        name.clone_into(&mut project.name);
        project.source = Some("main.c".to_owned());
        let work = Work {
            program: Opened::program_called(&project.firmware).unwrap(),
            project,
            source: Some("int main(void) { for (;;) {} }".to_owned()),
            picture: None,
        };
        let github = github();
        let mut github = github.borrow_mut();
        let mut publish = Publish::new(&account, work);
        let first = publish.start();
        let (published, _) = github.run(first, |answer| publish.answer(answer));
        let at = published.unwrap().repository.to_string();
        github.date(&at, now() - hours * 3_600);
        at
    }

    /// What anyone may find there: long names and short, with stars and
    /// with words of their owners, and what is no project at all.
    fn everyone_publishes() {
        for (login, name, example, hours) in [
            ("ada", "Semáforo com pedestre", 1, 3),
            (
                "ada",
                "Luz da noite que acende sozinha quando escurece no corredor de casa",
                2,
                30,
            ),
            ("ada", "Termômetro", 3, 24 * 9),
            ("grace", "Crossing of Grace", 1, 1),
            (
                "grace",
                "Supercalifragilisticexpialidocious-and-more-of-the-same-word",
                2,
                50,
            ),
            (
                "a-person-with-the-longest-name-there-is",
                "Keypad lock",
                4,
                24 * 70,
            ),
            ("linus", "Buzzer", 0, 24 * 800),
        ] {
            publishes(login, name, example, hours);
        }
        let github = github();
        let mut github = github.borrow_mut();
        github.star("grace/crossing-of-grace", 128);
        github.star("linus/buzzer", 3);
        github.describe(
            "linus/buzzer",
            "The bell of my door. It rings twice when somebody presses the button, once when they \
             let it go, and it wakes the whole street, which is what a bell is for.",
        );
        github.hold_up("lcyqss", "protobench", None);
    }

    fn open(harness: &mut Window) {
        harness.state_mut().browse_projects();
        harness.run_steps(12);
    }

    /// The name a card goes by.
    fn called(name: &str, at: &str) -> String {
        format!("{name} · {at}")
    }

    /// The names of the projects that show, in their order.
    fn cards(harness: &Window) -> Vec<String> {
        let app = harness.state();
        let Browser {
            whose, sort, query, ..
        } = &app.projects;
        let view = app.github.shelf.view(*whose, query, *sort);
        let name = |card: Card| card.sheet.map(|sheet| sheet.name);
        view.cards.into_iter().filter_map(name).collect()
    }

    fn click(harness: &mut Window, label: &str) {
        harness.get_by_label(label).click();
        harness.run_steps(6);
    }

    fn to_everyone(harness: &mut Window) {
        harness.state_mut().projects.whose = Whose::Everyone;
        harness.run_steps(12);
    }

    fn type_in(harness: &mut Window, text: &str) {
        let search = tr("Search the projects", "Procurar projetos");
        harness.get_by_label(search).focus();
        harness.run_steps(2);
        harness.get_by_label(search).type_text(text);
        harness.run_steps(2);
    }

    fn focused(harness: &Window, label: &str) -> bool {
        harness.get_by_label(label).is_focused()
    }

    /// Someone else's work is on the bench, and not on GitHub yet.
    fn build(harness: &mut Window) {
        let mut project = harness.state().sim.opened.project.clone();
        project.parts.pop();
        harness.state_mut().turn_to(project);
        harness.run_steps(3);
    }

    #[test]
    fn a_new_project_is_found_by_its_words() {
        use crate::palette::tests::finds;
        finds(&[("projeto novo", "new"), ("new project", "new")]);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn no_text_of_a_card_leaves_it_at_any_width_in_either_language() {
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
                    let mut harness = window(size, theme);
                    harness.run_steps(4);
                    everyone_publishes();
                    open(&mut harness);
                    harness.run_steps(12);
                    let tag = format!("{tag}-{light}-{}", language.code());
                    picture(&mut harness, &format!("projects-mine-{tag}.png"));
                    let mut seen = 0;
                    for whose in [Whose::Mine, Whose::Everyone] {
                        harness.state_mut().projects.whose = whose;
                        harness.run_steps(16);
                        let screen = Rect::from_min_size(Pos2::ZERO, size);
                        let texts = &harness.state().projects.texts;
                        for (text, card) in texts {
                            let inside = card.shrink2(vec2(PAD, PAD) - Vec2::splat(0.6));
                            assert!(inside.contains_rect(*text), "{tag}: {text:?} in {card:?}");
                            assert!(card.left() >= 0.0 && card.right() <= screen.right());
                        }
                        // And none is written over another.
                        for (n, (one, _)) in texts.iter().enumerate() {
                            for (other, _) in &texts[..n] {
                                let over = one.intersect(*other);
                                let apart = over.width() <= 0.5 || over.height() <= 0.5;
                                assert!(apart, "{tag}: {one:?} over {other:?}");
                            }
                        }
                        seen += texts.len();
                    }
                    assert!(seen > 12, "{tag}: {seen}");
                    picture(&mut harness, &format!("projects-everyone-{tag}.png"));
                    let clear = [
                        tr("Close the projects", "Fechar os projetos"),
                        tr("Search the projects", "Procurar projetos"),
                    ];
                    let screen = Rect::from_min_size(Pos2::ZERO, size);
                    for label in clear {
                        let rect = harness.get_by_label(label).rect();
                        assert!(screen.contains_rect(rect), "{tag} {label}: {rect:?}");
                    }
                }
            }
        }
        text::speak(system);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn projects_are_searched_sorted_and_only_real_ones_show() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        everyone_publishes();
        harness.get_by_label("GitHub").click();
        harness.run_steps(4);
        click(&mut harness, tr("Browse projects", "Ver os projetos"));
        harness.run_steps(12);
        // The panel under the title gave its place to the projects.
        assert!(!shows(
            &harness,
            tr("Name of the project", "Nome do projeto")
        ));
        assert_eq!(cards(&harness).len(), 3);
        assert!(shows(&harness, &format!("{}  3", tr("Mine", "Meus"))));
        click(
            &mut harness,
            &format!("{}  7", tr("Everyone's", "De todos")),
        );
        assert_eq!(cards(&harness).len(), 7);
        assert_eq!(cards(&harness)[0], "Crossing of Grace");
        assert!(!shows(&harness, "lcyqss/protobench"));

        let sorted = |name: &str| format!("{} {name}", tr("Sort by:", "Ordenar por:"));
        click(&mut harness, &sorted(tr("Recent", "Recentes")));
        picture(&mut harness, "projects-sorting.png");
        click(&mut harness, tr("Name", "Nome"));
        assert_eq!(cards(&harness)[0], "Buzzer");
        click(&mut harness, &sorted(tr("Name", "Nome")));
        click(&mut harness, tr("Stars", "Estrelas"));
        assert_eq!(cards(&harness)[..2], ["Crossing of Grace", "Buzzer"]);

        type_in(&mut harness, "semaforo");
        harness.run_steps(40);
        assert_eq!(cards(&harness), ["Semáforo com pedestre"]);
        picture(&mut harness, "projects-search.png");
        type_in(&mut harness, " zzz");
        harness.run_steps(40);
        assert_eq!(cards(&harness), [""; 0]);
        picture(&mut harness, "projects-no-match.png");
        click(&mut harness, tr("Show all of them", "Mostrar todos"));
        assert_eq!(cards(&harness).len(), 7);

        // Closed and opened again, it is all there, and nothing is asked.
        click(&mut harness, tr("Close the projects", "Fechar os projetos"));
        assert!(!harness.state().projects.open);
        let asked = github().borrow().asked.len();
        open(&mut harness);
        assert_eq!(cards(&harness).len(), 7);
        assert_eq!(github().borrow().asked.len(), asked);
        let refresh = tr("Look on GitHub again", "Procurar de novo no GitHub");
        click(&mut harness, refresh);
        assert!(github().borrow().asked.len() > asked);
        assert_eq!(cards(&harness).len(), 7);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn each_reason_for_showing_nothing_is_told_with_what_to_do() {
        for (tag, size, theme) in [
            ("night", SIZE, egui::Theme::Dark),
            ("phone", PHONE, egui::Theme::Light),
        ] {
            let mut harness = window(size, theme);
            harness.run_steps(4);
            *offline().borrow_mut() = true;
            harness.state_mut().browse_projects();
            // The list is on its way: cards with nothing on them.
            harness.run_steps(2);
            assert!(shows(
                &harness,
                tr("Looking on GitHub…", "Procurando no GitHub…")
            ));
            picture(&mut harness, &format!("projects-loading-{tag}.png"));
            harness.run_steps(12);
            assert!(shows(
                &harness,
                tr("No connection to GitHub", "Sem conexão com o GitHub")
            ));
            picture(&mut harness, &format!("projects-offline-{tag}.png"));

            *offline().borrow_mut() = false;
            github().borrow_mut().limited = true;
            github().borrow_mut().again = Some(now() + 11 * 60 + 30);
            let retry = tr("Try again", "Tentar de novo");
            click(&mut harness, retry);
            harness.run_steps(8);
            assert!(shows(
                &harness,
                tr("GitHub asked to wait", "O GitHub pediu para esperar")
            ));
            let end = tr("in 12 minutes.", "em 12 minutos.");
            assert!(harness.query_by_label_contains(end).is_some());
            picture(&mut harness, &format!("projects-limited-{tag}.png"));

            github().borrow_mut().limited = false;
            click(&mut harness, retry);
            harness.run_steps(12);
            let none = tr(
                "You have no projects yet",
                "Você ainda não tem nenhum projeto",
            );
            assert!(shows(&harness, none));
            picture(&mut harness, &format!("projects-none-{tag}.png"));
            // The one on the bench is kept because it was asked, example
            // that it is, and it shows at once.
            click(&mut harness, tr("Keep the current one", "Guardar o atual"));
            harness.run_steps(40);
            let there = "ada/blink-with-a-button";
            assert_eq!(github().borrow().repositories(), [there]);
            assert!(shows(&harness, &called("Blink with a button", there)));
            picture(&mut harness, &format!("projects-kept-{tag}.png"));

            // With cards on it, what goes wrong is said over them.
            *offline().borrow_mut() = true;
            let refresh = tr("Look on GitHub again", "Procurar de novo no GitHub");
            click(&mut harness, refresh);
            harness.run_steps(8);
            assert!(shows(&harness, &called("Blink with a button", there)));
            assert!(shows(&harness, retry));
            picture(&mut harness, &format!("projects-stale-{tag}.png"));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn more_are_shown_when_they_are_asked_for() {
        let mut harness = window(SIZE, egui::Theme::Light);
        harness.run_steps(4);
        let text = EXAMPLES[0].project;
        let name = Project::read(text).unwrap().name;
        for n in 0..45 {
            let project = text.replace(&name, &format!("Lamp {n:02}"));
            github()
                .borrow_mut()
                .hold_up("grace", &format!("lamp-{n:02}"), Some(&project));
        }
        open(&mut harness);
        to_everyone(&mut harness);
        assert_eq!(cards(&harness).len(), 30);
        let more = tr("Show more", "Mostrar mais");
        harness.get_by_label(more).scroll_to_me();
        harness.run_steps(40);
        picture(&mut harness, "projects-more.png");
        click(&mut harness, more);
        harness.run_steps(12);
        assert_eq!(cards(&harness).len(), 45);
        assert!(!shows(&harness, more));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn ones_own_are_renamed_and_unlinked_from_their_cards() {
        for (tag, size, theme) in [
            ("day", SIZE, egui::Theme::Light),
            ("phone", PHONE, egui::Theme::Dark),
        ] {
            let mut harness = window(size, theme);
            harness.run_steps(4);
            let at = publishes("ada", "Termômetro", 3, 24);
            let bench = harness.state().sim.opened.project.clone();
            open(&mut harness);
            let options = format!("{} Termômetro", tr("Options of", "Opções de"));
            click(&mut harness, &options);
            picture(&mut harness, &format!("projects-menu-{tag}.png"));
            click(&mut harness, tr("Rename…", "Renomear…"));
            let field = tr("New name", "Nome novo");
            assert!(focused(&harness, field));
            harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
            harness.run_steps(1);
            harness.get_by_label(field).type_text("Febre");
            harness.run_steps(2);
            picture(&mut harness, &format!("projects-rename-{tag}.png"));
            harness.key_press(Key::Enter);
            harness.run_steps(30);
            assert_eq!(github().borrow().repositories(), ["ada/febre"]);
            let kept = github().borrow().files("ada/febre").unwrap()["project.json"].clone();
            assert_eq!(Project::read(&kept).unwrap().name, "Febre");
            let card = called("Febre", "ada/febre");
            assert!(shows(&harness, &card));
            assert!(!shows(&harness, &called("Termômetro", &at)));
            // The bench had nothing to do with it.
            assert_eq!(harness.state().sim.opened.project, bench);
            picture(&mut harness, &format!("projects-renamed-{tag}.png"));

            let options = format!("{} Febre", tr("Options of", "Opções de"));
            click(&mut harness, &options);
            click(
                &mut harness,
                tr("Unlink from Protobench…", "Desvincular do Protobench…"),
            );
            picture(&mut harness, &format!("projects-unlink-{tag}.png"));
            // It is asked, and Escape says no: only to that.
            harness.key_press(Key::Escape);
            harness.run_steps(4);
            assert!(harness.state().projects.open);
            assert_eq!(github().borrow().topics("ada/febre"), ["protobench"]);
            click(&mut harness, &options);
            click(
                &mut harness,
                tr("Unlink from Protobench…", "Desvincular do Protobench…"),
            );
            click(&mut harness, tr("Unlink", "Desvincular"));
            harness.run_steps(12);
            assert_eq!(github().borrow().topics("ada/febre"), [""; 0]);
            assert!(!shows(&harness, &card));
            assert_eq!(harness.state().sim.opened.project, bench);
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_one_on_the_bench_is_renamed_there_too() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        build(&mut harness);
        harness.state_mut().github.send_now();
        harness.run_steps(40);
        open(&mut harness);
        let options = format!("{} Blink with a button", tr("Options of", "Opções de"));
        click(&mut harness, &options);
        click(&mut harness, tr("Rename…", "Renomear…"));
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        harness.run_steps(1);
        let field = tr("New name", "Nome novo");
        harness.get_by_label(field).type_text("Pisca");
        harness.run_steps(2);
        click(&mut harness, tr("Rename", "Renomear"));
        harness.run_steps(40);
        let project = harness.state().sim.opened.project.clone();
        assert_eq!(project.name, "Pisca");
        assert_eq!(project.repository.as_deref(), Some("ada/pisca"));
        assert_eq!(github().borrow().repositories(), ["ada/pisca"]);
        assert_eq!(cards(&harness), ["Pisca"]);
        picture(&mut harness, "projects-on-the-bench.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_project_opens_from_its_card_and_asks_before_work_is_left() {
        let mut harness = window(SIZE, egui::Theme::Light);
        harness.run_steps(4);
        everyone_publishes();
        open(&mut harness);
        to_everyone(&mut harness);
        let grace = "grace/crossing-of-grace";
        let card = called("Crossing of Grace", grace);
        // The link of one of someone else, and what may not be done to it.
        let options = format!("{} Crossing of Grace", tr("Options of", "Opções de"));
        click(&mut harness, &options);
        assert!(shows(&harness, tr("Open a copy", "Abrir uma cópia")));
        assert!(shows(&harness, tr("See it on GitHub", "Ver no GitHub")));
        assert!(!shows(&harness, tr("Rename…", "Renomear…")));
        harness
            .get_by_label(tr("Copy the link", "Copiar o link"))
            .click();
        harness.step();
        let link = Repository::parse(grace).unwrap().to_share();
        let copied = egui::OutputCommand::CopyText(link);
        let commands = &harness.output().platform_output.commands;
        assert!(commands.contains(&copied), "{commands:?}");
        harness.run_steps(4);
        picture(&mut harness, "projects-link-copied.png");

        // An example nobody changed is nobody's work: nothing is asked.
        click(&mut harness, &card);
        harness.run_steps(12);
        assert!(!harness.state().projects.open);
        let there = harness.state().sim.opened.project.repository.clone();
        assert_eq!(there.as_deref(), Some(grace));

        build(&mut harness);
        let work = harness.state().sim.opened.project.clone();
        open(&mut harness);
        let buzzer = called("Buzzer", "linus/buzzer");
        harness.state_mut().projects.query = "buzzer".to_owned();
        harness.run_steps(4);
        click(&mut harness, &buzzer);
        let question = tr(
            "Leave what is on the bench?",
            "Deixar o que está na bancada?",
        );
        assert!(shows(&harness, question));
        picture(&mut harness, "projects-leave.png");
        click(&mut harness, tr("Stay here", "Ficar aqui"));
        assert!(!shows(&harness, question));
        assert_eq!(harness.state().sim.opened.project, work);
        click(&mut harness, &buzzer);
        click(&mut harness, tr("Open anyway", "Abrir mesmo assim"));
        harness.run_steps(12);
        assert_eq!(harness.state().sim.opened.project.name, "Buzzer");
        harness.state_mut().undo();
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened.project, work);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn an_address_that_is_pasted_opens_and_one_that_is_typed_is_offered() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        let theirs = publishes("grace", "Night light", 2, 2);
        open(&mut harness);
        type_in(&mut harness, "grace/nothing-there");
        assert!(shows(
            &harness,
            &format!("{} grace/nothing-there", tr("Open", "Abrir"))
        ));
        picture(&mut harness, "projects-address.png");
        harness.key_press(Key::Enter);
        harness.run_steps(12);
        // What is not there is said over the projects, which stay.
        assert!(harness.state().projects.open);
        let said = harness.state().said.clone().unwrap().0;
        assert!(said.contains("grace/nothing-there") && shows(&harness, &said));
        picture(&mut harness, "projects-not-there.png");
        // No search is spent on an address.
        let searched = |asked: &&String| asked.contains("/search/");
        assert_eq!(github().borrow().asked.iter().filter(searched).count(), 2);

        harness.state_mut().projects.query.clear();
        type_in(&mut harness, "");
        let address = format!("https://github.com/{theirs}");
        harness.event(egui::Event::Paste(address));
        harness.run_steps(14);
        assert!(!harness.state().projects.open);
        let there = harness.state().sim.opened.project.repository.clone();
        assert_eq!(there, Some(theirs));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_keys_go_through_the_projects_and_stay_in_the_sheet() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        everyone_publishes();
        open(&mut harness);
        to_everyone(&mut harness);
        let search = tr("Search the projects", "Procurar projetos");
        assert!(focused(&harness, search));
        let names = cards(&harness);
        let labels: Vec<String> = {
            let app = harness.state();
            let view = app.github.shelf.view(Whose::Everyone, "", Sort::Recent);
            view.cards.iter().map(label).collect()
        };
        let press = |harness: &mut Window, key| {
            harness.key_press(key);
            harness.run_steps(3);
        };
        press(&mut harness, Key::ArrowDown);
        assert!(focused(&harness, &labels[0]));
        press(&mut harness, Key::ArrowRight);
        assert!(focused(&harness, &labels[1]));
        picture(&mut harness, "projects-focus.png");
        press(&mut harness, Key::ArrowDown);
        assert!(focused(&harness, &labels[5]), "{names:?}");
        press(&mut harness, Key::ArrowDown);
        assert!(focused(&harness, &labels[5]));
        press(&mut harness, Key::ArrowUp);
        press(&mut harness, Key::ArrowLeft);
        assert!(focused(&harness, &labels[0]));
        press(&mut harness, Key::ArrowUp);
        assert!(focused(&harness, search));

        // A slash goes back to the search and is not written in it.
        press(&mut harness, Key::ArrowDown);
        assert!(focused(&harness, &labels[0]));
        harness.key_down(Key::Slash);
        harness.event(egui::Event::Text("/".to_owned()));
        harness.key_up(Key::Slash);
        harness.run_steps(3);
        assert!(focused(&harness, search));
        assert_eq!(harness.state().projects.query, "");

        // However far Tab goes, it never leaves for the bench.
        let pause = tr("Pause", "Pausar");
        let running = harness.state().sim.running;
        for _ in 0..40 {
            press(&mut harness, Key::Tab);
            assert!(!focused(&harness, pause));
            let app = harness.ctx.memory(egui::Memory::focused);
            assert!(app.is_some());
        }
        // And the keys of the bench are not heard.
        let first = labels[0].clone();
        harness.get_by_label(&first).focus();
        harness.run_steps(2);
        press(&mut harness, Key::L);
        assert_eq!(harness.state().sim.running, running);
        assert!(harness.state().shown.labels);

        press(&mut harness, Key::Escape);
        assert!(!harness.state().projects.open);
        open(&mut harness);
        press(&mut harness, Key::ArrowDown);
        press(&mut harness, Key::Enter);
        harness.run_steps(14);
        assert!(!harness.state().projects.open);
        assert_eq!(harness.state().sim.opened.project.name, names[0]);
    }

    #[test]
    fn how_long_ago_is_told_in_words() {
        let hour = 3_600;
        let told = |past: u64| ago(1_000_000_000, 1_000_000_000 + past);
        assert_eq!(told(20), tr("just now", "agora há pouco"));
        assert_eq!(told(5 * 60), tr("5 min ago", "há 5 min"));
        assert_eq!(told(hour), tr("1 hour ago", "há 1 hora"));
        assert_eq!(told(30 * hour), tr("yesterday", "ontem"));
        assert_eq!(told(24 * 9 * hour), tr("9 days ago", "há 9 dias"));
        assert_eq!(told(24 * 70 * hour), tr("2 months ago", "há 2 meses"));
        assert_eq!(told(24 * 800 * hour), tr("2 years ago", "há 2 anos"));
        // A clock that is a little behind is no reason to talk of the future.
        assert_eq!(ago(100, 50), tr("just now", "agora há pouco"));
    }
}
