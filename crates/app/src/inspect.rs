//! The inside of the chip, in the window: where the program is, what its
//! variables hold, and the registers, the pins, the timers and the memory
//! under them. While it is stopped, what changed since the stop before is
//! marked.

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Key, Layout, Modifiers, Rect, Sense, Shape, Stroke,
    StrokeKind, TextFormat, Ui, Vec2, pos2, text::LayoutJob, vec2,
};
use protobench_engine_avr::{Atmega328p, Counts, TimerLook, Wave};

use crate::{
    FLASH,
    app::App,
    debug::{self, DATA, Held, Image, Reading, Unread, Variable, Why, chip},
    feature::{self, Action, Feature, Heard, Sign},
    monitor,
    panels::Column,
    text::{quantity, tr},
    theme::{self, Glass, Tokens, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("inspect")
    .actions(ACTIONS)
    .places(&[("inside", "the inside of the chip")])
    .shows(&[("the inside of the chip", |app| app.inside.open)]);

const ACTIONS: &[Action] = &[
    Action::new(
        "inside",
        feature::Section::Panels,
        ["Inside the chip", "Dentro do chip"],
        "debugger debug registers memory variables timers ports depurador depurar registradores \
         memoria variaveis portas atmega328p",
        Sign::Drawn(drawn_chip),
        |app, _| {
            if app.comes_forward(|app| app.inside.open) {
                app.look_inside();
            }
        },
    )
    .key(Modifiers::NONE, Key::I)
    .on(|app| app.inside.open && !app.is_behind())
    .at(70),
    Action::new(
        "step over",
        feature::Section::Run,
        ["Next line", "Próxima linha"],
        STEP,
        Sign::Drawn(|painter, at, ink| Step::Over.draw(painter, at, ink)),
        |app, _| app.go(Step::Over),
    )
    .desk_key(Modifiers::NONE, Key::F10)
    .unless(no_step)
    .at(90)
    .heard(Heard::Typing)
    .when(|app, _| app.is_still()),
    Action::new(
        "step into",
        feature::Section::Run,
        ["Into the function", "Entrar na função"],
        STEP,
        Sign::Drawn(|painter, at, ink| Step::Into.draw(painter, at, ink)),
        |app, _| app.go(Step::Into),
    )
    .desk_key(Modifiers::NONE, Key::F11)
    .unless(no_step)
    .at(100)
    .heard(Heard::Typing)
    .when(|app, _| app.is_still()),
    Action::new(
        "step out",
        feature::Section::Run,
        ["Out of the function", "Sair da função"],
        STEP,
        Sign::Drawn(|painter, at, ink| Step::Out.draw(painter, at, ink)),
        |app, _| app.go(Step::Out),
    )
    .desk_key(Modifiers::SHIFT, Key::F11)
    .unless(|app| {
        let outside = || {
            tr(
                "It is not inside a function",
                "Não está dentro de uma função",
            )
        };
        no_step(app).or_else(|| (!app.sim.can_step_out()).then(outside))
    })
    .at(110)
    .heard(Heard::Typing)
    .when(|app, _| app.is_still()),
    Action::new(
        "step instruction",
        feature::Section::Run,
        ["One instruction", "Uma instrução"],
        STEP,
        Sign::Drawn(|painter, at, ink| Step::Instruction.draw(painter, at, ink)),
        |app, _| app.go(Step::Instruction),
    )
    .desk_key(Modifiers::NONE, Key::F9)
    .unless(no_step)
    .at(120)
    .heard(Heard::Typing)
    .when(|app, _| app.is_still()),
];

/// The steps come after the debugger itself for whoever types its name: it is
/// not a word of theirs, but the start of one.
const STEP: &str = "step passo code codigo debugger-step depurador-passo";

/// Why the program cannot go one step on.
fn no_step(app: &App) -> Option<&'static str> {
    if app.sim.error.is_some() {
        let text = tr(
            "The program stopped at an error: start over",
            "O programa parou num erro: recomece",
        );
        Some(text)
    } else if app.sim.running {
        Some(tr("Pause it first", "Pause antes"))
    } else {
        None
    }
}

/// How tall the bar of the steps is.
pub(crate) const STEPS: f32 = 30.0;
/// Bytes to a line of a listing, and lines of one.
const ROW: u16 = 8;
const ROWS: u16 = 16;
/// Instructions shown before the next one, and in all.
const BEFORE: usize = 5;
const LINES: usize = 16;
/// Watches a person keeps, at most.
const WATCHES: usize = 16;

/// The parts of the panel that open and close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Variables,
    Program,
    Memory,
    Registers,
    Ports,
    Timers,
    Analog,
    Ram,
    Eeprom,
}

/// The inside of the chip in the window.
#[derive(Debug)]
pub(crate) struct Inside {
    pub(crate) open: bool,
    /// Which sections a person opened or closed.
    sections: [Option<bool>; 9],
    /// The chip when the program last stopped, and the stop before.
    now: Option<Image>,
    before: Option<Image>,
    /// What is being typed to watch.
    pub(crate) typed: String,
    /// Whether the variables of the libraries show too.
    libraries: bool,
    /// Where the listings of the RAM and of the EEPROM begin.
    pages: [u16; 2],
    /// An address being typed for the listing of the RAM.
    address: String,
}

impl Default for Inside {
    fn default() -> Self {
        Self {
            open: false,
            sections: [None; 9],
            now: None,
            before: None,
            typed: String::new(),
            libraries: false,
            pages: [0x100, 0],
            address: String::new(),
        }
    }
}

/// Whether something is not what it was at the stop before.
fn differs<T: PartialEq>(now: &T, before: Option<T>) -> bool {
    before.is_some_and(|before| before != *now)
}

/// A name and a value on one line, the value marked when it changed. Answers
/// the line, to be clicked.
fn pair(ui: &mut Ui, name: &str, value: &str, changed: bool) -> egui::Response {
    let t = theme::of(ui);
    let wide = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(wide, 18.0), Sense::click());
    let name = egui::RichText::new(name).color(t.ink_dim).size(12.0);
    let name = egui::WidgetText::from(name).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        wide * 0.62,
        egui::TextStyle::Body,
    );
    let left = wide - name.size().x - 10.0;
    let job = LayoutJob::simple_singleline(value.to_owned(), FontId::monospace(11.5), t.ink);
    let shown = cut(ui, job, left);
    let at = pos2(
        rect.right() - shown.size().x,
        rect.center().y - shown.size().y / 2.0,
    );
    if changed {
        mark(ui, t, Rect::from_min_size(at, shown.size()));
    }
    let is_cut = shown
        .rows
        .first()
        .is_some_and(|row| row.row.size.x + 0.5 < shown.size().x)
        || shown.elided;
    ui.painter().galley(at, shown, t.ink);
    let middle = rect.center().y - name.size().y / 2.0;
    ui.painter()
        .galley(pos2(rect.left(), middle), name, t.ink_dim);
    let told = value.to_owned();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &told));
    if is_cut {
        response.on_hover_text(theme::figure(value, 11.5, t.ink))
    } else {
        response
    }
}

/// Text on one line, cut where there is no more room.
fn cut(ui: &Ui, mut job: LayoutJob, room: f32) -> std::sync::Arc<egui::Galley> {
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(20.0));
    ui.painter().layout_job(job)
}

/// The mark behind what changed.
fn mark(ui: &Ui, t: Tokens, rect: Rect) {
    ui.painter()
        .rect_filled(rect.expand2(vec2(3.0, 1.0)), 3.0, t.accent_soft);
}

/// Some words in the small letters of the panel.
fn small(ui: &mut Ui, text: &str, ink: Color32) {
    let text = egui::RichText::new(text).small().color(ink);
    ui.add(egui::Label::new(text).wrap());
}

