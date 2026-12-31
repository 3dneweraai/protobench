//! The panel of the scenarios: each of them, how it ended, and the bench it
//! goes through while it goes.
//!
//! That bench is another one, turned on with what is on the person's, and it
//! stands in the place of theirs while it is drawn, as an older version does:
//! a scenario turns knobs and flips switches, and none of that is theirs to
//! find changed after. What is shown there and what `protobench test` answers
//! is the same thing going: see `Play`.

use std::{sync::Arc, time::Duration};

use eframe::egui::{
    self, Align, Align2, Color32, Context, Id, Key, Layout, Modifiers, OpenUrl, Painter, Pos2,
    RichText, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2,
};
use protobench_project::Kind;
use protobench_scenario::{End, Flaw, Mark, Outcome, Play, Scenario, Table, read};
use protobench_view::Camera;
use web_time::Instant;

use super::{Texts, stem};
use crate::{
    Opened,
    app::{App, EDGE, NARROW},
    arrange::{line, quiet_button, room, sign},
    sim::Sim,
    text::tr,
    theme::{self, FINGER, Glass, Tokens, icon},
};

/// How long a look at the files is good for, in seconds.
const FRESH: f64 = 0.5;
/// How much of a frame trying them all may take.
const SLICE: Duration = Duration::from_millis(8);
/// Between the edge of the panel and what is in it.
const MARGIN: f32 = 14.0;
/// How far from the left the words of a row begin: after its mark.
const AFTER: f32 = 32.0;
/// Where it is told how one is written.
const HOW: &str = "https://github.com/3dneweraai/protobench/blob/main/docs/scenarios.md";

/// The panel, while it is open.
#[derive(Default)]
struct Shelf {
    open: Option<Tests>,
}

/// Which scenario: its file, and its place in it.
type Place = (usize, usize);

/// What is on the panel.
struct Tests {
    /// The bench they are of.
    of: Opened,
    texts: Texts,
    /// Why there is nothing, when that is not that nothing was written.
    trouble: Option<String>,
    files: Vec<Paper>,
    /// The one that is on the bench.
    on: Option<On>,
    trying: Option<Trying>,
    /// How fast they go on the bench.
    speed: f64,
    /// Until when the files need no other look, in seconds of the window.
    until: f64,
    /// From where the bench was seen before.
    from: Option<Camera>,
    /// What is to be known of one that was just recorded.
    news: Option<String>,
}

/// A file of scenarios.
struct Paper {
    name: String,
    flaws: Vec<Flaw>,
    scenes: Vec<Scene>,
}

struct Scene {
    scenario: Arc<Scenario>,
    /// What came of it, once it was tried.
    outcome: Option<Outcome>,
}

/// A scenario on the bench, and the bench.
struct On {
    at: Place,
    sim: Sim,
    is_drawn: bool,
}

/// One of all of them that are being tried with nothing to be seen.
struct Trying {
    at: Place,
    table: Table,
    play: Play,
}

/// What was asked of the panel.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Asked {
    Play(Place),
    /// To go on from where it stands, or to stand.
    Pause,
    Speed(f64),
    All,
    /// To make one, by using the bench.
    Record,
    /// To have the person's bench again.
    Back,
    How,
    Close,
}

impl Tests {
    fn new(of: &Opened, texts: Result<Texts, String>) -> Self {
        let (texts, trouble) = match texts {
            Ok(texts) => (texts, None),
            Err(why) => (Texts::new(), Some(why)),
        };
        let files = texts.iter().map(|(name, text)| {
            let (scenes, flaws) = match read(text, stem(name), &of.project, tr) {
                Ok(scenes) => (scenes, Vec::new()),
                Err(flaws) => (Vec::new(), flaws),
            };
            let scenes = scenes.into_iter().map(|scenario| Scene {
                scenario: Arc::new(scenario),
                outcome: None,
            });
            Paper {
                name: name.clone(),
                flaws,
                scenes: scenes.collect(),
            }
        });
        Self {
            files: files.collect(),
            of: of.clone(),
            texts,
            trouble,
            on: None,
            trying: None,
            speed: 1.0,
            until: 0.0,
            from: None,
            news: None,
        }
    }

    fn scene(&self, (file, scene): Place) -> Option<&Scene> {
        self.files.get(file)?.scenes.get(scene)
    }

