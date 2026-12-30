//! The panels: toolbar and inspector. The list of parts is in `shelf`.

use eframe::egui::{
    self, Align, Align2, Color32, Key, Layout, Modifiers, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, TextureId, Ui, Vec2, pos2, vec2,
};
use protobench_project::{Kind, LedColor, Part, Project, WIRE_COLORS};
use protobench_view::Thing;

use crate::{
    EXAMPLES, Example,
    app::{App, Carry, EDGE, NARROW, SCOPE},
    card, explain,
    feature::{Action, Feature, Section, Sign},
    files::one_line,
    keys, library, menu,
    palette::Door,
    select::row_name,
    text::{capacitance, describe, nominal, quantity, tr},
    theme::{self, Glass, Tokens, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("panels")
    .actions(ACTIONS)
    .places(&[
        ("title", "the title bar"),
        ("tools", "the tools"),
        ("inspector", "the inspector"),
    ])
    .shows(&[("the inspector", |app| app.inspecting)]);

const ACTIONS: &[Action] = &[
    Action::new(
        "inspector",
        Section::Panels,
        ["Inspector", "Inspetor"],
        "details properties settings measurements panel detalhes propriedades ajustes medidas \
         painel",
        Sign::Icon(icon::INSPECTOR),
        |app, _| app.toggle_inspector(),
    )
    .on(|app| app.inspecting && !app.is_narrow())
    .unless(|app| {
        let by_itself = || {
            tr(
                "In a narrow window it comes with what is selected",
                "Numa janela estreita ele vem com o que está selecionado",
            )
        };
        app.is_narrow().then(by_itself)
    })
    .at(30),
    Action::new(
        "put away",
        Section::Window,
        ["Close what is on top", "Fechar o que está por cima"],
        "",
        Sign::Icon(icon::CLOSE),
        |app, _| app.put_away_the_top(),
    )
    .key(Modifiers::NONE, Key::Escape)
    .when(keys::no_menu)
    .unlisted(),
];

const CERAMICS: [f64; 5] = [22e-12, 1e-9, 10e-9, 100e-9, 1e-6];
const ELECTROLYTICS: [f64; 6] = [1e-6, 10e-6, 47e-6, 100e-6, 470e-6, 1_000e-6];
/// What the colors of a wire are called, in the order of [`WIRE_COLORS`].
const WIRE_NAMES: [[&str; 2]; 7] = [
    ["Yellow", "Amarelo"],
    ["Blue", "Azul"],
    ["Green", "Verde"],
    ["Purple", "Roxo"],
    ["Orange", "Laranja"],
    ["Teal", "Verde-água"],
    ["Pink", "Rosa"],
];
const PRESETS: [f64; 8] = [100.0, 220.0, 330.0, 470.0, 1e3, 4.7e3, 10e3, 100e3];
/// How wide a window is before the title bar has a button of its own to
/// start a new project: under it, that is in the menu of the examples.
const FOLDED: f32 = 1248.0;
/// How wide a window is before the bar of the tools has air between its
/// buttons.
const AIRY: f32 = 1444.0;
/// And before it has lines between its groups of them.
const LINED: f32 = 1332.0;
/// And before what shows over the bench has a button each there, and not one
/// for all of it.
const TOOLS_APART: f32 = 1240.0;
/// And before the search of everything has one: under it, it is with those.
const SEARCH_APART: f32 = 1050.0;
/// How wide a phone is before the bar of the tools has the margin of the others.
const SMALL_PHONE: f32 = 396.0;
/// And how wide before what shows over the bench has a button each.
const TINY_PHONE: f32 = 390.0;
/// And before the bar in the middle has room for the pace beside the clock:
/// under it, that shows under the time.
const CLOSE: f32 = 1300.0;
/// What the button of the real board takes of a bar, and the line before it
/// where there is room for one.
const BOARD: f32 = 34.0;
const LINE: f32 = 13.0;
/// How wide a window is before the bar at its bottom has room for that button:
/// under it, that is beside the name of the project.
const PHONE: f32 = 440.0;
/// How fast time can be made to go, and what each pace is called.
pub(crate) const SPEEDS: [(f64, &str); 5] = [
    (0.01, "1/100×"),
    (0.1, "1/10×"),
    (1.0, "1×"),
    (2.0, "2×"),
    (4.0, "4×"),
];

/// What stands in the place of the inspector, one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Column {
    Inside,
    Problems,
    Board,
    Shopping,
}

impl App {
    /// What is open, and starting another.
    pub(crate) fn title(&mut self, ui: &mut Ui, glass: Glass, narrow: bool) {
        let t = theme::of(ui);
        glass.panel(ui, 14, egui::Margin::symmetric(8, 6), |ui| {
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                let wide = self.whole_rect.width();
                // A window barely wide has no room for every button and a
                // name that can be read: there, starting a new project and
                // the shopping list are in with the examples.
                let folded = wide < FOLDED;
                ui.spacing_mut().item_spacing.x = if folded { 0.0 } else { 4.0 };
                self.files_switch(ui);
                if !narrow {
                    let name = tr("List of parts", "Lista de componentes");
                    if theme::icon_button(ui, icon::SIDEBAR, name, self.listed).clicked() {
                        self.listed = !self.listed;
                    }
                }
                ui.add_space(if folded { 2.0 } else { 4.0 });
                // What it is called ends where the bar in the middle starts,
                // or where the window does: the rest of a long name is cut.
                let mut by_name = false;
                let room = if narrow {
                    wide - 134.0
                        - self.problems_beside_title()
                        - if wide < PHONE { BOARD } else { 0.0 }
                } else {
                    // The bar in the middle is wider while it says the pace
                    // it really goes at, and has a smaller clock where that
                    // goes under the time.
                    let slow = match self.sim.reached {
                        _ if wide < CLOSE => -6.0,
                        Some(_) => 25.0 + LINE / 2.0,
                        None => LINE / 2.0,
                    };
                    let taken = if folded { 390.0 } else { 484.0 };
                    wide / 2.0 - taken - BOARD / 2.0 - slow
                };
                ui.vertical(|ui| {
                    // The title ends before the clock begins, down to where the
                    // window turns narrow.
                    ui.set_max_width(room.max(if narrow { 60.0 } else { 40.0 }));
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add_space(1.0);
                    let project = &self.sim.opened.project;
                    let name = egui::RichText::new(&project.name).font(theme::bold(13.0));
                    ui.add(egui::Label::new(name.color(t.ink)).truncate());
                    // Who is connected and where this is kept, in the room
                    // the name has. A click shows all of it.
                    by_name = self.kept_line(ui, room);
                });
                ui.add_space(if folded { 2.0 } else { 6.0 });
                let open = if folded {
                    let name = tr("New project or an example", "Projeto novo ou um exemplo");
                    theme::icon_button(ui, icon::NEW, name, false)
                } else {
                    let name = tr("New project", "Projeto novo");
                    if theme::icon_button(ui, icon::NEW, name, false).clicked() {
                        self.start_empty();
                    }
                    let name = tr("Examples", "Exemplos");
                    theme::icon_button(ui, icon::EXAMPLE, name, false)
                };
                // Asked for from the palette, each opens as if it was pressed.
                let asked = self.palette.asks_for(Door::Examples) || open.clicked();
                // From under the bar to the end of the window.
                let below = self.whole_rect.bottom() - open.rect.bottom() - 14.0;
                let tall = (below - 2.0 * 8.0 - EDGE).max(120.0);
                let by_key = asked && !ui.input(|i| i.pointer.any_released());
                egui::Popup::menu(&open)
                    .open_memory(asked.then_some(egui::SetOpenCommand::Toggle))
                    .gap(14.0)
                    .frame(egui::Frame::NONE)
                    .show(|ui| {
                        glass.panel(ui, 14, 8, |ui| {
                            self.examples(ui, glass, folded, tall, by_key);
                        });
                    });
                if !folded {
                    self.shopping_switch(ui);
                }
                let open = theme::icon_button(ui, icon::SHARE, "GitHub", false);
                let asked = self.palette.asks_for(Door::Github) || open.clicked() || by_name;
                egui::Popup::menu(&open)
                    .open_memory(asked.then_some(egui::SetOpenCommand::Toggle))
                    .gap(14.0)
                    .frame(egui::Frame::NONE)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| glass.panel(ui, 14, 12, |ui| self.sharing(ui)));
                // On a phone the bar with the clock has no room for it.
                if wide < PHONE {
                    self.board_button(ui);
                }
                if !narrow {
                    // A phone has no assistant to give the bench to.
                    let name = tr("Build with AI", "Criar com IA");
                    #[cfg(not(target_arch = "wasm32"))]
                    let connected = self.has_company();
                    #[cfg(target_arch = "wasm32")]
                    let connected = false;
                    let open = crate::assistant::button(ui, name, connected);
                    let asked = self.palette.asks_for(Door::Assistant) || open.clicked();
                    egui::Popup::menu(&open)
                        .open_memory(asked.then_some(egui::SetOpenCommand::Toggle))
                        .gap(14.0)
                        .frame(egui::Frame::NONE)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| glass.panel(ui, 14, 12, |ui| self.assistant(ui)));
                }
            });
        });
    }

    /// An empty bench takes the place of what is there, which undo brings
    /// back.
    pub(crate) fn start_empty(&mut self) {
        let name = tr("Untitled", "Sem nome");
        // Its program does nothing until one is written.
        self.turn_to(Project::empty(name, crate::code::START));
        self.tell(tr(
            "Empty bench. Drag a part from the list. Undo brings the last one back.",
            "Bancada vazia. Arraste um componente da lista. Desfazer traz o anterior de volta.",
        ));
    }

    /// The projects that come with it, and before them, where the title bar
    /// has no button for it, a bench with nothing on it and
    /// the shopping list. No taller than
    /// `tall`: what does not fit scrolls. `by_key` when it was only just
    /// opened by the keyboard.
    fn examples(&mut self, ui: &mut Ui, glass: Glass, with_new: bool, tall: f32, by_key: bool) {
        ui.set_width(300.0);
        ui.set_max_height(tall);
        let (first, picked) = glass.scroll(ui, "examples", tall, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut rows = Vec::new();
            if with_new {
                let name = tr("New project", "Projeto novo");
                let about = tr(
                    "An empty bench, to build from nothing.",
                    "Uma bancada vazia, para montar do zero.",
                );
                rows.push(menu::row(ui, 46.0, name, about));
                let about = tr(
                    "What to buy for this project, and how to wire it.",
                    "O que comprar pra este projeto, e como ligar.",
                );
                rows.push(menu::row(ui, 46.0, crate::shopping::title(), about));
                theme::rule(ui);
            }
            let first = rows.len();
            for Example { name, about, .. } in &EXAMPLES {
                let (name, about) = (tr(name[0], name[1]), tr(about[0], about[1]));
                rows.push(menu::row(ui, 58.0, name, about));
            }
            menu::walk(ui, &rows, by_key);
            let picked = rows.iter().position(egui::Response::clicked);
            (first, picked)
        });
        let Some(row) = picked else {
            return;
        };
        match row.checked_sub(first).and_then(|row| EXAMPLES.get(row)) {
            Some(example) => self.open_example(example),
            None if row == 0 => self.start_empty(),
            None => self.open_shopping(),
        }
        ui.close();
    }

    /// Puts a project that comes with it on the bench.
    pub(crate) fn open_example(&mut self, example: &Example) {
        if let Ok(mut project) = Project::read(example.project) {
            tr(example.name[0], example.name[1]).clone_into(&mut project.name);
            self.asked = None;
            self.turn_to(project);
            self.see_all();
        }
    }

    /// Runs what is on the bench, or pauses it.
    pub(crate) fn press_run(&mut self) {
        if self.sim.error.is_some() {
            // What stopped it is gone with a start from power-on.
            self.sim.restart();
            self.sim.running = true;
        } else {
            self.sim.run_or_pause();
        }
    }

    /// Opens the serial monitor, or puts it away.
    pub(crate) fn press_monitor(&mut self, narrow: bool) {
        self.talk.open = !self.talk.open;
        if self.talk.open && self.scope.open {
            self.toggle_scope();
        }
        if narrow && self.talk.open {
            // They share the bottom of a narrow window.
            self.listed = false;
            self.clear_column();
            self.stop_choosing();
        }
    }

    /// Shows this where the inspector is, or from below in a narrow window,
    /// in the place of whatever else was there.
    pub(crate) fn open_in_column(&mut self, which: Column) {
        self.stop_choosing();
        self.inside.open = which == Column::Inside;
        self.problems.open = which == Column::Problems;
        self.board.open = which == Column::Board;
        self.shopping.open = which == Column::Shopping;
        if self.whole_rect.width() < NARROW {
            // They share the bottom of a narrow window.
            self.listed = false;
            self.talk.open = false;
            if self.scope.open {
                self.toggle_scope();
            }
        }
    }

    /// Whether it is a phone, or a window as narrow as one.
    pub(crate) fn is_narrow(&self) -> bool {
        self.whole_rect.width() < NARROW
    }

    /// Whether the list of parts is there to be seen: the files and the
    /// schematic take its place.
    pub(crate) fn is_listed(&self) -> bool {
        self.listed && !self.has_beside()
    }

    /// Puts away what is in the place of the list of parts.
    pub(crate) fn put_away_beside(&mut self) {
        if self.files.open {
            self.toggle_files();
        }
        if self.diagram.open {
            self.toggle_schematic();
        }
    }

    /// Whether the files cover the bench, and what comes from below with it.
    pub(crate) fn is_behind(&self) -> bool {
        self.is_narrow() && self.files.open
    }

    /// Puts away the files where they cover the bench.
    pub(crate) fn clear_the_bench(&mut self) {
        if self.is_behind() {
            self.toggle_files();
        }
    }

    /// Puts away what covers a panel. Whether it is still to be opened or put
    /// away: one that was open under the files only comes into sight.
    pub(crate) fn comes_forward(&mut self, is_open: fn(&Self) -> bool) -> bool {
        let was_behind = self.is_behind() && is_open(self);
        self.clear_the_bench();
        !was_behind
    }

    /// Puts away what is over the rest, and that alone.
    fn put_away_the_top(&mut self) {
        if self.leave_card() {
            // A guide that stays is over the panels.
        } else if self.scope.picking.take().is_some() {
            // Only the point that was being picked for it.
        } else if self.asked.is_none() && self.shopping.open {
            self.shopping.open = false;
        } else {
            // What is asked about is over the real board, and goes first.
            self.board.open &= self.asked.is_some();
            self.stop_choosing();
        }
    }

    /// Puts away whatever stands in the place of the inspector.
    pub(crate) fn clear_column(&mut self) {
        self.inside.open = false;
        self.problems.open = false;
        self.board.open = false;
        self.shopping.open = false;
    }

    /// Shows the inspector, in the place of what stands there, or puts it
    /// away.
    pub(crate) fn toggle_inspector(&mut self) {
        self.inspecting = !self.inspecting;
        if self.inspecting {
            self.clear_column();
        }
    }

    /// Run, pause, start over, and how fast.
    pub(crate) fn transport(&mut self, ui: &mut Ui, glass: Glass) {
        let t = theme::of(ui);
        glass.panel(ui, 14, egui::Margin::symmetric(8, 6), |ui| {
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                ui.spacing_mut().item_spacing.x = 4.0;
                let name = tr("Start over", "Recomeçar");
                if theme::icon_button(ui, icon::RESTART, name, false).clicked() {
                    self.sim.restart();
                }
                let running = self.sim.running && self.sim.error.is_none();
                let (name, picture) = if running {
                    (tr("Pause", "Pausar"), icon::PAUSE)
                } else {
                    (tr("Run", "Rodar"), icon::PLAY)
                };
                if theme::icon_button(ui, picture, name, !running).clicked() {
                    self.press_run();
                }
                ui.add_space(4.0);
                // The clock, in a screen of its own. A narrow window has
                // room for all of the bar and no more.
                let whole = self.whole_rect.width();
                let narrow = whole < CLOSE;
                let slow = self.sim.reached.filter(|_| running);
                let wide = if narrow { 80.0 } else { 92.0 };
                let (screen, _) = ui.allocate_exact_size(vec2(wide, 28.0), Sense::hover());
                ui.painter().rect_filled(screen, 8.0, t.inset);
                let clock = format!("{:.3} s", self.sim.seconds());
                // There the pace it really goes at shows under the time.
                let under = slow.filter(|_| narrow);
                let (at, size) = match under {
                    Some(_) => (screen.right_top() + vec2(-8.0, 8.5), 11.0),
                    None => (screen.right_center() - vec2(10.0, 0.0), 13.0),
                };
                ui.painter().text(
                    at,
                    Align2::RIGHT_CENTER,
                    clock,
                    egui::FontId::monospace(size),
                    if running { t.ink } else { t.ink_dim },
                );
                if let Some(reached) = under {
                    let place = Rect::from_min_max(screen.left_center(), screen.max);
                    self.pace(
                        ui,
                        place.shrink2(vec2(8.0, 0.0)),
                        Align2::RIGHT_CENTER,
                        reached,
                    );
                }
                ui.add_space(4.0);
                if let Some(speed) = theme::segmented(ui, &SPEEDS, self.sim.speed) {
                    self.sim.speed = speed;
                }
                if let Some(reached) = slow.filter(|_| !narrow) {
                    let (place, _) = ui.allocate_exact_size(vec2(46.0, 28.0), Sense::hover());
                    self.pace(ui, place, Align2::CENTER_CENTER, reached);
                }
                if whole >= PHONE && self.has_its_panels() {
                    if !narrow {
                        theme::divider(ui);
                    }
                    self.board_button(ui);
                }
            });
        });
    }
}

