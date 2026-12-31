//! What is wrong with the circuit, told while it is built: how many problems
//! there are, the list of them with what to do about each, and a mark over
//! every place of the bench they are at.

use eframe::egui::{
    self, Align, Key, Layout, Modifiers, Pos2, Rect, Role, Sense, Shape, Stroke, StrokeKind, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};
use protobench_project::{Finding, Part, Project, Severity, Terminal, Trouble, Words};
use protobench_view::{Body, Camera, Thing};

use crate::{
    app::{App, BAR, EDGE, NARROW},
    bars::{Bar, IN_A_SIGN, OnBar, Own, Place, TALL},
    column::Column,
    cures::{self, Fix},
    explain,
    feature::{self, Action, Feature, Section, Sign, on_desk},
    hurts,
    text::tr,
    theme::{self, Glass, Tokens, icon},
    why,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("problems")
    .actions(ACTIONS)
    .tools(on_desk!(crate::mcp::check::TOOLS))
    .column(&COLUMN)
    .bar(&[OnBar::own(
        "problems",
        Bar::Run,
        60,
        Own::new(count_wide, App::problems_count).short(IN_A_SIGN, |_, _| COUNT),
    )]);

/// The list, where the inspector is. What was clicked in it does not come
/// over it.
pub(crate) const COLUMN: Column = Column::new("problems", App::problems_list)
    .share(0.46)
    .stays(|app| app.picked_problem().is_some());

/// How wide the count is where only the number shows.
const COUNT: f32 = 48.0;
/// The sign before it, and what is at its sides.
const SIGN: f32 = 17.0;
const BESIDE: f32 = 8.0;

const ACTIONS: &[Action] = &[Action::new(
    "problems",
    Section::Panels,
    ["Problems of the circuit", "Problemas do circuito"],
    "wrong error mistake check warning burn fix erro errado defeito verificar aviso queimar \
         consertar",
    Sign::Icon(icon::WARNING),
    |app, _| {
        if app.comes_forward(App::shows_problems) {
            app.toggle_problems();
        }
    },
)
.key(Modifiers::NONE, Key::P)
.on(|app| app.shows_problems() && !app.is_behind())
.at(80)];

/// The closest and the farthest the bench is looked at from to show a
/// problem, in millimeters: a tiny part still shows what is around it.
const NEAR: f32 = 80.0;
const FAR: f32 = 420.0;

/// The list of what is wrong.
#[derive(Debug, Default)]
pub(crate) struct Problems {
    /// The one that was clicked, and what that selected: anything else that
    /// is selected after is asked about for itself.
    picked: Option<(Finding, Selected)>,
    /// Whether the list still has to scroll to it.
    seeks: bool,
    /// What cures each of them, of the project and the list these are for.
    fixes: Vec<Option<Fix>>,
    fixes_of: Option<(Project, Vec<Finding>)>,
}

type Selected = (Option<Thing>, Vec<usize>);

/// How many problems there are of those that matter, and how many are only
/// worth knowing.
fn counted(findings: &[Finding]) -> (usize, usize) {
    let notes = findings.iter().filter(|f| f.severity == Severity::Note);
    let notes = notes.count();
    (findings.len() - notes, notes)
}

/// The part that burned, when that is what is wrong.
fn burnt(finding: &Finding) -> Option<usize> {
    let is_burnt = matches!(finding.trouble, Trouble::Burnt { .. });
    finding.parts.first().copied().filter(|_| is_burnt)
}

/// The count in words: of what matters, and of the rest when nothing does.
fn count_words(findings: &[Finding]) -> String {
    match counted(findings) {
        (0, 0) => tr("Looks right", "Tudo certo").to_owned(),
        (0, 1) => tr("1 note", "1 nota").to_owned(),
        (0, notes) => format!("{notes} {}", tr("notes", "notas")),
        (1, _) => tr("1 problem", "1 problema").to_owned(),
        (count, _) => format!("{count} {}", tr("problems", "problemas")),
    }
}

/// The name of the button, with the count.
fn button_name(findings: &[Finding]) -> String {
    let name = tr("Problems (P)", "Problemas (P)");
    format!("{name}: {}", count_words(findings))
}

fn ink_of(t: Tokens, severity: Option<Severity>) -> egui::Color32 {
    match severity {
        Some(Severity::Breaks) => t.danger,
        Some(Severity::Fails) => t.warn,
        Some(Severity::Note) => t.accent,
        None => t.ok,
    }
}

/// The heading of the problems that matter as much.
fn heading_of(severity: Severity) -> &'static str {
    match severity {
        Severity::Breaks => tr("Breaks on a real table", "Queima na vida real"),
        Severity::Fails => tr("Does not work", "Não funciona"),
        Severity::Note => tr("Worth knowing", "Bom saber"),
    }
}

/// A circle with a check in it, for a circuit with nothing wrong.
pub(crate) fn checked(painter: &egui::Painter, middle: Pos2, radius: f32, ink: egui::Color32) {
    let unit = radius / 7.0;
    let stroke = Stroke::new(1.5 * unit.min(1.6), ink);
    painter.circle_stroke(middle, radius, stroke);
    let check = [(-3.0, 0.2), (-0.8, 2.4), (3.2, -2.2)];
    let check = check.map(|(x, y)| middle + vec2(x, y) * unit);
    painter.add(Shape::line(check.to_vec(), stroke));
}

