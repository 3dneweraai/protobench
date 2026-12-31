//! The panel that leads the hand: how far it is, what to take now, where each
//! leg of it goes, and what goes to the next one.
//!
//! The bench that shows is another one, as it is on a real table, which stands
//! in the place of the person's while it is drawn. Nothing of theirs changes.
//! Until all of it is built nothing on it has power, as on the table, and then
//! it runs: that is what the real one should do.

use std::fmt::Write as _;

use eframe::egui::{
    self, Align, Align2, Color32, Context, Id, Key, Layout, Modifiers, OpenUrl, Painter, Pos2,
    Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, text::LayoutJob,
    vec2,
};
use protobench_assembly::{Assembly, Stage, Step, What, Words};
use protobench_project::{Advice, Kind, Terminal, bands};
use protobench_view::{BAND_COLORS, Camera, Thing};

use super::{BACK, NEXT, bench, plugged, printer};
use crate::{
    Opened,
    app::{App, EDGE, INSPECTOR, NARROW},
    feature, keys, library,
    panels::portrait,
    sim::Sim,
    store,
    text::{self, Language, tr},
    theme::{self, FINGER, Glass, Tokens, icon},
};

/// The most the panel takes of the height of a phone, from below.
const SHARE: f32 = 0.47;
/// Between the edge of the panel and what is in it.
const MARGIN: f32 = 14.0;
/// How tall the buttons that go on and back are.
const BUTTON: f32 = 32.0;

/// How far a project is built is kept by this name.
const KEPT: &str = "assembly";

/// The panel, while it is open, and what is not on the bench because of it.
#[derive(Default)]
pub(super) struct Guide {
    pub(super) open: Option<Table>,
    pub(super) hidden: Vec<Thing>,
}

/// The table that is being built on.
pub(super) struct Table {
    /// The bench it is about.
    of: Opened,
    pub(super) assembly: Assembly,
    /// The same, as it is built, and what stands on the bench.
    sim: Sim,
    /// The step that is being done, from 0. As many as there are is with all
    /// of them done.
    pub(super) at: usize,
    /// Whether the renderer has it.
    is_drawn: bool,
    /// Whether the view is still to go to the step.
    to_see: bool,
    /// From where the bench was seen before.
    from: Option<Camera>,
    /// Where the panel was drawn last.
    panel: Rect,
    /// Whether what is built so far is being looked over with the real board,
    /// in the place of the words of the step.
    checks: bool,
}

/// What was asked of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Go(bool),
    First,
    Above,
    /// All of the steps, on paper.
    Page,
    /// To look it over with the real board, or back to the step.
    Check(bool),
    Close,
}