/// A loudspeaker seen from the side, with the sound that leaves it, or
/// crossed out when it is muted.
pub(crate) fn speaker(
    painter: &egui::Painter,
    middle: egui::Pos2,
    ink: egui::Color32,
    muted: bool,
) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = egui::Stroke::new(1.5, ink);
    // Its magnet, and the cone that opens from it.
    let magnet = egui::Rect::from_min_max(at(-7.5, -2.5), at(-4.5, 2.5));
    painter.rect_filled(magnet, 1.0, ink);
    let cone = vec![at(-4.5, -2.5), at(-0.5, -6.0), at(-0.5, 6.0), at(-4.5, 2.5)];
    painter.add(egui::Shape::convex_polygon(cone, ink, egui::Stroke::NONE));
    if muted {
        painter.line_segment([at(2.5, -3.0), at(8.0, 3.0)], stroke);
        painter.line_segment([at(8.0, -3.0), at(2.5, 3.0)], stroke);
        return;
    }
    // Two waves, each a part of a circle around the cone.
    for radius in [4.0_f32, 7.5] {
        let wave = (-4..=4_i8).map(|n| {
            let angle = f32::from(n) * 0.2;
            at(-0.5 + radius * angle.cos(), radius * angle.sin())
        });
        painter.add(egui::Shape::line(wave.collect(), stroke));
    }
}

