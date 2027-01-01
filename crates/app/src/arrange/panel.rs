//! The panel that puts the circuit in order: the two ways to do it, the bench
//! as it would be with each, and what it takes before and after. The same panel
//! puts it on another board.
//!
//! Nothing of the person's changes until they say so. The bench that is shown
//! is another one, which stands in the place of theirs while it is drawn, as an
//! older version does, and the bars are away meanwhile: there is nothing to
//! change on a bench that is only shown. Using it is one change as any other,
//! and one undo brings back what was there.

use eframe::egui::{
    self, Align, Align2, Color32, Context, Id, Key, Layout, Modifiers, Painter, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, vec2,
};
use protobench_arrange::{Arranged, Arranging, Measure, Way, Why, measure, way_onto};
use protobench_project::{Board, Project, Severity};
use protobench_view::Camera;

use super::{crosses_more, is_worth_it};
use crate::{
    Opened,
    app::{App, EDGE, INSPECTOR, NARROW},
    bars::TALL,
    boards, problems,
    sim::Sim,
    text::{Language, board_name, language, tr},
    theme::{self, FINGER, Glass, Tokens, icon},
};

const WAYS: [Way; 2] = [Way::Breadboard, Way::Direct];

/// The most the panel takes of the height of a phone, from below.
const SHARE: f32 = 0.46;
/// Between the edge of the panel and what is in it.
const MARGIN: f32 = 14.0;

/// The panel, while it is open.
#[derive(Default)]
struct Order {
    open: Option<Table>,
}

/// What there is to pick: a way to lay the circuit, and the board it is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pick {
    way: Way,
    board: Board,
}

impl Pick {
    /// What it is called, and what it is, for a project on that board.
    fn words(self, was: Board) -> (&'static str, &'static str) {
        if self.board == was {
            words_of(self.way)
        } else {
            (board_name(self.board), boards::stands(self.board))
        }
    }

    fn start(self, project: Project) -> Arranging {
        if self.board == project.board {
            Arranging::new(project, self.way)
        } else {
            Arranging::onto(project, self.board)
        }
    }
}

/// What is on it.
struct Table {
    /// Whether it is another board that is being picked.
    turns: bool,
    /// The bench it is about.
    of: Opened,
    /// What that takes as it is.
    before: Measure,
    picked: Option<Pick>,
    answers: Vec<(Pick, Answer)>,
    job: Option<(Pick, Job)>,
    /// Which of them the renderer has, when it is not the person's bench.
    drawn: Option<Pick>,
    /// From where the bench was seen before.
    from: Option<Camera>,
}

enum Answer {
    Done(Box<Preview>),
    No(Why),
}

/// The circuit in order, and running.
struct Preview {
    project: Project,
    /// What it takes now.
    after: Measure,
    /// Whether there is something to gain by it.
    is_better: bool,
    sim: Sim,
}

/// Work that takes from a moment to some seconds, away from the window where
/// that can be.
struct Job {
    /// What each step of it answers: nothing, until the last one.
    #[cfg(not(target_arch = "wasm32"))]
    answer: std::sync::mpsc::Receiver<Option<Result<Arranged, Why>>>,
    /// A page has nobody else to do it. It starts some frames after, once it
    /// was said that it is being done, and does a step in each.
    #[cfg(target_arch = "wasm32")]
    waits: u8,
    #[cfg(target_arch = "wasm32")]
    arranging: Arranging,
}