/// How wide the count is said in words, whatever it comes to be.
fn count_wide(_: &App, ui: &Ui) -> f32 {
    let wide = |words: String| {
        let font = theme::medium(12.5);
        let ink = egui::Color32::WHITE;
        ui.painter().layout_no_wrap(words, font, ink).size().x
    };
    let some = tr("problems", "problemas");
    let all = [
        tr("Looks right", "Tudo certo").to_owned(),
        format!("99 {some}"),
    ];
    let widest = all.into_iter().map(wide).fold(0.0, f32::max);
    SIGN + 6.0 + widest + 2.0 * BESIDE
}

impl App {
    /// Shows the list of problems, or puts it away.
    pub(crate) fn toggle_problems(&mut self) {
        self.toggle_column(&COLUMN);
        self.stop_choosing();
        self.states.get_mut::<Problems>().picked = None;
    }

    fn selected_now(&self) -> Selected {
        (self.asked, self.several().to_vec())
    }

    /// Whether the list of problems is what shows: something else that is
    /// asked about comes over it, until that is closed.
    pub(crate) fn shows_problems(&self) -> bool {
        self.shows_in_column(&COLUMN)
    }

    /// The problem that was clicked, while what it selected is selected.
    fn picked_problem(&self) -> Option<&Finding> {
        let (picked, selected) = self.states.get::<Problems>().picked.as_ref()?;
        let is_still = self.asked.is_some() && self.selected_now() == *selected;
        let same = |finding: &&Finding| finding.is_same(picked);
        self.sim.findings().iter().find(same).filter(|_| is_still)
    }

    /// The thing of the bench a point of the circuit is.
    pub(crate) fn thing_at(&self, at: Terminal) -> Option<Thing> {
        match at {
            Terminal::Hole { .. } | Terminal::Rail { .. } => Some(Thing::Hole(at)),
            Terminal::Loose(_) => {
                let mut parts = self.sim.opened.project.parts.iter().enumerate();
                parts.find_map(|(part, all)| {
                    let leg = all.legs.iter().position(|leg| *leg == at)?;
                    Some(Thing::Leg { part, leg })
                })
            }
            _ => Some(Thing::Pin(at)),
        }
    }

    /// Where on the bench a problem is: at its parts, or at its wires, or at
    /// its pins.
    fn places_of(&self, finding: &Finding) -> Vec<Thing> {
        if !finding.parts.is_empty() {
            finding.parts.iter().copied().map(Thing::Part).collect()
        } else if !finding.wires.is_empty() {
            finding.wires.iter().copied().map(Thing::Wire).collect()
        } else {
            let at = finding.at.iter();
            at.filter_map(|at| self.thing_at(*at)).collect()
        }
    }

    /// Selects what a problem is about, and goes to look at it.
    fn go_to_problem(&mut self, finding: Finding) {
        self.open_in_column(&COLUMN);
        let places = self.places_of(&finding);
        if finding.parts.is_empty() {
            self.group.parts.clear();
            self.fresh = false;
            self.asked = places.first().copied();
        } else {
            self.select(finding.parts.clone());
        }
        self.states.get_mut::<Problems>().picked = Some((finding, self.selected_now()));
        self.states.get_mut::<Problems>().seeks = true;
        self.frame_places(&places);
    }

    /// Takes the bench to where these things are, in the middle of what the
    /// panels leave free.
    pub(crate) fn frame_places(&mut self, places: &[Thing]) {
        let scene = &self.sim.scene;
        let points = places.iter().flat_map(|thing| match thing {
            Thing::Wire(n) => scene.wire_path(*n).unwrap_or_default().to_vec(),
            thing => {
                let body = scene.body(*thing);
                body.map_or_else(Vec::new, |body| vec![body.min, body.max])
            }
        });
        let around = points.fold(None, |room: Option<Body>, point| {
            let room = room.unwrap_or(Body {
                min: point,
                max: point,
            });
            Some(Body {
                min: room.min.min(point),
                max: room.max.max(point),
            })
        });
        let (Some(around), Some(camera)) = (around, self.camera) else {
            return;
        };
        let whole = self.whole_rect;
        let free = self.free_of_problems(whole);
        let mut camera = camera.close_to(&around);
        // All of it in the middle half of what is free.
        let half = (free.width().min(free.height()) / 2.0).max(40.0);
        let size = (around.max - around.min).length();
        camera.distance = (size / Camera::spread(half, whole.height())).clamp(NEAR, FAR);
        let aside = free.center() - whole.center();
        camera.pan(glam::Vec2::new(aside.x, aside.y), whole.height());
        self.flight = Some(camera);
    }