/// What tells one circuit from another where it is kept how far it is built:
/// all that is said of building it. Turning a knob changes nothing of that.
fn mark_of(assembly: &Assembly) -> u64 {
    let steps = assembly.steps().iter();
    let words = steps.map(|step| assembly.words(*step).text(0));
    // FNV-1a, which is the same on every computer.
    let start = 0xcbf2_9ce4_8422_2325_u64;
    words.fold(start, |mark, words| {
        words.bytes().fold(mark, |mark, byte| {
            (mark ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
    })
}

impl Table {
    fn new(of: &Opened, from: Option<Camera>) -> Result<Self, String> {
        let assembly = Assembly::new(&of.project);
        let sim = Sim::new(Opened {
            project: assembly.project().clone(),
            program: of.program.clone(),
        })?;
        let kept = store::load_text(KEPT);
        let kept = kept.as_deref().and_then(|kept| kept.split_once(' '));
        let kept = kept.filter(|(mark, _)| *mark == format!("{:016x}", mark_of(&assembly)));
        let at = kept.and_then(|(_, at)| at.parse().ok()).unwrap_or(0);
        let mut table = Self {
            of: of.clone(),
            at: 0,
            assembly,
            sim,
            is_drawn: false,
            to_see: true,
            from,
            panel: Rect::NOTHING,
            checks: false,
        };
        // One that was built to the end is built again from the start.
        table.go_to(if at < table.count() { at } else { 0 });
        Ok(table)
    }

    fn count(&self) -> usize {
        self.assembly.steps().len()
    }

    /// The step that is being done. `None` with all of them done.
    pub(super) fn step(&self) -> Option<Step> {
        self.assembly.steps().get(self.at).copied()
    }

    /// How many steps are done once this one is.
    fn with_this(&self) -> usize {
        (self.at + 1).min(self.count())
    }

    pub(super) fn go_to(&mut self, at: usize) {
        let was_done = self.step().is_none();
        self.at = at.min(self.count());
        self.to_see = true;
        self.checks = false;
        let is_done = self.step().is_none();
        if is_done != was_done {
            // From when the power comes on, and with nothing lit before that.
            self.sim.restart();
        }
        self.sim.running = is_done;
    }

    fn keep(&self) {
        let text = format!("{:016x} {}", mark_of(&self.assembly), self.at);
        store::save_text(KEPT, &text);
    }
}

/// How large the panel is at most, in a window like this.
pub(super) fn room(whole: Rect) -> Vec2 {
    if whole.width() < NARROW {
        vec2(whole.width() - 2.0 * EDGE, whole.height() * SHARE)
    } else {
        vec2(INSPECTOR, whole.height() - 2.0 * EDGE)
    }
}

impl App {
    /// Whether the project is being built, step by step.
    pub(super) fn is_building(&self) -> bool {
        self.states.get::<Guide>().open.is_some()
    }

    /// Whether what is built of it is being looked over with the real board.
    pub(crate) fn is_checking(&self) -> bool {
        let table = self.states.get::<Guide>().open.as_ref();
        table.is_some_and(|table| table.checks)
    }

    /// The button that begins it, in the panel beside the bench.
    pub(crate) fn assembly_button(&mut self, ui: &mut Ui) {
        let project = &self.sim.opened.project;
        if project.parts.is_empty() && project.wires.is_empty() {
            return;
        }
        let ink = theme::of(ui).ink;
        let name = tr("Build it for real", "Montar de verdade");
        ui.add_space(5.0);
        let button = theme::button_as_tall(ui, FINGER, name, ink, plugged);
        let more = tr(
            "Step by step, on a real breadboard (D)",
            "Passo a passo, numa protoboard de verdade (D)",
        );
        if button.on_hover_text(more).clicked() {
            self.open_assembly();
        }
    }

    /// Begins, or goes on from where it was left.
    pub(super) fn open_assembly(&mut self) {
        let from = self.flight.or(self.camera);
        let table = match Table::new(&self.sim.opened, from) {
            Ok(table) => table,
            Err(why) => {
                self.tell(&why);
                return;
            }
        };
        self.stop_choosing();
        self.clear_the_bench();
        (self.carry, self.grabbed, self.held) = (None, None, None);
        self.pointed = None;
        self.renderer.set_ghost(&self.gpu.device, None);
        self.said = None;
        self.states.get_mut::<Guide>().open = Some(table);
    }

    /// Leaves it, with the bench as it was. How far it is stays kept.
    fn close_assembly(&mut self) {
        if let Some(table) = self.states.get_mut::<Guide>().open.take() {
            self.held = None;
            self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
            self.history.was_drawn();
            self.flight = table.from.or(self.flight);
        }
    }

    /// With no account there is no bench to be built from.
    pub(super) fn assembly_watch(&mut self, _: &Context) {
        if self.is_building() && self.github.account.is_none() {
            self.close_assembly();
        }
    }

    /// To the next step, or to the one before.
    pub(super) fn go_on_building(&mut self, is_on: bool) {
        if let Some(table) = &mut self.states.get_mut::<Guide>().open {
            let at = if is_on {
                table.at + 1
            } else {
                table.at.saturating_sub(1)
            };
            table.go_to(at);
            table.keep();
        }
    }

    /// Shows the bench as far as it is built, and the panel, in the place of
    /// all else. Whether it is open.
    pub(super) fn assembly_frame(&mut self, ui: &mut Ui) -> bool {
        let Some(mut table) = self.states.get_mut::<Guide>().open.take() else {
            return false;
        };
        let ctx = ui.ctx().clone();
        if table.of != self.sim.opened {
            // An assistant or a file changed the bench under it. The same
            // circuit, with a knob turned, goes on where it was.
            if let Ok(new) = Table::new(&self.sim.opened, table.from) {
                table = new;
            } else {
                self.states.get_mut::<Guide>().open = Some(table);
                self.close_assembly();
                return false;
            }
        }
        let mut asked = None;
        // A report that is being asked about has the keys.
        if !self.offers.is_asking() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            asked = Some(Asked::Close);
        }
        for (id, what) in [
            (NEXT, Asked::Go(true)),
            (BACK, Asked::Go(false)),
            ("from above", Asked::Above),
        ] {
            if keys::is_pressed(self, &ctx, id) {
                asked = Some(what);
            }
        }

        let hidden = bench::not_yet(&table.assembly, table.at);
        std::mem::swap(&mut self.sim, &mut table.sim);
        self.history.stand_in(true);
        self.states.get_mut::<Guide>().hidden = hidden;
        if !table.is_drawn {
            table.is_drawn = true;
            self.held = None;
            self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
        }
        self.whole_rect = ui.max_rect();
        if asked == Some(Asked::Above) {
            self.toggle_above();
            table.to_see = true;
        }
        let whole = self.view_of_step(table.step());
        if table.to_see {
            table.to_see = false;
            self.flight = Some(whole);
        }
        self.sim.hold(self.held);
        self.sim.frame(f64::from(ui.input(|i| i.stable_dt)));
        self.play();
        let runs = self.sim.running && self.sim.error.is_none();
        let glass = if let Some(step) = table.step() {
            let glass = self.look_around(ui, whole);
            if !self.not_built_yet().contains(&Thing::Breadboard) {
                self.names_of_holes(ui, false);
            }
            self.beside_the_panel(table.panel);
            self.mark_step(ui, &table.assembly, step);
            glass
        } else {
            self.look(ui).0
        };
        // What the board said of it is told on the bench too.
        let so_far = table.assembly.built(table.with_this());
        self.selftest_marks(ui, Vec::new(), Some(&so_far));
        std::mem::swap(&mut self.sim, &mut table.sim);
        self.history.stand_in(false);
        self.states.get_mut::<Guide>().hidden.clear();

        let (clicked, panel) = self.assembly_panel(ui, glass, &table);
        table.panel = panel;
        if let Some(Asked::Check(checks)) = clicked {
            table.checks = checks;
        }
        self.beside_the_panel(panel);
        asked = clicked.or(asked);
        if asked == Some(Asked::First) {
            table.go_to(0);
            table.keep();
        }
        // From the panel it is done before the next frame is drawn.
        if clicked == Some(Asked::Above) {
            self.toggle_above();
            table.to_see = true;
        }
        self.states.get_mut::<Guide>().open = Some(table);
        match asked {
            Some(Asked::Go(is_on)) => self.go_on_building(is_on),
            Some(Asked::Close) => self.close_assembly(),
            Some(Asked::Page) => self.page_to_print(&ctx),
            Some(Asked::First | Asked::Above | Asked::Check(_)) | None => {}
        }
        if runs || asked.is_some() {
            ctx.request_repaint();
        }
        true
    }

    /// Keeps all of the steps as a page, and opens it where it can be printed.
    fn page_to_print(&mut self, ctx: &Context) {
        let language = usize::from(text::language() == Language::Portuguese);
        let project = &self.sim.opened.project;
        let page = Assembly::new(project).page(project, language);
        let word = tr("step-by-step", "passo-a-passo");
        let name = format!("{}-{word}", protobench_publish::slug(&project.name));
        let folder = self.folder_to_keep_in();
        let kept = self.save_file(&name, "html", page.as_bytes(), folder.as_deref());
        if let Some(path) = kept {
            ctx.open_url(OpenUrl::new_tab(address_of(&path)));
        }
        // It is said in the panel, long enough to be read there.
        if let Some((_, until)) = &mut self.said {
            *until = self.now + 12.0;
        }
    }

    /// Beside the bench, and from below on a phone.
    fn assembly_panel(&mut self, ui: &Ui, glass: Glass, table: &Table) -> (Option<Asked>, Rect) {
        /// What it is called and how far it is, and the air under that.
        const HEAD: f32 = FINGER + 34.0 + 16.0;
        let whole = ui.max_rect();
        let is_narrow = whole.width() < NARROW;
        let size = room(whole);
        let (corner, by) = if is_narrow {
            (Align2::CENTER_BOTTOM, vec2(0.0, -EDGE))
        } else {
            (Align2::RIGHT_TOP, vec2(-EDGE, EDGE))
        };
        let foot = BUTTON + 10.0;
        let area = egui::Area::new(Id::unique("assembly")).anchor(corner, by);
        let shown = area.show(ui.ctx(), |ui| {
            ui.set_max_height(size.y);
            glass.panel(ui, 16, 14, |ui| {
                ui.set_width(size.x - 2.0 * MARGIN);
                ui.spacing_mut().item_spacing.y = 8.0;
                let mut asked = self.assembly_heading(ui, table);
                how_far(ui, table);
                let tall = (size.y - 2.0 * MARGIN - HEAD - foot).max(60.0);
                // Each step begins at its top.
                let name = format!("assembly {} {}", table.at, table.checks);
                let check = glass.scroll(ui, &name, tall, |ui| {
                    if table.checks {
                        self.look_it_over(ui, table);
                        return None;
                    }
                    match table.step() {
                        Some(step) => self.assembly_step(ui, &table.assembly, step),
                        None => all_done(ui),
                    }
                    let check = can_be_asked(ui, table);
                    let page = on_paper(ui, table);
                    check.or(page)
                });
                asked = check.or(asked);
                if let Some((text, _)) = &self.said {
                    line(ui, text, theme::of(ui).ok);
                }
                ui.add_space(2.0);
                asked = go_on(ui, table).or(asked);
                asked
            })
        });
        (shown.inner, shown.response.rect)
    }

    /// What it is called, how it is seen, and what closes it.
    fn assembly_heading(&self, ui: &mut Ui, table: &Table) -> Option<Asked> {
        let t = theme::of(ui);
        let mut asked = None;
        ui.horizontal(|ui| {
            ui.set_height(FINGER);
            let title = RichText::new(tr("Build it for real", "Montar de verdade"));
            ui.label(title.font(theme::bold(14.0)).color(t.ink));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let close = tr("Close (Esc)", "Fechar (Esc)");
                let button =
                    theme::drawn_button_of(ui, FINGER, close, false, |painter, at, ink| {
                        sign(painter, at, icon::CLOSE, ink);
                    });
                if button.clicked() {
                    asked = Some(Asked::Close);
                }
                if let Some(action) = feature::action("from above") {
                    let name = tr("From above (T)", "Vista de cima (T)");
                    let is_on = self.is_above();
                    let draw = |painter: &Painter, at, ink| action.sign.paint(painter, at, ink);
                    if theme::drawn_button_of(ui, FINGER, name, is_on, draw).clicked() {
                        asked = Some(Asked::Above);
                    }
                }
                if table.at > 0 {
                    let first = tr("Back to the first step", "Voltar pro primeiro passo");
                    let button =
                        theme::drawn_button_of(ui, FINGER, first, false, |painter, at, ink| {
                            sign(painter, at, icon::RESTART, ink);
                        });
                    if button.clicked() {
                        asked = Some(Asked::First);
                    }
                }
            });
        });
        asked
    }

    /// What to take in hand now, and where it goes.
    fn assembly_step(&self, ui: &mut Ui, assembly: &Assembly, step: Step) {
        let t = theme::of(ui);
        ui.spacing_mut().item_spacing.y = 8.0;
        let words = assembly.words(step);
        self.taken_in_hand(ui, assembly, step, &words);
        let project = assembly.project();
        if let What::Part(n) = step.what
            && let Some(ohms) = banded(project.parts[n].kind)
        {
            resistor(ui, t, ohms);
        }
        let color = match step.what {
            What::Wire(n) => Color32::from_hex(&project.wires[n].color).ok(),
            _ => None,
        };
        where_it_goes(ui, t, assembly, step, color);
        for note in &words.notes {
            let text = text::of(note.text.clone());
            if note.is_care {
                care(ui, t, &text);
            } else {
                line(ui, &text, t.ink_dim);
            }
        }
    }

    /// Whether what is on the table is right, asked of the real board.
    fn look_it_over(&mut self, ui: &mut Ui, table: &Table) {
        let t = theme::of(ui);
        ui.spacing_mut().item_spacing.y = 6.0;
        let title = RichText::new(so_far(table)).font(theme::bold(15.0));
        ui.label(title.color(t.ink));
        let is_done = table.step().is_none();
        line(
            ui,
            if is_done {
                tr(
                    "Put the USB cable in. A small program feels what gets to the pins of the \
                     board, for some seconds, and then the one of the project goes there.",
                    "Ligue o cabo USB. Um programinha sente o que chega nos pinos da placa, por \
                     alguns segundos, e depois o do projeto vai pra lá.",
                )
            } else {
                tr(
                    "With this step done, put the USB cable in only for this. A small program \
                     feels what gets to the pins of the board, for some seconds. Take the cable \
                     out before you go on.",
                    "Com este passo já feito, ligue o cabo USB só pra isto. Um programinha sente \
                     o que chega nos pinos da placa, por alguns segundos. Tire o cabo antes de \
                     continuar.",
                )
            },
            t.ink_dim,
        );
        if let Some(port) = self.board_pick(ui, t) {
            let so_far = Opened {
                project: table.assembly.built(table.with_this()),
                program: table.of.program.clone(),
            };
            ui.add_space(2.0);
            self.selftest_so_far(ui, &so_far, &port.name);
        }
    }

    /// Its picture, what it is, and what the project calls it.
    fn taken_in_hand(&self, ui: &mut Ui, assembly: &Assembly, step: Step, words: &Words) {
        const PLATE: f32 = 46.0;
        let t = theme::of(ui);
        let wide = ui.available_width();
        let room = wide - PLATE - 12.0;
        let title = text::of(words.title.clone());
        let painter = ui.painter().clone();
        let lay = |text: &str, font, ink| painter.layout(text.to_owned(), font, ink, room);
        let name = words.name.as_deref().filter(|name| !name.is_empty());
        let name = name.map(|name| lay(name, theme::regular(12.0), t.ink_dim));
        let shown = lay(&title, theme::bold(15.0), t.ink);
        let under = name.as_ref().map_or(0.0, |name| name.size().y + 1.0);
        let words = shown.size().y + under;
        let tall = words.max(PLATE);
        let (rect, response) = ui.allocate_exact_size(vec2(wide, tall), Sense::hover());
        let plate = Rect::from_min_size(rect.min, Vec2::splat(PLATE));
        painter.rect_filled(plate, 10.0, t.inset);
        match step.what {
            What::Part(n) => {
                let picture = library::picture_of(assembly.project().parts[n].kind);
                let (id, at) = (self.portraits[picture], plate.shrink(1.0));
                portrait(&painter, id, at, Color32::WHITE);
            }
            What::Wire(n) => {
                let color = Color32::from_hex(&assembly.project().wires[n].color);
                wire(&painter, plate, color.unwrap_or(t.ink));
            }
            What::Board => crate::inspect::drawn_chip(&painter, plate.center(), t.ink),
            What::Breadboard => crate::bench::board(&painter, plate.center(), t.ink),
            What::Cable => cable(&painter, plate.center(), t.ink),
        }
        let at = pos2(plate.right() + 12.0, rect.center().y - words / 2.0);
        let below = at + vec2(0.0, shown.size().y + 1.0);
        painter.galley(at, shown, t.ink);
        if let Some(name) = name {
            painter.galley(below, name, t.ink_dim);
        }
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, &title));
    }
}