/// The chip seen from above, with its legs.
pub(crate) fn drawn_chip(painter: &egui::Painter, middle: egui::Pos2, ink: Color32) {
    let stroke = Stroke::new(1.4, ink);
    let body = Rect::from_center_size(middle, Vec2::splat(11.0));
    painter.rect_stroke(body, 2.0, stroke, StrokeKind::Middle);
    painter.rect_stroke(body.shrink(3.2), 0.5, stroke, StrokeKind::Middle);
    for n in [-2.5_f32, 2.5] {
        for side in [-1.0_f32, 1.0] {
            let (near, far) = (5.5 * side, 8.0 * side);
            painter.line_segment([middle + vec2(n, near), middle + vec2(n, far)], stroke);
            painter.line_segment([middle + vec2(near, n), middle + vec2(far, n)], stroke);
        }
    }
}

/// The ways to go on from a stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Over,
    Into,
    Out,
    Instruction,
}

impl Step {
    const ALL: [Self; 4] = [Self::Over, Self::Into, Self::Out, Self::Instruction];

    /// What it is called. The keys are not told in a browser, which has uses
    /// of its own for them.
    fn name(self) -> &'static str {
        if cfg!(target_arch = "wasm32") {
            return match self {
                Self::Over => tr("Next line", "Próxima linha"),
                Self::Into => tr("Into the function", "Entrar na função"),
                Self::Out => tr("Out of the function", "Sair da função"),
                Self::Instruction => tr("One instruction", "Uma instrução"),
            };
        }
        match self {
            Self::Over => tr("Next line (F10)", "Próxima linha (F10)"),
            Self::Into => tr("Into the function (F11)", "Entrar na função (F11)"),
            Self::Out => tr(
                "Out of the function (Shift+F11)",
                "Sair da função (Shift+F11)",
            ),
            Self::Instruction => tr("One instruction (F9)", "Uma instrução (F9)"),
        }
    }

    /// A point for where the program is, and an arrow for where it goes.
    pub(crate) fn draw(self, painter: &egui::Painter, middle: egui::Pos2, ink: Color32) {
        let stroke = Stroke::new(1.5, ink);
        let at = |x: f32, y: f32| middle + vec2(x, y);
        let head = |tip: egui::Pos2, from: Vec2| {
            let from = from.normalized() * 4.2;
            let side = |angle: f32| egui::emath::Rot2::from_angle(angle) * from;
            painter.line_segment([tip, tip + side(0.7)], stroke);
            painter.line_segment([tip, tip + side(-0.7)], stroke);
        };
        match self {
            Self::Over => {
                painter.circle_filled(at(0.0, 5.0), 2.0, ink);
                let arc = (0..=10_u8).map(|n| {
                    let angle = std::f32::consts::PI * (1.0 + f32::from(n) / 10.0);
                    at(6.5 * angle.cos(), 2.0 + 7.0 * angle.sin())
                });
                painter.add(Shape::line(arc.collect(), stroke));
                head(at(6.5, 2.5), vec2(-0.25, -1.0));
            }
            Self::Into => {
                painter.circle_filled(at(0.0, 6.5), 2.0, ink);
                painter.line_segment([at(0.0, -7.0), at(0.0, 2.0)], stroke);
                head(at(0.0, 2.0), vec2(0.0, -1.0));
            }
            Self::Out => {
                painter.circle_filled(at(0.0, 6.5), 2.0, ink);
                painter.line_segment([at(0.0, -7.0), at(0.0, 2.0)], stroke);
                head(at(0.0, -7.0), vec2(0.0, 1.0));
            }
            Self::Instruction => {
                painter.circle_filled(at(-6.0, 0.0), 2.0, ink);
                painter.line_segment([at(-1.5, 0.0), at(6.5, 0.0)], stroke);
                head(at(6.5, 0.0), vec2(-1.0, 0.0));
            }
        }
    }
}

impl App {
    /// Shows the inside of the chip, or puts it away.
    pub(crate) fn look_inside(&mut self) {
        if self.inside.open {
            self.inside.open = false;
        } else {
            self.open_in_column(Column::Inside);
        }
    }

    /// Whether the program stands still, by hand or by itself.
    fn is_still(&self) -> bool {
        !self.sim.running || self.sim.error.is_some()
    }

    /// Takes note of what the chip holds each time the program stops, and
    /// brings the line it stopped at into view.
    pub(crate) fn inside_frame(&mut self) {
        if !self.is_still() {
            return;
        }
        let Some(chip) = self.sim.chip() else {
            return;
        };
        let was = self.inside.now.as_ref().map(|image| image.cycles);
        if was == Some(chip.cycles()) {
            return;
        }
        let image = Image::of(chip);
        let last = self.inside.now.replace(image);
        // It started over: what was before is of another run.
        self.inside.before = last.filter(|last| last.cycles < chip.cycles());
        if self.sim.debug.why.is_some()
            && let Some(line) = self.line_now()
        {
            self.code.bring(line);
        }
    }

    /// The line of the source the program is stopped at, when that is known
    /// and the text is still the one it was made from.
    pub(crate) fn line_now(&self) -> Option<u32> {
        if !self.is_still() || self.code.is_edited() {
            return None;
        }
        self.sim.standing()?.0.line
    }

    pub(crate) fn go(&mut self, step: Step) {
        match step {
            Step::Over => self.sim.step_line(false),
            Step::Into => self.sim.step_line(true),
            Step::Out => self.sim.step_out(),
            Step::Instruction => self.sim.step_instruction(),
        }
    }

    /// Run or pause, and the steps, in one bar.
    pub(crate) fn steps(&mut self, ui: &mut Ui) {
        let still = self.is_still();
        let is_well = self.sim.error.is_none();
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.add_enabled_ui(is_well, |ui| {
            // Named apart from the one of the bar with the clock.
            let (name, picture) = if still {
                (tr("Go on (Space)", "Continuar (Espaço)"), icon::PLAY)
            } else {
                (tr("Stop here (Space)", "Parar aqui (Espaço)"), icon::PAUSE)
            };
            if theme::icon_button(ui, picture, name, false).clicked() {
                self.sim.run_or_pause();
            }
        });
        for step in Step::ALL {
            let can = still && is_well && (step != Step::Out || self.sim.can_step_out());
            ui.add_enabled_ui(can, |ui| {
                let draw = |painter: &egui::Painter, at, ink| step.draw(painter, at, ink);
                if theme::drawn_button(ui, step.name(), false, draw).clicked() {
                    self.go(step);
                }
            });
        }
    }