    /// What of the bench shows with the list of problems open.
    fn free_of_problems(&self, whole: Rect) -> Rect {
        if whole.width() < NARROW {
            let top = EDGE + 2.0 * (BAR + 8.0);
            let bottom = EDGE + BAR + 8.0 + COLUMN.low(whole).y;
            return Rect::from_min_max(
                whole.min + vec2(0.0, top),
                pos2(whole.right(), (whole.bottom() - bottom).max(top + 80.0)),
            );
        }
        let (left, right) = self.between_panels(whole, true);
        let top = EDGE + 2.0 * (BAR + 8.0);
        let bottom = whole.bottom() - self.under(whole) - EDGE;
        Rect::from_min_max(
            pos2(left, whole.top() + top),
            pos2(right.max(left + 80.0), bottom.max(top + 80.0)),
        )
    }

    /// How many problems there are, at the end of the bar of the run. A click
    /// lists them. It is as wide for one as for many, for the bar to stay
    /// where it is while they come and go.
    fn problems_count(&mut self, ui: &mut Ui, place: Place) {
        let t = theme::of(ui);
        let findings = self.sim.findings();
        let worst = findings.first().map(|finding| finding.severity);
        let ink = ink_of(t, worst);
        let name = button_name(findings);
        // Where there is no room, the number alone, and nothing when there is
        // none.
        let words = match counted(findings) {
            _ if !place.is_short => count_words(findings),
            (0, 0) => String::new(),
            (0, count) | (count, _) => count.min(99).to_string(),
        };
        let is_open = self.shows_problems();
        let (room, response) = ui.allocate_exact_size(vec2(place.wide, TALL), Sense::click());
        let back = Rect::from_center_size(room.center(), vec2(room.width(), 30.0));
        let fill = match (is_open, response.hovered()) {
            (true, _) => t.accent_soft,
            (false, true) => t.raised,
            (false, false) => egui::Color32::TRANSPARENT,
        };
        ui.painter().rect_filled(back, 8.0, fill);
        if response.has_focus() {
            let ring = Stroke::new(2.0, t.accent);
            ui.painter()
                .rect_stroke(back, 8.0, ring, StrokeKind::Inside);
        }
        let color = if is_open { t.accent } else { t.ink };
        let text = ui
            .painter()
            .layout_no_wrap(words, theme::medium(12.5), color);
        let gap = if text.size().x > 0.0 { 6.0 } else { 0.0 };
        // The two of them in the middle of the room there is for them.
        let left = back.center().x - (SIGN + gap + text.size().x) / 2.0;
        let sign = pos2(left + SIGN / 2.0, back.center().y);
        match worst {
            None => checked(ui.painter(), sign, 7.0, ink),
            Some(severity) => {
                let sign_of = if severity == Severity::Note {
                    icon::INFO
                } else {
                    icon::WARNING
                };
                let center = egui::Align2::CENTER_CENTER;
                ui.painter()
                    .text(sign, center, sign_of, theme::icons(SIGN), ink);
            }
        }
        let at = pos2(left + SIGN + gap, back.center().y - text.size().y / 2.0);
        ui.painter().galley(at, text, color);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
        let response = response.on_hover_text(tr(
            "What is wrong with the circuit, and what to do (P)",
            "O que há de errado no circuito, e o que fazer (P)",
        ));
        if response.clicked() {
            self.toggle_problems();
        }
    }

    /// Finds what cures each problem, when the project or the list is another
    /// than when this was last done.
    fn find_fixes(&mut self) {
        let project = &self.sim.opened.project;
        let findings = self.sim.findings();
        let known = self.states.get::<Problems>().fixes_of.as_ref();
        let is_known = known.is_some_and(|(of, all)| {
            let mut pairs = all.iter().zip(findings);
            of == project && all.len() == findings.len() && pairs.all(|(a, b)| a.is_same(b))
        });
        if is_known {
            return;
        }
        let bodies = cures::in_the_way(project, &self.sim.scene);
        let facts = self.sim.facts();
        let fixes = findings.iter();
        let fixes = fixes.map(|finding| cures::fix(project, &bodies, facts, finding));
        self.states.get_mut::<Problems>().fixes = fixes.collect();
        self.states.get_mut::<Problems>().fixes_of = Some((project.clone(), findings.to_vec()));
    }

    /// Does what cures a problem, in a way that can be taken back, and goes to
    /// look at it.
    pub(crate) fn apply_fix(&mut self, fix: &Fix) {
        self.asked = None;
        self.group.parts.clear();
        self.states.get_mut::<Problems>().picked = None;
        self.swap(fix.project.clone());
        // One that cannot be built says why, and changes nothing.
        if self.sim.opened.project == fix.project {
            let undo = tr("Undo takes it back.", "Desfazer volta atrás.");
            self.tell(&format!("{} {undo}", fix.cure.done(tr)));
            self.frame_places(&[Thing::Part(fix.part)]);
        }
    }