/// What is being done, and which step it is of how many: a bar in as many
/// pieces as there are stages.
fn how_far(ui: &mut Ui, table: &Table) {
    /// Between two stages.
    const GAP: f32 = 3.0;
    let t = theme::of(ui);
    let (at, count) = (table.at, table.count());
    let steps = table.assembly.steps();
    let stage = table.step().map(|step| {
        let [english, portuguese] = step.stage.title();
        tr(english, portuguese)
    });
    let stage = stage.unwrap_or(tr("All of it is built", "Tudo montado"));
    let number = (at + 1).min(count);
    let told = format!("{number} {} {count}", tr("of", "de"));
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let painter = ui.painter();
    let (left, right) = (rect.left_top(), rect.right_top());
    painter.text(
        left,
        Align2::LEFT_TOP,
        stage,
        theme::medium(12.0),
        t.ink_dim,
    );
    painter.text(right, Align2::RIGHT_TOP, &told, theme::bold(12.5), t.ink);

    let mut stages: Vec<(Stage, usize)> = Vec::new();
    for step in steps {
        match stages.last_mut() {
            Some((stage, count)) if *stage == step.stage => *count += 1,
            _ => stages.push((step.stage, 1)),
        }
    }
    let many = |n: usize| u16::try_from(n).map_or(1.0, f32::from);
    let gaps = GAP * many(stages.len().saturating_sub(1));
    let one = (rect.width() - gaps) / many(count.max(1));
    let (mut x, mut before) = (rect.left(), 0);
    let line = rect.bottom() - 4.0..=rect.bottom();
    for (_, long) in stages {
        let piece = Rect::from_x_y_ranges(x..=x + one * many(long), line.clone());
        painter.rect_filled(piece, 2.0, t.rule_strong);
        // The step of now is not done yet, and its place is there.
        let done = at.saturating_sub(before).min(long);
        if done > 0 {
            let mut full = piece;
            full.max.x = full.min.x + one * many(done);
            painter.rect_filled(full, 2.0, t.accent);
        }
        if (before..before + long).contains(&at) {
            let start = piece.min.x + one * many(at - before);
            let now = Rect::from_x_y_ranges(start..=start + one, line.clone());
            painter.rect_filled(now, 2.0, t.accent.gamma_multiply(0.45));
        }
        x = piece.max.x + GAP;
        before += long;
    }
    let label = format!("{stage}, {told}");
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, &label));
}