impl App {
    /// The pace the bench really goes at, when this computer does not keep
    /// up with the one that was asked for.
    fn pace(&self, ui: &Ui, place: Rect, side: Align2, reached: f64) {
        let t = theme::of(ui);
        let digits = if reached < 0.995 { 2 } else { 1 };
        let pace = format!("{reached:.digits$}×");
        let size = if place.height() < 20.0 { 10.5 } else { 12.0 };
        let font = egui::FontId::monospace(size);
        let at = side.pos_in_rect(&place);
        ui.painter().text(at, side, &pace, font, t.warn);
        let response = ui.interact(place, ui.scope_id().with("real pace"), Sense::hover());
        let name = format!("{} {pace}", tr("Real pace:", "Ritmo real:"));
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &name));
        let asked = self.sim.speed;
        response.on_hover_text(format!(
            "{} {pace}, {} {asked}×.",
            tr(
                "This computer does not keep up. The bench goes at",
                "Este computador não dá conta. A bancada anda a",
            ),
            tr("not at the", "e não aos"),
        ));
    }

    /// The search of everything, undo, redo, what shows over the bench and
    /// whether it is heard, and the inspector.
    pub(crate) fn tools(&mut self, ui: &mut Ui, glass: Glass, narrow: bool) {
        // In a window that is barely wide the bar in the middle is close, and
        // what shows over the bench is behind one button.
        let wide = self.whole_rect.width();
        let tight = wide < if narrow { TINY_PHONE } else { TOOLS_APART };
        let has_search = narrow || wide >= SEARCH_APART;
        // On a phone all of it has to go across.
        let is_close = narrow || wide < LINED;
        let side = if wide < SMALL_PHONE { 5 } else { 8 };
        glass.panel(ui, 14, egui::Margin::symmetric(side, 6), |ui| {
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                ui.spacing_mut().item_spacing.x = if wide < AIRY { 0.0 } else { 4.0 };
                if has_search {
                    self.palette_button(ui);
                    if !is_close {
                        theme::divider(ui);
                    }
                }
                ui.add_enabled_ui(!self.past.is_empty(), |ui| {
                    if theme::icon_button(ui, icon::UNDO, tr("Undo", "Desfazer"), false).clicked() {
                        self.undo();
                    }
                });
                ui.add_enabled_ui(!self.future.is_empty(), |ui| {
                    if theme::icon_button(ui, icon::REDO, tr("Redo", "Refazer"), false).clicked() {
                        self.redo();
                    }
                });
                if !is_close {
                    theme::divider(ui);
                }
                if tight {
                    let name = tr(
                        "More: what shows and is heard",
                        "Mais: o que aparece e se ouve",
                    );
                    let open = theme::drawn_button(ui, name, false, |painter, middle, ink| {
                        for x in [-5.5, 0.0, 5.5] {
                            painter.circle_filled(middle + vec2(x, 0.0), 1.6, ink);
                        }
                    });
                    egui::Popup::menu(&open)
                        .gap(14.0)
                        .frame(egui::Frame::NONE)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| {
                            glass.panel(ui, 14, 8, |ui| {
                                ui.horizontal(|ui| {
                                    if !has_search {
                                        self.palette_button(ui);
                                        theme::divider(ui);
                                    }
                                    self.over_the_bench(ui);
                                    self.schematic_switch(ui);
                                });
                            });
                        });
                } else {
                    self.over_the_bench(ui);
                }
                crate::language::button(ui, glass, |ui| self.offers.choice(ui));
                if !is_close {
                    theme::divider(ui);
                }
                let name = tr("Serial monitor", "Monitor serial");
                let monitor = theme::icon_button(ui, icon::SERIAL, name, self.talk.open);
                if monitor.clicked() {
                    self.press_monitor(narrow);
                }
                if (self.sim.heard.fresh || self.board.heard.fresh) && !self.talk.open {
                    // The board said something nobody has read.
                    let at = monitor.rect.right_top() + vec2(-7.0, 7.0);
                    ui.painter().circle_filled(at, 3.0, theme::of(ui).accent);
                }
                let name = tr("Oscilloscope (O)", "Osciloscópio (O)");
                let open = self.scope.open;
                if theme::drawn_button(ui, name, open, crate::scope::wave).clicked() {
                    self.toggle_scope();
                }
                if !tight {
                    self.schematic_switch(ui);
                }
                let name = tr("Inside the chip (I)", "Dentro do chip (I)");
                let draw = crate::inspect::drawn_chip;
                if theme::drawn_button(ui, name, self.inside.open, draw).clicked() {
                    self.look_inside();
                }
                if narrow {
                    let name = tr("List of parts", "Lista de componentes");
                    if theme::icon_button(ui, icon::PLUS, name, self.listed).clicked() {
                        self.listed = !self.listed;
                        self.asked = None;
                        if self.listed {
                            self.clear_column();
                        }
                    }
                } else {
                    let name = tr("Inspector", "Inspetor");
                    if theme::icon_button(ui, icon::INSPECTOR, name, self.inspecting).clicked() {
                        self.toggle_inspector();
                    }
                }
            });
        });
    }

    /// What shows over the bench, and whether it is heard.
    fn over_the_bench(&mut self, ui: &mut Ui) {
        let name = tr("Labels (L)", "Legendas (L)");
        if theme::icon_button(ui, icon::LABELS, name, self.shown.labels).clicked() {
            self.show(|shown| shown.labels ^= true);
        }
        let name = tr("Current moving (E)", "Energia passando (E)");
        if theme::icon_button(ui, icon::CURRENT, name, self.shown.current).clicked() {
            self.show(|shown| shown.current ^= true);
        }
        // What is heard of the bench, beside what is seen of it.
        let name = if self.muted {
            tr("Turn the sound on", "Ligar o som")
        } else {
            tr("Turn the sound off", "Desligar o som")
        };
        let muted = self.muted;
        let draw = |painter: &egui::Painter, middle, ink| speaker(painter, middle, ink, muted);
        if theme::drawn_button(ui, name, !muted, draw).clicked() {
            self.muted = !self.muted;
        }
    }

    /// What is selected, or everything there is to measure.
    pub(crate) fn inspector(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        ui.set_max_height(size.y);
        glass.panel(ui, 16, 14, |ui| {
            ui.set_width(size.x - 28.0);
            glass.scroll(ui, "inspector", size.y - 28.0, |ui| match self.asked {
                Some(_) if !self.several().is_empty() => self.selected_together(ui),
                Some(thing) => self.selected(ui, thing),
                None => {
                    self.measurements(ui);
                    self.paste_button(ui);
                    self.note_button(ui);
                }
            });
        });
    }

    /// What was clicked: what it is, how it is set, what goes on in it.
    fn selected(&mut self, ui: &mut Ui, thing: Thing) {
        let t = theme::of(ui);
        let explained = explain::explain(thing, &self.sim);
        ui.horizontal(|ui| {
            if let Thing::Part(part) = thing
                && let Some(part) = self.sim.opened.project.parts.get(part)
            {
                let picture = library::picture_of(part.kind);
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                ui.painter().rect_filled(rect, 10.0, t.inset);
                portrait(
                    ui.painter(),
                    self.portraits[picture],
                    rect.shrink(1.0),
                    Color32::WHITE,
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false).clicked() {
                    self.asked = None;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if let Thing::Part(part) = thing {
                        self.part_heading(ui, part, &explained.name);
                        return;
                    }
                    let name = egui::RichText::new(&explained.name).font(theme::bold(14.0));
                    ui.add(egui::Label::new(name.color(t.ink)).wrap());
                });
            });
        });
        if let Some(way) = &explained.way {
            ui.add_space(8.0);
            ui.label(theme::section(t, tr("The circuit", "O circuito")));
            ui.add_space(2.0);
            chips(ui, t, way);
        }
        self.settings(ui, thing);
        if !explained.now.is_empty() {
            theme::rule(ui);
            ui.label(theme::section(t, tr("Right now", "Agora")));
            for (name, value) in &explained.now {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(*name).color(t.ink_dim));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(theme::figure(value, 12.5, t.ink));
                    });
                });
            }
        }
        if matches!(thing, Thing::Part(_)) {
            ui.add_space(10.0);
            self.scope(ui, 84.0);
        }
        theme::rule(ui);
        if let Thing::Part(part) = thing
            && let Some(part) = self.sim.opened.project.parts.get(part)
        {
            // The same guide as in the card of the list.
            let kind = part.kind;
            ui.add_space(4.0);
            card::tabs(ui, &mut self.shelf.placed);
            ui.add_space(6.0);
            let page = &mut self.shelf.placed;
            if let Some(wish) = card::show(ui, kind, &self.portraits, true, page) {
                self.grant(wish);
            }
            return;
        }
        ui.label(theme::section(t, tr("What it is", "O que é")));
        ui.label(egui::RichText::new(&explained.about).color(t.ink_dim));
        if matches!(thing, Thing::Pin(_) | Thing::Hole(_) | Thing::Leg { .. }) {
            self.note_button(ui);
        }
        if explained.drawn_only {
            ui.add_space(4.0);
            let note = tr(
                "Only drawn for now, not simulated.",
                "Por enquanto só desenho, não é simulado.",
            );
            ui.label(egui::RichText::new(note).small().color(t.ink_faint));
        }
    }

    /// What can be changed about what is selected.
    fn settings(&mut self, ui: &mut Ui, thing: Thing) {
        let t = theme::of(ui);
        let (Thing::Part(_) | Thing::Wire(_)) = thing else {
            return;
        };
        theme::rule(ui);
        ui.label(theme::section(t, tr("Settings", "Ajustes")));
        ui.add_space(2.0);
        if let Thing::Wire(n) = thing {
            let Some(wire) = self.sim.opened.project.wires.get(n) else {
                return;
            };
            let power = matches!(
                self.sim.paths.pin(wire.from),
                Some(protobench_project::Terminal::Ground | protobench_project::Terminal::Five)
            );
            if power {
                let text = tr(
                    "Its color comes from what it carries.",
                    "A cor dele vem do que ele leva.",
                );
                ui.label(egui::RichText::new(text).small().color(t.ink_dim));
            } else {
                let now = wire.color.clone();
                let colors = WIRE_COLORS.map(|c| (c, Color32::from_hex(c).unwrap_or(t.ink)));
                let named = |color: &&str| {
                    let at = WIRE_COLORS.iter().position(|c| c == color);
                    let [english, portuguese] = at.map_or(["Wire", "Fio"], |at| WIRE_NAMES[at]);
                    tr(english, portuguese).to_owned()
                };
                if let Some(color) = swatches(ui, t, &colors, |c| *c == now, named) {
                    self.change(|project| color.clone_into(&mut project.wires[n].color));
                }
            }
        }
        if let Thing::Part(n) = thing {
            let Some(kind) = self.sim.opened.project.parts.get(n).map(|p| p.kind) else {
                return;
            };
            match kind {
                Kind::Resistor { ohms } => self.resistance(ui, n, ohms),
                Kind::Led { color } => {
                    let colors = LedColor::ALL.map(|c| (c, swatch(Kind::Led { color: c }, t)));
                    let named = |color: &LedColor| describe(Kind::Led { color: *color });
                    if let Some(color) = swatches(ui, t, &colors, |c| *c == color, named) {
                        self.change(|project| project.parts[n].kind = Kind::Led { color });
                    }
                }
                Kind::Switch { closed } => {
                    let choices = [(false, tr("Off", "Desligada")), (true, tr("On", "Ligada"))];
                    if let Some(closed) = theme::segmented(ui, &choices, closed) {
                        self.set(n, Kind::Switch { closed });
                    }
                }
                Kind::LightSensor { light } => {
                    let ends = [tr("Dark", "Escuro"), tr("Bright", "Claro")];
                    if let Some(light) = slider(ui, light, 0.0..=1.0, ends) {
                        self.set(n, Kind::LightSensor { light });
                    }
                }
                Kind::Potentiometer { ohms, turn } => {
                    if let Some(turn) = slider(ui, turn, 0.0..=1.0, ["0%", "100%"]) {
                        self.set(n, Kind::Potentiometer { ohms, turn });
                    }
                }
                Kind::TemperatureSensor { celsius } => {
                    let ends = ["-10 °C", "60 °C"];
                    if let Some(celsius) = slider(ui, celsius, -10.0..=60.0, ends) {
                        self.set(n, Kind::TemperatureSensor { celsius });
                    }
                }
                Kind::DistanceSensor { cm } => {
                    if let Some(cm) = slider(ui, cm, 2.0..=150.0, ["2 cm", tr("1.5 m", "1,5 m")]) {
                        self.set(n, Kind::DistanceSensor { cm });
                    }
                }
                Kind::Dht11 { celsius, humidity } => {
                    let set = |celsius, humidity| Kind::Dht11 { celsius, humidity };
                    if let Some(celsius) = slider(ui, celsius, 0.0..=50.0, ["0 °C", "50 °C"]) {
                        self.set(n, set(celsius, humidity));
                    }
                    if let Some(humidity) = slider(ui, humidity, 20.0..=90.0, ["20%", "90%"]) {
                        self.set(n, set(celsius, humidity));
                    }
                }
                Kind::Dht22 { celsius, humidity } => {
                    let set = |celsius, humidity| Kind::Dht22 { celsius, humidity };
                    if let Some(celsius) = slider(ui, celsius, -40.0..=80.0, ["-40 °C", "80 °C"])
                    {
                        self.set(n, set(celsius, humidity));
                    }
                    if let Some(humidity) = slider(ui, humidity, 0.0..=100.0, ["0%", "100%"]) {
                        self.set(n, set(celsius, humidity));
                    }
                }
                Kind::Encoder { position } => {
                    ui.horizontal(|ui| {
                        let back = tr("− 1 click", "− 1 clique");
                        if theme::button(ui, icon::UNDO, back, t.ink).clicked() {
                            let position = position.saturating_sub(1);
                            self.set(n, Kind::Encoder { position });
                        }
                        let on = tr("+ 1 click", "+ 1 clique");
                        if theme::button(ui, icon::REDO, on, t.ink).clicked() {
                            let position = position.saturating_add(1);
                            self.set(n, Kind::Encoder { position });
                        }
                    });
                }
                Kind::MotionSensor { moving } => {
                    let choices = [
                        (false, tr("Nobody", "Ninguém")),
                        (true, tr("Someone moves", "Alguém passando")),
                    ];
                    if let Some(moving) = theme::segmented(ui, &choices, moving) {
                        self.set(n, Kind::MotionSensor { moving });
                    }
                }
                Kind::Capacitor { farads } => {
                    if let Some(farads) = farads_of(ui, &CERAMICS, farads) {
                        self.change(|p| p.parts[n].kind = Kind::Capacitor { farads });
                    }
                }
                Kind::Electrolytic { farads } => {
                    if let Some(farads) = farads_of(ui, &ELECTROLYTICS, farads) {
                        self.change(|p| p.parts[n].kind = Kind::Electrolytic { farads });
                    }
                }
                Kind::Button
                | Kind::Keypad
                | Kind::Ws2812
                | Kind::Diode
                | Kind::Buzzer
                | Kind::PassiveBuzzer
                | Kind::Transistor
                | Kind::RgbLed
                | Kind::SevenSegment
                | Kind::Servo
                | Kind::Motor
                | Kind::Relay
                | Kind::Lcd
                | Kind::Oled
                | Kind::ShiftRegister => {}
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let part = match thing {
                Thing::Part(part) => Some(part),
                _ => None,
            };
            let locked = part.is_some_and(|part| self.is_locked(part));
            ui.add_enabled_ui(!locked, |ui| {
                if let Some(part) = part {
                    self.side_buttons(ui, part);
                }
                let remove = theme::button(ui, icon::TRASH, tr("Remove", "Apagar"), t.danger);
                let remove = remove.on_hover_text(tr("Key Delete", "Tecla Delete"));
                if remove.on_disabled_hover_text(Self::kept_there(1)).clicked() {
                    self.remove();
                }
            });
            if let Some(part) = part {
                self.lock_button(ui, locked);
                self.name_button(ui, part);
            }
        });
        if matches!(thing, Thing::Part(_)) {
            self.copy_buttons(ui);
            self.choose_button(ui);
        }
    }

    fn resistance(&mut self, ui: &mut Ui, part: usize, ohms: f64) {
        let t = theme::of(ui);
        let mut wanted = values(ui, &PRESETS, ohms, |ohms| nominal(ohms, "Ω"));
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tr("Other", "Outro")).color(t.ink_dim));
            let field = egui::TextEdit::singleline(&mut self.typed)
                .hint_text(egui::RichText::new(nominal(ohms, "Ω")).color(t.ink_faint))
                .desired_width(90.0)
                .margin(egui::Margin::symmetric(8, 5));
            let field = ui.add(field);
            let done = field.lost_focus();
            if field.has_focus() {
                self.typed_for = Some(part);
            }
            if done && let Some(value) = library::ohms(&self.typed) {
                wanted = Some(value);
            }
            if done {
                self.typed.clear();
                self.typed_for = None;
            }
        });
        if let Some(ohms) = wanted {
            self.change(|project| project.parts[part].kind = Kind::Resistor { ohms });
        }
    }

    /// A value that was being typed for a part when something else was asked
    /// about is taken as it is, for the part it was typed for.
    pub(crate) fn keep_typed(&mut self) {
        let Some(part) = self.typed_for else {
            return;
        };
        if self.asked == Some(Thing::Part(part)) {
            return;
        }
        self.typed_for = None;
        let typed = std::mem::take(&mut self.typed);
        let parts = &self.sim.opened.project.parts;
        let is_resistor = matches!(parts.get(part).map(|p| p.kind), Some(Kind::Resistor { .. }));
        if is_resistor && let Some(ohms) = library::ohms(&typed) {
            let asked = self.asked;
            self.change(|project| project.parts[part].kind = Kind::Resistor { ohms });
            self.asked = asked;
        }
    }

    fn measurements(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let name = egui::RichText::new(tr("Measurements", "Medidas")).font(theme::bold(14.0));
        ui.label(name.color(t.ink));
        ui.add_space(4.0);
        if self.sim.opened.project.parts.is_empty() {
            let text = tr(
                "Nothing to measure yet. Drag a part onto the breadboard.",
                "Nada pra medir ainda. Arraste um componente pra protoboard.",
            );
            ui.label(egui::RichText::new(text).color(t.ink_dim));
            return;
        }
        ui.spacing_mut().item_spacing.y = 2.0;
        let parts = self.sim.opened.project.parts.iter();
        let mut clicked = None;
        // A long list scrolls by itself, and the half of a row at its end says
        // that there is more.
        egui::ScrollArea::vertical()
            .id_salt("parts")
            .max_height(5.5 * 46.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (index, part) in parts.enumerate() {
                    // As a meter reads them: a pin that flickers shows its average.
                    let current = self.sim.current(index);
                    let volts = self.sim.voltage(index);
                    let (current, volts) = explain::metered(part.kind, current, volts);
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                    let fill = if response.hovered() || self.pointed == Some(Thing::Part(index)) {
                        t.raised
                    } else {
                        Color32::TRANSPARENT
                    };
                    let painter = ui.painter();
                    painter.rect_filled(rect, 9.0, fill);
                    {
                        let picture = library::picture_of(part.kind);
                        let at = Rect::from_center_size(
                            rect.left_center() + vec2(20.0, 0.0),
                            Vec2::splat(36.0),
                        );
                        portrait(painter, self.portraits[picture], at, Color32::WHITE);
                    }
                    let text = rect.left_center() + vec2(44.0, 0.0);
                    let right = rect.right_center() - vec2(8.0, 0.0);
                    let over = self.sim.burns(index);
                    let figure = painter.text(
                        right - vec2(0.0, 0.5),
                        Align2::RIGHT_BOTTOM,
                        quantity(current, "A"),
                        egui::FontId::monospace(13.0),
                        if over { t.danger } else { t.ink },
                    );
                    // Its own name, as much of it as there is room for before
                    // the figures, and what it is known by after that.
                    let mut free = figure.left() - text.x - 8.0;
                    if part.locked {
                        free -= 15.0;
                    }
                    let name = one_line(ui, part.called(), theme::medium(13.0), t.ink, free);
                    let end = text.x + name.size().x;
                    painter.galley(text - vec2(0.0, 0.5 + name.size().y), name, t.ink);
                    if part.locked {
                        let at = pos2(end + 10.0, text.y - 8.5);
                        theme::padlock(painter, at, t.ink_dim, 11.0, true);
                    }
                    let about = if part.name.is_some() {
                        format!("{} · {}", part.id, describe(part.kind))
                    } else {
                        describe(part.kind)
                    };
                    // Up to where the voltage starts.
                    let free = right.x - 58.0 - text.x;
                    let about = one_line(ui, &about, theme::regular(11.0), t.ink_dim, free);
                    painter.galley(text + vec2(0.0, 1.5), about, t.ink_dim);
                    painter.text(
                        right + vec2(0.0, 2.0),
                        Align2::RIGHT_TOP,
                        quantity(volts, "V"),
                        egui::FontId::monospace(10.5),
                        t.ink_dim,
                    );
                    let name = row_name(part);
                    response
                        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                    if response.clicked() {
                        clicked = Some(index);
                    }
                    if part.name.is_some() {
                        response.on_hover_text(name);
                    }
                }
            });
        if let Some(index) = clicked {
            self.chosen = index;
            self.asked = Some(Thing::Part(index));
        }
        ui.add_space(12.0);
        self.scope(ui, 96.0);
    }

    /// The current through the chosen part, over the last two seconds.
    pub(crate) fn scope(&self, ui: &mut Ui, height: f32) {
        let t = theme::of(ui);
        let Some(part) = self.sim.opened.project.parts.get(self.chosen) else {
            return;
        };
        let trace = &self.sim.traces[self.chosen];
        let top = trace.iter().fold(0.0_f32, |top, i| top.max(i.abs()));
        // The next of 1, 2, 5, 10… above what it reached.
        let ceiling = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0]
            .into_iter()
            .find(|c| *c >= top * 1.05)
            .unwrap_or(top * 1.05);
        ui.horizontal(|ui| {
            let name = format!("{} {}", tr("Current in", "Corrente em"), part.called());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::figure(format!("{ceiling} mA"), 10.5, t.ink_faint));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(theme::section(t, &name)).truncate());
                });
            });
        });
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 8.0, t.inset);
        let plot = rect.shrink2(vec2(0.0, 10.0));
        for line in 0..=4_u8 {
            let x = plot.left() + plot.width() * f32::from(line) / 4.0;
            painter.vline(x, rect.y_range(), Stroke::new(1.0, t.rule));
        }
        let base = plot.bottom();
        painter.hline(rect.x_range(), base, Stroke::new(1.0, t.rule_strong));
        #[allow(clippy::cast_precision_loss)]
        let step = plot.width() / SCOPE as f32;
        let mut line: Vec<Pos2> = Vec::new();
        for (age, current) in trace.iter().rev().take(SCOPE).enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let x = plot.right() - age as f32 * step;
            let y = base - current.abs() / ceiling * plot.height();
            // Only corners: a flat stretch is two points, not hundreds.
            if let [.., a, b] = line[..]
                && (a.y - b.y).abs() < 0.05
                && (b.y - y).abs() < 0.05
            {
                line.pop();
            }
            line.push(pos2(x, y));
        }
        painter.add(Shape::line(line, Stroke::new(1.6, t.accent)));
        painter.rect_stroke(rect, 8.0, Stroke::new(1.0, t.rule), StrokeKind::Inside);
        ui.horizontal(|ui| {
            ui.label(theme::figure("−2 s", 10.5, t.ink_faint));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::figure(tr("now", "agora"), 10.5, t.ink_faint));
            });
        });
    }

    /// A line at the bottom: what is wrong, what just happened, or what can be
    /// done. It is in a stretch of the window that is as wide as `room`.
    pub(crate) fn status(&mut self, ui: &mut Ui, glass: Glass, room: f32) {
        let t = theme::of(ui);
        let now = ui.input(|i| i.time);
        let project = &self.sim.opened.project;
        // The list of what is wrong tells it already.
        let danger = self.sim.danger().filter(|_| !self.shows_problems());
        let danger = danger.map(|danger| {
            let words = danger.words(project, tr, Part::called);
            format!("{} {}", words.what, words.cure)
        });
        let danger = self.sim.error.clone().or(danger);
        // What several parts in hand do not fit by is said while they are held.
        let held = match &self.carry {
            Some(Carry::Several(load)) => load.refused(),
            Some(Carry::Copies(copies)) => copies.refused(),
            _ => None,
        };
        let danger = held.map(str::to_owned).or(danger);
        let said = self.said.as_ref();
        let said = said.filter(|(_, until)| *until > now && held.is_none());
        let (sign, ink, text) = match (danger, said, &self.carry) {
            (_, Some((text, _)), _) => (icon::INFO, t.accent, text.clone()),
            (Some(text), ..) => (icon::WARNING, t.warn, text),
            (_, _, Some(Carry::Part { .. })) => {
                let text = tr(
                    "Let go on the breadboard, the pins or the desk. R turns it, V flips it, Esc \
                     cancels.",
                    "Solte na protoboard, nos pinos ou na mesa. R gira, V vira, Esc cancela.",
                );
                (icon::INFO, t.accent, text.to_owned())
            }
            (_, _, Some(Carry::Several(_))) => {
                let text = tr(
                    "Let go where all of them fit. Esc cancels.",
                    "Solte onde todos couberem. Esc cancela.",
                );
                (icon::INFO, t.accent, text.to_owned())
            }
            (_, _, Some(Carry::Copies(_))) => {
                let text = if ui.input(egui::InputState::has_touch_screen) {
                    tr("Tap where they go.", "Toque onde eles vão.")
                } else {
                    tr(
                        "Click where all of them fit. Esc cancels.",
                        "Clique onde todos couberem. Esc cancela.",
                    )
                };
                (icon::INFO, t.accent, text.to_owned())
            }
            (_, _, Some(Carry::Wire { .. })) => {
                let text = tr(
                    "Let go on another hole, pin or leg.",
                    "Solte em outro furo, pino ou perna.",
                );
                (icon::INFO, t.accent, text.to_owned())
            }
            _ => return,
        };
        let widest = (room - 60.0).clamp(200.0, 640.0);
        glass.panel(ui, 14, egui::Margin::symmetric(14, 9), |ui| {
            ui.set_max_width(widest);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(sign)
                        .font(theme::icons(17.0))
                        .color(ink),
                );
                let text = egui::RichText::new(text)
                    .font(theme::medium(12.5))
                    .color(t.ink);
                // Wrapped only when it has to be.
                let wide =
                    ui.painter()
                        .layout_no_wrap(text.text().to_owned(), theme::medium(12.5), t.ink);
                let width = wide.size().x.min(widest - 40.0) + 1.0;
                ui.add_sized(vec2(width, 18.0), egui::Label::new(text).wrap());
            });
        });
    }
}