    /// The inside of the chip, in a panel.
    pub(crate) fn inside(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        let t = theme::of(ui);
        ui.set_max_height(size.y);
        glass.panel(ui, 16, 14, |ui| {
            ui.set_width(size.x - 28.0);
            ui.horizontal(|ui| {
                ui.set_height(28.0);
                let name = tr("Inside the chip", "Dentro do chip");
                ui.label(
                    egui::RichText::new(name)
                        .font(theme::bold(14.0))
                        .color(t.ink),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false).clicked() {
                        self.inside.open = false;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.set_height(STEPS);
                self.steps(ui);
            });
            ui.add_space(4.0);
            let tall = (size.y - 28.0 - 28.0 - STEPS - 4.0 - 12.0).max(60.0);
            egui::ScrollArea::vertical()
                .id_salt("inside")
                .max_height(tall)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    self.whereabouts(ui, t);
                    self.sections(ui, t);
                });
        });
    }

    /// Whether a section is open: as the person left it, or as it is of most
    /// use.
    fn is_open(&self, section: Section) -> bool {
        let usual = match section {
            Section::Variables | Section::Memory => true,
            // With no lines to go by, it goes by instructions.
            Section::Program => !self.sim.has_lines(),
            _ => false,
        };
        self.inside.sections[section as usize].unwrap_or(usual)
    }

    /// The title of a section, which opens and closes it, with a word on what
    /// is in it. Answers whether it is open.
    fn header(&mut self, ui: &mut Ui, section: Section, name: &str, word: &str) -> bool {
        let t = theme::of(ui);
        ui.add_space(3.0);
        let line = Stroke::new(1.0, t.rule);
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
        ui.painter().hline(rect.x_range(), rect.top(), line);
        let is_open = self.is_open(section);
        let ink = if response.hovered() { t.ink } else { t.ink_dim };
        let at = pos2(rect.left() + 4.0, rect.center().y + 1.0);
        let points = if is_open {
            vec![
                at + vec2(-3.5, -2.0),
                at + vec2(3.5, -2.0),
                at + vec2(0.0, 2.5),
            ]
        } else {
            vec![
                at + vec2(-2.0, -3.5),
                at + vec2(2.5, 0.0),
                at + vec2(-2.0, 3.5),
            ]
        };
        ui.painter()
            .add(Shape::convex_polygon(points, ink, Stroke::NONE));
        let title = ui.painter().text(
            pos2(rect.left() + 13.0, rect.center().y + 1.0),
            Align2::LEFT_CENTER,
            name,
            theme::bold(11.5),
            ink,
        );
        let job =
            LayoutJob::simple_singleline(word.to_owned(), FontId::monospace(10.5), t.ink_faint);
        let word = cut(ui, job, rect.right() - title.right() - 10.0);
        let at = pos2(
            rect.right() - word.size().x,
            rect.center().y + 1.0 - word.size().y / 2.0,
        );
        ui.painter().galley(at, word, t.ink_faint);
        if response.has_focus() {
            let ring = Stroke::new(2.0, t.accent);
            ui.painter()
                .rect_stroke(rect, 4.0, ring, StrokeKind::Inside);
        }
        response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_open, name));
        if response.clicked() {
            self.inside.sections[section as usize] = Some(!is_open);
        }
        is_open
    }

    /// Where the program is, and how it got there.
    fn whereabouts(&mut self, ui: &mut Ui, t: Tokens) {
        let Some(avr) = self.sim.chip() else {
            return;
        };
        let still = self.is_still();
        let standing = self.sim.standing().filter(|_| still);
        let line = tr("line", "linha");
        let place = standing.as_ref().map(|(level, _)| {
            let function = level.function.as_deref().unwrap_or("?");
            match level.line {
                Some(n) => format!("{line} {n} · {function}"),
                None => function.to_owned(),
            }
        });
        let (what, ink) = match (still, self.sim.debug.why, avr.is_asleep()) {
            (false, ..) => (tr("Running", "Rodando"), t.ok),
            (true, Some(Why::Breakpoint), _) => (tr("At a breakpoint", "Num breakpoint"), t.danger),
            (true, _, true) => (tr("Stopped, asleep", "Parado, dormindo"), t.warn),
            (true, ..) => (tr("Stopped", "Parado"), t.warn),
        };
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.5, ink);
            ui.label(
                egui::RichText::new(what)
                    .font(theme::medium(12.5))
                    .color(t.ink),
            );
            if let Some(place) = place {
                let place = egui::RichText::new(place).color(t.ink_dim).size(12.0);
                ui.add(egui::Label::new(place).truncate());
            }
        });
        let known = standing.as_ref().and_then(|(level, _)| level.line);
        let text = known.filter(|_| !self.code.is_edited()).and_then(|n| {
            let n = usize::try_from(n).ok()?.checked_sub(1)?;
            self.code.text.lines().nth(n)
        });
        if let Some(text) = text {
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
            ui.painter().rect_filled(rect, 6.0, t.inset);
            let job = LayoutJob::simple_singleline(
                text.trim().to_owned(),
                FontId::monospace(11.5),
                t.ink,
            );
            let shown = cut(ui, job, rect.width() - 16.0);
            let at = pos2(rect.left() + 8.0, rect.center().y - shown.size().y / 2.0);
            ui.painter().galley(at, shown, t.ink);
        }
        if let Some((_, Some(within))) = &standing {
            let inside = tr("inside", "dentro de");
            small(ui, &format!("{inside} {within}"), t.ink_dim);
        }
        let before = self.inside.before.as_ref().filter(|_| still);
        let pc = avr.program_counter();
        let next = avr.instruction(pc).0;
        let value = format!("{pc:#06x}  {next}");
        let changed = differs(&pc, before.map(Held::pc));
        pair(
            ui,
            tr("Next instruction", "Próxima instrução"),
            &value,
            changed,
        );
        let cycles = format!("{} · {:.6} s", thousands(avr.cycles()), self.sim.seconds());
        let name = tr("Cycles", "Ciclos");
        let response = pair(ui, name, &cycles, false);
        if let Some(before) = before {
            let since = avr.cycles() - before.cycles;
            let words = tr("cycles since the last stop", "ciclos desde a última parada");
            response.on_hover_text(format!("{} {words}", thousands(since)));
        }
        self.callers(ui, t, still);
        self.lines_note(ui, t);
    }

    /// The functions that wait for the one the program is in.
    fn callers(&mut self, ui: &mut Ui, t: Tokens, still: bool) {
        let (Some(map), Some(avr)) = (&self.sim.debug.map, self.sim.chip()) else {
            return;
        };
        let levels = debug::levels(map, avr);
        if !still || levels.len() < 2 {
            return;
        }
        small(ui, tr("Called from", "Chamado por"), t.ink_faint);
        let mut to = None;
        for level in &levels[1..] {
            let name = level.function.as_deref().unwrap_or("?");
            let place = match level.line {
                Some(n) => format!("{} {n}", tr("line", "linha")),
                None => format!("{:#06x}", level.at),
            };
            if pair(ui, name, &place, false).clicked() {
                to = level.line;
            }
        }
        if let Some(line) = to {
            self.code.bring(line);
        }
    }

    /// Why the source is not gone by line after line, when it is not.
    fn lines_note(&self, ui: &mut Ui, t: Tokens) {
        if self.sim.has_lines() {
            if self.code.is_edited() {
                small(
                    ui,
                    tr(
                        "The source was changed: build it to go by its lines.",
                        "O código mudou: compile para andar pelas linhas dele.",
                    ),
                    t.ink_faint,
                );
            }
            return;
        }
        ui.horizontal(|ui| {
            if self.code.is_finding_lines() {
                ui.add(egui::Spinner::new().size(11.0));
            }
            small(ui, self.code.why_no_lines(), t.ink_faint);
        });
    }

    /// All that opens and closes.
    fn sections(&mut self, ui: &mut Ui, t: Tokens) {
        let count = self.sim.debug.watched.len();
        let word = match count {
            0 => String::new(),
            1 => tr("1 watched", "1 observada").into(),
            n => format!("{n} {}", tr("watched", "observadas")),
        };
        if self.header(ui, Section::Variables, tr("Variables", "Variáveis"), &word) {
            self.variables(ui, t);
        }
        if self.header(ui, Section::Program, tr("Program", "Programa"), "") {
            self.instructions(ui, t);
        }
        if self.header(ui, Section::Memory, tr("Memory", "Memória"), "") {
            self.memory(ui, t);
        }
        // From here on the chip is only read. A copy of what it was goes
        // beside it, and the sections are drawn from the two.
        let still = self.is_still();
        let Some(avr) = self.sim.chip() else {
            return;
        };
        let sreg = debug::flags(Held::data(avr, 0x5f).unwrap_or(0));
        let sends = self.sim.built.serial.framing();
        let serial = if sends.sends || sends.listens {
            monitor::setting(&sends)
        } else {
            String::new()
        };
        if self.header(
            ui,
            Section::Registers,
            tr("Registers", "Registradores"),
            &sreg,
        ) {
            self.read(ui, still, registers);
        }
        if self.header(ui, Section::Ports, tr("Pins", "Pinos"), "") {
            self.read(ui, still, ports);
        }
        if self.header(ui, Section::Timers, "Timers", "") {
            self.read(ui, still, timers);
        }
        let name = tr("Converter and serial", "Conversor e serial");
        if self.header(ui, Section::Analog, name, &serial) {
            self.read(ui, still, converter);
            let (on, off) = (tr("on", "ligada"), tr("off", "desligada"));
            let told = |is_on| if is_on { on } else { off };
            pair(ui, tr("Sending", "Transmissão"), told(sends.sends), false);
            pair(ui, tr("Receiving", "Recepção"), told(sends.listens), false);
            if !serial.is_empty() {
                pair(ui, tr("Serial port", "Porta serial"), &serial, false);
            }
        }
        if self.header(ui, Section::Ram, tr("Bytes of the RAM", "Bytes da RAM"), "") {
            self.bytes(ui, t, 0);
        }
        if self.header(
            ui,
            Section::Eeprom,
            tr("Bytes of the EEPROM", "Bytes da EEPROM"),
            "",
        ) {
            self.bytes(ui, t, 1);
        }
        ui.add_space(4.0);
    }

    /// Draws something from the chip and from what it was at the stop before.
    fn read(&self, ui: &mut Ui, still: bool, draw: fn(&mut Ui, &Atmega328p, Option<&Image>)) {
        let before = self.inside.before.as_ref().filter(|_| still);
        if let Some(avr) = self.sim.chip() {
            draw(ui, avr, before);
        }
    }

    /// What is watched, and the variables there are.
    fn variables(&mut self, ui: &mut Ui, t: Tokens) {
        self.watching(ui, t);
        let still = self.is_still();
        let (Some(avr), Some(map)) = (self.sim.chip(), self.sim.debug.map.clone()) else {
            return;
        };
        let before = self.inside.before.as_ref().filter(|_| still);
        let libraries = self.inside.libraries;
        let mut watch = None;
        let shown = |v: &&Variable| v.mine || libraries;
        for variable in map.variables.iter().filter(shown) {
            let name = match &variable.of {
                Some(of) => format!("{of}::{}", variable.name),
                None => variable.name.clone(),
            };
            let value = variable.value(avr);
            let changed = differs(&value, before.map(|image| variable.value(image)));
            let response = pair(ui, &name, &value, changed);
            let response = response.on_hover_ui(|ui| {
                ui.label(theme::figure(
                    format!("{} {name}", variable.kind.name()),
                    11.5,
                    t.ink,
                ));
                small(
                    ui,
                    tr("Click to watch it", "Clique para observar"),
                    t.ink_faint,
                );
            });
            if response.clicked() {
                watch = Some(name);
            }
        }
        if let Some(name) = watch {
            self.watch_name(&name);
        }
        let others = map.variables.iter().filter(|v| !v.mine).count();
        if map.variables.len() == others {
            small(
                ui,
                tr(
                    "The program has no variable that stays in the memory.",
                    "O programa não tem variável que fique na memória.",
                ),
                t.ink_faint,
            );
        }
        if others > 0 {
            let words = if libraries {
                tr("Hide those of the libraries", "Esconder as das bibliotecas")
            } else {
                tr("Show those of the libraries", "Mostrar as das bibliotecas")
            };
            let text = egui::RichText::new(format!("{words} ({others})"));
            let text = egui::Label::new(text.small().color(t.accent)).sense(Sense::click());
            let link = ui.add(text).on_hover_cursor(egui::CursorIcon::PointingHand);
            if link.clicked() {
                self.inside.libraries = !libraries;
            }
        }
    }

    /// Adds something to what is watched, once.
    pub(crate) fn watch_name(&mut self, name: &str) {
        let watched = &mut self.sim.debug.watched;
        let name = name.trim();
        if name.is_empty() || watched.iter().any(|known| known == name) {
            return;
        }
        if watched.len() == WATCHES {
            watched.remove(0);
        }
        watched.push(name.to_owned());
    }

    /// The short list of what a person keeps an eye on.
    fn watching(&mut self, ui: &mut Ui, t: Tokens) {
        let still = self.is_still();
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
        ui.painter().rect_filled(rect, 7.0, t.inset);
        let hint = tr(
            "Watch: count, PORTB, r24, 0x100:16",
            "Observar: count, PORTB, r24, 0x100:16",
        );
        let edit = egui::TextEdit::singleline(&mut self.inside.typed)
            .hint_text(egui::RichText::new(hint).color(t.ink_faint))
            .font(FontId::monospace(11.5))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO);
        let edit = ui.put(rect.shrink2(vec2(8.0, 6.0)), edit);
        if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            let typed = std::mem::take(&mut self.inside.typed);
            self.watch_name(&typed);
            edit.request_focus();
        }
        if self.sim.debug.watched.is_empty() {
            return;
        }
        let before = self.inside.before.as_ref().filter(|_| still);
        let mut gone = None;
        for (n, name) in self.sim.debug.watched.iter().enumerate() {
            let map = self.sim.debug.map.as_deref();
            let Some(avr) = self.sim.chip() else {
                return;
            };
            let now = Reading::of(name, avr, map);
            let was = before.map(|image| Reading::of(name, image, map));
            let changed = differs(&now, was);
            let value = match now {
                Ok(reading) => reading.value,
                Err(Unread::Gone) => tr("only in registers", "só em registradores").into(),
                Err(Unread::Unknown) => tr("nothing of that name", "nada com esse nome").into(),
                Err(Unread::NoPart) => tr("it has no such part", "não tem essa parte").into(),
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (at, close) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                let ink = if close.hovered() { t.ink } else { t.ink_faint };
                let middle = Align2::CENTER_CENTER;
                ui.painter()
                    .text(at.center(), middle, icon::CLOSE, theme::icons(11.0), ink);
                let label = format!("{} {name}", tr("Stop watching", "Parar de observar"));
                close.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
                if close.on_hover_text(&label).clicked() {
                    gone = Some(n);
                }
                // A listing of bytes takes the lines it has.
                if value.contains('\n') {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(name).color(t.ink_dim).size(12.0));
                        for line in value.lines() {
                            pair(ui, "", line, changed);
                        }
                    });
                } else {
                    pair(ui, name, &value, changed);
                }
            });
        }
        if let Some(n) = gone {
            self.sim.debug.watched.remove(n);
        }
        theme::rule(ui);
    }

    /// The instructions around the next one. A click before one stops the
    /// program there.
    fn instructions(&mut self, ui: &mut Ui, t: Tokens) {
        if !self.is_still() {
            let text = tr(
                "Stop the program to see its instructions.",
                "Pare o programa para ver as instruções dele.",
            );
            small(ui, text, t.ink_faint);
            return;
        }
        let Some(avr) = self.sim.chip() else {
            return;
        };
        let pc = avr.program_counter();
        let map = self.sim.debug.map.as_deref();
        let label = |at: u16| {
            let map = map?;
            let n = map.labels.binary_search_by_key(&at, |(at, _)| *at).ok()?;
            Some(map.labels[n].1.as_str())
        };
        let mut toggled = None;
        let size = self.sim.opened.program.len() * 2;
        for (at, text) in around(avr, pc, size) {
            if let Some(name) = label(at) {
                let name = format!("{name}:");
                ui.label(theme::figure(name, 11.0, t.ink_faint));
            }
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 17.0), Sense::click());
            let is_stop = self.sim.debug.addresses.contains(&at);
            if at == pc {
                ui.painter().rect_filled(rect, 3.0, t.accent_soft);
            }
            let dot = pos2(rect.left() + 6.0, rect.center().y);
            if is_stop {
                ui.painter().circle_filled(dot, 4.0, t.danger);
            } else if response.hovered() {
                ui.painter()
                    .circle_stroke(dot, 3.5, Stroke::new(1.0, t.ink_faint));
            }
            let font = FontId::monospace(11.0);
            let middle = Align2::LEFT_CENTER;
            let place = pos2(rect.left() + 16.0, rect.center().y);
            let address = format!("{at:04x}");
            ui.painter()
                .text(place, middle, address, font.clone(), t.ink_faint);
            let line = map.and_then(|map| map.place(at).line);
            let room = rect.width() - 50.0 - 26.0;
            let job = LayoutJob::simple_singleline(text.clone(), font.clone(), t.ink);
            let shown = cut(ui, job, room);
            let place = pos2(rect.left() + 50.0, rect.center().y - shown.size().y / 2.0);
            ui.painter().galley(place, shown, t.ink);
            if let Some(line) = line {
                let place = pos2(rect.right(), rect.center().y);
                ui.painter()
                    .text(place, Align2::RIGHT_CENTER, line, font, t.ink_faint);
            }
            let name = format!("{at:#06x}: {text}");
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, true, is_stop, &name)
            });
            let how = if is_stop {
                tr(
                    "Click to no longer stop here",
                    "Clique para não parar mais aqui",
                )
            } else {
                tr("Click to stop before it", "Clique para parar antes dela")
            };
            if response.on_hover_text(how).clicked() {
                toggled = Some(at);
            }
        }
        if let Some(at) = toggled {
            let addresses = &mut self.sim.debug.addresses;
            if !addresses.remove(&at) {
                addresses.insert(at);
            }
            self.sim.arm();
        }
    }

    /// How much of the flash and of the RAM is taken, and by what.
    fn memory(&self, ui: &mut Ui, t: Tokens) {
        let Some(avr) = self.sim.chip() else {
            return;
        };
        let share = |part: f32, all: f32| part / all * 100.0;
        // Bytes of a chip with 32 K of them.
        #[allow(clippy::cast_precision_loss)]
        let size = |bytes: usize| bytes as f32;
        let flash = self.sim.opened.program.len() * 2;
        let value = format!("{flash} bytes · {:.0}%", share(size(flash), size(FLASH)));
        pair(
            ui,
            tr("Flash of the program", "Flash do programa"),
            &value,
            false,
        );
        let whole = size(FLASH);
        bar(ui, t, &[(0.0, size(flash) / whole, t.accent)]);

        let (now, most) = (
            chip::stack(avr.stack_pointer()),
            chip::stack(avr.deepest_stack()),
        );
        let ram = self.sim.debug.map.as_ref().map(|map| map.variables_end);
        let taken = ram.map(|end| end.saturating_sub(0x100));
        if let Some(taken) = taken {
            let value = format!("{taken} bytes · {:.0}%", share(f32::from(taken), 2_048.0));
            pair(
                ui,
                tr("RAM of the variables", "RAM das variáveis"),
                &value,
                false,
            );
        }
        let before = self.inside.before.as_ref().filter(|_| self.is_still());
        let changed = differs(&now, before.map(|image| chip::stack(image.word(0x5d))));
        let at_most = tr("at most", "no máximo");
        let value = format!("{now}, {at_most} {most}");
        let name = tr("RAM of the stack", "RAM da pilha");
        pair(ui, name, &value, changed).on_hover_text(tr(
            "Where functions leave what they come back to. If it meets the variables, the \
             program breaks.",
            "Onde as funções deixam para onde voltar. Se ela encontra as variáveis, o programa \
             quebra.",
        ));
        let part = |bytes: u16| f32::from(bytes) / 2_048.0;
        let mut parts = vec![
            (1.0 - part(most), 1.0, t.warn.gamma_multiply(0.45)),
            (1.0 - part(now), 1.0, t.warn),
        ];
        if let Some(taken) = taken {
            parts.push((0.0, part(taken), t.accent));
        }
        bar(ui, t, &parts);
        if let Some(end) = ram {
            let free = avr.deepest_stack().saturating_sub(end);
            let name = tr("Never used between the two", "Nunca usado entre as duas");
            pair(ui, name, &free.to_string(), false);
        }
    }

    /// The bytes of the RAM, or of the EEPROM, a page at a time.
    fn bytes(&mut self, ui: &mut Ui, t: Tokens, which: usize) {
        let (first, end) = if which == 0 {
            (0x100, DATA)
        } else {
            (0, 1_024)
        };
        let last = end - ROW * ROWS;
        let pointer = self.sim.chip().map_or(0, Atmega328p::stack_pointer);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let page = self.inside.pages[which];
            let mut to = None;
            let step = ROW * ROWS;
            let label = |ui: &mut Ui, words: &str, can: bool| {
                let words = egui::RichText::new(words).size(12.0);
                ui.add_enabled(can, egui::Button::new(words)).clicked()
            };
            if label(ui, "<", page > first) {
                to = Some(page.saturating_sub(step));
            }
            if label(ui, ">", page < last) {
                to = Some(page + step);
            }
            if which == 0 {
                if label(ui, tr("Variables", "Variáveis"), true) {
                    to = Some(first);
                }
                if label(ui, tr("Stack", "Pilha"), true) {
                    to = Some(pointer.saturating_add(1));
                }
                let edit = egui::TextEdit::singleline(&mut self.inside.address)
                    .hint_text("0x100")
                    .font(FontId::monospace(11.5))
                    .desired_width(48.0);
                let edit = ui.add(edit);
                if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    let typed = std::mem::take(&mut self.inside.address);
                    let typed = typed.trim().trim_start_matches("0x");
                    to = u16::from_str_radix(typed, 16).ok();
                }
            }
            if let Some(to) = to {
                self.inside.pages[which] = (to / ROW * ROW).clamp(first, last);
            }
        });
        let before = self.inside.before.as_ref().filter(|_| self.is_still());
        let Some(avr) = self.sim.chip() else {
            return;
        };
        let now = |at| {
            if which == 0 {
                Held::data(avr, at)
            } else {
                Held::eeprom(avr, at)
            }
        };
        let was = |at| {
            before.and_then(|image| {
                if which == 0 {
                    image.data(at)
                } else {
                    image.eeprom(at)
                }
            })
        };
        let from = self.inside.pages[which];
        let font = FontId::monospace(11.0);
        let plain = |ink| TextFormat::simple(font.clone(), ink);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for row in 0..ROWS {
                let at = from + row * ROW;
                let mut job = LayoutJob::default();
                job.append(&format!("{at:04x} "), 0.0, plain(t.ink_faint));
                let mut letters = String::new();
                for at in at..at + ROW {
                    let byte = now(at).unwrap_or(0);
                    let ink = if byte == 0 || byte == 0xff {
                        t.ink_faint
                    } else {
                        t.ink
                    };
                    let mut format = plain(ink);
                    if differs(&byte, was(at)) {
                        format = plain(t.ink);
                        format.background = t.accent_soft;
                    } else if which == 0 && at == pointer.saturating_add(1) {
                        // Where the stack begins, for now.
                        format.underline = Stroke::new(1.0, t.warn);
                    }
                    job.append(" ", 0.0, plain(t.ink));
                    job.append(&format!("{byte:02x}"), 0.0, format);
                    let is_text = (b' '..=b'~').contains(&byte);
                    letters.push(if is_text { char::from(byte) } else { '.' });
                }
                job.append(&format!("  {letters}"), 0.0, plain(t.ink_dim));
                ui.label(job);
            }
        });
    }
}