    fn places(&self) -> Vec<Place> {
        let files = self.files.iter().enumerate();
        files
            .flat_map(|(file, paper)| (0..paper.scenes.len()).map(move |scene| (file, scene)))
            .collect()
    }

    /// Keeps what came of one, or forgets it.
    fn ended(&mut self, (file, scene): Place, outcome: Option<Outcome>) {
        let file = self.files.get_mut(file);
        if let Some(scene) = file.and_then(|file| file.scenes.get_mut(scene)) {
            scene.outcome = outcome;
        }
    }

    /// Turns on a bench for that one to go through.
    fn play(&mut self, at: Place) -> Result<(), String> {
        let Some(scene) = self.scene(at) else {
            return Ok(());
        };
        let play = Play::new(Arc::clone(&scene.scenario), tr);
        let mut sim = Sim::new(self.of.clone())?;
        sim.play = Some(play);
        sim.speed = self.speed;
        self.ended(at, None);
        self.on = Some(On {
            at,
            sim,
            is_drawn: false,
        });
        Ok(())
    }

    /// Begins to try that one with nothing to be seen: with none, all were.
    fn attempt(&mut self, at: Option<Place>) {
        self.trying = None;
        let Some((at, scene)) = at.and_then(|at| Some((at, self.scene(at)?))) else {
            return;
        };
        let play = Play::new(Arc::clone(&scene.scenario), tr);
        match Table::new(self.of.project.clone(), &self.of.program) {
            Ok(table) => self.trying = Some(Trying { at, table, play }),
            Err(problem) => self.trouble = Some(problem.to_string()),
        }
    }

    /// Goes on trying them all, for a little of this frame.
    fn go_on(&mut self) {
        let start = Instant::now();
        while start.elapsed() < SLICE {
            let Some(trying) = &mut self.trying else {
                return;
            };
            for _ in 0..16 {
                trying.play.go(&mut trying.table);
            }
            if trying.play.is_over() {
                let (at, outcome) = (trying.at, trying.play.outcome());
                self.ended(at, Some(outcome));
                let next = self.places().into_iter().find(|next| *next > at);
                self.attempt(next);
            }
        }
    }

    /// Keeps what came of the one on the bench, once it is over.
    fn take_note(&mut self) {
        let Some(on) = &self.on else { return };
        let play = on.sim.play.as_ref().filter(|play| play.is_over());
        if let Some(outcome) = play.map(Play::outcome)
            && self.scene(on.at).is_some_and(|was| was.outcome.is_none())
        {
            self.ended(on.at, Some(outcome));
        }
    }
}

/// How one stands, for its mark and for who does not see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Untried,
    Going,
    Passed,
    Failed,
}

impl State {
    fn of(outcome: Option<&Outcome>, is_going: bool) -> Self {
        match outcome {
            _ if is_going => Self::Going,
            None => Self::Untried,
            Some(outcome) if outcome.is_passed() => Self::Passed,
            Some(_) => Self::Failed,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Untried => tr("not tried yet", "ainda não testado"),
            Self::Going => tr("going", "tocando"),
            Self::Passed => tr("passed", "passou"),
            Self::Failed => tr("failed", "falhou"),
        }
    }

    fn draw(self, painter: &Painter, middle: Pos2, t: Tokens) {
        match self {
            Self::Untried => {
                painter.circle_stroke(middle, 4.5, Stroke::new(1.5, t.ink_faint));
            }
            Self::Going => {
                painter.circle_stroke(middle, 6.0, Stroke::new(1.5, t.accent));
                painter.circle_filled(middle, 3.0, t.accent);
            }
            Self::Passed => tick(painter, middle, Stroke::new(2.0, t.ok)),
            Self::Failed => sign(painter, middle, icon::CLOSE, t.danger),
        }
    }
}

fn tick(painter: &Painter, middle: Pos2, stroke: Stroke) {
    let corner = middle + vec2(-1.5, 4.0);
    painter.line_segment([middle + vec2(-5.0, 0.5), corner], stroke);
    painter.line_segment([corner, middle + vec2(5.5, -4.0)], stroke);
}

/// A list of things that were true.
pub(super) fn checked(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    for (row, wide) in [(-4.0, 6.0), (4.0, 4.0)] {
        let left = middle + vec2(-5.0, row);
        painter.line_segment([left + vec2(-3.0, 0.0), left + vec2(-1.0, 2.0)], stroke);
        painter.line_segment([left + vec2(-1.0, 2.0), left + vec2(2.5, -2.5)], stroke);
        painter.line_segment(
            [left + vec2(6.0, 0.0), left + vec2(6.0 + wide, 0.0)],
            stroke,
        );
    }
}