/// Where each leg goes, or each end of a wire, one under the other: for a
/// wire, tied by its color.
fn where_it_goes(ui: &mut Ui, t: Tokens, assembly: &Assembly, step: Step, wire: Option<Color32>) {
    let places = bench::places(assembly, step);
    if places.is_empty() {
        return;
    }
    let spots = assembly.words(step).spots;
    // A chip has many legs, all in holes: the letter and the number do.
    let is_many = places.len() > 4;
    let mut lines = Vec::new();
    for (leg, at) in &places {
        if is_many && matches!(at, Terminal::Hole { .. }) {
            lines.push((at.to_string(), leg.clone()));
            continue;
        }
        // Those of a button that are not in the words are holes too.
        let words = spots.iter().find(|spot| spot.at == *at);
        let words = words.map_or_else(
            || format!("{} {at}", tr("hole", "furo")),
            |spot| text::of(spot.words.clone()),
        );
        lines.push((words, leg.clone()));
    }
    let columns: u8 = if is_many { 2 } else { 1 };
    let wide = ui.available_width() / f32::from(columns);
    let mut dots: Vec<Pos2> = Vec::new();
    let rows = lines.chunks(usize::from(columns));
    let area = ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        for row in rows {
            ui.horizontal(|ui| {
                for (place, leg) in row {
                    dots.push(spot(ui, t, place, leg.as_deref(), wide));
                }
            });
        }
    });
    let painter = ui.painter_at(area.response.rect.expand(4.0));
    if let (Some(color), [first, .., last]) = (wire, &dots[..]) {
        painter.line_segment([*first, *last], Stroke::new(5.0, t.rule_strong));
        painter.line_segment([*first, *last], Stroke::new(3.6, color));
    }
    for dot in dots {
        painter.circle_filled(dot, 5.0, t.surface);
        painter.circle_stroke(dot, 4.4, Stroke::new(2.0, t.accent));
    }
}