/// The usual values of something, one of them chosen. Answers the one clicked.
fn values(ui: &mut Ui, all: &[f64], chosen: f64, name: impl Fn(f64) -> String) -> Option<f64> {
    let t = theme::of(ui);
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
        for &value in all {
            let (fill, ink) = if (value / chosen - 1.0).abs() < 1e-6 {
                (t.accent_soft, t.accent)
            } else {
                (t.raised, t.ink)
            };
            let text = egui::RichText::new(name(value)).font(theme::medium(11.5));
            let button = egui::Button::new(text.color(ink)).fill(fill);
            if ui.add(button.min_size(vec2(0.0, 24.0))).clicked() {
                clicked = Some(value);
            }
        }
    });
    clicked
}

fn farads_of(ui: &mut Ui, all: &[f64], chosen: f64) -> Option<f64> {
    values(ui, all, chosen, capacitance)
}

/// A slider between two words. Answers where it was moved to.
fn slider(
    ui: &mut Ui,
    mut value: f64,
    range: std::ops::RangeInclusive<f64>,
    ends: [&str; 2],
) -> Option<f64> {
    let t = theme::of(ui);
    let word = |text: &str| egui::RichText::new(text).small().color(t.ink_dim);
    ui.horizontal(|ui| {
        ui.label(word(ends[0]));
        let last = ui
            .painter()
            .layout_no_wrap(ends[1].to_owned(), theme::regular(11.5), t.ink)
            .size()
            .x;
        ui.spacing_mut().slider_width = ui.available_width() - last - 14.0;
        let slider = egui::Slider::new(&mut value, range).show_value(false);
        let moved = ui.add(slider).changed();
        ui.label(word(ends[1]));
        moved.then_some(value)
    })
    .inner
}