impl App {
    pub(super) fn has_scenarios_open(&self) -> bool {
        self.states.get::<Shelf>().open.is_some()
    }

    /// Opens them, with nothing in hand.
    pub(crate) fn open_scenarios(&mut self) {
        self.stop_choosing();
        self.clear_the_bench();
        (self.carry, self.grabbed, self.held) = (None, None, None);
        self.pointed = None;
        self.renderer.set_ghost(&self.gpu.device, None);
        self.said = None;
        let mut tests = Tests::new(&self.sim.opened, self.scenario_texts());
        tests.from = self.flight.or(self.camera);
        self.states.get_mut::<Shelf>().open = Some(tests);
        self.flight = Some(self.view_to_arrange());
    }

    /// Opens them, with something to say of one that was just recorded.
    pub(super) fn open_scenarios_with(&mut self, news: String) {
        self.open_scenarios();
        if let Some(tests) = &mut self.states.get_mut::<Shelf>().open {
            tests.news = Some(news);
        }
    }

    /// Closes them, with the bench as it was.
    fn close_scenarios(&mut self) {
        if let Some(tests) = self.states.get_mut::<Shelf>().open.take() {
            self.held = None;
            self.leave_scenario(tests.on.as_ref());
            self.flight = tests.from.or(self.flight);
        }
    }

    /// The renderer has the bench of the person again, if it had another.
    fn leave_scenario(&mut self, on: Option<&On>) {
        if on.is_some_and(|on| on.is_drawn) {
            self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
            self.history.was_drawn();
        }
    }

    /// With no account there is no bench of one's own to try anything on.
    pub(super) fn scenarios_watch(&mut self, ctx: &Context) {
        if self.has_scenarios_open() && self.github.account.is_none() {
            self.close_scenarios();
        }
        self.recording_frame(ctx);
    }

    /// Reads the files again, when it is time to or when what is on the bench
    /// is another: what was tried is of what it was.
    fn read_scenarios(&mut self, tests: &mut Tests) {
        let is_other = tests.of != self.sim.opened;
        if !is_other && self.now < tests.until {
            return;
        }
        tests.until = self.now + FRESH;
        let texts = self.scenario_texts();
        if is_other || texts.as_ref().is_ok_and(|texts| *texts != tests.texts) {
            self.leave_scenario(tests.on.as_ref());
            *tests = Tests {
                speed: tests.speed,
                until: tests.until,
                from: tests.from,
                news: tests.news.take(),
                ..Tests::new(&self.sim.opened, texts)
            };
        }
    }

    /// Shows them, and the bench one of them goes through, in the place of all
    /// else. Whether they are open.
    pub(crate) fn scenarios_frame(&mut self, ui: &mut Ui) -> bool {
        let Some(mut tests) = self.states.get_mut::<Shelf>().open.take() else {
            return false;
        };
        let ctx = ui.ctx().clone();
        self.read_scenarios(&mut tests);
        tests.go_on();
        // A report that is being asked about has the keys.
        let by_key = if self.offers.is_asking() || ctx.egui_wants_keyboard_input() {
            None
        } else {
            keys(ui, &tests)
        };

        let mut on = tests.on.take();
        if let Some(on) = &mut on {
            std::mem::swap(&mut self.sim, &mut on.sim);
            self.history.stand_in(true);
            if !std::mem::replace(&mut on.is_drawn, true) {
                self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
            }
        } else {
            self.sim.hold(self.held);
        }
        let levers = self.levers();
        self.sim.frame(f64::from(ui.input(|i| i.stable_dt)));
        if self.levers() != levers {
            self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
        }
        self.play();
        let runs = self.sim.running && self.sim.error.is_none();
        let (glass, _) = self.look(ui);
        if let Some(on) = &mut on {
            std::mem::swap(&mut self.sim, &mut on.sim);
            self.history.stand_in(false);
        }
        self.panels.clear();
        tests.on = on;
        tests.take_note();

        let asked = scenarios_panel(ui, glass, &tests).or(by_key);
        let is_busy = runs || tests.trying.is_some() || asked.is_some();
        self.states.get_mut::<Shelf>().open = Some(tests);
        if let Some(asked) = asked {
            self.do_with_scenarios(&ctx, asked);
        }
        if is_busy {
            ctx.request_repaint();
        } else {
            // The files may be written again with nothing moving here.
            ctx.request_repaint_after(Duration::from_secs_f64(FRESH));
        }
        true
    }