/// A number with its thousands apart.
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut told = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            // A thin space reads alike in every language.
            told.push('\u{202f}');
        }
        told.push(digit);
    }
    told
}

/// A bar with some of its length taken, in parts from 0 to 1.
fn bar(ui: &mut Ui, t: Tokens, parts: &[(f32, f32, Color32)]) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 3.0, t.inset);
    for (from, to, ink) in parts {
        if to <= from {
            continue;
        }
        let at = |part: f32| rect.left() + rect.width() * part.clamp(0.0, 1.0);
        // The least of it still shows.
        let (from, to) = (at(*from), at(*to));
        let part = Rect::from_min_max(
            pos2(from.min(rect.right() - 2.0), rect.top()),
            pos2(to.max(rect.left() + 2.0), rect.bottom()),
        );
        ui.painter().rect_filled(part, 3.0, *ink);
    }
    ui.add_space(2.0);
}

/// The instructions around an address, each with where it is.
///
/// `size` is how many bytes the program has: after them there is nothing to
/// see, unless it went there.
fn around(avr: &Atmega328p, pc: u16, size: usize) -> Vec<(u16, String)> {
    let size = u16::try_from(size).unwrap_or(u16::MAX);
    let end = if pc < size { size } else { 0x8000 };
    // An instruction takes one word or two, and backwards nothing tells which:
    // it begins where going forward gets to the address.
    let back = pc.saturating_sub(64);
    let mut starts = (back..=pc).step_by(2);
    let walk = |from: u16| {
        let mut all = Vec::new();
        let mut at = from;
        while at < pc {
            let (text, size) = avr.instruction(at);
            all.push((at, text));
            at += size;
        }
        (at == pc).then_some(all)
    };
    let before = starts.find_map(walk).unwrap_or_default();
    let skip = before.len().saturating_sub(BEFORE);
    let mut all: Vec<(u16, String)> = before.into_iter().skip(skip).collect();
    let mut at = pc;
    while all.len() < LINES && at < end {
        let (text, size) = avr.instruction(at);
        all.push((at, text));
        at += size;
    }
    all
}