    /// Everything that is wrong, the worst first, with what to do.
    pub(crate) fn problems_list(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        let t = theme::of(ui);
        self.find_fixes();
        let findings = self.sim.findings().to_vec();
        let fixes = self.states.get::<Problems>().fixes.iter();
        let cures = findings.iter().zip(fixes).map(|(finding, fix)| match fix {
            Some(fix) => Some(fix.cure.name(tr)),
            None => burnt(finding).map(|_| hurts::replace_it()),
        });
        let cures: Vec<Option<&str>> = cures.collect();
        let project = &self.sim.opened.project;
        let words = findings.iter();
        let words: Vec<Words> = words
            .map(|finding| finding.words(project, tr, Part::called))
            .collect();
        let picked = self.picked_problem().cloned();
        let seeks = std::mem::take(&mut self.states.get_mut::<Problems>().seeks);
        let mut clicked = None;
        let mut fixed = None;
        let mut asks_why = false;
        ui.set_max_height(size.y);
        glass.panel(ui, 16, 14, |ui| {
            ui.set_width(size.x - 28.0);
            ui.horizontal(|ui| {
                ui.set_height(28.0);
                let name = egui::RichText::new(tr("Problems", "Problemas"));
                ui.label(name.font(theme::bold(14.0)).color(t.ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false).clicked() {
                        self.toggle_problems();
                    }
                });
            });
            // The bar is in the margin of the panel, and not over the rows.
            ui.spacing_mut().scroll.bar_outer_margin = -9.0;
            let list = egui::ScrollArea::vertical()
                .id_salt("problems")
                .max_height((size.y - 28.0 - 34.0).max(60.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if counted(&findings).0 == 0 {
                        nothing_wrong(ui, t, findings.is_empty());
                    }
                    let mut last = None;
                    for (n, (finding, words)) in findings.iter().zip(&words).enumerate() {
                        let severity = finding.severity;
                        if last != Some(severity) {
                            let all = findings.iter();
                            let count = all.filter(|f| f.severity == severity).count();
                            group_line(ui, t, severity, count, last.is_none());
                            last = Some(severity);
                        }
                        let is_picked = picked.as_ref().is_some_and(|it| it.is_same(finding));
                        let cure = cures.get(n).copied().flatten();
                        let (row, does) = problem_row(ui, t, severity, words, cure, is_picked);
                        if does {
                            fixed = Some(n);
                        }
                        if is_picked && seeks {
                            // All of it, now that it says why, and clear of
                            // where the list fades.
                            ui.scroll_to_rect(row.rect.expand(16.0), None);
                        }
                        if row.clicked() {
                            clicked = Some((finding.clone(), is_picked));
                        }
                    }
                    ui.add_space(6.0);
                    asks_why = why::way_here(ui);
                });
            glass.fade_ends(ui, &list);
        });
        if let Some(why) = feature::action("why").filter(|_| asks_why) {
            (why.act)(self, ui.ctx());
            return;
        }
        if let Some(part) = fixed.and_then(|n| burnt(findings.get(n)?)) {
            self.replace_part(part);
            return;
        }
        let fix = fixed.and_then(|n| {
            self.states
                .get::<Problems>()
                .fixes
                .get(n)
                .cloned()
                .flatten()
        });
        if let Some(fix) = fix {
            self.apply_fix(&fix);
            return;
        }
        match clicked {
            // A second click goes back to all of the bench.
            Some((_, true)) => {
                self.asked = None;
                self.group.parts.clear();
                self.states.get_mut::<Problems>().picked = None;
                self.see_all();
            }
            Some((finding, false)) => self.go_to_problem(finding),
            None => {}
        }
    }

    /// A mark over each place something is wrong at, clear of what is
    /// `taken`. What is only worth knowing is marked while the list is open.
    pub(crate) fn problem_marks(&mut self, ui: &Ui, mut taken: Vec<Rect>) {
        let t = theme::of(ui);
        let rect = ui.max_rect();
        let with_notes = self.shows_problems();
        if let Some(picked) = self.picked_problem() {
            let around = Stroke::new(2.0, ink_of(t, Some(picked.severity)));
            for wire in &picked.wires {
                self.outline(ui, Thing::Wire(*wire), around);
            }
            if picked.parts.is_empty() {
                for thing in picked.at.iter().filter_map(|at| self.thing_at(*at)) {
                    self.outline(ui, thing, around);
                }
            }
        }
        let mut marked: Vec<Thing> = Vec::new();
        let mut clicked = None;
        let radius = if rect.width() < NARROW { 7.5 } else { 9.0 };
        for finding in self.sim.findings() {
            if finding.severity == Severity::Note && !with_notes {
                continue;
            }
            for thing in self.places_of(finding) {
                // The worst of what is wrong with it, which comes first.
                if marked.contains(&thing) {
                    continue;
                }
                marked.push(thing);
                let Some((at, place)) = self.sign_place(ui, thing, radius, &mut taken) else {
                    continue;
                };
                let ink = ink_of(t, Some(finding.severity));
                draw_mark(ui, t, at, place, ink, |painter, middle, paper| {
                    let sign = if finding.severity == Severity::Note {
                        "i"
                    } else {
                        "!"
                    };
                    let center = egui::Align2::CENTER_CENTER;
                    painter.text(middle, center, sign, theme::bold(radius * 1.45), paper);
                });
                if self.carry.is_some() {
                    continue;
                }
                let id = ui.scope_id().with(("the mark of a problem", marked.len()));
                let mark = ui.interact(place.expand(2.0), id, Sense::click());
                let name = format!(
                    "{} {}",
                    tr("What is wrong with", "O que há de errado com"),
                    explain::name(thing, &self.sim)
                );
                mark.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
                if mark.clicked() {
                    clicked = Some(finding.clone());
                }
                if mark.hovered() {
                    let project = &self.sim.opened.project;
                    let words = finding.words(project, tr, Part::called);
                    mark.on_hover_text(words.what);
                }
            }
        }
        if let Some(finding) = clicked {
            self.go_to_problem(finding);
        }
    }

    /// Where a round sign goes over something of the bench, clear of what is
    /// `taken`, and the point its stem ends at. That room is taken from then
    /// on.
    pub(crate) fn sign_place(
        &self,
        ui: &Ui,
        thing: Thing,
        radius: f32,
        taken: &mut Vec<Rect>,
    ) -> Option<(Pos2, Rect)> {
        let rect = ui.max_rect();
        let top = self.sim.scene.top(thing)?;
        let (at, _) = self.projection(rect)(top + glam::Vec3::Y * 1.0)?;
        if !rect.contains(at) {
            return None;
        }
        let mut place =
            Rect::from_center_size(at - vec2(0.0, radius + 9.0), Vec2::splat(2.0 * radius));
        for _ in 0..6 {
            let covers = taken.iter().find(|it| it.expand(1.0).intersects(place));
            let Some(other) = covers else { break };
            place = place.translate(vec2(0.0, other.top() - 2.0 - place.bottom()));
        }
        let stem = Rect::from_two_pos(place.center(), at);
        if self.panels.iter().any(|panel| panel.intersects(stem)) {
            // Whole, or not at all: the list still tells of it.
            return None;
        }
        taken.push(place);
        Some((at, place))
    }
}