impl Job {
    #[cfg(not(target_arch = "wasm32"))]
    fn new(project: Project, pick: Pick, ctx: &Context) -> Self {
        let (told, answer) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut arranging = pick.start(project);
            loop {
                let step = arranging.step();
                let is_done = step.is_some();
                // Nobody listens any more when the panel was closed.
                if told.send(step).is_err() || is_done {
                    break;
                }
            }
            ctx.request_repaint();
        });
        Self { answer }
    }

    #[cfg(target_arch = "wasm32")]
    fn new(project: Project, pick: Pick, ctx: &Context) -> Self {
        ctx.request_repaint();
        Self {
            waits: 3,
            arranging: pick.start(project),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll(&mut self, _: &Context) -> Option<Result<Arranged, Why>> {
        use std::sync::mpsc::TryRecvError;
        loop {
            match self.answer.try_recv() {
                Ok(Some(answer)) => return Some(answer),
                Ok(None) => {}
                Err(TryRecvError::Empty) => return None,
                // It ended with nothing to say, which is a fault of ours.
                Err(TryRecvError::Disconnected) => return Some(Err(Why::NotTheSame)),
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn poll(&mut self, ctx: &Context) -> Option<Result<Arranged, Why>> {
        ctx.request_repaint();
        self.waits = self.waits.saturating_sub(1);
        if self.waits > 0 {
            return None;
        }
        self.arranging.step()
    }
}

/// What was asked of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Pick(Pick),
    Use,
    Keep,
    Problems,
}

impl Table {
    fn new(sim: &Sim, turns: bool, from: Option<Camera>) -> Self {
        Self {
            turns,
            of: sim.opened.clone(),
            before: measure(&sim.opened.project, &sim.scene),
            picked: None,
            answers: Vec::new(),
            job: None,
            drawn: None,
            from,
        }
    }

    /// What there is to pick from.
    fn picks(&self) -> Vec<Pick> {
        let project = &self.of.project;
        let board = project.board;
        if self.turns {
            let others = Board::all().filter(|other| *other != board);
            let onto = |board| Pick {
                way: way_onto(project, board),
                board,
            };
            return others.map(onto).collect();
        }
        // One that stands on the breadboard has no way without it.
        let is_there = |way: &Way| *way == Way::Breadboard || !board.is_on_breadboard();
        let ways = WAYS.into_iter().filter(is_there);
        ways.map(|way| Pick { way, board }).collect()
    }

    fn answer(&self) -> Option<&Answer> {
        let pick = self.picked?;
        let mut answers = self.answers.iter();
        let answer = answers.find(|(own, _)| *own == pick);
        answer.map(|(_, answer)| answer)
    }

    /// What there is to use, of the way that was picked.
    fn found(&self) -> Option<&Preview> {
        match self.answer()? {
            Answer::Done(preview) if preview.is_better => Some(preview),
            _ => None,
        }
    }

    /// Takes one, and has it worked out if it was not yet.
    fn pick(&mut self, pick: Pick, ctx: &Context) {
        self.picked = Some(pick);
        let is_known = self.answers.iter().any(|(own, _)| *own == pick);
        let is_coming = self.job.as_ref().is_some_and(|(own, _)| *own == pick);
        if !is_known && !is_coming {
            let project = self.of.project.clone();
            self.job = Some((pick, Job::new(project, pick, ctx)));
        }
    }

    /// Takes what was worked out.
    fn gather(&mut self, ctx: &Context) {
        let Some((pick, job)) = &mut self.job else {
            return;
        };
        let pick = *pick;
        let Some(found) = job.poll(ctx) else {
            return;
        };
        self.job = None;
        let answer = match found.and_then(|found| self.preview(found.project, pick)) {
            Ok(preview) => Answer::Done(Box::new(preview)),
            Err(why) => Answer::No(why),
        };
        self.answers.push((pick, answer));
    }

    fn preview(&self, project: Project, pick: Pick) -> Result<Preview, Why> {
        let opened = Opened {
            project: project.clone(),
            program: self.of.program.clone(),
        };
        let sim = Sim::new(opened).map_err(Why::Broken)?;
        let after = measure(&project, &sim.scene);
        Ok(Preview {
            // Another board is not for having less wire.
            is_better: self.turns || is_worth_it(&self.of.project, pick.way, self.before, after),
            project,
            after,
            sim,
        })
    }
}

/// What a way is called, and what it is.
fn words_of(way: Way) -> (&'static str, &'static str) {
    match way {
        Way::Breadboard => (
            tr("On a breadboard", "Na protoboard"),
            tr(
                "Parts share rows, and power goes through the rails.",
                "Os componentes dividem fileiras, e a energia vai pelos trilhos.",
            ),
        ),
        Way::Direct => (
            tr("Without a breadboard", "Sem protoboard"),
            tr(
                "Parts lie on the desk, with wires from leg to leg.",
                "Os componentes ficam na mesa, com fios de perna a perna.",
            ),
        ),
    }
}

/// Why a circuit is left as it is, and what can be done about it.
fn say(why: &Why, pick: Pick, project: &Project) -> String {
    let called = |part: usize| project.parts.get(part).map_or("?", |part| part.called());
    match why {
        Why::Empty => tr(
            "There is nothing on the bench to arrange yet.",
            "Ainda não tem nada na bancada pra organizar.",
        )
        .to_owned(),
        Why::Broken(what) => {
            let start = tr(
                "This project cannot be arranged:",
                "Este projeto não pode ser organizado:",
            );
            format!("{start} {what}.")
        }
        Why::NoRoom { part } => {
            let start = match pick.way {
                Way::Breadboard => tr(
                    "It does not all fit on one breadboard.",
                    "Nem tudo cabe em uma protoboard.",
                ),
                Way::Direct => tr("It does not all fit on the desk.", "Nem tudo cabe na mesa."),
            };
            let left = tr("There was no room for", "Não teve lugar pra");
            match part {
                Some(part) => format!("{start} {left} {}.", called(*part)),
                None => start.to_owned(),
            }
        }
        Why::Held { part } => {
            let held = if pick.board == project.board && !pick.board.is_on_breadboard() {
                tr(
                    "is locked, and in the way. Unlock it, or pick the other way.",
                    "está travado, e no caminho. Destrave, ou escolha o outro jeito.",
                )
            } else {
                tr(
                    "is locked, and in the way. Unlock it, and try again.",
                    "está travado, e no caminho. Destrave, e tente de novo.",
                )
            };
            format!("{} {held}", called(*part))
        }
        Why::Pins { pins } => {
            let pins: Vec<String> = pins.iter().map(ToString::to_string).collect();
            let joined = tr(
                "are joined to each other and to no part. A pin takes one wire, so that takes a \
                 row of holes: join them to a part, or take those wires away.",
                "estão ligados entre si e a nenhum componente. Cada pino recebe um fio, então \
                 isso pede uma fileira de furos: ligue a um componente, ou tire esses fios.",
            );
            format!("{} {joined}", pins.join(", "))
        }
        Why::Stands => tr(
            "The board of this project stands on the breadboard, so there is no way without one.",
            "A placa deste projeto fica em pé na protoboard, então não dá pra ficar sem ela.",
        )
        .to_owned(),
        Why::NoPin { pin } => {
            let start = tr("Something is joined to", "Tem coisa ligada em");
            let end = tr(
                "a pin that board has not.",
                "um pino que essa placa não tem.",
            );
            format!("{start} {pin}, {end}")
        }
        Why::NotTheSame | Why::Worse => tr(
            "No arrangement was found that keeps this circuit just as it is, so nothing changes.",
            "Não achei um jeito que mantenha este circuito igual, então nada muda.",
        )
        .to_owned(),
    }
}

/// Three parts in line, each with its wire, straight.
pub(super) fn in_order(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    for (row, wide) in [(-5.0, 5.0), (0.0, 7.5), (5.0, 5.0)] {
        let left = middle + vec2(-6.0, row);
        painter.circle_stroke(left, 1.6, stroke);
        painter.line_segment(
            [left + vec2(4.0, 0.0), left + vec2(5.0 + wide, 0.0)],
            stroke,
        );
    }
}

/// How large the panel is at most, in a window like this.
pub(crate) fn room(whole: Rect) -> Vec2 {
    if whole.width() < NARROW {
        vec2(whole.width() - 2.0 * EDGE, whole.height() * SHARE)
    } else {
        vec2(INSPECTOR, whole.height() - 2.0 * EDGE)
    }
}

impl App {
    /// Whether the panel that puts the circuit in order is open.
    pub(super) fn is_arranging(&self) -> bool {
        self.states.get::<Order>().open.is_some()
    }

    /// The button that opens it, in the panel beside the bench, when it has
    /// no room on its bar.
    pub(crate) fn arrange_button(&mut self, ui: &mut Ui) {
        if !self.has_left("arrange") {
            return;
        }
        let ink = theme::of(ui).ink;
        let name = tr("Arrange the circuit", "Organizar o circuito");
        ui.add_space(5.0);
        let button = theme::button_as_tall(ui, FINGER, name, ink, in_order);
        if button.on_hover_text(tr("Key A", "Tecla A")).clicked() {
            self.open_arrange();
        }
    }

    /// Whether the button stands alone under the bar: it has no room on it, and
    /// the measurements, where it goes then, do not show. `is_beside` tells
    /// whether anything does in their place.
    pub(crate) fn arranges_alone(&self, is_beside: bool) -> bool {
        let measures = is_beside && self.asked.is_none() && self.column_shown().is_none();
        self.has_left("arrange") && !measures && self.carry.is_none()
    }

    /// The button alone, with its sign as on the bar.
    pub(crate) fn arrange_alone(&mut self, ui: &mut Ui, glass: Glass) {
        let name = tr("Arrange the circuit (A)", "Organizar o circuito (A)");
        glass.panel(ui, 12, 4, |ui| {
            if theme::bar_button(ui, Vec2::splat(TALL), name, false, in_order).clicked() {
                self.open_arrange();
            }
        });
    }

    /// Opens it, with nothing in hand.
    pub(super) fn open_arrange(&mut self) {
        self.open_table(false);
    }

    /// Opens it to pick another board for the circuit.
    pub(crate) fn open_boards(&mut self) {
        self.open_table(true);
    }

    fn open_table(&mut self, turns: bool) {
        self.stop_choosing();
        self.clear_the_bench();
        (self.carry, self.grabbed, self.held) = (None, None, None);
        self.pointed = None;
        self.renderer.set_ghost(&self.gpu.device, None);
        self.said = None;
        let table = Table::new(&self.sim, turns, self.flight.or(self.camera));
        self.states.get_mut::<Order>().open = Some(table);
        self.flight = Some(self.view_to_arrange());
    }

    /// Closes it, with the bench as it was.
    fn close_arrange(&mut self) {
        if let Some(table) = self.states.get_mut::<Order>().open.take() {
            self.held = None;
            self.bench_is_back(&table);
            self.flight = table.from.or(self.flight);
        }
    }

    /// The renderer has the bench of the person again, if it had another.
    fn bench_is_back(&mut self, table: &Table) {
        if table.drawn.is_some() {
            self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
            self.history.was_drawn();
        }
    }

    /// With no account there is nothing to change, and nothing to arrange.
    pub(super) fn arrange_watch(&mut self, _: &Context) {
        if self.is_arranging() && self.github.account.is_none() {
            self.close_arrange();
        }
    }

    /// Puts the circuit in order on the bench.
    fn use_arrangement(&mut self, ctx: &Context) {
        let table = self.states.get_mut::<Order>().open.take();
        let Some((table, found)) = table.and_then(|table| {
            let found = table.found()?.project.clone();
            Some((table, found))
        }) else {
            return;
        };
        self.held = None;
        self.bench_is_back(&table);
        if found.board.chip() != self.sim.opened.project.board.chip() {
            return self.go_to_chip(ctx, found);
        }
        self.swap(found.clone());
        self.see_all();
        if self.sim.opened.project != found {
            // It said why.
            return;
        }
        let done = if table.turns {
            tr(
                "Another board, and still the same circuit. One undo brings back what was there.",
                "Outra placa, e ainda é o mesmo circuito. Um desfazer traz de volta o que estava \
                 aqui.",
            )
        } else {
            tr(
                "Arranged, and still the same circuit. One undo brings back what was there.",
                "Organizado, e ainda é o mesmo circuito. Um desfazer traz de volta o que estava \
                 aqui.",
            )
        };
        self.tell_for(done, 8.0);
    }

    /// All of the bench, in what a panel of this size leaves free. Who looks
    /// from straight above goes on doing so.
    pub(crate) fn view_to_arrange(&self) -> Camera {
        let whole = self.whole_rect;
        let (tall, taken) = (whole.height().max(1.0), room(whole) + Vec2::splat(EDGE));
        let extent = self.sim.scene.extent();
        let is_above = self.is_above();
        let all = |aspect: f32| {
            let camera = self.sim.scene.view(aspect);
            let camera = if is_above {
                camera.from_above()
            } else {
                camera
            };
            camera.holding(&extent, aspect)
        };
        if whole.width() < NARROW {
            let free = (tall - taken.y).max(1.0);
            let aspect = whole.width() / free;
            let mut camera = all(aspect);
            camera.distance *= tall / free;
            camera.pan(glam::Vec2::new(0.0, -taken.y / 2.0), tall);
            camera
        } else {
            let aspect = (whole.width() - taken.x) / tall;
            let mut camera = all(aspect);
            camera.pan(glam::Vec2::new(-taken.x / 2.0, 0.0), tall);
            camera
        }
    }

    /// Shows the panel, and the bench as it would be, in the place of all
    /// else. Whether it is open.
    pub(crate) fn arrange_frame(&mut self, ui: &mut Ui) -> bool {
        let Some(mut table) = self.states.get_mut::<Order>().open.take() else {
            return false;
        };
        let ctx = ui.ctx().clone();
        if table.of != self.sim.opened {
            // An assistant, a file or a switch changed the bench under it:
            // what was found is of another.
            self.bench_is_back(&table);
            table = Table::new(&self.sim, table.turns, table.from);
        }
        table.gather(&ctx);
        // A report that is being asked about has the keys.
        let mut asked = None;
        if !self.offers.is_asking() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            asked = Some(Asked::Keep);
        }

        let picked = table.picked;
        let mut answers = table.answers.iter_mut();
        let mut shown = answers.find_map(|(own, answer)| match answer {
            Answer::Done(preview) if Some(*own) == picked && preview.is_better => {
                Some(&mut preview.sim)
            }
            _ => None,
        });
        let which = picked.filter(|_| shown.is_some());
        if let Some(sim) = shown.as_deref_mut() {
            std::mem::swap(&mut self.sim, sim);
            self.history.stand_in(true);
        }
        if table.drawn != which {
            table.drawn = which;
            self.held = None;
            self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
            self.flight = Some(self.view_to_arrange());
        }
        self.sim.hold(self.held);
        self.sim.frame(f64::from(ui.input(|i| i.stable_dt)));
        self.play();
        let runs = self.sim.running && self.sim.error.is_none();
        let (glass, _) = self.look(ui);
        if let Some(sim) = shown {
            std::mem::swap(&mut self.sim, sim);
            self.history.stand_in(false);
        }
        self.panels.clear();

        asked = self.arrange_panel(ui, glass, &table).or(asked);
        if let Some(Asked::Pick(pick)) = asked {
            table.pick(pick, &ctx);
        }
        self.states.get_mut::<Order>().open = Some(table);
        match asked {
            Some(Asked::Use) => self.use_arrangement(&ctx),
            Some(Asked::Keep) => self.close_arrange(),
            Some(Asked::Problems) => {
                self.close_arrange();
                self.open_in_column(&problems::COLUMN);
            }
            Some(Asked::Pick(_)) | None => {}
        }
        if runs || asked.is_some() {
            ctx.request_repaint();
        }
        true
    }

    /// Beside the bench, and from below on a phone.
    fn arrange_panel(&self, ui: &Ui, glass: Glass, table: &Table) -> Option<Asked> {
        /// What it is called, and the air under that.
        const HEAD: f32 = FINGER + 8.0;
        let whole = ui.max_rect();
        let is_narrow = whole.width() < NARROW;
        let size = room(whole);
        let (corner, by) = if is_narrow {
            (Align2::CENTER_BOTTOM, vec2(0.0, -EDGE))
        } else {
            (Align2::RIGHT_TOP, vec2(-EDGE, EDGE))
        };
        // Side by side on a phone, and one over the other where it is not as
        // wide.
        let rows = if is_narrow || table.found().is_none() {
            1.0
        } else {
            2.0
        };
        let foot = rows * (FINGER + 8.0);
        let area = egui::Area::new(Id::unique("arrange")).anchor(corner, by);
        let shown = area.show(ui.ctx(), |ui| {
            ui.set_max_height(size.y);
            glass.panel(ui, 16, 14, |ui| {
                ui.set_width(size.x - 2.0 * MARGIN);
                ui.spacing_mut().item_spacing.y = 8.0;
                let mut asked = heading(ui, table.turns);
                let tall = (size.y - 2.0 * MARGIN - HEAD - foot).max(60.0);
                let inner = glass.scroll(ui, "arrange", tall, |ui| {
                    self.arrange_choices(ui, table, is_narrow)
                });
                asked = inner.or(asked);
                if table.answer().is_some() {
                    asked = answers(ui, table.found().is_some(), is_narrow).or(asked);
                }
                asked
            })
        });
        shown.inner
    }

    /// What there is to pick, and what came of the one that was.
    fn arrange_choices(&self, ui: &mut Ui, table: &Table, is_narrow: bool) -> Option<Asked> {
        let t = theme::of(ui);
        let project = &table.of.project;
        ui.spacing_mut().item_spacing.y = 8.0;
        let picks = table.picks();
        if let (true, false, Some(pick)) = (project.parts.is_empty(), table.turns, picks.first()) {
            line(ui, &say(&Why::Empty, *pick, project), t.ink_dim);
            return None;
        }
        let mut asked = None;
        // On a phone what came of it needs the room, once there is something.
        let is_short = is_narrow && table.picked.is_some();
        for pick in picks {
            let words = pick.words(project.board);
            if choice(ui, t, words, table.picked == Some(pick), is_short).clicked() {
                asked = Some(Asked::Pick(pick));
            }
        }
        let Some(pick) = table.picked else {
            let promise = tr(
                "The parts and what they are joined to stay the same. You see it before anything \
                 changes.",
                "Os componentes e as ligações continuam iguais. Você vê antes de mudar qualquer \
                 coisa.",
            );
            line(ui, promise, t.ink_dim);
            return asked;
        };
        match table.answer() {
            None => {
                let looking = tr("Finding the best places…", "Achando os melhores lugares…");
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(16.0).color(t.accent));
                    line(ui, looking, t.ink_dim);
                });
            }
            Some(Answer::No(why)) => line(ui, &say(why, pick, project), t.ink),
            Some(Answer::Done(preview)) if preview.is_better => {
                // An empty bench has no wires to tell of.
                if !project.parts.is_empty() {
                    gains(ui, t, table.before, preview.after);
                }
                if !table.turns && crosses_more(table.before, preview.after) {
                    let yours = tr(
                        "Wires cross more here than in yours, and this is the least I found. \
                         Yours is easier to follow.",
                        "Aqui os fios se cruzam mais que no seu, e foi o mínimo que achei. O seu \
                         é mais fácil de acompanhar.",
                    );
                    line(ui, yours, t.warn);
                }
                if preview.after.wires > table.before.wires && pick.way == Way::Direct {
                    let more = tr(
                        "Without rows and rails to share, it takes more wires.",
                        "Sem fileiras e trilhos pra dividir, precisa de mais fios.",
                    );
                    line(ui, more, t.ink_dim);
                }
                if self.keeps_a_problem(ui, t) {
                    asked = Some(Asked::Problems);
                }
            }
            Some(Answer::Done(preview)) if preview.after.wires < table.before.wires => {
                line(ui, &crossed(table.before, preview.after), t.ink);
            }
            Some(Answer::Done(_)) => {
                let done = tr(
                    "It is already as simple as this gets: there is nothing to gain.",
                    "Já está tão simples quanto dá: não tem nada a ganhar.",
                );
                line(ui, done, t.ink);
            }
        }
        asked
    }

    /// Says that what would burn still would, when something does. Answers
    /// whether the list of what is wrong was asked for.
    fn keeps_a_problem(&self, ui: &mut Ui, t: Tokens) -> bool {
        let mut findings = self.sim.findings().iter();
        if !findings.any(|finding| finding.severity == Severity::Breaks) {
            return false;
        }
        let still = tr(
            "Something in this circuit would burn. Arranging keeps it wired as it is, problems \
             included.",
            "Algo neste circuito queimaria. Organizar mantém tudo ligado como está, com os \
             problemas junto.",
        );
        line(ui, still, t.warn);
        let see = tr("See the problems", "Ver os problemas");
        quiet_button(ui, icon::WARNING, see).clicked()
    }
}