/// Steps with an arrow between them.
fn chips(ui: &mut Ui, t: Tokens, steps: &[String]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for (n, step) in steps.iter().enumerate() {
            if n > 0 {
                let next = egui::RichText::new(icon::NEXT).font(theme::icons(11.0));
                ui.label(next.color(t.ink_faint));
            }
            let text = ui
                .painter()
                .layout_no_wrap(step.clone(), theme::medium(12.0), t.accent);
            let size = text.size() + vec2(14.0, 7.0);
            let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(rect, 7.0, t.accent_soft);
            ui.painter()
                .galley(rect.min + vec2(7.0, 3.5), text, t.accent);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, step));
        }
    });
}

/// Colors to pick from. Answers the one clicked.
fn swatches<T: Copy>(
    ui: &mut Ui,
    t: Tokens,
    colors: &[(T, Color32)],
    chosen: impl Fn(&T) -> bool,
    named: impl Fn(&T) -> String,
) -> Option<T> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (value, color) in colors {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
            let center = rect.center();
            ui.painter().circle_filled(center, 9.0, *color);
            ui.painter()
                .circle_stroke(center, 9.0, Stroke::new(1.0, t.rule_strong));
            if chosen(value) || response.has_focus() {
                ui.painter()
                    .circle_stroke(center, 12.0, Stroke::new(2.0, t.accent));
            } else if response.hovered() {
                ui.painter()
                    .circle_stroke(center, 12.0, Stroke::new(1.0, t.rule_strong));
            }
            let (name, is_chosen) = (named(value), chosen(value));
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, is_chosen, &name)
            });
            if response.on_hover_text(&name).clicked() {
                clicked = Some(*value);
            }
        }
    });
    clicked
}