    /// How the switches of the bench stand: their levers are drawn by where
    /// they are.
    fn levers(&self) -> Vec<Kind> {
        let parts = self.sim.opened.project.parts.iter();
        let kinds = parts.map(|part| part.kind);
        let has_lever = |kind: &Kind| {
            let package = kind.package();
            let mut settings = package.settings.iter();
            settings.any(|range| range.hand.is_some() && package.is_drawn_by(&range.name))
        };
        kinds.filter(has_lever).collect()
    }

    fn do_with_scenarios(&mut self, ctx: &Context, asked: Asked) {
        if asked == Asked::Close {
            self.close_scenarios();
            return;
        }
        if asked == Asked::Record {
            self.close_scenarios();
            self.record_scenario();
            return;
        }
        let Some(mut tests) = self.states.get_mut::<Shelf>().open.take() else {
            return;
        };
        match asked {
            Asked::Play(at) => {
                self.held = None;
                let was = tests.on.take();
                if let Err(why) = tests.play(at) {
                    self.leave_scenario(was.as_ref());
                    self.tell(&why);
                }
            }
            Asked::Back => {
                let was = tests.on.take();
                self.leave_scenario(was.as_ref());
            }
            Asked::Pause => {
                if let Some(on) = &mut tests.on {
                    on.sim.running ^= true;
                }
            }
            Asked::Speed(speed) => {
                tests.speed = speed;
                if let Some(on) = &mut tests.on {
                    on.sim.speed = speed;
                }
            }
            Asked::All => {
                for at in tests.places() {
                    tests.ended(at, None);
                }
                let first = tests.places().first().copied();
                tests.attempt(first);
            }
            Asked::How => ctx.open_url(OpenUrl::new_tab(HOW)),
            Asked::Record | Asked::Close => {}
        }
        self.states.get_mut::<Shelf>().open = Some(tests);
    }
}

/// Escape goes back a step, and Space plays again, or stops and goes on.
fn keys(ui: &Ui, tests: &Tests) -> Option<Asked> {
    let hit = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    if hit(Key::Escape) {
        let is_on = tests.on.is_some();
        return Some(if is_on { Asked::Back } else { Asked::Close });
    }
    let on = tests.on.as_ref().filter(|_| hit(Key::Space))?;
    Some(again_or_pause(on))
}

fn again_or_pause(on: &On) -> Asked {
    let is_over = on.sim.play.as_ref().is_none_or(Play::is_over);
    if is_over {
        Asked::Play(on.at)
    } else {
        Asked::Pause
    }
}

/// Beside the bench, and from below on a phone.
fn scenarios_panel(ui: &Ui, glass: Glass, tests: &Tests) -> Option<Asked> {
    /// What it is called, and the air under that.
    const HEAD: f32 = FINGER + 8.0;
    let whole = ui.max_rect();
    let size = room(whole);
    let (corner, by) = if whole.width() < NARROW {
        (Align2::CENTER_BOTTOM, vec2(0.0, -EDGE))
    } else {
        (Align2::RIGHT_TOP, vec2(-EDGE, EDGE))
    };
    let area = egui::Area::new(Id::unique("scenarios")).anchor(corner, by);
    let shown = area.show(ui.ctx(), |ui| {
        ui.set_max_height(size.y);
        glass.panel(ui, 16, 14, |ui| {
            ui.set_width(size.x - 2.0 * MARGIN);
            ui.spacing_mut().item_spacing.y = 8.0;
            let mut asked = heading(ui, tests);
            let foot = FINGER + 8.0;
            let tall = (size.y - 2.0 * MARGIN - HEAD - foot).max(60.0);
            let inner = glass.scroll(ui, "scenarios", tall, |ui| list(ui, tests));
            asked = inner.or(asked);
            foot_of(ui, tests).or(asked)
        })
    });
    shown.inner
}