/// A round sign on a stem that ends at what it is about, with what `sign`
/// draws in it, around its middle and in the ink it is given.
pub(crate) fn draw_mark(
    ui: &Ui,
    t: Tokens,
    at: Pos2,
    place: Rect,
    ink: egui::Color32,
    sign: impl FnOnce(&egui::Painter, Pos2, egui::Color32),
) {
    let paper = if t.dark {
        egui::Color32::BLACK
    } else {
        egui::Color32::WHITE
    };
    let painter = ui.painter();
    let radius = place.width() / 2.0;
    let middle = place.center();
    let stem = [middle + vec2(0.0, radius), at];
    painter.line_segment(stem, Stroke::new(3.5, t.surface));
    painter.line_segment(stem, Stroke::new(1.8, ink));
    painter.circle_filled(middle, radius + 1.5, t.surface);
    painter.circle_filled(middle, radius, ink);
    sign(painter, middle, paper);
}

/// What is told of a circuit in which nothing that matters is wrong. What is
/// worth knowing may be of something loose, and comes below.
fn nothing_wrong(ui: &mut Ui, t: Tokens, is_all: bool) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    checked(ui.painter(), rect.center(), 14.0, t.ok);
    let title = tr("This circuit looks right", "Este circuito parece certo");
    let text = if is_all {
        tr(
            "Nothing found that would burn, and nothing left loose. It is looked at again with \
             each change, and while it runs.",
            "Nada que queimaria, nem nada solto. O circuito é conferido de novo a cada mudança, e \
             enquanto roda.",
        )
    } else {
        tr(
            "Nothing found that would burn. There is something below to have a look at. It is \
             looked at again with each change, and while it runs.",
            "Nada que queimaria. Tem algo aí embaixo pra você dar uma olhada. O circuito é \
             conferido de novo a cada mudança, e enquanto roda.",
        )
    };
    ui.vertical_centered(|ui| {
        let title = egui::RichText::new(title).font(theme::bold(13.0));
        ui.add(egui::Label::new(title.color(t.ink)).wrap());
        let text = egui::RichText::new(text).font(theme::regular(12.0));
        ui.add(egui::Label::new(text.color(t.ink_dim)).wrap());
    });
    ui.add_space(6.0);
}

/// The line over the problems that matter as much, with how many they are.
fn group_line(ui: &mut Ui, t: Tokens, severity: Severity, count: usize, is_first: bool) {
    if !is_first {
        ui.add_space(6.0);
    }
    ui.horizontal(|ui| {
        ui.label(theme::section(t, heading_of(severity)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(8.0);
            ui.label(theme::figure(count.to_string(), 11.0, t.ink_faint));
        });
    });
}

