//! Looking at a version of the project, and going back to one.
//!
//! What is looked at has a bench of its own, which stands in the place of the
//! person's while it is drawn and at no other time. So nothing that keeps the
//! project, sends it to GitHub, writes its file or gives it to an assistant
//! ever sees the old one, and there is nothing to put back afterwards.
//!
//! Going back is one change of the bench as any other: undo takes it back,
//! and it is saved as a new version, after the one of what was there.

use std::time::Duration;

use eframe::egui::{
    self, Align2, Id, Key, Modifiers, Pos2, RichText, Sense, Shape, Stroke, Ui, Vec2, vec2,
};
use protobench_project::{Project, Side};
use protobench_publish::{Fetched, Problem, Repository};
use protobench_view::Camera;

use crate::{
    Opened,
    app::{App, BAR, EDGE, NARROW},
    feature::Feature,
    files::written_sheet,
    github::Standing,
    history::{Event, Of, Place, Reader, Row, Which, side},
    marks::{Marks, Sign, room_for_code},
    net::Net,
    saves, sharing,
    sim::Sim,
    text::tr,
    theme::{self, Glass, icon},
    versions::Sheet,
    when,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("past")
    .places(&[
        ("the version looked at", "the version looked at"),
        ("the clock of the version", "the bar of the run"),
    ])
    .shows(&[("an older version", |app| app.history.looked_at().is_some())])
    .stands_in(App::look_back);

/// How long the bench is waited for to be saved before it goes back to a
/// version, in seconds. After that it is kept on this computer.
const PATIENCE: f64 = 20.0;

/// The versions of the project, and what is being done with them.
pub(crate) struct Past {
    pub(crate) reader: Reader,
    pub(crate) sheet: Sheet,
    /// The version to look at, once it was read.
    pub(crate) opening: Option<Which>,
    looking: Option<Looking>,
    /// Whether the renderer has the bench of the version that is looked at,
    /// and not the person's.
    is_drawn: bool,
    /// Whether that version stands in the place of the bench right now.
    is_in_place: bool,
    /// How many versions this computer had kept when they were last read.
    counted: usize,
    since: Since,
}

/// How what is different now is shown on a version.
#[derive(Debug, Default)]
struct Since {
    /// Whether it is not marked on the bench.
    is_plain: bool,
    /// Whether what became of the program shows beside it.
    shows_code: bool,
    /// From where the bench was seen before it made room for that.
    before: Option<Camera>,
}

/// A version that is being looked at.
struct Looking {
    row: Row,
    work: Fetched,
    sim: Sim,
    /// What is different on the bench now.
    marks: Option<Marks>,
    /// Since when the bench is being saved, to go back to this one after.
    restoring: Option<f64>,
}

/// What was asked of the version that is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    Restore,
    Leave,
    Versions,
    /// To have the marks, or not.
    Marks,
    /// To have the program beside it, or not.
    Code,
}

impl Past {
    pub(crate) fn new(lines: Vec<Box<dyn Net>>) -> Self {
        Self {
            reader: Reader::new(lines),
            sheet: Sheet::default(),
            opening: None,
            looking: None,
            is_drawn: false,
            is_in_place: false,
            counted: 0,
            since: Since::default(),
        }
    }

    /// Whether a version, or another bench that is only shown, stands in the
    /// place of the person's: nothing of it is theirs to keep.
    pub(crate) fn is_in_place(&self) -> bool {
        self.is_in_place
    }

    /// Another bench stands in the place of the person's while it is drawn,
    /// or theirs is back.
    pub(crate) fn stand_in(&mut self, is_in_place: bool) {
        self.is_in_place = is_in_place;
    }

    /// The renderer was given the bench that is in place.
    pub(crate) fn was_drawn(&mut self) {
        self.is_drawn = self.is_in_place;
    }

    /// What is different now from the version that is looked at.
    #[cfg(test)]
    pub(crate) fn marks(&self) -> Option<&Marks> {
        self.looking.as_ref()?.marks.as_ref()
    }

