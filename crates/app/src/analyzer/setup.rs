//! The buttons over the traces: which points are recorded, how they are read,
//! what is waited for, and what is saved.

use eframe::egui::{
    self, Color32, Popup, PopupCloseBehavior, RichText, ScrollArea, Stroke, TextEdit, Ui, pos2,
    vec2,
};
use protobench_instruments::{Level, Limit, Want, Way, csv, time, vcd};
use protobench_project::Terminal;

use super::tape::{Analyzer, Kind, LINES, Stage, Waits, length_of, number};
use crate::{
    app::App,
    schematic,
    scope::{color, name_of, points, under::entry},
    sim::Sim,
    text::{short, tr},
    theme::{self, Glass, icon},
};

/// How wide what opens under a button is.
const WIDE: f32 = 300.0;
/// The rates a serial line most often has.
const RATES: [f64; 6] = [9_600.0, 19_200.0, 38_400.0, 57_600.0, 115_200.0, 250_000.0];

impl App {
    /// All the buttons, in as many rows as they take.
    pub(super) fn analyzer_tools(&mut self, ui: &mut Ui, glass: Glass) {
        let t = theme::of(ui);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            self.analyzer_runs(ui);
            let analyzer = self.states.get_mut::<Analyzer>();
            let sim = &mut self.sim;

            let name = tr("Points", "Pontos");
            let button = theme::button(ui, icon::WIRE, name, t.ink);
            stays(&button, glass, |ui| analyzer.choose_points(ui, sim));

            let button = theme::button(ui, icon::LABELS, tr("Read as", "Ler como"), t.ink);
            stays(&button, glass, |ui| analyzer.choose_buses(ui, sim));

            let waits = analyzer.waits.clone();
            let is_set = waits != Waits::Nothing;
            let name = if is_set {
                let told = short(&analyzer.waits_for(sim), 28);
                format!("{} {told}", tr("Wait for", "Esperar"))
            } else {
                tr("Trigger", "Gatilho").to_owned()
            };
            let ink = if is_set { t.accent } else { t.ink };
            let button = theme::button_with(ui, &name, ink, flag);
            stays(&button, glass, |ui| analyzer.choose_trigger(ui, sim));

            let name = tr("Cursors", "Cursores");
            let on = analyzer.cursors.is_some();
            if theme::drawn_button(ui, name, on, cursors)
                .on_hover_text(tr(
                    "Two cursors to measure between. They take hold of the edges",
                    "Dois cursores para medir entre eles. Eles grudam nas bordas",
                ))
                .clicked()
            {
                analyzer.toggle_cursors();
            }
            for (name, times) in [
                (tr("Less time", "Menos tempo"), 0.5),
                (tr("More time", "Mais tempo"), 2.0),
            ] {
                let is_more = times < 1.0;
                let button = theme::drawn_button(ui, name, false, |painter, middle, ink| {
                    glass_sign(painter, middle, ink, is_more);
                });
                if button.on_hover_text(name).clicked() {
                    analyzer.zoom(times, None);
                }
            }
            let name = tr("All of it", "Tudo");
            if theme::drawn_button(ui, name, false, ends)
                .on_hover_text(name)
                .clicked()
            {
                analyzer.show_all();
            }
            let button = theme::button_with(ui, tr("Save", "Salvar"), t.ink, schematic::tray);
            let mut kept = None;
            opens(&button, glass, |ui| {
                let is_part = analyzer.cursors.is_some();
                let about = if is_part {
                    tr("Between the cursors", "Entre os cursores")
                } else {
                    tr("All that was recorded", "Tudo o que foi gravado")
                };
                ui.label(
                    RichText::new(about)
                        .font(theme::regular(11.5))
                        .color(t.ink_dim),
                );
                let vcd = tr("for GTKWave and PulseView", "para GTKWave e PulseView");
                let csv = tr("for a spreadsheet", "para uma planilha");
                for (name, beside) in [("VCD", vcd), ("CSV", csv)] {
                    if entry(ui, name, beside, t.ink) {
                        kept = Some(name);
                    }
                }
            });
            if !analyzer.follows && analyzer.stage != Stage::Stopped {
                let name = tr("Go along with it", "Acompanhar");
                if theme::icon_button(ui, icon::NEXT, name, false)
                    .on_hover_text(name)
                    .clicked()
                {
                    analyzer.follows = true;
                }
            }
            if let Some(kept) = kept {
                self.save_signals(kept);
            }
        });
    }

    /// What records, and what makes the bench under it go or stand still: it
    /// is covered.
    fn analyzer_runs(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let analyzer = self.states.get_mut::<Analyzer>();
        if analyzer.stage == Stage::Stopped {
            let name = tr("Record", "Gravar");
            if theme::main_button_with(ui, name, |painter, at, ink| {
                painter.circle_filled(at, 5.0, ink);
            })
            .clicked()
            {
                analyzer.record(&mut self.sim);
            }
        } else {
            let name = tr("Stop", "Parar");
            let button = theme::button_as_tall(ui, 32.0, name, t.ink, |painter, at, ink| {
                let square = egui::Rect::from_center_size(at, vec2(9.0, 9.0));
                painter.rect_filled(square, 2.0, ink);
            });
            if button.clicked() {
                analyzer.stop(&mut self.sim);
            }
        }
        let (sign, name) = if self.sim.running {
            (icon::PAUSE, tr("Pause the bench", "Pausar a bancada"))
        } else {
            (icon::PLAY, tr("Run the bench", "Ligar a bancada"))
        };
        if theme::icon_button(ui, sign, name, false)
            .on_hover_text(name)
            .clicked()
        {
            self.sim.run_or_pause();
        }
    }

    /// Saves what was recorded, or what of it is between the cursors.
    fn save_signals(&mut self, kept: &str) {
        let analyzer = self.states.get::<Analyzer>();
        let Some(capture) = analyzer.tape.capture() else {
            return;
        };
        let (from, to) = analyzer.saved();
        let (ending, text) = match kept {
            "VCD" => ("vcd", vcd(capture, from, to)),
            _ => ("csv", csv(capture, from, to)),
        };
        let word = tr("signals", "sinais");
        let project = &self.sim.opened.project.name;
        let name = format!("{}-{word}", protobench_publish::slug(project));
        #[cfg(test)]
        let folder = analyzer.folder.clone();
        #[cfg(not(test))]
        let folder: Option<std::path::PathBuf> = None;
        self.save_file(&name, ending, text.as_bytes(), folder.as_deref());
    }
}