/// One problem: what it is and what to do, and why it matters once it is
/// picked, with a button that does it where that is certain. Answers whether
/// that was clicked too.
fn problem_row(
    ui: &mut Ui,
    t: Tokens,
    severity: Severity,
    words: &Words,
    cure: Option<&str>,
    is_picked: bool,
) -> (egui::Response, bool) {
    let wide = ui.available_width();
    let inner = (wide - 24.0 - 10.0).max(40.0);
    let layout = |text: &str, font, ink| ui.painter().layout(text.to_owned(), font, ink, inner);
    let mut texts = vec![(layout(&words.what, theme::medium(12.5), t.ink), t.ink)];
    if is_picked {
        texts.push((
            layout(&words.why, theme::regular(12.0), t.ink_dim),
            t.ink_dim,
        ));
    }
    let ink = if is_picked { t.ink } else { t.ink_dim };
    texts.push((layout(&words.cure, theme::regular(12.0), ink), ink));
    let between = 4.0;
    let tall: f32 = texts.iter().map(|(text, _)| text.size().y + between).sum();
    let below = if cure.is_some() { 36.0 } else { 0.0 };
    let size = vec2(wide, tall - between + 16.0 + below);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = match (is_picked, response.hovered()) {
        (true, _) => t.accent_soft,
        (false, true) => t.rule_strong,
        (false, false) => t.raised,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 9.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(1.5, t.accent);
        painter.rect_stroke(rect, 9.0, ring, StrokeKind::Inside);
    }
    let dot = rect.min + vec2(12.0, 8.0 + 7.5);
    painter.circle_filled(dot, 4.0, ink_of(t, Some(severity)));
    let mut at = rect.min + vec2(24.0, 8.0);
    for (text, ink) in texts {
        let down = text.size().y + between;
        painter.galley(at, text, ink);
        at.y += down;
    }
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_picked, &words.what));
    let Some(cure) = cure else {
        return (response, false);
    };
    let place = Rect::from_min_size(at + vec2(0.0, 4.0), vec2(inner, 28.0));
    // On the row, which has its room already: the list goes on below it.
    let mut on_it = ui.new_child(egui::UiBuilder::new().max_rect(place));
    let button = theme::button_with(&mut on_it, cure, t.accent, |painter, middle, ink| {
        checked(painter, middle, 6.5, ink);
    });
    (response, button.clicked())
}

#[cfg(test)]
mod tests {
    use eframe::egui::Theme;
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_contracts::Span;
    use protobench_project::{Kind, LedColor};

    use super::*;
    use crate::{
        app::tests::{picture, place, window},
        cures::Cure,
    };

    type Window = Harness<'static, App>;

    const WIDE: Vec2 = vec2(1360.0, 860.0);
    const PHONE: Vec2 = vec2(390.0, 760.0);
    const RESISTOR: usize = 0;
    const LIGHT: usize = 1;

    /// Another hole of the same column of the breadboard, on its own half.
    fn beside(hole: Terminal) -> Terminal {
        let Terminal::Hole { row, column } = hole else {
            panic!("{hole} is no hole");
        };
        let row = if row % 5 < 4 { row + 1 } else { row - 1 };
        Terminal::Hole { row, column }
    }

    /// Puts a wire around the resistor of the first project, which leaves its
    /// LED with none, and an LED on the breadboard that no wire reaches.
    fn spoil(harness: &mut Window) {
        let mut opened = harness.state().sim.opened.clone();
        let project = &mut opened.project;
        let [from, to] = [0, 1].map(|leg| beside(project.parts[RESISTOR].legs[leg]));
        project.add_wire(from, to);
        let color = LedColor::Green;
        let legs = [28, 29].map(|column| Terminal::Hole { row: 7, column });
        project.add_part(
            Kind::ours("led").with_chosen("color", color.word()),
            legs.to_vec(),
        );
        harness.state_mut().sim.open(opened).unwrap();
        // The picture follows it.
        harness.state_mut().settle();
        harness.run_steps(6);
        // The currents that are told stay as they are.
        harness.state_mut().sim.running = false;
        harness.run_steps(2);
    }

    fn told(harness: &Window) -> Vec<(Finding, String)> {
        let sim = &harness.state().sim;
        let words = |finding: &Finding| finding.words(&sim.opened.project, tr, Part::called);
        let all = sim.findings().iter();
        all.map(|finding| (finding.clone(), words(finding).what))
            .collect()
    }

    fn shows(harness: &Window, label: &str) -> usize {
        harness.query_all_by_label(label).count()
    }

