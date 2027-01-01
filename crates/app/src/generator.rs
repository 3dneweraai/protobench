//! The generators: what puts a signal on a point of the circuit with no
//! program for it. They are set beside the bench, and one that is turned
//! plays something else at once, with everything running.

use eframe::egui::{
    self, Align, Color32, FontId, Id, Key, Layout, Modifiers, Painter, Pos2, Rect, RichText, Sense,
    Shape, Stroke, StrokeKind, TextEdit, Ui, Vec2, pos2, vec2,
};
use protobench_instruments::{MOST_VOLTS, Wave};
use protobench_project::{Generator, Project, Terminal};

use crate::{
    app::App,
    bars::{Bar, OnBar},
    column::Column,
    feature::{Action, Feature, Section, Sign, on_desk},
    files::one_line as cut,
    scope::{name_of, points},
    text::tr,
    theme::{self, Glass, Tokens, icon},
};

#[cfg(not(target_arch = "wasm32"))]
mod tools;
mod words;

use words::{
    COLUMNS, bytes_of, bytes_written, drawn, many_lines, one_line, steps_of, steps_written, table,
    value_of, written,
};

/// What the generators add to the window.
pub(crate) const FEATURE: Feature = Feature::new("generator")
    .actions(ACTIONS)
    .places(&[("generators", "the generators")])
    .shows(&[("the generators", |app| app.is_in_column(&COLUMN))])
    .column(&COLUMN)
    .bar(&[
        // One that is on goes on with nothing of it in sight.
        OnBar::new("generator", Bar::Instruments, 20).lit(any_is_on),
    ])
    .tools(on_desk!(tools::TOOLS));

/// The generators, where the inspector is.
const COLUMN: Column = Column::new("generators", App::generators).share(0.6);

const ACTIONS: &[Action] = &[
    Action::new(
        "generator",
        Section::Panels,
        ["Signal generator", "Gerador de sinais"],
        "pattern square wave pulse sine ramp serial i2c spi drive source function padrao onda \
         quadrada pulso seno rampa fonte funcao",
        Sign::Drawn(sign),
        |app, _| app.toggle_column(&COLUMN),
    )
    .key(Modifiers::NONE, Key::G)
    .on(|app| app.shows_in_column(&COLUMN))
    .at(47),
    Action::new(
        "generators off",
        Section::Bench,
        ["Turn all the generators off", "Desligar todos os geradores"],
        "stop signal silence parar sinal calar",
        Sign::Drawn(sign),
        |app, _| {
            app.change(|project| {
                for generator in &mut project.generators {
                    generator.on = false;
                }
            });
        },
    )
    .unless(|app| (!any_is_on(app)).then(|| tr("No generator is on", "Nenhum gerador está ligado")))
    .at(95),
];

fn any_is_on(app: &App) -> bool {
    app.sim.opened.project.generators.iter().any(|one| one.on)
}

/// A square wave, and where it comes out of.
fn sign(painter: &Painter, middle: Pos2, ink: Color32) {
    let line = [
        (-8.0, 4.5),
        (-4.0, 4.5),
        (-4.0, -4.5),
        (0.5, -4.5),
        (0.5, 4.5),
        (5.0, 4.5),
        (5.0, -4.5),
        (8.0, -4.5),
    ];
    let line = line.map(|(x, y)| middle + vec2(x, y)).to_vec();
    painter.add(Shape::line(line, Stroke::new(1.5, ink)));
}

/// How the column was left.
#[derive(Debug, Default)]
struct Bench {
    /// The generator that is open, by its name.
    open: Option<String>,
    /// The output that a point is being chosen for.
    picking: Option<usize>,
    /// The field that is typed into, and what is in it so far.
    typed: Option<(Id, String)>,
    /// What is being drawn, while the hand is down, and where it was.
    drawing: Option<([Option<f64>; COLUMNS], usize)>,
}

/// The kinds of wave there are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shapes {
    Square,
    Pulses,
    Sine,
    Ramp,
    Drawn,
    Serial,
    I2c,
    Spi,
}

impl Shapes {
    const ALL: [Self; 8] = [
        Self::Square,
        Self::Pulses,
        Self::Sine,
        Self::Ramp,
        Self::Drawn,
        Self::Serial,
        Self::I2c,
        Self::Spi,
    ];