    /// As if these were the programs of then and of now.
    #[cfg(test)]
    pub(crate) fn as_if_from(&mut self, was: &str, now: &str) {
        if let Some(looking) = &mut self.looking {
            let marks = looking.marks.take();
            looking.marks = marks.map(|marks| marks.with_code(Some(was), Some(now)));
        }
    }

    /// The version that is looked at.
    pub(crate) fn looked_at(&self) -> Option<&Which> {
        self.looking.as_ref().map(|looking| &looking.row.which)
    }
}

/// A clock with an arrow that goes back around it, for what was before.
pub(crate) fn clock(painter: &egui::Painter, middle: Pos2, ink: egui::Color32) {
    let stroke = Stroke::new(1.5, ink);
    let round = |angle: f32| middle + 6.5 * vec2(angle.cos(), angle.sin());
    // Nearly all the way around, from where the arrow is.
    let from = -2.75_f32;
    let arc: Vec<Pos2> = (0..=24_u8)
        .map(|n| round(from + f32::from(n) * 0.225))
        .collect();
    painter.add(Shape::line(arc, stroke));
    let tip = round(from);
    let arrow = vec![tip + vec2(-1.2, -4.2), tip, tip + vec2(4.2, -0.4)];
    painter.add(Shape::line(arrow, stroke));
    let hands = vec![middle + vec2(0.0, -3.4), middle, middle + vec2(2.6, 1.6)];
    painter.add(Shape::line(hands, stroke));
}

impl App {
    /// Which project the versions are of.
    fn versions_of(&self) -> Of {
        let at = self.sim.opened.project.repository.as_deref();
        let at = at.and_then(|at| Repository::parse(at).ok());
        let key = match &at {
            Some(at) => Some(saves::there(&at.to_string())),
            None => self.whose_versions().map(|whose| whose.key()),
        };
        Of { at, key }
    }

    /// The versions of the project on the bench are read from now on, and
    /// asked for again.
    pub(crate) fn read_versions(&mut self) {
        let of = self.versions_of();
        self.history.counted = self.saves.count;
        let reader = &mut self.history.reader;
        reader.turn(of, self.saves.saves());
        reader.refresh(self.saves.saves());
    }

    /// Whether the person may name the versions of the project: they are on
    /// this computer, or in a repository of theirs.
    pub(crate) fn owns_versions(&self) -> bool {
        let account = self.github.account.as_ref();
        match self.versions_of().at {
            Some(at) => account.is_some_and(|account| at.is_of(&account.login)),
            None => true,
        }
    }

    /// Takes what came of the versions since the last frame, and goes on with
    /// what waited for it.
    pub(crate) fn versions_frame(&mut self, ctx: &egui::Context) {
        let is_open = self.history.sheet.open;
        if is_open {
            let of = self.versions_of();
            self.history.reader.turn(of, self.saves.saves());
            if self.history.counted != self.saves.count {
                self.history.counted = self.saves.count;
                self.history.reader.reread(self.saves.saves());
            }
        }
        let is_idle = self.history.looking.is_none() && !self.history.reader.is_naming();
        if !is_open && is_idle {
            // What is on its way is taken when it is looked for again.
            return;
        }
        let account = self.github.account.as_ref();
        let events = self.history.reader.gather(account, self.saves.saves());
        for event in events {
            match event {
                Event::Read(which, problem) if self.history.opening.as_ref() == Some(&which) => {
                    self.history.opening = None;
                    match problem {
                        Some(problem) => self.tell(&sharing::say(&problem)),
                        None => self.look_at(&which),
                    }
                }
                Event::Named(Some(problem)) => self.tell(&sharing::say(&problem)),
                Event::Read(..) | Event::Named(None) => {}
            }
        }
        if self.history.reader.is_waiting() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        self.go_on_restoring(ctx);
    }