pub(crate) fn portrait(painter: &egui::Painter, id: TextureId, rect: Rect, tint: Color32) {
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(id, rect, whole, tint);
}

fn swatch(kind: Kind, t: Tokens) -> Color32 {
    match kind {
        Kind::Led { color } => match color {
            LedColor::Red => Color32::from_rgb(255, 69, 58),
            LedColor::Yellow => Color32::from_rgb(255, 204, 0),
            LedColor::Green => Color32::from_rgb(48, 209, 88),
            LedColor::Blue => Color32::from_rgb(40, 110, 255),
            LedColor::White => Color32::from_rgb(242, 244, 248),
        },
        _ => t.ink_faint,
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Theme;
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_project::{Terminal, Trouble, Wire};

    use super::*;
    use crate::app::tests::{picture, window};

    /// The hole beside this one, on the same row of the breadboard.
    fn beside(hole: Terminal) -> Terminal {
        match hole {
            Terminal::Hole { row, column } if row % 5 < 4 => Terminal::Hole {
                row: row + 1,
                column,
            },
            Terminal::Hole { row, column } => Terminal::Hole {
                row: row - 1,
                column,
            },
            other => other,
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_would_burn_is_told_whole_at_any_size() {
        for (size, name) in [
            (vec2(1360.0, 860.0), "wide"),
            (vec2(1000.0, 700.0), "1000"),
            (vec2(390.0, 760.0), "phone"),
        ] {
            for (theme, hour) in [(Theme::Light, "day"), (Theme::Dark, "night")] {
                let mut harness = window(size, theme);
                harness.run_steps(2);
                // A wire around the resistor of the first project leaves its
                // LED with none.
                let mut opened = harness.state().sim.opened.clone();
                let [from, to] = [0, 1].map(|leg| beside(opened.project.parts[0].legs[leg]));
                let color = WIRE_COLORS[0].to_owned();
                opened.project.wires.push(Wire { from, to, color });
                harness.state_mut().sim.open(opened).unwrap();
                harness.state_mut().settle();
                harness.run_steps(8);
                let danger = harness.state().sim.danger().map(|danger| danger.trouble);
                assert!(
                    matches!(danger, Some(Trouble::NoResistor { .. })),
                    "{danger:?}"
                );
                let told = tr("no resistor on its way", "sem resistor no caminho");
                let line = harness.get_by_label_contains(told).rect();
                let inside = Rect::from_min_size(Pos2::ZERO, size).shrink(10.0);
                assert!(inside.contains_rect(line), "{line:?} in {size:?}");
                // It hides nothing that is there to be used.
                let around = line.expand(8.0);
                for corner in [around.left_top(), around.right_top(), around.center()] {
                    assert!(!harness.state().is_covered(corner), "{line:?} in {size:?}");
                }
                for corner in [around.left_bottom(), around.right_bottom()] {
                    assert!(!harness.state().is_covered(corner), "{line:?} in {size:?}");
                }
                picture(&mut harness, &format!("danger-{name}-{hour}.png"));
            }
        }
    }

    /// Whether what scrolls at that point of the window fades at its top, and
    /// at its bottom.
    fn fades(harness: &Harness<'static, App>, at: Pos2) -> [bool; 2] {
        let mut found = [false; 2];
        for shown in &harness.output().shapes {
            let (clip, Shape::Mesh(mesh)) = (shown.clip_rect, &shown.shape) else {
                continue;
            };
            let bounds = mesh.calc_bounds();
            // The picture of the bench is as wide, and much taller; and what
            // is beside it scrolls too.
            let is_edge = bounds.width() > 200.0 && bounds.height() < 40.0;
            if clip.contains(at) && is_edge && bounds.x_range().contains(at.x) {
                found[0] |= (bounds.top() - clip.top()).abs() < 1.0;
                found[1] |= (bounds.bottom() - clip.bottom()).abs() < 1.0;
            }
        }
        found
    }

    /// Where the bar starts of what scrolls there.
    fn bar_of(harness: &Harness<'static, App>, at: Pos2) -> f32 {
        let shapes = harness.output().shapes.iter();
        let bars = shapes.filter_map(|shown| match &shown.shape {
            Shape::Rect(bar) => Some(bar.rect),
            _ => None,
        });
        let bars = bars.filter(|bar| {
            let is_tall = bar.height() > 40.0 && bar.width() < 12.0;
            is_tall && (at.x + 80.0..at.x + 200.0).contains(&bar.left())
        });
        bars.map(|bar| bar.left()).fold(f32::NAN, f32::min)
    }

    /// Turns the wheel there, down to the end.
    fn to_the_end(harness: &mut Harness<'static, App>, at: Pos2) {
        harness.hover_at(at);
        harness.run_steps(2);
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -4_000.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(40);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_examples_are_all_reached_in_a_low_window() {
        // The title over the bench may say the same.
        const ROW: egui::accesskit::Role = egui::accesskit::Role::Button;
        let [first, last] = [&EXAMPLES[0], &EXAMPLES[EXAMPLES.len() - 1]];
        let called = |example: &Example| tr(example.name[0], example.name[1]);
        for (size, theme, name) in [
            (vec2(1360.0, 480.0), Theme::Dark, "low"),
            (vec2(1360.0, 860.0), Theme::Light, "day"),
            (vec2(1000.0, 560.0), Theme::Light, "1000"),
            (vec2(390.0, 760.0), Theme::Dark, "phone"),
        ] {
            let mut harness = window(size, theme);
            harness.state_mut().open_example(first);
            harness.run_steps(3);
            let folded = tr("New project or an example", "Projeto novo ou um exemplo");
            let open = harness
                .query_by_label(tr("Examples", "Exemplos"))
                .or_else(|| harness.query_by_label(folded))
                .unwrap();
            let bar = open.rect().bottom();
            open.click();
            harness.run_steps(4);
            // Under the bar, with its end hidden and seen to be.
            let top = harness.get_by_role_and_label(ROW, called(first)).rect();
            assert!(top.top() > bar, "{name}: {top:?}");
            let inside = top.center() + vec2(0.0, 40.0);
            let edges = fades(&harness, inside);
            picture(&mut harness, &format!("examples-{name}.png"));
            assert_eq!(edges, [false, true], "{name}");

            // The arrows go down to the last one, which comes into view.
            // The two rows before them, where the title has no room.
            let is_folded = harness.query_by_label(folded).is_some();
            let new = if is_folded { 2 } else { 0 };
            for _ in 0..EXAMPLES.len() + new {
                harness.key_press(egui::Key::ArrowDown);
                harness.run_steps(2);
            }
            harness.run_steps(30);
            let row = harness.get_by_role_and_label(ROW, called(last));
            assert!(row.is_focused(), "{name}");
            let place = row.rect();
            assert!(place.top() > bar && place.bottom() < size.y, "{place:?}");
            let edges = fades(&harness, inside);
            picture(&mut harness, &format!("examples-{name}-end.png"));
            assert_eq!(edges, [true, false], "{name}");
            harness.key_press(egui::Key::Enter);
            harness.run_steps(4);
            let project = &harness.state().sim.opened.project;
            assert_eq!(project.name, called(last), "{name}");
            let gone = harness.query_by_role_and_label(ROW, called(first));
            assert!(gone.is_none(), "{name}");
        }
        // The wheel goes there too.
        let mut harness = window(vec2(1360.0, 480.0), Theme::Dark);
        harness.state_mut().open_example(first);
        harness.run_steps(3);
        harness.get_by_label(tr("Examples", "Exemplos")).click();
        harness.run_steps(4);
        let inside = harness
            .get_by_role_and_label(ROW, called(first))
            .rect()
            .center()
            + vec2(0.0, 40.0);
        to_the_end(&mut harness, inside);
        assert_eq!(fades(&harness, inside), [true, false]);
        harness.get_by_role_and_label(ROW, called(last)).click();
        harness.run_steps(4);
        assert_eq!(harness.state().sim.opened.project.name, called(last));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_guide_in_the_inspector_is_read_to_its_end_at_any_height() {
        for (size, theme, name) in [
            (vec2(1360.0, 860.0), Theme::Light, "860"),
            (vec2(1360.0, 620.0), Theme::Dark, "620"),
            (vec2(1360.0, 480.0), Theme::Light, "480"),
            (vec2(390.0, 760.0), Theme::Dark, "phone"),
        ] {
            let mut harness = window(size, theme);
            harness.run_steps(3);
            harness.state_mut().asked = Some(Thing::Part(1));
            harness.state_mut().shelf.placed = card::Page::Wiring;
            harness.run_steps(4);
            let panels = harness.state().panels.clone();
            let title = tr("Settings", "Ajustes");
            let at = harness.get_by_label(title).rect().center();
            let panel = panels.iter().find(|panel| panel.contains(at)).unwrap();
            assert!(panel.bottom() < size.y, "{name}: {panel:?}");
            let inside = panel.center();
            // What is cut at the bottom fades, until the end is reached.
            let edges = fades(&harness, inside);
            picture(&mut harness, &format!("inspector-{name}.png"));
            assert_eq!(edges, [false, true], "{name}");
            to_the_end(&mut harness, inside);
            let edges = fades(&harness, inside);
            picture(&mut harness, &format!("inspector-{name}-end.png"));
            assert!(bar_of(&harness, inside) > panel.right() - 14.0, "{name}");
            assert_eq!(edges, [true, false], "{name}");
        }
    }
}