    fn press_button(harness: &mut Window) {
        let name = button_name(harness.state().sim.findings());
        harness.get_by_label(&name).click();
        harness.run_steps(4);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_part_that_burned_is_a_problem_until_another_is_put_there_from_the_list() {
        for (size, theme, name) in [
            (WIDE, Theme::Light, "1360-day"),
            (vec2(1000.0, 700.0), Theme::Dark, "1000-night"),
            (PHONE, Theme::Dark, "390-night"),
        ] {
            let mut harness = window(size, theme);
            harness.run_steps(4);
            let mut opened = harness.state().sim.opened.clone();
            opened.project.parts[RESISTOR].kind = Kind::ours("resistor").with("ohms", 22.0);
            harness.state_mut().sim.open(opened).unwrap();
            harness.state_mut().settle();
            let burn = feature::action("burn").unwrap();
            let ctx = harness.ctx.clone();
            (burn.act)(harness.state_mut(), &ctx);
            harness.run_steps(2);
            // What it took goes out of sight a second after it burned.
            harness.state_mut().sim.run_for(Span::from_ms(12_000));
            harness.state_mut().sim.running = false;
            harness.run_steps(4);
            let all = told(&harness);
            let [(finding, what)] = &all[..] else {
                panic!("{all:?}");
            };
            assert_eq!(burnt(finding), Some(LIGHT));
            assert!(what.contains("mA"), "{what}");
            picture(&mut harness, &format!("problems-burnt-closed-{name}.png"));

            press_button(&mut harness);
            assert_eq!(shows(&harness, what), 1);
            picture(&mut harness, &format!("problems-burnt-{name}.png"));
            // One is beside it on the bench, and the other is in its row.
            let row = harness.get_by_label(what).rect();
            let replace = harness.query_all_by_label(hurts::replace_it());
            let inside: Vec<_> = replace.filter(|it| row.contains_rect(it.rect())).collect();
            assert_eq!(inside.len(), 1);
            inside[0].click();
            harness.run_steps(4);
            // With the bench still: nothing ran since.
            assert!(!harness.state().sim.running);
            assert_eq!(told(&harness), []);
            assert_eq!(shows(&harness, what), 0);
            // It is kept, and the next window starts with it off.
            (burn.act)(harness.state_mut(), &ctx);
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_wires_of_parts_that_are_gone_are_told_and_marked_at_both_ends() {
        for (size, theme, name) in [
            (WIDE, Theme::Light, "1360-day"),
            (vec2(1000.0, 700.0), Theme::Dark, "1000-night"),
            (PHONE, Theme::Dark, "390-night"),
        ] {
            let mut harness = window(size, theme);
            harness.run_steps(4);
            let mut opened = harness.state().sim.opened.clone();
            for part in (0..opened.project.parts.len()).rev() {
                opened.project.remove_part(part);
            }
            harness.state_mut().sim.open(opened).unwrap();
            harness.state_mut().settle();
            harness.state_mut().sim.run_for(Span::from_ms(100));
            harness.run_steps(4);
            let all = told(&harness);
            let [(finding, what)] = &all[..] else {
                panic!("{all:?}");
            };
            assert_eq!(finding.trouble, Trouble::WireToNothing);
            // Two pins, and where the wire of each ends.
            assert_eq!(finding.at.len(), 4, "{finding:?}");
            press_button(&mut harness);
            // The list does not say that nothing is loose over what is.
            let loose = tr("nothing left loose", "nem nada solto");
            assert_eq!(harness.query_all_by_label_contains(loose).count(), 0);
            harness.get_by_label(what).click();
            harness.run_steps(90);
            for at in &finding.at {
                let thing = harness.state().thing_at(*at).unwrap();
                let mark = format!(
                    "{} {}",
                    tr("What is wrong with", "O que há de errado com"),
                    explain::name(thing, &harness.state().sim)
                );
                assert_eq!(shows(&harness, &mark), 1, "{mark}");
            }
            picture(&mut harness, &format!("problems-wire-{name}.png"));
        }
    }

    #[test]
    fn the_list_of_problems_is_found_by_its_words() {
        use crate::palette::tests::finds;
        finds(&[("problems", "problems"), ("problemas", "problems")]);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn all_that_is_wrong_is_counted_and_listed_at_any_size() {
        for (size, name) in [
            (WIDE, "1360"),
            (vec2(1000.0, 700.0), "1000"),
            (PHONE, "390"),
        ] {
            for (theme, hour) in [(Theme::Light, "day"), (Theme::Dark, "night")] {
                let mut harness = window(size, theme);
                harness.run_steps(4);
                spoil(&mut harness);
                let all = told(&harness);
                let has =
                    |is_it: &dyn Fn(Trouble) -> bool| all.iter().any(|(f, _)| is_it(f.trouble));
                assert!(
                    has(&|it| matches!(it, Trouble::NoResistor { .. })),
                    "{all:?}"
                );
                assert!(has(&|it| it == Trouble::Unjoined), "{all:?}");
                let whole = Rect::from_min_size(Pos2::ZERO, size);
                let button = button_name(harness.state().sim.findings());
                let button = harness.get_by_label(&button).rect();
                assert!(whole.contains_rect(button), "{button:?} in {size:?}");
                picture(&mut harness, &format!("problems-closed-{name}-{hour}.png"));

                press_button(&mut harness);
                assert!(harness.state().shows_problems());
                for (_, what) in &all {
                    assert_eq!(shows(&harness, what), 1, "{what}");
                    let row = harness.get_by_label(what).rect();
                    assert!(row.left() >= 0.0 && row.right() <= size.x, "{row:?}");
                }
                picture(&mut harness, &format!("problems-{name}-{hour}.png"));
                press_button(&mut harness);
                assert!(!harness.state().shows_problems());
            }
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_click_on_a_problem_goes_to_its_part_and_says_why() {
        for (size, theme, name) in [
            (WIDE, Theme::Dark, "1360-night"),
            (WIDE, Theme::Light, "1360-day"),
            (PHONE, Theme::Light, "390-day"),
            (PHONE, Theme::Dark, "390-night"),
        ] {
            let mut harness = window(size, theme);
            harness.run_steps(4);
            spoil(&mut harness);
            press_button(&mut harness);
            let all = told(&harness);
            let bare = all
                .iter()
                .find(|(finding, _)| matches!(finding.trouble, Trouble::NoResistor { .. }));
            let (_, what) = bare.unwrap().clone();
            harness.get_by_label(&what).click();
            harness.run_steps(90);
            let app = harness.state();
            assert_eq!(app.asked, Some(Thing::Part(LIGHT)));
            // The list stays, and the part is in sight beside it.
            assert!(app.shows_problems() && app.picked_problem().is_some());
            assert!(app.flight.is_none(), "it never got there");
            let at = place(&harness, Thing::Part(LIGHT), size);
            let free = app.free_of_problems(app.whole_rect);
            assert!(free.contains(at), "{at:?} in {free:?}");
            assert!(!app.is_covered(at), "{at:?}");
            picture(&mut harness, &format!("problems-picked-{name}.png"));

            // Another click goes back to all of the bench.
            harness.get_by_label(&what).click();
            harness.run_steps(90);
            assert_eq!(harness.state().asked, None);
            assert!(harness.state().is_seeing_all());
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_mark_over_a_part_opens_the_list_at_what_is_wrong_with_it() {
        let mut harness = window(WIDE, Theme::Dark);
        harness.run_steps(4);
        spoil(&mut harness);
        let mark = |harness: &Window, part| {
            let name = explain::name(Thing::Part(part), &harness.state().sim);
            format!(
                "{} {name}",
                tr("What is wrong with", "O que há de errado com")
            )
        };
        // What is only worth knowing is not marked until it is asked for.
        let light = mark(&harness, LIGHT);
        let last = harness.state().sim.opened.project.parts.len() - 1;
        let loose = mark(&harness, last);
        assert_eq!((shows(&harness, &light), shows(&harness, &loose)), (1, 0));
        for count in [1, 0] {
            harness.state_mut().toggle_problems();
            harness.run_steps(6);
            assert_eq!(shows(&harness, &loose), count);
        }
        // It does not cover the part.
        let part = place(&harness, Thing::Part(LIGHT), WIDE);
        assert!(!harness.get_by_label(&light).rect().contains(part));
        harness.get_by_label(&light).click();
        harness.run_steps(6);
        let app = harness.state();
        assert!(app.shows_problems());
        let picked = app.picked_problem().map(|finding| finding.trouble);
        assert!(
            matches!(picked, Some(Trouble::NoResistor { .. })),
            "{picked:?}"
        );
        // No mark is half under a panel, wherever the view went.
        harness.run_steps(90);
        let app = harness.state();
        for part in [LIGHT, last] {
            for mark in harness.query_all_by_label(&mark(&harness, part)) {
                assert!(!app.is_covered(mark.rect().center()), "{part}");
            }
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_circuit_with_nothing_wrong_is_said_to_look_right() {
        for (size, theme, name) in [
            (WIDE, Theme::Light, "1360-day"),
            (WIDE, Theme::Dark, "1360-night"),
            (PHONE, Theme::Dark, "390-night"),
        ] {
            let mut harness = window(size, theme);
            harness.run_steps(6);
            assert_eq!(counted(harness.state().sim.findings()).0, 0);
            press_button(&mut harness);
            let right = tr("This circuit looks right", "Este circuito parece certo");
            assert_eq!(shows(&harness, right), 1);
            picture(&mut harness, &format!("problems-none-{name}.png"));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_list_follows_what_is_built_and_does_not_start_the_run_over() {
        let mut harness = window(WIDE, Theme::Light);
        harness.run_steps(6);
        let seconds = harness.state().sim.seconds();
        harness.key_press(egui::Key::P);
        harness.run_steps(3);
        assert!(harness.state().shows_problems());
        assert!(harness.state().sim.seconds() > seconds);
        let right = tr("This circuit looks right", "Este circuito parece certo");
        assert_eq!(shows(&harness, right), 1);
        spoil(&mut harness);
        assert_eq!(shows(&harness, right), 0);
        assert!(counted(harness.state().sim.findings()).0 > 0);

        // Another thing that is asked about comes over it, until it is closed.
        harness.state_mut().select(vec![RESISTOR]);
        harness.run_steps(3);
        assert!(!harness.state().shows_problems());
        harness.get_by_label(tr("Close", "Fechar")).click();
        harness.run_steps(3);
        assert!(harness.state().shows_problems());
        harness.key_press(egui::Key::P);
        harness.run_steps(3);
        assert!(!harness.state().shows_problems());
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn one_click_puts_a_resistor_in_and_undo_takes_it_away() {
        for (size, theme, name) in [
            (WIDE, Theme::Light, "1360-day"),
            (WIDE, Theme::Dark, "1360-night"),
            (PHONE, Theme::Dark, "390-night"),
        ] {
            let mut harness = window(size, theme);
            harness.run_steps(4);
            spoil(&mut harness);
            let before = harness.state().sim.opened.project.clone();
            press_button(&mut harness);
            picture(&mut harness, &format!("problems-fix-{name}.png"));
            harness.get_by_label(Cure::Resist.name(tr)).click();
            harness.run_steps(90);
            let sim = &harness.state().sim;
            assert_eq!(sim.opened.project.parts.len(), before.parts.len() + 1);
            assert_eq!(sim.danger(), None);
            assert_eq!(shows(&harness, Cure::Resist.name(tr)), 0);
            // The list is still there for the next one, and the new part is in
            // sight.
            assert!(harness.state().shows_problems());
            let at = place(&harness, Thing::Part(before.parts.len()), size);
            assert!(!harness.state().is_covered(at), "{at:?}");
            picture(&mut harness, &format!("problems-fixed-{name}.png"));

            harness.get_by_label(tr("Undo", "Desfazer")).click();
            harness.run_steps(6);
            assert_eq!(harness.state().sim.opened.project, before);
            assert_eq!(shows(&harness, Cure::Resist.name(tr)), 1);
        }
    }
}