    /// Shows a version in place of the bench, once it is read. Whatever the
    /// bench has that is in no version yet is saved first.
    pub(crate) fn look_at(&mut self, which: &Which) {
        let rows = self.history.reader.rows();
        let Some(row) = rows.into_iter().find(|row| row.which == *which) else {
            return;
        };
        let work = match self.history.reader.work(which) {
            Some(Ok(work)) => work.clone(),
            Some(Err(problem @ Problem::NotAProject(_))) => {
                let said = sharing::say(problem);
                self.tell(&said);
                return;
            }
            _ => {
                self.history.reader.insist(which);
                self.history.opening = Some(which.clone());
                return;
            }
        };
        let opened = Opened {
            project: work.project.clone(),
            program: work.program.clone(),
        };
        let sim = match Sim::new(opened) {
            Ok(sim) => sim,
            Err(error) => {
                self.tell(&error);
                return;
            }
        };
        self.save_what_is_here();
        // Nothing is in hand or selected on a bench that is only looked at.
        (self.carry, self.grabbed, self.held) = (None, None, None);
        (self.asked, self.pointed) = (None, None);
        self.group.parts.clear();
        self.group.frame = None;
        self.renderer.set_ghost(&self.gpu.device, None);
        self.said = None;
        self.history.opening = None;
        self.history.sheet.open = false;
        self.history.is_drawn = false;
        self.history.looking = Some(Looking {
            row,
            work,
            sim,
            marks: None,
            restoring: None,
        });
    }

    /// Saves now what the bench has that no version has.
    fn save_what_is_here(&mut self) {
        self.saves.put_away(when::clock());
        if self.has_owed_work() {
            self.github.send_now();
        }
    }

    /// Whether the bench has something that is to go to GitHub, and has not
    /// gone.
    fn has_owed_work(&self) -> bool {
        let standing = self.github.standing(&self.sim.opened.project);
        matches!(
            standing,
            Standing::Owed | Standing::Sending | Standing::Failed(_)
        )
    }

    /// Goes back to the bench as it is now.
    pub(crate) fn leave_version(&mut self) {
        self.history.opening = None;
        self.flight = self.history.since.before.take().or(self.flight);
        if self.history.looking.take().is_some() {
            self.held = None;
            self.draw_what_is_here();
        }
    }

    /// The renderer has the bench of the person again, if it had another.
    pub(crate) fn draw_what_is_here(&mut self) {
        if self.history.is_drawn && !self.history.is_in_place {
            self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
            self.history.is_drawn = false;
        }
    }

    /// The version that is looked at goes on the bench, once what is there
    /// is saved.
    fn restore_version(&mut self) {
        self.save_what_is_here();
        let now = self.now;
        if let Some(looking) = &mut self.history.looking {
            looking.restoring.get_or_insert(now);
        }
    }