/// What it is called, and what closes it.
fn heading(ui: &mut Ui, turns: bool) -> Option<Asked> {
    let t = theme::of(ui);
    let row = ui.horizontal(|ui| {
        ui.set_height(FINGER);
        let title = if turns {
            tr("Change the board", "Trocar a placa")
        } else {
            tr("Arrange", "Organizar")
        };
        let title = RichText::new(title);
        ui.label(title.font(theme::bold(14.0)).color(t.ink));
        let end = Layout::right_to_left(Align::Center);
        let close = ui.with_layout(end, |ui| {
            let close = tr("Close", "Fechar");
            theme::drawn_button_of(ui, FINGER, close, false, |painter, middle, ink| {
                sign(painter, middle, icon::CLOSE, ink);
            })
        });
        close.inner.clicked()
    });
    row.inner.then_some(Asked::Keep)
}

/// Whether to use it. With nothing to use, the bench can only be kept.
fn answers(ui: &mut Ui, has_found: bool, is_narrow: bool) -> Option<Asked> {
    let mut asked = None;
    let layout = if is_narrow {
        Layout::left_to_right(Align::Center)
    } else {
        Layout::top_down(Align::Min)
    };
    let size = vec2(ui.available_width(), 0.0);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        if has_found {
            let name = tr("Use this", "Usar assim");
            if theme::main_word(ui, name).clicked() {
                asked = Some(Asked::Use);
            }
        }
        let keep = tr("Keep it as it was", "Deixar como estava");
        if quiet_button(ui, icon::UNDO, keep).clicked() {
            asked = Some(Asked::Keep);
        }
    });
    asked
}