/// One of them. Answers where its dot goes.
fn spot(ui: &mut Ui, t: Tokens, place: &str, leg: Option<&str>, wide: f32) -> Pos2 {
    const GUTTER: f32 = 20.0;
    let mut job = LayoutJob::default();
    let mut add = |text: &str, font, color| {
        let format = egui::TextFormat {
            font_id: font,
            color,
            valign: Align::Center,
            ..Default::default()
        };
        job.append(text, 0.0, format);
    };
    add(place, theme::medium(13.5), t.ink);
    if let Some(leg) = leg {
        add(&format!("   {leg}"), theme::regular(12.0), t.ink_dim);
    }
    job.wrap.max_width = wide - GUTTER - 6.0;
    let text = ui.painter().layout_job(job);
    let size = vec2(wide, text.size().y.max(18.0) + 6.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let at = pos2(rect.left() + GUTTER, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, t.ink);
    let label = leg.map_or_else(|| place.to_owned(), |leg| format!("{leg}: {place}"));
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, &label));
    pos2(rect.left() + 7.0, rect.center().y)
}

/// The value a part is told from others by the bands of.
fn banded(kind: Kind) -> Option<f64> {
    let mut notes = kind.package().assembly.iter();
    let name = notes.find_map(|note| match note {
        Advice::Bands(name) => Some(name),
        _ => None,
    })?;
    let mut settings = kind.settings().into_iter();
    settings.find_map(|(known, at)| (known == name).then_some(at))
}