/// What it is called, how many passed, and what closes it.
fn heading(ui: &mut Ui, tests: &Tests) -> Option<Asked> {
    let t = theme::of(ui);
    let row = ui.horizontal(|ui| {
        ui.set_height(FINGER);
        let title = RichText::new(tr("Scenarios", "Cenários"));
        ui.label(title.font(theme::bold(14.0)).color(t.ink));
        if let Some((passed, tried)) = tally(tests) {
            let ink = if passed == tried { t.ok } else { t.danger };
            let told = RichText::new(crate::text::of([
                format!("{passed} of {tried} passed"),
                format!("passou em {passed} de {tried}"),
            ]));
            ui.label(told.font(theme::medium(12.0)).color(ink));
        }
        let end = Layout::right_to_left(Align::Center);
        let close = ui.with_layout(end, |ui| {
            let close = tr("Close", "Fechar");
            theme::drawn_button_of(ui, FINGER, close, false, |painter, middle, ink| {
                sign(painter, middle, icon::CLOSE, ink);
            })
        });
        close.inner.clicked()
    });
    row.inner.then_some(Asked::Close)
}

/// How many of those that were tried passed.
fn tally(tests: &Tests) -> Option<(usize, usize)> {
    let scenes = tests.files.iter().flat_map(|file| &file.scenes);
    let tried: Vec<bool> = scenes
        .filter_map(|scene| scene.outcome.as_ref())
        .map(Outcome::is_passed)
        .collect();
    let passed = tried.iter().filter(|passed| **passed).count();
    (!tried.is_empty()).then_some((passed, tried.len()))
}

fn list(ui: &mut Ui, tests: &Tests) -> Option<Asked> {
    let t = theme::of(ui);
    ui.spacing_mut().item_spacing.y = 4.0;
    let mut asked = None;
    if let Some(news) = &tests.news {
        line(ui, news, t.ink);
    }
    if let Some(trouble) = &tests.trouble {
        line(ui, trouble, t.warn);
    } else if tests.files.is_empty() {
        let what = tr(
            "A scenario says what is done on the bench, and what must then be true: the button is \
             pressed, and the light comes on. It is tried as often as you want, here and on \
             GitHub.",
            "Um cenário diz o que é feito na bancada e o que tem de ser verdade depois: o botão é \
             apertado, e a luz acende. Dá pra testar quantas vezes quiser, aqui e no GitHub.",
        );
        let place = tr(
            "They are files that end in .yaml, in the folder tests, beside the project. This one \
             has none yet.",
            "São arquivos que terminam em .yaml, na pasta tests, ao lado do projeto. Este ainda \
             não tem nenhum.",
        );
        line(ui, what, t.ink);
        line(ui, place, t.ink_dim);
        let how = tr("How one is written", "Como se escreve um");
        if quiet_button(ui, icon::INFO, how).clicked() {
            asked = Some(Asked::How);
        }
    }
    for (file, paper) in tests.files.iter().enumerate() {
        if tests.files.len() > 1 || !paper.flaws.is_empty() {
            line(ui, &paper.name, t.ink_dim);
        }
        for flaw in &paper.flaws {
            let place = tr("Line", "Linha");
            line(ui, &format!("{place} {}: {}", flaw.line, flaw.said), t.warn);
        }
        for (scene, there) in paper.scenes.iter().enumerate() {
            let at = (file, scene);
            if row(ui, t, tests, at, there) {
                asked = Some(Asked::Play(at));
            }
        }
    }
    asked
}

/// One of them, with what came of it. Whether it is to be played.
fn row(ui: &mut Ui, t: Tokens, tests: &Tests, at: Place, scene: &Scene) -> bool {
    let play = tests.on.as_ref().filter(|on| on.at == at);
    let play = play.and_then(|on| on.sim.play.as_ref());
    let is_tried = tests.trying.as_ref().is_some_and(|trying| trying.at == at);
    let is_going = is_tried || play.is_some_and(|play| !play.is_over());
    let state = State::of(scene.outcome.as_ref(), is_going);
    let name = &scene.scenario.name;

    let wide = ui.available_width();
    let painter = ui.painter();
    let room = wide - AFTER - 34.0;
    let title = painter.layout(name.clone(), theme::medium(13.0), t.ink, room);
    let tall = (title.size().y + 16.0).max(FINGER);
    let (rect, response) = ui.allocate_exact_size(vec2(wide, tall), Sense::click());
    let fill = match (play.is_some(), response.hovered()) {
        (true, _) => t.accent_soft,
        (false, true) => t.rule_strong,
        (false, false) => t.raised,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 9.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(2.0, t.accent);
        painter.rect_stroke(rect, 9.0, ring, StrokeKind::Inside);
    }
    let mark = rect.left_center() + vec2(AFTER / 2.0, 0.0);
    state.draw(painter, mark, t);
    let up = title.size().y / 2.0;
    painter.galley(rect.left_center() + vec2(AFTER, -up), title, t.ink);
    let end = rect.right_center() - vec2(17.0, 0.0);
    sign(painter, end, icon::PLAY, t.ink_dim);
    let told = format!("{name}: {}", state.word());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &told));

    if let Some(play) = play {
        let steps = play.player().scenario().steps.iter();
        for (step, mark) in steps.zip(play.player().marks()) {
            done(ui, t, &step.text, *mark);
        }
    }
    if let Some(outcome) = scene
        .outcome
        .as_ref()
        .filter(|outcome| !outcome.is_passed())
    {
        failure(ui, t, outcome);
    }
    response.clicked()
}