impl Analyzer {
    /// Every point there is to record: a click puts it among the lines, or
    /// takes it away.
    fn choose_points(&mut self, ui: &mut Ui, sim: &mut Sim) {
        let t = theme::of(ui);
        let (pins, legs) = points(sim);
        // Those that were chosen are there even when nothing is on them.
        let mut all: Vec<Terminal> = pins.into_iter().chain(legs).collect();
        for at in &self.lines {
            if !all.contains(at) {
                all.push(*at);
            }
        }
        let count = self.lines.len();
        let told = format!("{count}/{LINES}");
        ui.horizontal(|ui| {
            ui.label(theme::section(t, tr("Points to record", "Pontos a gravar")));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(told)
                        .font(theme::regular(11.0))
                        .color(t.ink_dim),
                );
            });
        });
        ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                for at in all {
                    let line = self.lines.iter().position(|line| *line == at);
                    let dot = line.map(|line| color(t, line));
                    if theme::chip(ui, &name_of(at, sim), line.is_some(), dot).clicked() {
                        match line {
                            Some(line) => self.remove(sim, line),
                            None => self.add(sim, at),
                        }
                    }
                }
            });
        });
        if count >= LINES {
            let full = tr(
                "That is all it takes: take one away for another.",
                "É tudo o que cabe: tire um para pôr outro.",
            );
            ui.label(
                RichText::new(full)
                    .font(theme::regular(11.5))
                    .color(t.ink_dim),
            );
        }
    }

    /// What is read on the lines, how, and what else can be.
    fn choose_buses(&mut self, ui: &mut Ui, sim: &mut Sim) {
        let t = theme::of(ui);
        let mut gone = None;
        let mut changed = false;
        for (n, bus) in self.buses.iter_mut().enumerate() {
            ui.push_id(n, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(bus.kind.name())
                            .font(theme::bold(12.5))
                            .color(t.ink),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let name = format!("{} {}", tr("Do not read", "Não ler"), bus.kind.name());
                        if theme::icon_button(ui, icon::CLOSE, &name, false).clicked() {
                            gone = Some(n);
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                    let kind = bus.kind;
                    for (at, (name, is_spare, _)) in bus.lines.iter_mut().zip(kind.lines()) {
                        let on = at.and_then(|at| self.lines.iter().position(|l| *l == at));
                        let point = at.map_or("–".to_owned(), |at| name_of(at, sim));
                        let dot = on.map_or(t.ink_faint, |on| color(t, on));
                        let button = theme::chip(ui, &format!("{name}: {point}"), false, Some(dot));
                        let hint = tr(
                            "The point this line is on: click for the next",
                            "O ponto em que esta linha está: clique para o próximo",
                        );
                        if button.on_hover_text(hint).clicked() {
                            let next = self.lines.get(on.map_or(0, |on| on + 1)).copied();
                            // After the last comes none, where there may be none.
                            let first = self.lines.first().copied().filter(|_| !is_spare);
                            *at = next.or(first);
                            changed = true;
                        }
                    }
                    if kind == Kind::Uart {
                        let known = self.heard.get(n).and_then(|heard| heard.baud);
                        let auto = known.filter(|_| bus.baud.is_none());
                        let auto =
                            auto.map_or("auto".to_owned(), |baud| format!("auto · {baud:.0}"));
                        if theme::chip(ui, &auto, bus.baud.is_none(), None).clicked() {
                            (bus.baud, changed) = (None, true);
                        }
                        for rate in RATES {
                            let on = bus.baud == Some(rate);
                            if theme::chip(ui, &format!("{rate:.0}"), on, None).clicked() {
                                (bus.baud, changed) = (Some(rate), true);
                            }
                        }
                    }
                });
                if bus.kind == Kind::Spi {
                    ui.horizontal(|ui| {
                        let mode = tr("Mode", "Modo");
                        ui.label(
                            RichText::new(mode)
                                .font(theme::regular(12.0))
                                .color(t.ink_dim),
                        );
                        let modes = [(0, "0"), (1, "1"), (2, "2"), (3, "3")];
                        if let Some(mode) = theme::segmented(ui, &modes, bus.mode) {
                            (bus.mode, changed) = (mode, true);
                        }
                        let firsts = [(false, "MSB"), (true, "LSB")];
                        if let Some(first) = theme::segmented(ui, &firsts, bus.lowest_first) {
                            (bus.lowest_first, changed) = (first, true);
                        }
                    });
                }
            });
            theme::rule(ui);
        }
        if changed {
            self.forget_said();
        }
        if let Some(gone) = gone {
            self.remove_bus(gone);
        }
        ui.label(theme::section(t, tr("Read as well", "Ler também")));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            for kind in Kind::ALL {
                if theme::chip(ui, kind.name(), false, None).clicked() {
                    self.add_bus(sim, kind);
                }
            }
        });
    }

    /// What is waited for, in words.
    pub(super) fn waits_for(&self, sim: &Sim) -> String {
        let is = |level: Level| match level {
            Level::High => tr("high", "alto"),
            Level::Low => tr("low", "baixo"),
            Level::Open => tr("either", "qualquer"),
        };
        match &self.waits {
            Waits::Nothing => String::new(),
            Waits::Edge(at, way) => {
                let does = match way {
                    Way::Up => tr("to rise", "subir"),
                    Way::Down => tr("to fall", "descer"),
                    Way::Either => tr("to change", "mudar"),
                };
                format!("{} {does}", name_of(*at, sim))
            }
            Waits::Levels(all) => {
                let all = all.iter();
                let all = all.map(|(at, level)| format!("{} {}", name_of(*at, sim), is(*level)));
                all.collect::<Vec<_>>().join(", ")
            }
            Waits::Pulse { at, level, limit } => {
                let (sign, long) = match limit {
                    Limit::Narrower(long) => ("<", long),
                    Limit::Wider(long) => (">", long),
                };
                let name = name_of(*at, sim);
                format!("{name} {} {sign} {}", is(*level), time(*long))
            }
            Waits::Said { bus, want } => {
                let bus = self.buses.get(*bus).map_or("", |bus| bus.kind.name());
                match want {
                    Want::Any => bus.to_owned(),
                    Want::Address(address) => format!("{bus} 0x{address:02X}"),
                    Want::Value(value) => format!("{bus} 0x{value:02X}"),
                    Want::Broken => format!("{bus}: {}", tr("a fault", "um erro")),
                }
            }
        }
    }

    /// What to wait for: the kind of thing, and then its own choices.
    fn choose_trigger(&mut self, ui: &mut Ui, sim: &Sim) {
        let t = theme::of(ui);
        ui.label(theme::section(
            t,
            tr("Hold the picture when", "Prender a imagem quando"),
        ));
        let kinds = [
            (0, tr("Never", "Nunca")),
            (1, tr("Edge", "Borda")),
            (2, tr("Levels", "Níveis")),
            (3, tr("Pulse", "Pulso")),
            (4, tr("Frame", "Frame")),
        ];
        let is = self.waits_kind();
        if let Some(kind) = theme::segmented(ui, &kinds, is)
            && kind != is
        {
            self.wait_for_a(kind);
        }
        ui.add_space(4.0);
        let mut waits = self.waits.clone();
        match &mut waits {
            Waits::Nothing => {}
            Waits::Edge(at, way) => {
                self.which_line(ui, sim, at);
                let ways = [
                    (Way::Up, tr("Rises", "Sobe")),
                    (Way::Down, tr("Falls", "Desce")),
                    (Way::Either, tr("Changes", "Muda")),
                ];
                *way = theme::segmented(ui, &ways, *way).unwrap_or(*way);
            }
            Waits::Levels(all) => self.which_levels(ui, sim, all),
            Waits::Pulse { at, level, limit } => {
                self.which_line(ui, sim, at);
                let levels = [
                    (Level::High, tr("High", "Alto")),
                    (Level::Low, tr("Low", "Baixo")),
                    (Level::Open, tr("Either", "Qualquer")),
                ];
                *level = theme::segmented(ui, &levels, *level).unwrap_or(*level);
                let (mut is_wider, mut long) = match *limit {
                    Limit::Narrower(long) => (false, long),
                    Limit::Wider(long) => (true, long),
                };
                ui.horizontal(|ui| {
                    let sides = [
                        (false, tr("Shorter than", "Menor que")),
                        (true, tr("Longer than", "Maior que")),
                    ];
                    is_wider = theme::segmented(ui, &sides, is_wider).unwrap_or(is_wider);
                    let name = tr("How long, such as 10 us", "Quanto tempo, como 10 us");
                    let is_right = length_of(&self.typed).is_some();
                    if field(ui, &mut self.typed, name, is_right) {
                        long = length_of(&self.typed).unwrap_or(long);
                    }
                });
                *limit = if is_wider {
                    Limit::Wider(long)
                } else {
                    Limit::Narrower(long)
                };
            }
            Waits::Said { bus, want } => self.which_talk(ui, bus, want),
        }
        if self.buses.is_empty() && is == 0 {
            let hint = tr(
                "To wait for something said on a bus, say first how to read it, in Read as.",
                "Para esperar algo dito num barramento, diga antes como ler, em Ler como.",
            );
            ui.label(
                RichText::new(hint)
                    .font(theme::regular(11.5))
                    .color(t.ink_dim),
            );
        }
        if waits != self.waits && self.waits_kind() == is {
            self.wait_for(waits);
        }
    }

    fn waits_kind(&self) -> i32 {
        match self.waits {
            Waits::Nothing => 0,
            Waits::Edge(..) => 1,
            Waits::Levels(_) => 2,
            Waits::Pulse { .. } => 3,
            Waits::Said { .. } => 4,
        }
    }

    /// Waits for something of another kind, on the first line there is.
    fn wait_for_a(&mut self, kind: i32) {
        if kind == 3 {
            "10 us".clone_into(&mut self.typed);
        }
        let first = match (self.lines.first(), kind) {
            (Some(at), 1..=3) => *at,
            (_, 4) if !self.buses.is_empty() => {
                self.typed.clear();
                self.wait_for(Waits::Said {
                    bus: 0,
                    want: Want::Any,
                });
                return;
            }
            (_, 0) => return self.wait_for(Waits::Nothing),
            _ => return,
        };
        self.wait_for(match kind {
            1 => Waits::Edge(first, Way::Up),
            2 => Waits::Levels(vec![(first, Level::High)]),
            _ => Waits::Pulse {
                at: first,
                level: Level::High,
                limit: Limit::Narrower(10_000_000),
            },
        });
    }

    fn which_line(&self, ui: &mut Ui, sim: &Sim, at: &mut Terminal) {
        let t = theme::of(ui);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            for (n, line) in self.lines.iter().enumerate() {
                let dot = Some(color(t, n));
                if theme::chip(ui, &name_of(*line, sim), line == at, dot).clicked() {
                    *at = *line;
                }
            }
        });
    }

    /// Each line, at any level, high or low: a click goes to the next.
    fn which_levels(&self, ui: &mut Ui, sim: &Sim, all: &mut Vec<(Terminal, Level)>) {
        let t = theme::of(ui);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            for (n, line) in self.lines.iter().enumerate() {
                let place = all.iter().position(|(at, _)| at == line);
                let level = place.map(|place| all[place].1);
                let sign = match level {
                    Some(Level::High) => "1",
                    Some(Level::Low) => "0",
                    _ => "×",
                };
                let name = format!("{} {sign}", name_of(*line, sim));
                if theme::chip(ui, &name, level.is_some(), Some(color(t, n))).clicked() {
                    match (place, level) {
                        (Some(place), Some(Level::High)) => all[place].1 = Level::Low,
                        // One stays: with none it would be waiting for nothing.
                        (Some(place), _) if all.len() > 1 => {
                            all.remove(place);
                        }
                        (Some(place), _) => all[place].1 = Level::High,
                        (None, _) => all.push((*line, Level::High)),
                    }
                }
            }
        });
        let hint = tr(
            "All of them at once. A click goes from any level to 1, and to 0.",
            "Todos ao mesmo tempo. Um clique vai de qualquer nível para 1, e para 0.",
        );
        ui.label(
            RichText::new(hint)
                .font(theme::regular(11.5))
                .color(t.ink_dim),
        );
    }

    /// What has to be said, and on which bus.
    fn which_talk(&mut self, ui: &mut Ui, bus: &mut usize, want: &mut Want) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            for (n, read) in self.buses.iter().enumerate() {
                if theme::chip(ui, read.kind.name(), n == *bus, None).clicked() {
                    *bus = n;
                }
            }
        });
        let kind = self.buses.get(*bus).map(|bus| bus.kind);
        let mut choices = vec![(0, tr("Anything", "Qualquer coisa"))];
        if kind == Some(Kind::I2c) {
            choices.push((1, tr("Address", "Endereço")));
        }
        choices.push((2, "Byte"));
        choices.push((3, tr("Fault", "Erro")));
        let is = match want {
            Want::Any => 0,
            Want::Address(_) => 1,
            Want::Value(_) => 2,
            Want::Broken => 3,
        };
        if let Some(chosen) = theme::segmented(ui, &choices, is) {
            if chosen == 1 { "0x27" } else { "0x41" }.clone_into(&mut self.typed);
            *want = match chosen {
                1 => Want::Address(0x27),
                2 => Want::Value(0x41),
                3 => Want::Broken,
                _ => Want::Any,
            };
        }
        let read = number(&self.typed);
        let (name, is_right) = match want {
            Want::Address(_) => (
                tr("Address, such as 0x27", "Endereço, como 0x27"),
                read.is_some_and(|read| read < 0x80),
            ),
            Want::Value(_) => (
                tr("Byte, such as 0x41", "Byte, como 0x41"),
                read.is_some_and(|read| read < 0x200),
            ),
            Want::Any | Want::Broken => return,
        };
        if field(ui, &mut self.typed, name, is_right)
            && let Some(read) = number(&self.typed)
        {
            match want {
                Want::Address(address) => {
                    let read = u8::try_from(read).ok().filter(|read| *read < 0x80);
                    *address = read.unwrap_or(*address);
                }
                Want::Value(value) if read < 0x200 => *value = read,
                _ => {}
            }
        }
    }
}