/// A resistor with the bands of its value, to be told from the others.
fn resistor(ui: &mut Ui, t: Tokens, ohms: f64) {
    /// The color of the last band, among all of them.
    const GOLD: usize = 10;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let painter = ui.painter();
    let middle = rect.center();
    let lead = [
        pos2(middle.x - 100.0, middle.y),
        pos2(middle.x + 100.0, middle.y),
    ];
    painter.line_segment(lead, Stroke::new(3.0, Color32::from_rgb(150, 152, 156)));
    let body = Rect::from_center_size(middle, vec2(124.0, 28.0));
    let clay = Color32::from_rgb(228, 206, 166);
    painter.rect_filled(body, 12.0, clay);
    let ([a, b], times) = bands::<2>(ohms);
    // The last one says how exact it is, and is apart from the others.
    for (at, band) in [(-38.0, a), (-20.0, b), (-2.0, times), (36.0, GOLD)] {
        let [_, red, green, blue] = BAND_COLORS[band].to_be_bytes();
        let color = Color32::from_rgb(red, green, blue);
        let band = Rect::from_center_size(middle + vec2(at, 0.0), vec2(9.0, 28.0));
        painter.rect_filled(band, 0.0, color);
    }
    painter.rect_stroke(
        body,
        12.0,
        Stroke::new(1.0, t.rule_strong),
        StrokeKind::Outside,
    );
}