/// What each flag says when it is set.
fn flag(letter: char) -> &'static str {
    match letter {
        'I' => tr("I: interrupts are let in", "I: interrupções liberadas"),
        'T' => tr("T: a bit kept aside", "T: um bit guardado"),
        'H' => tr(
            "H: carry out of the low half",
            "H: vai-um da metade de baixo",
        ),
        'S' => tr(
            "S: the result is less than zero",
            "S: o resultado é menor que zero",
        ),
        'V' => tr("V: the sign did not fit", "V: o sinal não coube"),
        'N' => tr("N: the highest bit is 1", "N: o bit mais alto é 1"),
        'Z' => tr("Z: the result is zero", "Z: o resultado é zero"),
        _ => tr("C: carry", "C: vai-um"),
    }
}

/// The status, the 32 registers, and the pairs that point.
fn registers(ui: &mut Ui, avr: &Atmega328p, before: Option<&Image>) {
    let t = theme::of(ui);
    let data = |at| Held::data(avr, at).unwrap_or(0);
    let was = |at| before.and_then(|image| image.data(at));
    let sp = avr.stack_pointer();
    let value = format!("{sp:#06x}");
    let changed = differs(&sp, before.map(|image| image.word(0x5d)));
    pair(
        ui,
        tr("Stack pointer", "Ponteiro da pilha"),
        &value,
        changed,
    );
    // The flags, each a square that is lit when it is set.
    let wide = ui.available_width() / 8.0;
    let sreg = data(0x5f);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (n, letter) in debug::FLAGS.chars().enumerate() {
            let (rect, response) = ui.allocate_exact_size(vec2(wide, 22.0), Sense::hover());
            let mask = 0x80_u8 >> n;
            let is_on = sreg & mask != 0;
            let changed = was(0x5f).is_some_and(|was| (was ^ sreg) & mask != 0);
            let square = rect.shrink2(vec2(2.0, 1.0));
            let fill = if is_on { t.accent } else { t.inset };
            ui.painter().rect_filled(square, 4.0, fill);
            if changed {
                let ring = Stroke::new(1.5, t.warn);
                ui.painter()
                    .rect_stroke(square, 4.0, ring, StrokeKind::Outside);
            }
            let ink = if is_on && !t.dark {
                Color32::WHITE
            } else {
                t.ink
            };
            let ink = if is_on { ink } else { t.ink_faint };
            let middle = Align2::CENTER_CENTER;
            ui.painter()
                .text(square.center(), middle, letter, theme::bold(11.0), ink);
            response.on_hover_text(flag(letter));
        }
    });
    ui.add_space(2.0);
    let wide = ui.available_width() / 4.0;
    for row in 0..8_u16 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for column in 0..4 {
                let n = row + 8 * column;
                let value = data(n);
                let (rect, response) = ui.allocate_exact_size(vec2(wide, 17.0), Sense::hover());
                let font = FontId::monospace(11.5);
                let (left, y) = (rect.left(), rect.center().y);
                let middle = Align2::LEFT_CENTER;
                let name = format!("r{n}");
                let ink = t.ink_faint;
                ui.painter()
                    .text(pos2(left, y), middle, &name, font.clone(), ink);
                let at = pos2(left + 28.0, y);
                let shown = format!("{value:02x}");
                let galley = ui.painter().layout_no_wrap(shown, font, t.ink);
                let place =
                    Rect::from_min_size(at - vec2(0.0, galley.size().y / 2.0), galley.size());
                if differs(&value, was(n)) {
                    mark(ui, t, place);
                }
                ui.painter().galley(place.min, galley, t.ink);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Label,
                        true,
                        format!("{name} {value:#04x}"),
                    )
                });
                response.on_hover_text(format!("{name} = {value} = 0b{value:08b}"));
            }
        });
    }
    for (name, at) in [("X  r27:r26", 26), ("Y  r29:r28", 28), ("Z  r31:r30", 30)] {
        let value = avr.word(at);
        let changed = differs(&value, before.map(|image| image.word(at)));
        pair(ui, name, &format!("{value:#06x}"), changed);
    }
}