/// A short field, in red while what is in it says nothing. Answers whether it
/// was changed.
fn field(ui: &mut Ui, text: &mut String, name: &str, is_right: bool) -> bool {
    let t = theme::of(ui);
    let ink = if is_right { t.ink } else { t.danger };
    let edit = TextEdit::singleline(text)
        .font(egui::FontId::monospace(12.0))
        .text_color(ink)
        .desired_width(74.0);
    let response = ui.add(edit);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
    response.on_hover_text(name).changed()
}

/// What opens under a button, on glass, and closes with a click.
fn opens(button: &egui::Response, glass: Glass, add: impl FnOnce(&mut Ui)) {
    let popup = Popup::menu(button).gap(8.0).frame(egui::Frame::NONE);
    popup.show(|ui| held(ui, glass, add));
}

/// The same, that stays while something in it is clicked.
fn stays(button: &egui::Response, glass: Glass, add: impl FnOnce(&mut Ui)) {
    let popup = Popup::menu(button).gap(8.0).frame(egui::Frame::NONE);
    let popup = popup.close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    popup.show(|ui| held(ui, glass, add));
}

fn held(ui: &mut Ui, glass: Glass, add: impl FnOnce(&mut Ui)) {
    glass.panel(ui, 14, 12, |ui| {
        ui.set_width(WIDE);
        ui.spacing_mut().item_spacing.y = 6.0;
        add(ui);
    });
}