/// A wire bent as it is on the bench, on a plate.
fn wire(painter: &Painter, plate: Rect, color: Color32) {
    let (left, right) = (plate.left() + 10.0, plate.right() - 10.0);
    let (low, high) = (plate.bottom() - 11.0, plate.top() + 9.0);
    let bend = egui::epaint::CubicBezierShape::from_points_stroke(
        [
            pos2(left, low),
            pos2(left, high),
            pos2(right, high),
            pos2(right, low),
        ],
        false,
        Color32::TRANSPARENT,
        Stroke::new(4.0, color),
    );
    let bend: Shape = bend.into();
    painter.add(bend);
    for x in [left, right] {
        let tip = Rect::from_center_size(pos2(x, low + 1.0), vec2(5.0, 6.0));
        painter.rect_filled(tip, 1.0, Color32::from_gray(70));
    }
}

/// The end of a USB cable.
fn cable(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.6, ink);
    let plug = Rect::from_min_max(at(-5.0, -11.0), at(5.0, -3.0));
    painter.rect_stroke(plug, 1.0, stroke, StrokeKind::Middle);
    let grip = Rect::from_min_max(at(-7.0, -3.0), at(7.0, 7.0));
    painter.rect_filled(grip, 2.0, ink);
    painter.line_segment([at(0.0, 7.0), at(0.0, 13.0)], stroke);
}

/// What is asked of the real board, by how much is built.
fn so_far(table: &Table) -> &'static str {
    if table.step().is_some() {
        tr("Is it right so far?", "Está certo até aqui?")
    } else {
        tr("Is it built right?", "Está montado certo?")
    }
}

/// The button that asks it of the real board, once there is something on its
/// pins for it to feel.
fn can_be_asked(ui: &mut Ui, table: &Table) -> Option<Asked> {
    if !bench::is_felt(&table.assembly, table.with_this()) {
        return None;
    }
    let t = theme::of(ui);
    ui.add_space(2.0);
    let button = theme::button_as_tall(ui, FINGER, so_far(table), t.ink, |painter, at, ink| {
        sign(painter, at, icon::WIRE, ink);
    });
    let about = tr(
        "The real board, on the cable, feels what is wired to it",
        "A placa de verdade, no cabo, sente o que está ligado nela",
    );
    let button = button.on_hover_text(about);
    button.clicked().then_some(Asked::Check(true))
}