/// The three ports, bit by bit, with the pin of the board over each.
fn ports(ui: &mut Ui, avr: &Atmega328p, before: Option<&Image>) {
    let t = theme::of(ui);
    let mono = FontId::monospace(10.5);
    let label = 40.0;
    let cell = (ui.available_width() - label) / 8.0;
    for (n, letter) in (0_u16..).zip(chip::PORTS) {
        let [pin, ddr, port] = chip::port(avr, n);
        let was = before.map(|image| chip::port(image, n));
        let rows = [
            (tr("Pin", "Pino").to_owned(), None),
            (format!("DDR{letter}"), Some((ddr, 1))),
            (format!("PORT{letter}"), Some((port, 2))),
            (format!("PIN{letter}"), Some((pin, 0))),
        ];
        for (name, value) in rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let (rect, _) = ui.allocate_exact_size(vec2(label, 17.0), Sense::hover());
                let at = rect.left_center();
                let (left, middle) = (Align2::LEFT_CENTER, Align2::CENTER_CENTER);
                ui.painter()
                    .text(at, left, &name, mono.clone(), t.ink_faint);
                for bit in (0..8_usize).rev() {
                    let (rect, response) = ui.allocate_exact_size(vec2(cell, 17.0), Sense::hover());
                    let on_board = chip::PINS[usize::from(n)][bit];
                    let Some((value, which)) = value else {
                        ui.painter().text(
                            rect.center(),
                            middle,
                            on_board,
                            theme::bold(10.5),
                            t.ink_dim,
                        );
                        continue;
                    };
                    if on_board.is_empty() {
                        // It has no pin on the board.
                        let ink = t.ink_faint.gamma_multiply(0.5);
                        ui.painter()
                            .text(rect.center(), middle, "–", mono.clone(), ink);
                        continue;
                    }
                    let is_on = value >> bit & 1 != 0;
                    if was.is_some_and(|was| (was[which] ^ value) >> bit & 1 != 0) {
                        mark(ui, t, rect.shrink2(vec2(7.0, 2.0)));
                    }
                    let ink = if is_on { t.ink } else { t.ink_faint };
                    let digit = if is_on { "1" } else { "0" };
                    ui.painter()
                        .text(rect.center(), middle, digit, mono.clone(), ink);
                    let is_out = ddr >> bit & 1 != 0;
                    let is_high = port >> bit & 1 != 0;
                    let does = match (is_out, is_high) {
                        (true, true) => tr("output, high", "saída, em nível alto"),
                        (true, false) => tr("output, low", "saída, em nível baixo"),
                        (false, true) => tr("input, pulled up", "entrada, com pull-up"),
                        (false, false) => tr("input", "entrada"),
                    };
                    response.on_hover_text(format!("P{letter}{bit} · {on_board}: {does}"));
                }
            });
        }
        ui.add_space(5.0);
    }
}