pub(crate) fn line(ui: &mut Ui, text: &str, ink: Color32) {
    let text = RichText::new(text).font(theme::regular(12.5)).color(ink);
    ui.add(egui::Label::new(text).wrap());
}

pub(crate) fn sign(painter: &Painter, middle: Pos2, sign: char, ink: Color32) {
    painter.text(middle, Align2::CENTER_CENTER, sign, theme::icons(15.0), ink);
}

/// A button with words that is not the main one, as tall as a finger needs.
pub(crate) fn quiet_button(ui: &mut Ui, icon: char, name: &str) -> egui::Response {
    let ink = theme::of(ui).ink;
    theme::button_as_tall(ui, FINGER, name, ink, |painter, middle, ink| {
        sign(painter, middle, icon, ink);
    })
}

/// One of what there is to pick, by its name and what it is.
fn choice(
    ui: &mut Ui,
    t: Tokens,
    (name, what): (&str, &str),
    is_picked: bool,
    is_short: bool,
) -> egui::Response {
    let wide = ui.available_width();
    let layout = |text: &str, font, ink| {
        let painter = ui.painter();
        painter.layout(text.to_owned(), font, ink, wide - 24.0)
    };
    let title = layout(name, theme::medium(13.0), t.ink);
    let text = (!is_short).then(|| layout(what, theme::regular(12.0), t.ink_dim));
    let under = text.as_ref().map_or(0.0, |text| text.size().y + 3.0);
    let tall = (title.size().y + under + 16.0).max(FINGER);
    let (rect, response) = ui.allocate_exact_size(vec2(wide, tall), Sense::click());
    let fill = match (is_picked, response.hovered()) {
        (true, _) => t.accent_soft,
        (false, true) => t.rule_strong,
        (false, false) => t.raised,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 9.0, fill);
    if is_picked || response.has_focus() {
        let ring = Stroke::new(if response.has_focus() { 2.0 } else { 1.0 }, t.accent);
        painter.rect_stroke(rect, 9.0, ring, StrokeKind::Inside);
    }
    let at = rect.min + vec2(12.0, 8.0);
    let below = at + vec2(0.0, title.size().y + 3.0);
    painter.galley(at, title, t.ink);
    if let Some(text) = text {
        painter.galley(below, text, t.ink_dim);
    }
    let role = egui::Role::Button;
    response.widget_info(|| WidgetInfo::selected(role, true, is_picked, name));
    response
}