    fn of(wave: &Wave) -> Self {
        match wave {
            Wave::Square { .. } => Self::Square,
            Wave::Pulses { .. } => Self::Pulses,
            Wave::Sine { .. } => Self::Sine,
            Wave::Ramp { .. } => Self::Ramp,
            Wave::Table { .. } => Self::Drawn,
            Wave::Serial { .. } => Self::Serial,
            Wave::I2c { .. } => Self::I2c,
            Wave::Spi { .. } => Self::Spi,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Square => tr("Square", "Quadrada"),
            Self::Pulses => tr("Pulses", "Pulsos"),
            Self::Sine => tr("Sine", "Seno"),
            Self::Ramp => tr("Ramp", "Rampa"),
            Self::Drawn => tr("Drawn", "Desenhada"),
            Self::Serial => "Serial",
            Self::I2c => "I²C",
            Self::Spi => "SPI",
        }
    }

    /// What it is to begin with.
    fn usual(self) -> Wave {
        match self {
            Self::Square => Wave::Square {
                hertz: 1_000.0,
                duty: 0.5,
            },
            Self::Pulses => Wave::Pulses {
                count: 5,
                high: 1e-3,
                low: 1e-3,
                every: Some(0.1),
            },
            Self::Sine => Wave::Sine {
                hertz: 50.0,
                low: 0.0,
                high: MOST_VOLTS,
            },
            Self::Ramp => Wave::Ramp {
                start: 0.0,
                end: MOST_VOLTS,
                seconds: 1.0,
            },
            Self::Drawn => {
                let half = |n| Some(if n < COLUMNS / 2 { MOST_VOLTS } else { 0.0 });
                table(&std::array::from_fn(half), 0.01)
            }
            Self::Serial => Wave::Serial {
                text: "on\n".to_owned(),
                baud: 9_600.0,
                every: Some(1.0),
            },
            Self::I2c => Wave::I2c {
                address: 0x27,
                write: vec![0],
                read: 0,
                hertz: 100_000.0,
                every: Some(0.1),
            },
            Self::Spi => Wave::Spi {
                bytes: vec![0x55],
                hertz: 1e6,
                mode: 0,
                lowest_first: false,
                every: Some(0.1),
            },
        }
    }
}

/// What a generator plays, in few words.
fn about(wave: &Wave) -> String {
    let shape = Shapes::of(wave).name();
    let more = match wave {
        Wave::Square { hertz, duty } => {
            format!("{} · {}%", written(*hertz, "Hz"), written(duty * 100.0, ""))
        }
        Wave::Pulses { count, high, .. } => format!("{count} × {}", written(*high, "s")),
        Wave::Sine { hertz, .. } => written(*hertz, "Hz"),
        Wave::Ramp { seconds, .. } => written(*seconds, "s"),
        Wave::Table { every, .. } => every.map_or(String::new(), |every| written(every, "s")),
        Wave::Serial { text, .. } => format!("\"{}\"", one_line(text)),
        Wave::I2c { address, .. } => format!("0x{address:02X}"),
        Wave::Spi { bytes, .. } => bytes_written(bytes),
    };
    format!("{shape} {more}")
}

/// What was done in the column to one of them.
enum Done {
    Changed(Generator),
    Gone,
}