    fn go_on_restoring(&mut self, ctx: &egui::Context) {
        let looking = self.history.looking.as_ref();
        let Some(since) = looking.and_then(|looking| looking.restoring) else {
            return;
        };
        if self.github.is_sending() && self.now - since < PATIENCE {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        let Opened { project, program } = &self.sim.opened;
        if self.has_owed_work()
            && let Some(at) = project.repository.as_deref()
        {
            // GitHub did not take it. It is a version all the same, here.
            let source = self.github.source_of(project, program);
            let work = Fetched {
                project: project.clone(),
                program: program.clone(),
                source: source.map(|(_, text)| text),
            };
            self.saves.keep_for(at, &work, when::clock());
        }
        if let Some(looking) = self.history.looking.take() {
            self.go_back_to(&looking.row, looking.work);
        }
    }

    /// Puts a version on the bench, as a change that can be taken back.
    fn go_back_to(&mut self, row: &Row, work: Fetched) {
        self.draw_what_is_here();
        let now = &self.sim.opened.project;
        // It is as it was, and is still the project it is.
        let project = Project {
            name: now.name.clone(),
            license: now.license,
            author: now.author.clone(),
            repository: now.repository.clone(),
            apart: now.apart,
            format: work.project.format_now(),
            ..work.project
        };
        let source = project.source.clone().zip(work.source);
        let opened = Opened {
            project,
            program: work.program,
        };
        match &opened.project.repository {
            Some(at) => self.github.remember(at, &opened.program, source),
            None => self.github.came_with(&opened.program, source),
        }
        // The same program may have been made from another text.
        self.code.ask_again();
        self.exchange(opened.clone());
        if self.sim.opened != opened {
            // It said why.
            return;
        }
        self.saves.went_back(&row.which.id);
        let is_there = row.which.place == Place::GitHub;
        let version = is_there.then_some(row.which.id.as_str());
        let project = &self.sim.opened.project;
        if self.owns_versions() && project.repository.is_some() {
            self.github.go_back(project, version, self.now);
        }
        self.history.since.before = None;
        self.see_all();
        let back = tr("Back to the version", "De volta à versão");
        let undo = tr(
            "Undo brings back what was there.",
            "Desfazer traz de volta o que estava aqui.",
        );
        self.tell_for(&format!("{back} {}. {undo}", told(row)), 8.0);
    }

    /// Shows the version that is looked at, if one is, in place of the bench
    /// and of all that builds on it. Whether one is.
    pub(crate) fn look_back(&mut self, ui: &mut Ui) -> bool {
        let Some(mut looking) = self.history.looking.take() else {
            return false;
        };
        let ctx = ui.ctx().clone();
        self.compare(&mut looking);
        let mut choice = None;
        // The sheet, and a report that is being asked about, have the keys.
        let is_covered = self.history.sheet.open || self.offers.is_asking();
        if !is_covered && !ctx.egui_wants_keyboard_input() {
            choice = self.keys_of_the_past(ui, &mut looking.sim);
        }
        std::mem::swap(&mut self.sim, &mut looking.sim);
        self.history.is_in_place = true;
        if !self.history.is_drawn {
            self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
            self.history.is_drawn = true;
        }
        self.sim.hold(self.held);
        self.sim.frame(f64::from(ui.input(|i| i.stable_dt)));
        self.play();
        let marks = looking.marks.as_ref();
        self.make_room_for_code(ui.max_rect(), marks.is_some_and(Marks::has_code));
        let (glass, taken) = self.look(ui);
        if let Some(marks) = marks.filter(|_| !self.history.since.is_plain) {
            self.draw_marks(ui, marks, &taken);
        }
        let runs = self.sim.running && self.sim.error.is_none();
        let clicked = self.around_the_past(ui, glass, &looking);
        std::mem::swap(&mut self.sim, &mut looking.sim);
        self.history.is_in_place = false;
        self.history.looking = Some(looking);
        self.panels.clear();
        self.versions(&ctx, glass);
        match clicked.or(choice) {
            Some(Choice::Restore) => self.restore_version(),
            Some(Choice::Leave) => self.leave_version(),
            Some(Choice::Versions) => self.browse_versions(),
            Some(Choice::Marks) => self.history.since.is_plain ^= true,
            Some(Choice::Code) => self.history.since.shows_code ^= true,
            None => {}
        }
        if runs {
            ctx.request_repaint();
        }
        true
    }

    /// The bench moves aside for what became of the program to stand beside
    /// it, and goes back after.
    fn make_room_for_code(&mut self, whole: egui::Rect, has_code: bool) {
        let (room, is_beside) = room_for_code(whole, 0.0);
        let is_there = is_beside && has_code && self.history.since.shows_code;
        if is_there == self.history.since.before.is_some() {
            return;
        }
        if let Some(before) = self.history.since.before.take() {
            self.flight = Some(before);
            return;
        }
        let taken = room.width() + 2.0 * EDGE;
        let aspect = (whole.width() - taken) / whole.height().max(1.0);
        let mut camera = self
            .sim
            .scene
            .view(aspect)
            .holding(&self.sim.scene.extent(), aspect);
        camera.pan(glam::Vec2::new(-taken / 2.0, 0.0), whole.height());
        let here = self.camera.unwrap_or_else(|| self.view_of_all(whole));
        self.history.since.before = Some(self.flight.unwrap_or(here));
        self.flight = Some(camera);
    }

    /// Works out what is different on the bench now, when that is not known
    /// of it as it is.
    fn compare(&self, looking: &mut Looking) {
        let opened = &self.sim.opened;
        let marks = looking.marks.as_ref();
        if marks.is_some_and(|marks| marks.is_of(opened)) {
            return;
        }
        let source = self.github.source_of(&opened.project, &opened.program);
        let source = source.map(|(_, text)| text);
        let now = Side {
            project: &opened.project,
            program: &opened.program,
            source: source.as_deref(),
        };
        let then = side(&looking.work);
        let marks = Marks::new((&looking.sim, then), (&self.sim, now));
        looking.marks = Some(marks.with_code(then.source, now.source));
    }

    /// The keys that do something with a bench that is only looked at.
    fn keys_of_the_past(&mut self, ui: &Ui, sim: &mut Sim) -> Option<Choice> {
        let hit = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if hit(Key::Space) {
            sim.run_or_pause();
        }
        if hit(Key::L) {
            self.show(|shown| shown.labels ^= true);
        }
        if hit(Key::E) {
            self.show(|shown| shown.current ^= true);
        }
        if hit(Key::H) {
            return Some(Choice::Versions);
        }
        hit(Key::Escape).then_some(Choice::Leave)
    }

    /// What stands around the version: which one it is, and what can be done
    /// with it. The bench that is in place is the old one.
    fn around_the_past(&mut self, ui: &Ui, glass: Glass, looking: &Looking) -> Option<Choice> {
        let (row, is_saving) = (&looking.row, looking.restoring.is_some());
        let marks = looking.marks.as_ref();
        let whole = ui.max_rect();
        let ctx = ui.ctx().clone();
        let narrow = whole.width() < NARROW;
        // With no room beside the words, the buttons go under them.
        let is_stacked = whole.width() < 900.0;
        let banner = egui::Area::new(Id::unique("the version looked at"))
            .anchor(Align2::CENTER_TOP, vec2(0.0, EDGE))
            .show(&ctx, |ui| {
                glass.panel(ui, 16, 14, |ui| {
                    if is_stacked {
                        ui.set_width((whole.width() - 2.0 * EDGE - 28.0).min(480.0));
                        Self::which_version(ui, row, is_saving);
                        ui.add_space(6.0);
                        let what = ui.horizontal_wrapped(|ui| Self::what_to_do(ui, is_saving));
                        ui.add_space(4.0);
                        let since = ui.horizontal_wrapped(|ui| self.since_then(ui, marks));
                        what.inner.or(since.inner)
                    } else {
                        let what = ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            ui.vertical(|ui| {
                                ui.set_max_width((whole.width() - 460.0).min(520.0));
                                Self::which_version(ui, row, is_saving);
                            });
                            ui.add_space(14.0);
                            Self::what_to_do(ui, is_saving)
                        });
                        ui.add_space(6.0);
                        let since = ui.horizontal(|ui| self.since_then(ui, marks));
                        what.inner.or(since.inner)
                    }
                })
            });
        let mut choice = banner.inner;
        let below = banner.response.rect.bottom() + 8.0 - whole.top();
        let is_seen = self.history.since.shows_code && !self.history.sheet.open;
        let code = marks.filter(|marks| is_seen && marks.has_code());
        let mut aside = 0.0;
        if let Some(marks) = code {
            let (room, is_beside) = room_for_code(whole, below);
            if is_beside {
                aside = -room.width() / 2.0;
            }
            if marks.show_code(ui, glass, room) {
                choice = Some(Choice::Code);
            }
        }
        egui::Area::new(Id::unique("the clock of the version"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -EDGE))
            .show(&ctx, |ui| self.run_alone(ui, glass));
        let place = if narrow {
            (Align2::CENTER_TOP, vec2(aside, below))
        } else {
            (Align2::CENTER_BOTTOM, vec2(aside, -EDGE - BAR - 8.0))
        };
        egui::Area::new(Id::unique("the status of the version"))
            .anchor(place.0, place.1)
            .interactable(false)
            .show(&ctx, |ui| {
                if !self.history.sheet.open {
                    self.status(ui, glass, whole.width() + 2.0 * (aside - EDGE));
                }
            });
        choice
    }

    /// What is different now: what the marks mean, and the way to do without
    /// them and to see what became of the program.
    fn since_then(&self, ui: &mut Ui, marks: Option<&Marks>) -> Option<Choice> {
        let t = theme::of(ui);
        let marks = marks?;
        ui.spacing_mut().item_spacing = vec2(12.0, 6.0);
        if marks.is_empty() {
            let same = tr(
                "It is as your bench is now.",
                "Está igual à sua bancada de agora.",
            );
            ui.label(RichText::new(same).color(t.ink_dim));
            return None;
        }
        let mut choice = None;
        let is_plain = self.history.since.is_plain;
        let is_marked = Sign::ALL.iter().any(|sign| marks.count(*sign) > 0);
        if !is_marked && !marks.has_code() {
            // Something with no place on the bench, such as the name.
            let words = RichText::new(marks.words().replace('\n', ", ")).color(t.ink_dim);
            ui.add(egui::Label::new(words).wrap());
            return None;
        }
        marks.legend(ui, is_plain);
        if is_marked {
            let name = if is_plain {
                tr("Show the marks", "Mostrar as marcas")
            } else {
                tr("Hide the marks", "Esconder as marcas")
            };
            let button = theme::button_with(ui, name, t.ink, |painter, middle, ink| {
                let stroke = Stroke::new(1.4, ink);
                let around = egui::Rect::from_center_size(middle, vec2(13.0, 10.0));
                painter.rect_stroke(around, 3.0, stroke, egui::StrokeKind::Middle);
                if !is_plain {
                    painter.line_segment([around.left_bottom(), around.right_top()], stroke);
                }
            });
            if button.clicked() {
                choice = Some(Choice::Marks);
            }
        }
        if marks.has_code() {
            let name = if self.history.since.shows_code {
                tr("Hide the program", "Esconder o programa")
            } else {
                tr("What changed in the program", "O que mudou no programa")
            };
            if theme::button_with(ui, name, t.ink, written_sheet).clicked() {
                choice = Some(Choice::Code);
            }
        }
        choice
    }

    fn which_version(ui: &mut Ui, row: &Row, is_saving: bool) {
        let t = theme::of(ui);
        ui.spacing_mut().item_spacing.y = 2.0;
        let looking = tr("You are looking at the version", "Você está vendo a versão");
        let title = format!("{looking} {}", told(row));
        let title = RichText::new(title).font(theme::bold(13.5)).color(t.ink);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (place, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
            clock(ui.painter(), place.center(), t.accent);
            ui.add(egui::Label::new(title).wrap());
        });
        let text = if is_saving {
            tr(
                "Saving what is on your bench first…",
                "Salvando antes o que está na sua bancada…",
            )
        } else {
            tr(
                "Nothing here changes your project.",
                "Nada aqui muda o seu projeto.",
            )
        };
        ui.add(egui::Label::new(RichText::new(text).color(t.ink_dim)).wrap());
    }

    fn what_to_do(ui: &mut Ui, is_saving: bool) -> Option<Choice> {
        let t = theme::of(ui);
        let mut choice = None;
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let restore = tr("Restore this version", "Restaurar esta versão");
        let button =
            ui.add_enabled_ui(!is_saving, |ui| theme::main_button(ui, icon::UNDO, restore));
        if button.inner.clicked() && !is_saving {
            choice = Some(Choice::Restore);
        }
        let back = tr("Back to now", "Voltar ao agora");
        if theme::button(ui, icon::CLOSE, back, t.ink).clicked() {
            choice = Some(Choice::Leave);
        }
        choice
    }
}

/// Which version it is, in words that go on from `the version`.
fn told(row: &Row) -> String {
    let now = when::here(when::clock());
    let when = row.when.map(|when| when::here(when).told(now));
    match (&row.name, when) {
        (Some(name), _) => format!("“{name}”"),
        (None, Some(when)) => format!("{}{when}", tr("of ", "")),
        (None, None) => tr("with no date", "sem data").to_owned(),
    }
}