/// An edge with a flag on it.
fn flag(painter: &egui::Painter, middle: egui::Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    let line = [(-6.5, 5.5), (-1.0, 5.5), (-1.0, -5.5), (6.5, -5.5)];
    let line = line.map(|(x, y)| middle + vec2(x, y)).to_vec();
    painter.add(egui::Shape::line(line, stroke));
    painter.circle_filled(middle + vec2(-1.0, 0.0), 2.4, ink);
}

/// Two upright lines, and what is between them.
fn cursors(painter: &egui::Painter, middle: egui::Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    for x in [-5.5, 5.5] {
        painter.vline(middle.x + x, (middle.y - 7.0)..=(middle.y + 7.0), stroke);
    }
    painter.hline((middle.x - 3.0)..=(middle.x + 3.0), middle.y, stroke);
}

/// A lens, with a sign of more or of less in it.
fn glass_sign(painter: &egui::Painter, middle: egui::Pos2, ink: Color32, is_more: bool) {
    let stroke = Stroke::new(1.5, ink);
    let lens = middle - vec2(1.5, 1.5);
    painter.circle_stroke(lens, 5.5, stroke);
    painter.line_segment([lens + vec2(4.0, 4.0), lens + vec2(8.5, 8.5)], stroke);
    painter.hline((lens.x - 2.5)..=(lens.x + 2.5), lens.y, stroke);
    if is_more {
        painter.vline(lens.x, (lens.y - 2.5)..=(lens.y + 2.5), stroke);
    }
}

/// From one end to the other.
fn ends(painter: &egui::Painter, middle: egui::Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    for side in [-1.0, 1.0] {
        let end = middle.x + side * 7.5;
        painter.vline(end, (middle.y - 5.5)..=(middle.y + 5.5), stroke);
        let tip = pos2(end - side * 2.0, middle.y);
        for y in [-3.0, 3.0] {
            painter.line_segment([tip, tip + vec2(-side * 3.0, y)], stroke);
        }
    }
    painter.hline((middle.x - 5.5)..=(middle.x + 5.5), middle.y, stroke);
}