/// How the count of a timer goes, in a few words.
fn way(look: &TimerLook) -> String {
    let wave = match look.wave {
        Wave::Normal => tr("counts and wraps", "conta e dá a volta"),
        Wave::Ctc => tr("up to a match (CTC)", "até uma igualdade (CTC)"),
        Wave::FastPwm => "fast PWM",
        Wave::PhasePwm => tr("phase-correct PWM", "PWM de fase correta"),
    };
    match look.counts {
        Counts::Nothing => tr("stopped", "parado").into(),
        Counts::Cycles(by) => format!("{wave}, clk/{by}"),
        Counts::Edges { .. } => format!("{wave}, {}", tr("by its pin", "pelo pino")),
    }
}

fn timers(ui: &mut Ui, avr: &Atmega328p, before: Option<&Image>) {
    for (n, look) in avr.timers().iter().enumerate() {
        let was = before.map(|image| &image.timers[n]);
        let number = look.number;
        let set = was.is_some_and(|was| (was.wave, was.counts) != (look.wave, look.counts));
        pair(ui, &format!("Timer {number}"), &way(look), set);
        if look.counts == Counts::Nothing && look.count == 0 {
            continue;
        }
        let of = tr("of", "de");
        let value = format!("{} {of} {}", look.count, look.top);
        let changed = differs(&look.count, was.map(|was| was.count));
        let count = pair(ui, &format!("  TCNT{number}"), &value, changed);
        if let Some(rounds) = look.rounds {
            let times = tr("times around in a second", "voltas por segundo");
            count.on_hover_text(format!("{rounds:.1} {times}"));
        }
        for (output, name) in ['A', 'B'].into_iter().enumerate() {
            let made = &look.outputs[output];
            let pin = chip::OUTPUTS[n][output];
            let (compare, value) = match made.pulses {
                Some((hertz, duty)) => (
                    format!(
                        "  OCR{number}{name} = {} · {} {pin}",
                        made.compare,
                        tr("pin", "pino")
                    ),
                    format!("{} · {:.1}%", quantity(hertz, "Hz"), duty * 100.0),
                ),
                None => (format!("  OCR{number}{name}"), made.compare.to_string()),
            };
            let changed = was.is_some_and(|was| was.outputs[output] != *made);
            pair(ui, &compare, &value, changed);
        }
    }
}

fn converter(ui: &mut Ui, avr: &Atmega328p, before: Option<&Image>) {
    let look = avr.converter();
    let name = tr("Analog converter", "Conversor analógico");
    if !look.on {
        pair(ui, name, tr("off", "desligado"), false);
        return;
    }
    let value = if look.busy {
        tr("measuring", "medindo")
    } else {
        tr("on", "ligado")
    };
    pair(ui, name, value, false);
    let was = before.map(|image| image.converter);
    let input = format!(
        "{} {} {}",
        chip::input(look.input),
        tr("against", "contra"),
        chip::reference(look.reference)
    );
    let set = was.is_some_and(|was| (was.input, was.reference) != (look.input, look.reference));
    pair(ui, tr("It reads", "Ele lê"), &input, set);
    let full = match look.reference {
        3 => 1.1,
        _ => 5.0,
    };
    let volts = f64::from(look.value) / 1_024.0 * full;
    let value = format!("{} · {}", look.value, quantity(volts, "V"));
    let name = tr("Last result", "Último resultado");
    pair(
        ui,
        name,
        &value,
        differs(&look.value, was.map(|was| was.value)),
    );
}

// A test runner on a pull request may have no GPU, so what opens a window
// waits to be asked for.
#[cfg(test)]
mod tests {
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_engine_avr::parse_hex;

    use super::*;
    use crate::{
        app::tests::{picture, window},
        debug::tests::{C, SKETCH, line},
    };

    const WIDE: Vec2 = vec2(1360.0, 860.0);

    #[test]
    fn the_inside_of_the_chip_is_found_by_its_words() {
        use crate::palette::tests::{finds, found_ids as found};
        finds(&[("debugger", "inside"), ("depurador", "inside")]);
        // The steps come with it, after it.
        let steps = found("debugger").into_iter();
        assert_eq!(steps.filter(|id| id.starts_with("step")).count(), 4);
    }