/// Why one with fewer wires is not offered.
fn crossed(before: Measure, after: Measure) -> String {
    let (wires, had) = (after.wires, before.wires);
    let (crossings, crossed) = (after.crossings, before.crossings);
    match language() {
        Language::English => format!(
            "The best I found has fewer wires, {wires} and not {had}, but they cross more: \
             {crossings} times, and yours {crossed}. Yours is easier to follow, so it stays."
        ),
        Language::Portuguese => format!(
            "O melhor que achei tem menos fios, {wires} em vez de {had}, mas eles se cruzam \
             mais: {crossings} vezes, e os seus {crossed}. O seu é mais fácil de acompanhar, \
             então fica como está."
        ),
    }
}

/// What it takes, before and after.
fn gains(ui: &mut Ui, t: Tokens, before: Measure, after: Measure) {
    let wires = tr("Wires", "Fios");
    gain(ui, t, wires, before.wires, after.wires, "");
    let crossings = tr("Crossings", "Cruzamentos");
    gain(ui, t, crossings, before.crossings, after.crossings, "");
    let centimeters = |of: Measure| of.length.div_ceil(10);
    let length = tr("Wire in all", "Fio no total");
    gain(
        ui,
        t,
        length,
        centimeters(before),
        centimeters(after),
        " cm",
    );
}

/// A number before and after, in the color of what is good when there is less
/// of it.
fn gain<T: Copy + PartialOrd + std::fmt::Display>(
    ui: &mut Ui,
    t: Tokens,
    name: &str,
    before: T,
    after: T,
    unit: &str,
) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
    let ink = if after < before {
        t.ok
    } else if after > before {
        t.warn
    } else {
        t.ink
    };
    let painter = ui.painter();
    let (left, right) = (rect.left_center(), rect.right_center());
    let font = theme::regular(12.5);
    painter.text(left, Align2::LEFT_CENTER, name, font, t.ink_dim);
    let told = format!("{before} → {after}{unit}");
    let number = theme::medium(13.0);
    painter.text(right, Align2::RIGHT_CENTER, &told, number, ink);
    let label = format!("{name}: {told}");
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, &label));
}

#[cfg(test)]
mod tests;