/// A step of the one on the bench, and how it stands.
fn done(ui: &mut Ui, t: Tokens, text: &str, mark: Mark) {
    let (state, ink) = match mark {
        Mark::Waiting => (State::Untried, t.ink_dim),
        Mark::Doing => (State::Going, t.ink),
        Mark::Passed(_) => (State::Passed, t.ink),
        Mark::Failed(_) => (State::Failed, t.danger),
    };
    let wide = ui.available_width();
    let font = theme::regular(12.0);
    let text = ui
        .painter()
        .layout(text.to_owned(), font, ink, wide - AFTER - 8.0);
    let size = vec2(wide, text.size().y + 6.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let middle = rect.left_top() + vec2(AFTER / 2.0, 11.0);
    state.draw(ui.painter(), middle, t);
    let told = format!("{}: {}", text.text(), state.word());
    let at = rect.left_top() + vec2(AFTER, 3.0);
    ui.painter().galley(at, text, ink);
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, &told));
}

/// What was not as it should be, and when.
fn failure(ui: &mut Ui, t: Tokens, outcome: &Outcome) {
    if let End::Failed(failure) = &outcome.end {
        let place = tr("Line", "Linha");
        let step = &failure.step;
        let about = if step.is_empty() { "always" } else { step };
        #[allow(clippy::cast_precision_loss)]
        let seconds = failure.ms as f64 / 1e3;
        let told = format!("{place} {}, {seconds:.3} s: {about}", failure.line);
        line(ui, &told, t.ink_dim);
    }
    line(ui, &outcome.why(), t.danger);
}

/// What can be done now: with the one on the bench, or with all of them.
fn foot_of(ui: &mut Ui, tests: &Tests) -> Option<Asked> {
    const SPEEDS: [(f64, &str); 3] = [(0.1, "1/10×"), (1.0, "1×"), (4.0, "4×")];
    let mut asked = None;
    ui.horizontal(|ui| {
        ui.set_height(FINGER);
        ui.spacing_mut().item_spacing.x = 8.0;
        let Some(on) = &tests.on else {
            if tests.trying.is_some() {
                ui.add(egui::Spinner::new().size(16.0).color(theme::of(ui).accent));
                let trying = tr("Trying them all…", "Testando todos…");
                line(ui, trying, theme::of(ui).ink_dim);
                return;
            }
            let all = tr("Try them all", "Testar todos");
            if !tests.places().is_empty() && theme::main_word(ui, all).clicked() {
                asked = Some(Asked::All);
            }
            let ink = theme::of(ui).ink;
            let record = tr("Record", "Gravar");
            if theme::button_as_tall(ui, FINGER, record, ink, super::record::dot).clicked() {
                asked = Some(Asked::Record);
            }
            return;
        };
        let does = again_or_pause(on);
        let (sign, name) = match does {
            Asked::Pause if on.sim.running => (icon::PAUSE, tr("Pause", "Pausar")),
            Asked::Pause => (icon::PLAY, tr("Go on", "Continuar")),
            _ => (icon::RESTART, tr("Play again", "Tocar de novo")),
        };
        if quiet_button(ui, sign, name).clicked() {
            asked = Some(does);
        }
        if let Some(speed) = theme::segmented_as_tall(ui, FINGER, &SPEEDS, tests.speed) {
            asked = Some(Asked::Speed(speed));
        }
    });
    asked
}

#[cfg(test)]
mod tests;