/// The button that has the steps on paper: before the first of them, and once
/// they are done.
fn on_paper(ui: &mut Ui, table: &Table) -> Option<Asked> {
    if table.at > 0 && table.step().is_some() {
        return None;
    }
    let t = theme::of(ui);
    let name = tr("Page to print", "Página para imprimir");
    let button = theme::button_as_tall(ui, FINGER, name, t.ink, printer);
    let about = tr(
        "Every step with its picture, for paper or for a phone",
        "Cada passo com a sua figura, para o papel ou para o celular",
    );
    let button = button.on_hover_text(about);
    button.clicked().then_some(Asked::Page)
}

/// With nothing left to do.
fn all_done(ui: &mut Ui) {
    let t = theme::of(ui);
    ui.spacing_mut().item_spacing.y = 8.0;
    let title = RichText::new(tr("It is all built", "Está tudo montado"));
    ui.label(title.font(theme::bold(15.0)).color(t.ink));
    line(
        ui,
        tr(
            "With the cable in and the program on the board, it does what the bench beside \
             this shows: here it is running now.",
            "Com o cabo ligado e o programa na placa, ele faz o que aparece na bancada aqui do \
             lado: ela já está rodando.",
        ),
        t.ink_dim,
    );
}

/// The two buttons that lead from step to step.
fn go_on(ui: &mut Ui, table: &Table) -> Option<Asked> {
    let t = theme::of(ui);
    let mut asked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if table.checks {
            // It takes the place of the one that goes a step back.
            let back = tr("Back", "Voltar");
            let button = theme::button_as_tall(ui, BUTTON, back, t.ink, arrow);
            let about = tr("Back to the step", "Voltar pro passo");
            if button.on_hover_text(about).clicked() {
                asked = Some(Asked::Check(false));
            }
        } else {
            ui.add_enabled_ui(table.at > 0, |ui| {
                let ink = if table.at > 0 { t.ink } else { t.ink_faint };
                let back = tr("Back", "Voltar");
                let button = theme::button_as_tall(ui, BUTTON, back, ink, |painter, at, ink| {
                    arrow(painter, at, ink);
                });
                let button = button.on_hover_text(tr("Key ←", "Tecla ←"));
                if button.clicked() {
                    asked = Some(Asked::Go(false));
                }
            });
        }
        let wide = ui.available_width();
        let Some(step) = table.step() else {
            let done = tr("Finish", "Concluir");
            if theme::main_button_drawn(ui, done, wide, |_, _, _| {}).clicked() {
                asked = Some(Asked::Close);
            }
            return;
        };
        let next = match step.what {
            What::Cable => tr("It is on", "Está ligado"),
            _ => tr("Next", "Próximo"),
        };
        let button = theme::main_button_as_wide(ui, icon::NEXT, next, wide);
        if button.on_hover_text(tr("Key →", "Tecla →")).clicked() {
            asked = Some(Asked::Go(true));
        }
    });
    asked
}

/// A file as a browser is told of it.
fn address_of(path: &std::path::Path) -> String {
    let mut address = String::from("file://");
    let path = path.to_string_lossy().replace('\\', "/");
    if !path.starts_with('/') {
        address.push('/');
    }
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            address.push(char::from(byte));
        } else {
            let _ = write!(address, "%{byte:02X}");
        }
    }
    address
}

/// To the left, as the sign of the next step is to the right.
fn arrow(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let line = vec![at(2.0, -4.5), at(-2.5, 0.0), at(2.0, 4.5)];
    painter.add(Shape::line(line, Stroke::new(1.5, ink)));
}

fn line(ui: &mut Ui, text: &str, ink: Color32) {
    let text = RichText::new(text).font(theme::regular(12.5)).color(ink);
    ui.add(egui::Label::new(text).wrap());
}

/// What goes wrong when it is not minded.
fn care(ui: &mut Ui, t: Tokens, text: &str) {
    const GUTTER: f32 = 20.0;
    let wide = ui.available_width();
    let shown = ui
        .painter()
        .layout(text.to_owned(), theme::regular(12.5), t.ink, wide - GUTTER);
    let size = vec2(wide, shown.size().y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let at = rect.left_top() + vec2(7.0, 8.0);
    sign(ui.painter(), at, icon::WARNING, t.warn);
    ui.painter()
        .galley(rect.min + vec2(GUTTER, 0.0), shown, t.ink);
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, text));
}

fn sign(painter: &Painter, middle: Pos2, sign: char, ink: Color32) {
    painter.text(middle, Align2::CENTER_CENTER, sign, theme::icons(15.0), ink);
}