impl App {
    /// The column: each generator there is, and the one that is open with all
    /// that can be set on it.
    fn generators(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        let t = theme::of(ui);
        ui.set_max_height(size.y);
        glass.panel(ui, 16, 14, |ui| {
            ui.set_width(size.x - 28.0);
            ui.horizontal(|ui| {
                ui.set_height(28.0);
                let name = tr("Signal generators", "Geradores de sinais");
                ui.label(RichText::new(name).font(theme::bold(14.0)).color(t.ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false).clicked() {
                        self.clear_column();
                    }
                    let name = tr("New generator", "Gerador novo");
                    let new = theme::icon_button(ui, icon::PLUS, name, false);
                    if new.on_hover_text(name).clicked() {
                        self.new_generator();
                    }
                });
            });
            ui.add_space(4.0);
            let tall = (size.y - 28.0 - 28.0 - 4.0 - 12.0).max(60.0);
            egui::ScrollArea::vertical()
                .id_salt("generators")
                .max_height(tall)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    self.all_generators(ui, t);
                });
        });
    }

    fn all_generators(&mut self, ui: &mut Ui, t: Tokens) {
        let all = self.sim.opened.project.generators.clone();
        if all.is_empty() {
            let nothing = tr(
                "A generator puts a signal on a pin or a leg with no program for it: a wave, a \
                 drawing, or a message on a serial line, I²C or SPI. It has 50 Ω, as one on a \
                 table does.",
                "Um gerador põe um sinal num pino ou numa perna sem programa para isso: uma onda, \
                 um desenho, ou uma mensagem em linha serial, I²C ou SPI. Ele tem 50 Ω, como um \
                 de mesa.",
            );
            let nothing = RichText::new(nothing).font(theme::regular(12.5));
            ui.label(nothing.color(t.ink_dim));
            let name = tr("New generator", "Gerador novo");
            if theme::main_button(ui, icon::PLUS, name).clicked() {
                self.new_generator();
            }
            return;
        }
        for (n, generator) in all.iter().enumerate() {
            let done = ui.push_id(&generator.id, |ui| self.generator(ui, t, generator));
            match done.inner {
                Some(Done::Changed(now)) => {
                    let mut project = self.sim.opened.project.clone();
                    project.generators[n] = now;
                    self.keep_generators(project);
                }
                Some(Done::Gone) => {
                    let mut project = self.sim.opened.project.clone();
                    project.generators.remove(n);
                    self.keep_generators(project);
                    return;
                }
                None => {}
            }
            theme::rule(ui);
        }
    }

    fn new_generator(&mut self) {
        let mut project = self.sim.opened.project.clone();
        let place = project.add_generator(Shapes::Square.usual(), vec![None]);
        let bench = self.states.get_mut::<Bench>();
        bench.open = Some(project.generators[place].id.clone());
        // The first thing to say of it is where it goes.
        bench.picking = Some(0);
        self.keep_generators(project);
    }

    /// Puts the changed generators on the bench, when one can be so.
    fn keep_generators(&mut self, project: Project) {
        if project.check().is_ok() {
            self.swap(project);
        } else {
            self.tell(tr(
                "No generator does that: it stays as it was",
                "Nenhum gerador faz isso: ele fica como estava",
            ));
        }
    }

    /// One of them: a row, and under it what can be set when it is open.
    fn generator(&mut self, ui: &mut Ui, t: Tokens, generator: &Generator) -> Option<Done> {
        let mut now = generator.clone();
        let is_open = self.states.get::<Bench>().open.as_ref() == Some(&generator.id);
        ui.horizontal(|ui| {
            ui.set_height(28.0);
            let states = [(true, tr("On", "Ligado")), (false, tr("Off", "Desligado"))];
            let wide = theme::segmented_wide(ui, &states);
            let size = vec2(ui.available_width() - wide - 8.0, 28.0);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            if response.hovered() || response.has_focus() {
                ui.painter().rect_filled(rect, 7.0, t.raised);
            }
            let ink = if generator.on { t.ink } else { t.ink_faint };
            let to = generator.to.iter().flatten();
            let to: Vec<String> = to.map(|at| name_of(*at, &self.sim)).collect();
            let to = if to.is_empty() {
                tr("on nothing", "em nada").to_owned()
            } else {
                to.join(", ")
            };
            let told = format!("{} → {to} · {}", generator.id, about(&generator.wave));
            let text = cut(ui, &told, theme::medium(12.0), ink, rect.width() - 12.0);
            let at = pos2(rect.left() + 6.0, rect.center().y - text.size().y / 2.0);
            ui.painter().galley(at, text, ink);
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, true, is_open, &told)
            });
            if response.on_hover_text(&told).clicked() {
                let bench = self.states.get_mut::<Bench>();
                bench.open = (!is_open).then(|| generator.id.clone());
                bench.picking = None;
            }
            now.on = theme::segmented(ui, &states, generator.on).unwrap_or(generator.on);
        });
        if !is_open {
            return (now != *generator).then_some(Done::Changed(now));
        }
        chips(ui, |ui| {
            let is = Shapes::of(&now.wave);
            for shape in Shapes::ALL {
                if theme::chip(ui, shape.name(), shape == is, None).clicked() && shape != is {
                    now.wave = shape.usual();
                    // Those there are stay on what they are on.
                    now.to.resize(now.wave.outputs().len(), None);
                    let first_free = now.to.iter().position(Option::is_none);
                    self.states.get_mut::<Bench>().picking = first_free;
                }
            }
        });
        self.where_it_goes(ui, t, &mut now);
        let mut fields = Fields {
            typed: &mut self.states.get_mut::<Bench>().typed,
            t,
        };
        fields.wave(ui, &mut now.wave);
        if let Wave::Table { steps, every } = &now.wave
            && let Some(wave) = self.draw_one(ui, t, steps, *every)
        {
            now.wave = wave;
        }
        let mut fields = Fields {
            typed: &mut self.states.get_mut::<Bench>().typed,
            t,
        };
        let high = tr("High level", "Nível alto");
        let has_levels = !matches!(
            now.wave,
            Wave::Sine { .. } | Wave::Ramp { .. } | Wave::Table { .. }
        );
        if has_levels {
            fields.number(ui, high, "V", &mut now.volts);
        }
        let ohms = tr("Output resistance", "Resistência de saída");
        fields.number(ui, ohms, "Ω", &mut now.ohms);
        let name = tr("Take it away", "Tirar");
        if theme::button(ui, icon::TRASH, name, t.danger).clicked() {
            return Some(Done::Gone);
        }
        (now != *generator).then_some(Done::Changed(now))
    }

    /// Each output, with the point it is on. A click on one shows the points
    /// there are to choose from.
    fn where_it_goes(&mut self, ui: &mut Ui, t: Tokens, now: &mut Generator) {
        let picking = self.states.get::<Bench>().picking;
        let mut picked = picking;
        chips(ui, |ui| {
            for (n, output) in now.wave.outputs().iter().enumerate() {
                let to = now.to[n].map(|at| name_of(at, &self.sim));
                let to = to.unwrap_or_else(|| tr("nothing", "nada").to_owned());
                let name = format!("{output} → {to}");
                if theme::chip(ui, &name, picking == Some(n), None).clicked() {
                    picked = (picking != Some(n)).then_some(n);
                }
            }
        });
        if let Some(output) = picking.filter(|n| *n < now.to.len()) {
            let title = tr("The point it goes to", "O ponto em que ele vai");
            ui.label(theme::section(t, title));
            let (mut pins, legs) = points(&self.sim);
            let free = self
                .sim
                .opened
                .project
                .board
                .pins()
                .iter()
                .map(|(at, _)| *at);
            let free: Vec<Terminal> = free.filter(|pin| !pins.contains(pin)).collect();
            pins.extend(legs);
            pins.extend(free);
            chips(ui, |ui| {
                for at in pins {
                    let is = now.to[output] == Some(at);
                    let name = name_of(at, &self.sim);
                    if theme::chip(ui, &name, is, None).clicked() {
                        now.to[output] = (!is).then_some(at);
                        // On to the next that goes nowhere yet.
                        picked = now.to.iter().position(Option::is_none);
                    }
                }
            });
        }
        self.states.get_mut::<Bench>().picking = picked;
    }

    /// A wave drawn by hand, from left to right, over and over.
    fn draw_one(
        &mut self,
        ui: &mut Ui,
        t: Tokens,
        steps: &[(f64, Option<f64>)],
        every: Option<f64>,
    ) -> Option<Wave> {
        let last = steps.last().map_or(0.0, |(at, _)| *at);
        let long = every.unwrap_or(last * 1.25).max(1e-5);
        let size = vec2(ui.available_width(), 96.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let name = tr("Draw the wave here", "Desenhe a onda aqui");
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, name));
        let room = rect.shrink2(vec2(6.0, 8.0));
        let bench = self.states.get_mut::<Bench>();
        let was = drawn(steps, long);
        let mut columns = bench.drawing.map_or(was, |(columns, _)| columns);
        if let Some(at) = response.interact_pointer_pos()
            && (response.is_pointer_button_down_on() || response.clicked())
        {
            let (column, level) = under(at, room);
            let from = bench.drawing.map_or(column, |(_, from)| from);
            // A quick hand jumps over some.
            columns[from.min(column)..=from.max(column)].fill(Some(level));
            bench.drawing = Some((columns, column));
        }
        let is_done = bench.drawing.is_some() && !response.is_pointer_button_down_on();
        if is_done {
            bench.drawing = None;
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 8.0, t.inset);
        for part in [0.0, 0.5, 1.0] {
            let y = egui::lerp(room.bottom()..=room.top(), part);
            painter.hline(room.x_range(), y, Stroke::new(1.0, t.rule));
        }
        let x = |column: usize| {
            #[allow(clippy::cast_precision_loss)]
            let part = column as f32 / COLUMNS as f32;
            egui::lerp(room.x_range(), part)
        };
        let mut line: Vec<Pos2> = Vec::new();
        let stroke = Stroke::new(1.8, t.accent);
        for (column, level) in columns.iter().enumerate() {
            let Some(level) = level else {
                painter.add(Shape::line(std::mem::take(&mut line), stroke));
                continue;
            };
            #[allow(clippy::cast_possible_truncation)]
            let part = (level / MOST_VOLTS) as f32;
            let y = egui::lerp(room.bottom()..=room.top(), part);
            line.extend([pos2(x(column), y), pos2(x(column + 1), y)]);
        }
        painter.add(Shape::line(line, stroke));
        let corner = rect.right_top() + vec2(-6.0, 4.0);
        let told = format!("{} · {}", written(MOST_VOLTS, "V"), written(long, "s"));
        let font = FontId::monospace(10.0);
        painter.text(corner, egui::Align2::RIGHT_TOP, told, font, t.ink_faint);
        (is_done && columns != was).then(|| table(&columns, long))
    }
}