    #[test]
    fn a_long_number_has_its_thousands_apart() {
        assert_eq!(thousands(7), "7");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000), "1\u{202f}000");
        assert_eq!(thousands(12_345_678), "12\u{202f}345\u{202f}678");
    }

    /// A window with this source on its bench, built as a person builds it.
    fn on(size: Vec2, theme: egui::Theme, code: &str) -> Harness<'static, App> {
        let mut harness = window(size, theme);
        harness.run_steps(4);
        let app = harness.state_mut();
        let (hex, _) = crate::firmware::compile(code).unwrap();
        let program = parse_hex(&hex).unwrap();
        let source = ("main.c".to_owned(), code.to_owned());
        app.github.came_with(&program, Some(source));
        let mut opened = app.sim.opened.clone();
        opened.program = program;
        app.exchange(opened);
        harness.run_steps(2);
        assert_eq!(harness.state().code.text, code);
        harness
    }

    /// Shows the inside of the chip, by its button.
    fn look(harness: &mut Harness<'static, App>) {
        let name = tr("Inside the chip (I)", "Dentro do chip (I)");
        harness.get_by_label(name).click();
        harness.run_steps(3);
        assert!(harness.state().inside.open);
    }

    /// Clicks on the first of that name: the steps are over the code and in
    /// the panel of the chip.
    fn click(harness: &mut Harness<'static, App>, name: &str) {
        let found = harness.get_all_by_label(name).next();
        found.unwrap().click();
        harness.run_steps(2);
    }

    /// Starts over from power-on, with the marks where they are.
    fn again(harness: &mut Harness<'static, App>) {
        let sim = &mut harness.state_mut().sim;
        sim.restart();
        sim.running = true;
    }

    /// Lets the window go on until the program stops.
    fn stops(harness: &mut Harness<'static, App>) -> Option<u32> {
        for _ in 0..400 {
            harness.run_steps(1);
            if !harness.state().sim.running {
                harness.run_steps(2);
                assert_eq!(harness.state().sim.error, None);
                return harness.state().line_now();
            }
        }
        panic!("it did not stop");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_program_with_no_source_shows_what_the_chip_holds_and_goes_by_instructions() {
        let mut harness = window(WIDE, egui::Theme::Dark);
        harness.run_steps(4);
        // Its source is not known, and nothing is compiled for it.
        let app = harness.state_mut();
        let mut opened = app.sim.opened.clone();
        // ldi r24, 0x20; out DDRB, r24; out PORTB, r24; inc r24; rjmp .-4
        opened.program = vec![0xe280, 0xb984, 0xb985, 0x9583, 0xcffe];
        app.exchange(opened);
        harness.run_steps(2);
        look(&mut harness);
        click(&mut harness, tr("Stop here (Space)", "Parar aqui (Espaço)"));
        assert!(!harness.state().sim.running);
        assert!(!harness.state().sim.has_lines());
        for name in [tr("Registers", "Registradores"), tr("Pins", "Pinos")] {
            click(&mut harness, name);
        }
        let held = |harness: &Harness<'static, App>, at: u16| {
            Held::data(harness.state().sim.chip().unwrap(), at).unwrap()
        };
        let before = held(&harness, 24);
        let cycles = harness.state().sim.chip().unwrap().cycles();
        for _ in 0..2 {
            click(&mut harness, Step::Instruction.name());
        }
        // Round the loop: one more in the register, two instructions later.
        assert_eq!(held(&harness, 24), before.wrapping_add(1));
        assert_eq!(harness.state().sim.chip().unwrap().cycles(), cycles + 3);
        let shown = format!("r24 {:#04x}", held(&harness, 24));
        assert!(harness.query_all_by_label(&shown).next().is_some());
        picture(&mut harness, "chip-hex-night.png");
        // A click before an instruction stops the program there.
        let at = harness.state().sim.chip().unwrap().program_counter();
        let text = harness.state().sim.chip().unwrap().instruction(at).0;
        click(&mut harness, &format!("{at:#06x}: {text}"));
        assert!(harness.state().sim.debug.addresses.contains(&at));
        click(&mut harness, tr("Go on (Space)", "Continuar (Espaço)"));
        stops(&mut harness);
        assert_eq!(harness.state().sim.debug.why, Some(Why::Breakpoint));
        assert_eq!(harness.state().sim.chip().unwrap().program_counter(), at);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_tools_keep_clear_of_the_clock_and_fold_where_there_is_no_room() {
        for wide in [
            1_444.0, 1_443.0, 1_360.0, 1_332.0, 1_331.0, 1_300.0, 1_299.0, 1_240.0, 1_239.0,
            1_050.0, 1_049.0, 1_000.0, 981.0,
        ] {
            let mut harness = window(vec2(wide, 760.0), egui::Theme::Light);
            // The clock is at its widest while it says the pace it goes at.
            harness.state_mut().sim.reached = Some(0.5);
            harness.run_steps(4);
            let panels = &harness.state().panels;
            let (transport, tools) = (panels[1], panels[2]);
            assert!(
                transport.right() < tools.left(),
                "{wide}: {transport:?} {tools:?}"
            );
            assert!(tools.right() <= wide, "{wide}: {tools:?}");
            let search = tr("Search everything (Ctrl+K)", "Buscar tudo (Ctrl+K)");
            let has_search = harness.query_by_label(search).is_some();
            assert_eq!(has_search, wide >= 1_050.0, "{wide}");
            let labels = tr("Labels (L)", "Legendas (L)");
            if wide > 1_239.0 {
                assert!(harness.query_by_label(labels).is_some());
                continue;
            }
            assert!(harness.query_by_label(labels).is_none());
            click(
                &mut harness,
                tr(
                    "More: what shows and is heard",
                    "Mais: o que aparece e se ouve",
                ),
            );
            let shown = harness.state().shown.labels;
            click(&mut harness, labels);
            assert_ne!(harness.state().shown.labels, shown);
            assert!(harness.query_by_label(search).is_some());
            // It stays, for the next one.
            assert!(harness.query_by_label(labels).is_some());
            picture(&mut harness, &format!("tools-{wide}.png"));
        }
        // On a phone all of it is there.
        let search = tr("Search everything (Ctrl+K)", "Buscar tudo (Ctrl+K)");
        for wide in [396.0, 390.0] {
            let mut harness = window(vec2(wide, 760.0), egui::Theme::Dark);
            harness.run_steps(4);
            let tools = harness.state().panels[2];
            assert!(tools.left() >= 8.0 && tools.right() <= wide, "{tools:?}");
            for name in [search, tr("Labels (L)", "Legendas (L)")] {
                assert!(tools.contains_rect(harness.get_by_label(name).rect()));
            }
            picture(&mut harness, &format!("tools-{wide}.png"));
        }
        // On a small one some of it is behind a button.
        let mut harness = window(vec2(360.0, 640.0), egui::Theme::Dark);
        harness.run_steps(4);
        let tools = harness.state().panels[2];
        assert!(tools.left() >= 8.0 && tools.right() <= 360.0, "{tools:?}");
        assert!(tools.contains_rect(harness.get_by_label(search).rect()));
        picture(&mut harness, "tools-360.png");
        let mut harness = window(vec2(320.0, 640.0), egui::Theme::Light);
        harness.run_steps(4);
        let tools = harness.state().panels[2];
        assert!(tools.left() >= 8.0 && tools.right() <= 320.0, "{tools:?}");
        assert!(tools.contains_rect(harness.get_by_label(search).rect()));
        assert!(
            harness
                .query_by_label(tr("Labels (L)", "Legendas (L)"))
                .is_none()
        );
        picture(&mut harness, "tools-320.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe, and avr-gcc or its container"]
    fn a_click_beside_a_line_stops_the_program_there() {
        let calls = line(C, "count = twice");
        for (size, theme, name) in [
            (WIDE, egui::Theme::Dark, "night"),
            (vec2(1000.0, 760.0), egui::Theme::Light, "1000"),
            (vec2(390.0, 760.0), egui::Theme::Light, "phone"),
        ] {
            let mut harness = on(size, theme, C);
            let is_narrow = size.x < crate::app::NARROW;
            click(&mut harness, tr("Files (F)", "Arquivos (F)"));
            harness.run_steps(6);
            if is_narrow {
                picture(&mut harness, "stop-phone-files.png");
            }
            let mark = format!("{} {calls}", tr("Stop at line", "Parar na linha"));
            click(&mut harness, &mark);
            assert_eq!(stops(&mut harness), Some(calls));
            assert!(harness.state().sim.debug.lines.contains(&calls));
            again(&mut harness);
            assert_eq!(stops(&mut harness), Some(calls));
            if !is_narrow {
                look(&mut harness);
                harness.state_mut().watch_name("where.x");
                harness.state_mut().watch_name("PORTB");
                harness.run_steps(1);
            }
            picture(&mut harness, &format!("stop-{name}.png"));

            // Over the call, by the button: the next line, with its value.
            click(&mut harness, Step::Over.name());
            assert_eq!(stops(&mut harness), Some(line(C, "hits[count")));
            let app = harness.state();
            let read = |name: &str| {
                let map = app.sim.debug.map.as_deref();
                Reading::of(name, app.sim.chip().unwrap(), map)
                    .unwrap()
                    .value
            };
            assert_eq!(read("count"), "1");
            picture(&mut harness, &format!("step-{name}.png"));

            // Written over, the marks go with their lines.
            let app = harness.state_mut();
            app.code.text = format!("// new\n{C}");
            app.code.moved(C);
            assert_eq!(app.code.marks.iter().collect::<Vec<_>>(), [&(calls + 1)]);
            assert_eq!(app.line_now(), None);
            harness.run_steps(2);
            // Until it is built, the program stops where it did.
            assert!(harness.state().sim.debug.lines.contains(&calls));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe, and arduino-cli or its container"]
    fn a_sketch_shows_its_variables_as_it_goes() {
        for (size, theme, name) in [
            (WIDE, egui::Theme::Light, "day"),
            (vec2(390.0, 760.0), egui::Theme::Dark, "phone"),
        ] {
            let mut harness = on(size, theme, SKETCH);
            look(&mut harness);
            harness.state_mut().toggle(line(SKETCH, "delay(10"));
            assert_eq!(stops(&mut harness), Some(line(SKETCH, "delay(10")));
            again(&mut harness);
            assert_eq!(stops(&mut harness), Some(line(SKETCH, "delay(10")));
            click(&mut harness, tr("Go on (Space)", "Continuar (Espaço)"));
            stops(&mut harness);
            harness.run_steps(2);
            // The value the code gave it, twice around: 40, 41, 43.
            assert!(harness.query_all_by_label("43").next().is_some());
            assert!(harness.query_all_by_label("\"hi\"").next().is_some());
            picture(&mut harness, &format!("chip-{name}.png"));
            if size == WIDE {
                let app = harness.state_mut();
                app.inside.sections = [Some(false); 9];
                app.inside.sections[Section::Registers as usize] = Some(true);
                app.inside.sections[Section::Ports as usize] = Some(true);
                app.inside.sections[Section::Timers as usize] = Some(true);
                harness.run_steps(2);
                picture(&mut harness, "chip-registers-day.png");
                let app = harness.state_mut();
                app.inside.sections = [Some(false); 9];
                app.inside.sections[Section::Memory as usize] = Some(true);
                app.inside.sections[Section::Analog as usize] = Some(true);
                app.inside.sections[Section::Ram as usize] = Some(true);
                harness.run_steps(2);
                picture(&mut harness, "chip-memory-day.png");
            }
        }
    }
}