/// The column of a drawing that is under a point, and the volts there, by
/// tenths.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn under(at: Pos2, room: Rect) -> (usize, f64) {
    let part = ((at.x - room.left()) / room.width()).clamp(0.0, 1.0);
    #[allow(clippy::cast_precision_loss)]
    let column = (part * COLUMNS as f32) as usize;
    let up = ((room.bottom() - at.y) / room.height()).clamp(0.0, 1.0);
    let level = (f64::from(up) * MOST_VOLTS * 10.0).round() / 10.0;
    (column.min(COLUMNS - 1), level)
}

/// Chips in as many rows as they take.
fn chips(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
        add(ui);
    });
}

/// The fields of what is open: each is taken in when it is left.
struct Fields<'a> {
    typed: &'a mut Option<(Id, String)>,
    t: Tokens,
}

impl Fields<'_> {
    /// A name with a field after it. Answers what was typed, once it is, when
    /// `is_right` takes it.
    fn text(
        &mut self,
        ui: &mut Ui,
        name: &str,
        shown: &str,
        is_right: impl Fn(&str) -> bool,
    ) -> Option<String> {
        let t = self.t;
        let id = ui.scope_id().with(name);
        let mut text = match &*self.typed {
            Some((typed, text)) if *typed == id => text.clone(),
            _ => shown.to_owned(),
        };
        let mut done = None;
        ui.horizontal(|ui| {
            ui.set_height(28.0);
            // All the fields begin at one place, however long the names are.
            let half = (ui.available_width() / 2.0).min(170.0);
            let label = RichText::new(name).font(theme::regular(12.0));
            ui.label(label.color(t.ink_dim));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ink = if is_right(&text) { t.ink } else { t.danger };
                let room = ui.available_width().min(half).max(60.0);
                let edit = TextEdit::singleline(&mut text)
                    .id(id)
                    .font(FontId::monospace(12.0))
                    .text_color(ink)
                    .margin(egui::Margin::symmetric(8, 5))
                    .desired_width(room - 16.0);
                let edit = ui.add(edit);
                edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
                if edit.has_focus() {
                    *self.typed = Some((id, text.clone()));
                    let ring = Stroke::new(2.0, t.accent);
                    ui.painter()
                        .rect_stroke(edit.rect, 6.0, ring, StrokeKind::Inside);
                } else if self.typed.take_if(|(typed, _)| *typed == id).is_some() {
                    done = Some(text.clone()).filter(|text| text != shown && is_right(text));
                }
            });
        });
        done
    }

    fn number(&mut self, ui: &mut Ui, name: &str, unit: &str, value: &mut f64) {
        let is_right = |text: &str| value_of(text, unit).is_some();
        let typed = self.text(ui, name, &written(*value, unit), is_right);
        *value = typed
            .and_then(|text| value_of(&text, unit))
            .unwrap_or(*value);
    }

    /// After how long it begins again: with nothing written, never.
    fn every(&mut self, ui: &mut Ui, every: &mut Option<f64>) {
        let name = tr("Again every", "De novo a cada");
        let shown = every.map_or(String::new(), |every| written(every, "s"));
        let is_right = |text: &str| text.trim().is_empty() || value_of(text, "s").is_some();
        if let Some(text) = self.text(ui, name, &shown, is_right) {
            *every = value_of(&text, "s");
        }
    }

    fn bytes(&mut self, ui: &mut Ui, name: &str, bytes: &mut Vec<u8>) {
        let is_right = |text: &str| bytes_of(text).is_some();
        let typed = self.text(ui, name, &bytes_written(bytes), is_right);
        if let Some(typed) = typed.and_then(|text| bytes_of(&text)) {
            *bytes = typed;
        }
    }

    /// All that can be set on a wave.
    fn wave(&mut self, ui: &mut Ui, wave: &mut Wave) {
        let pace = tr("Frequency", "Frequência");
        let clock = tr("Clock", "Clock");
        match wave {
            Wave::Square { hertz, duty } => {
                self.number(ui, pace, "Hz", hertz);
                let mut percent = *duty * 100.0;
                self.number(ui, tr("Time high", "Tempo em alto"), "%", &mut percent);
                // Only when it was changed: there and back is not the same.
                if (percent - *duty * 100.0).abs() > 0.0 {
                    *duty = percent / 100.0;
                }
            }
            Wave::Pulses {
                count,
                high,
                low,
                every,
            } => {
                self.whole(ui, tr("How many", "Quantos"), count);
                self.number(ui, tr("High for", "Em alto por"), "s", high);
                self.number(ui, tr("Low for", "Em baixo por"), "s", low);
                self.every(ui, every);
            }
            Wave::Sine { hertz, low, high } => {
                self.number(ui, pace, "Hz", hertz);
                self.number(ui, tr("From", "De"), "V", low);
                self.number(ui, tr("To", "Até"), "V", high);
            }
            Wave::Ramp {
                start,
                end,
                seconds,
            } => {
                self.number(ui, tr("From", "De"), "V", start);
                self.number(ui, tr("To", "Até"), "V", end);
                self.number(ui, tr("It takes", "Leva"), "s", seconds);
            }
            Wave::Table { steps, every } => {
                let name = tr("Times and volts", "Tempos e volts");
                let is_right = |text: &str| steps_of(text).is_some();
                let typed = self.text(ui, name, &steps_written(steps), is_right);
                if let Some(typed) = typed.and_then(|text| steps_of(&text)) {
                    *steps = typed;
                }
                self.every(ui, every);
            }
            Wave::Serial { text, baud, every } => {
                let name = tr("Text", "Texto");
                if let Some(typed) = self.text(ui, name, &one_line(text), |t| !t.is_empty()) {
                    *text = many_lines(&typed);
                }
                self.number(ui, tr("Bits a second", "Bits por segundo"), "", baud);
                self.every(ui, every);
            }
            Wave::I2c {
                address,
                write,
                read,
                hertz,
                every,
            } => {
                let name = tr("Address", "Endereço");
                let shown = format!("0x{address:02X}");
                let byte = |text: &str| {
                    let read = crate::analyzer::number(text);
                    read.and_then(|read| u8::try_from(read).ok())
                };
                let is_right = |text: &str| byte(text).is_some_and(|read| read < 0x80);
                if let Some(text) = self.text(ui, name, &shown, is_right) {
                    *address = byte(&text).unwrap_or(*address);
                }
                self.bytes(ui, tr("Writes", "Escreve"), write);
                let name = tr("Then reads, in bytes", "Depois lê, em bytes");
                let typed = self.text(ui, name, &read.to_string(), |t| byte(t).is_some());
                *read = typed.and_then(|text| byte(&text)).unwrap_or(*read);
                self.number(ui, clock, "Hz", hertz);
                self.every(ui, every);
            }
            Wave::Spi {
                bytes,
                hertz,
                mode,
                lowest_first,
                every,
            } => {
                self.bytes(ui, "Bytes", bytes);
                self.number(ui, clock, "Hz", hertz);
                ui.horizontal(|ui| {
                    let modes = [(0, "0"), (1, "1"), (2, "2"), (3, "3")];
                    let label = RichText::new(tr("Mode", "Modo")).font(theme::regular(12.0));
                    ui.label(label.color(self.t.ink_dim));
                    *mode = theme::segmented(ui, &modes, *mode).unwrap_or(*mode);
                    let firsts = [(false, "MSB"), (true, "LSB")];
                    let first = theme::segmented(ui, &firsts, *lowest_first);
                    *lowest_first = first.unwrap_or(*lowest_first);
                });
                self.every(ui, every);
            }
        }
    }

    fn whole(&mut self, ui: &mut Ui, name: &str, value: &mut u32) {
        let is_right = |text: &str| text.trim().parse::<u32>().is_ok();
        let typed = self.text(ui, name, &value.to_string(), is_right);
        *value = typed
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(*value);
    }
}

#[cfg(test)]
mod tests;
