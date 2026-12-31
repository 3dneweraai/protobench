//! The serial monitor: what the board says over its USB cable, as text, and a
//! line to type back to it.

use std::collections::VecDeque;

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Key, Layout, Painter, Pos2, Sense, Shape, Stroke,
    StrokeKind, TextFormat, Ui, Vec2, text::LayoutJob, vec2,
};
use protobench_project::Framing;

use crate::{
    app::App,
    bars::{Bar, OnBar},
    board::{Board, RATES},
    feature::{Action, Feature, Section, Sign},
    plot::{self, Plot},
    text::tr,
    theme::{self, Glass, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("monitor")
    .actions(ACTIONS)
    .places(&[("monitor", "the serial monitor")])
    .shows(&[("the serial monitor", |app| app.talk.open)])
    .bar(&[OnBar::new("monitor", Bar::Views, 50)
        .after_a_line()
        .lit(|app| app.talk.open)
        .does(|app, _| app.press_monitor(app.is_narrow()))
        .mark(|app, t| {
            // The board said something nobody has read.
            let is_fresh = app.sim.heard.fresh || app.states.get::<Board>().heard.fresh;
            (is_fresh && !app.talk.open).then_some(t.accent)
        })]);

const ACTIONS: &[Action] = &[
    Action::new(
        "monitor",
        Section::Panels,
        ["Serial monitor", "Monitor serial"],
        "console terminal print uart usb text texto println",
        Sign::Icon(icon::SERIAL),
        |app, _| {
            let shows = app.talk.open && !app.talk.plots;
            app.talk.plots = false;
            if app.comes_forward(|app| app.talk.open) && (shows || !app.talk.open) {
                app.press_monitor(app.is_narrow());
            }
        },
    )
    .on(|app| app.talk.open && !app.talk.plots && !app.is_behind())
    .at(50),
    Action::new(
        "plotter",
        Section::Panels,
        ["Serial plotter", "Plotter serial"],
        "graph chart numbers plot grafico numeros curva desenhar",
        Sign::Drawn(curve),
        |app, _| {
            let shows = app.talk.open && app.talk.plots;
            app.talk.plots = true;
            if app.comes_forward(|app| app.talk.open) && (shows || !app.talk.open) {
                app.press_monitor(app.is_narrow());
            }
        },
    )
    .on(|app| app.talk.open && app.talk.plots && !app.is_behind())
    .at(60),
];

/// Numbers drawn as a line, over the two lines they are measured from.
fn curve(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    let at = |(x, y): (f32, f32)| middle + vec2(x, y);
    let sides = [(-7.5, -7.0), (-7.5, 7.0), (7.5, 7.0)].map(at);
    painter.add(Shape::line(sides.to_vec(), stroke));
    let line = [(-4.5, 3.0), (-1.5, -2.0), (1.5, 1.0), (6.5, -5.5)].map(at);
    painter.add(Shape::line(line.to_vec(), stroke));
}

/// How many lines are kept, and how many characters in all: what a person
/// scrolls back through, not a log.
const LINES: usize = 400;
const CHARS: usize = 12_000;
/// A line the board never ends is cut at this many characters.
const LONGEST: usize = 400;
/// Under this width which board is heard has a line of its own, so tall.
pub(crate) const FOLDED: f32 = 580.0;
pub(crate) const FOLD: f32 = 36.0;
/// Rates a program is likely to have asked for, in bits a second. The chip
/// divides its clock, so what it makes is near one of them, seldom on it.
pub(crate) const USUAL: [f64; 18] = [
    300.0,
    600.0,
    1_200.0,
    2_400.0,
    4_800.0,
    9_600.0,
    14_400.0,
    19_200.0,
    28_800.0,
    31_250.0,
    38_400.0,
    57_600.0,
    74_880.0,
    115_200.0,
    230_400.0,
    250_000.0,
    500_000.0,
    1_000_000.0,
];

/// The monitor in the window: whether it shows, and the line being typed.
#[derive(Debug, Default)]
pub(crate) struct Talk {
    pub(crate) open: bool,
    pub(crate) line: String,
    /// Whether it draws the numbers that come, instead of writing them.
    pub(crate) plots: bool,
    pub(crate) look: plot::Look,
    /// Whether it is of the real board, and not of the one on the bench.
    pub(crate) real: bool,
    /// The rate picked for the real board.
    pub(crate) rate: Option<u32>,
}

/// What came over the serial port, as lines to read, among what was typed.
#[derive(Debug, Default)]
pub(crate) struct Heard {
    /// The lines, the oldest first, and whether each was typed here.
    lines: VecDeque<(String, bool)>,
    /// How many characters the last line has, while the board is still
    /// saying it; `None` once it ended.
    open: Option<usize>,
    /// The start of a character whose other bytes have not come yet.
    rest: Vec<u8>,
    /// How many characters there are in all.
    chars: usize,
    /// The numbers among them, to draw.
    pub(crate) plot: Plot,
    /// Whether something came that nobody has looked at.
    pub(crate) fresh: bool,
    /// All of it with when it was said, to be able to go back.
    log: Log,
    /// All that came since someone else took it, for who asked to be told.
    #[cfg(any(test, target_arch = "wasm32"))]
    tap: Option<String>,
}

/// What was said and typed, by when.
#[derive(Debug, Default)]
struct Log {
    /// The oldest first, each at an instant, in picoseconds.
    words: VecDeque<(u64, Word)>,
    /// How many bytes they are.
    bytes: usize,
    /// How many of them were said by the instant that is looked at, when that
    /// is before the last.
    shown: Option<usize>,
}

#[derive(Debug, Clone)]
enum Word {
    Heard(Box<[u8]>),
    Typed(Box<str>),
}

impl Word {
    fn len(&self) -> usize {
        match self {
            Self::Heard(bytes) => bytes.len(),
            Self::Typed(line) => line.len(),
        }
    }
}

/// How much is kept to go back to: more than what shows.
const LOGGED: usize = 1 << 17;

impl Log {
    fn add(&mut self, at: u64, word: Word) {
        self.go_on();
        self.bytes += word.len() + size_of::<(u64, Word)>();
        self.words.push_back((at, word));
        while self.bytes > LOGGED
            && let Some((_, gone)) = self.words.pop_front()
        {
            self.bytes -= gone.len() + size_of::<(u64, Word)>();
        }
    }

    /// What was said after the instant that is looked at never was.
    fn go_on(&mut self) {
        if let Some(shown) = self.shown.take() {
            let gone = self.words.drain(shown..);
            let gone = gone.map(|(_, word)| word.len() + size_of::<(u64, Word)>());
            self.bytes -= gone.sum::<usize>();
        }
    }
}

impl Heard {
    /// Takes in bytes the bench said by an instant, to be able to go back.
    pub(crate) fn hear_at(&mut self, at: u64, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.log.add(at, Word::Heard(bytes.into()));
            self.hear(bytes);
        }
    }

    /// The same for a line typed to it.
    pub(crate) fn typed_at(&mut self, at: u64, line: &str) {
        self.log.add(at, Word::Typed(line.into()));
        self.typed(line);
    }

    /// Shows what had been said by an instant, before now or after.
    pub(crate) fn go_to(&mut self, at: u64) {
        let mut log = std::mem::take(&mut self.log);
        let mut then = Self::default();
        let said = log.words.partition_point(|(when, _)| *when <= at);
        for (_, word) in log.words.range(..said) {
            match word {
                Word::Heard(bytes) => then.hear(bytes),
                Word::Typed(line) => then.typed(line),
            }
        }
        // It was read already, and told to who asked.
        then.fresh = false;
        #[cfg(any(test, target_arch = "wasm32"))]
        {
            then.tap = self.tap.take();
        }
        log.shown = (said < log.words.len()).then_some(said);
        then.log = log;
        *self = then;
    }

    /// The run goes on from the instant that is looked at.
    pub(crate) fn go_on(&mut self) {
        self.log.go_on();
    }

    /// Keeps what comes from now on, for [`Self::tapped`] to answer.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn tap(&mut self) {
        self.tap.get_or_insert_default();
    }

    /// What came since this was last asked, as text, with its ends of lines.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn tapped(&mut self) -> String {
        self.tap.as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// Takes in bytes the board sent, as UTF-8. What is not text shows as �.
    pub(crate) fn hear(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.fresh = true;
        let mut all = std::mem::take(&mut self.rest);
        all.extend_from_slice(bytes);
        let mut left = &all[..];
        while !left.is_empty() {
            let (good, bad) = match std::str::from_utf8(left) {
                Ok(text) => (text, None),
                Err(error) => {
                    let (good, rest) = left.split_at(error.valid_up_to());
                    let good = std::str::from_utf8(good).unwrap_or_default();
                    (good, Some((rest, error.error_len())))
                }
            };
            good.chars().for_each(|c| self.put(c));
            left = match bad {
                None => &[],
                Some((rest, Some(wrong))) => {
                    self.put(char::REPLACEMENT_CHARACTER);
                    &rest[wrong..]
                }
                // A character cut in the middle: the rest of it may yet come.
                Some((rest, None)) => {
                    self.rest = rest.to_vec();
                    &[]
                }
            };
        }
        self.forget();
    }

    fn put(&mut self, c: char) {
        self.plot.put(c);
        #[cfg(any(test, target_arch = "wasm32"))]
        if let Some(tap) = &mut self.tap {
            tap.push(c);
        }
        match c {
            '\n' => {
                if self.open.take().is_none() {
                    self.lines.push_back((String::new(), false));
                }
            }
            // The other half of the end of a line, for who sends both.
            '\r' => {}
            _ => {
                let c = if c.is_control() && c != '\t' {
                    char::REPLACEMENT_CHARACTER
                } else {
                    c
                };
                if self.open.is_none() {
                    self.lines.push_back((String::new(), false));
                }
                let width = self.open.unwrap_or(0) + 1;
                if let Some((line, _)) = self.lines.back_mut() {
                    line.push(c);
                }
                self.chars += 1;
                self.open = (width < LONGEST).then_some(width);
            }
        }
    }

    /// Puts down a line that was typed here, on a line of its own.
    pub(crate) fn typed(&mut self, line: &str) {
        self.open = None;
        self.chars += line.chars().count();
        self.lines.push_back((line.to_owned(), true));
        self.forget();
    }

    /// Lets go of the oldest lines, when there are too many.
    fn forget(&mut self) {
        while self.lines.len() > 1 && (self.lines.len() > LINES || self.chars > CHARS) {
            let gone = self.lines.pop_front();
            self.chars -= gone.map_or(0, |(line, _)| line.chars().count());
        }
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// The lines, the oldest first, and whether each was typed here.
    pub(crate) fn lines(&self) -> impl Iterator<Item = (&str, bool)> {
        self.lines.iter().map(|(line, typed)| (&**line, *typed))
    }

    /// What the board said, without what was typed.
    #[cfg(any(test, not(target_arch = "wasm32")))]
    pub(crate) fn said(&self) -> String {
        let said = self.lines().filter(|(_, typed)| !typed);
        said.map(|(line, _)| line).collect::<Vec<_>>().join("\n")
    }
}

/// How a port is set, as people write it: `9600 baud · 8N1`.
pub(crate) fn setting(framing: &Framing) -> String {
    let baud = framing.baud();
    let near = |usual: &&f64| (baud / **usual - 1.0).abs() < 0.025;
    let baud = USUAL.iter().find(near).copied().unwrap_or(baud.round());
    let parity = match framing.odd {
        None => 'N',
        Some(false) => 'E',
        Some(true) => 'O',
    };
    format!("{baud:.0} baud · {}{parity}{}", framing.bits, framing.stops)
}

/// A rate to pick, in a list of them. Answers whether it was.
fn rate_row(ui: &mut Ui, rate: u32, is_picked: bool) -> bool {
    let t = theme::of(ui);
    let size = vec2(ui.available_width(), 26.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 6.0, t.raised);
    }
    let ink = if is_picked { t.accent } else { t.ink };
    let at = rect.left_center() + vec2(8.0, 0.0);
    let font = FontId::monospace(12.0);
    ui.painter()
        .text(at, Align2::LEFT_CENTER, rate.to_string(), font, ink);
    let name = format!("{rate} baud");
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::MenuItemRadio, true, is_picked, &name)
    });
    response.clicked()
}

impl App {
    /// What the board says on its serial port, and a line to type to it.
    pub(crate) fn monitor(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        let t = theme::of(ui);
        let framing = self.sim.built.serial.framing();
        let is_on = framing.sends || framing.listens;
        let real = self.talk.real;
        self.heard_mut().fresh = false;
        // A visitor hears the one on the bench, and is asked nothing.
        let alone = self.is_visitor();
        // Where it is narrow, which board it is has a line of its own.
        let folded = size.x < FOLDED && !alone;
        ui.set_max_height(size.y);
        glass.panel(ui, 16, 12, |ui| {
            ui.set_width(size.x - 24.0);
            ui.horizontal(|ui| {
                ui.set_height(30.0);
                ui.spacing_mut().item_spacing.x = 4.0;
                if size.x > 440.0 || !is_on && !real {
                    // On a phone how it is set says what it is.
                    let name = tr("Serial monitor", "Monitor serial");
                    let name = egui::RichText::new(name).font(theme::bold(13.0));
                    ui.label(name.color(t.ink));
                    ui.add_space(6.0);
                }
                if !folded && !alone {
                    self.which(ui);
                    ui.add_space(6.0);
                }
                if real {
                    self.rates(ui, glass);
                } else if is_on {
                    ui.label(theme::figure(setting(&framing), 11.5, t.ink_dim))
                        .on_hover_text(tr(
                            "As the program set it. The monitor follows by itself.",
                            "Como o programa configurou. O monitor acompanha sozinho.",
                        ));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false).clicked() {
                        self.talk.open = false;
                    }
                    let name = tr("Clear", "Limpar");
                    if theme::icon_button(ui, icon::TRASH, name, false).clicked() {
                        self.heard_mut().clear();
                    }
                    let views = [(false, tr("Text", "Texto")), (true, tr("Plot", "Gráfico"))];
                    if let Some(plots) = theme::segmented(ui, &views, self.talk.plots) {
                        self.talk.plots = plots;
                    }
                    let broken = self.sim.built.serial.broken();
                    if broken > 0 && !real {
                        let text = format!("{broken} {}", tr("garbled", "com erro"));
                        ui.label(theme::figure(text, 11.5, t.warn))
                            .on_hover_text(tr(
                                "Bytes that came with a wrong stop or parity bit, and were dropped.",
                                "Bytes que chegaram com o bit de parada ou de paridade errado, e foram descartados.",
                            ));
                    }
                });
            });
            ui.add_space(4.0);
            if folded {
                self.which(ui);
                ui.add_space(4.0);
            }

            // What was said, in a screen of its own.
            let above = if folded { 30.0 + FOLD } else { 30.0 };
            let tall = (size.y - 24.0 - above - 4.0 - 6.0 - 30.0 - 16.0).max(40.0);
            let listens = if real {
                self.states.get::<Board>().listens()
            } else {
                framing.listens
            };
            // With no curve to show, why there is none.
            let is_silent = real && !listens && self.states.get::<Board>().heard.plot.lines.is_empty();
            if self.talk.plots && !is_silent {
                self.plotter(ui, vec2(size.x - 24.0, tall + 16.0));
                ui.add_space(6.0);
                self.typing(ui, listens);
                return;
            }
            let screen = egui::Frame::new()
                .fill(t.inset)
                .corner_radius(8.0)
                .inner_margin(8.0);
            let has_said = self.heard().lines().next().is_some();
            screen.show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(tall)
                    .auto_shrink([false, false])
                    .stick_to_bottom(has_said)
                    .show(ui, |ui| {
                        self.said(ui, is_on);
                        if real {
                            self.board_silence(ui);
                        }
                    });
            });
            ui.add_space(6.0);
            self.typing(ui, listens);
        });
    }

    /// What the board that is shown said.
    fn heard_mut(&mut self) -> &mut Heard {
        if self.talk.real {
            &mut self.states.get_mut::<Board>().heard
        } else {
            &mut self.sim.heard
        }
    }

    fn heard(&self) -> &Heard {
        if self.talk.real {
            &self.states.get::<Board>().heard
        } else {
            &self.sim.heard
        }
    }

    /// Which board is heard: the one on the bench or a real one.
    fn which(&mut self, ui: &mut Ui) {
        let boards = [
            (false, tr("Simulated", "Simulada")),
            (true, tr("Real board", "Real")),
        ];
        if let Some(real) = theme::segmented(ui, &boards, self.talk.real) {
            self.talk.real = real;
        }
    }

    /// The rate the real board is heard at, and the others.
    fn rates(&mut self, ui: &mut Ui, glass: Glass) {
        let t = theme::of(ui);
        let rate = self.board_rate();
        let name = format!("{rate} baud");
        let text = ui
            .painter()
            .layout_no_wrap(name.clone(), FontId::monospace(11.5), t.ink_dim);
        let size = vec2(text.size().x + 30.0, 28.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let fill = if response.hovered() {
            t.rule_strong
        } else {
            t.raised
        };
        ui.painter().rect_filled(rect, 7.0, fill);
        if response.has_focus() {
            let ring = Stroke::new(2.0, t.accent);
            ui.painter()
                .rect_stroke(rect, 7.0, ring, StrokeKind::Inside);
        }
        let at = rect.left_center() + vec2(9.0, -text.size().y / 2.0);
        ui.painter().galley(at, text, t.ink_dim);
        let tip = rect.right_center() + vec2(-12.0, 2.0);
        let caret = vec![tip + vec2(-3.5, -3.5), tip, tip + vec2(3.5, -3.5)];
        ui.painter()
            .add(egui::Shape::line(caret, Stroke::new(1.5, t.ink_dim)));
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        let response = response.on_hover_text(tr(
            "The number the program gives to Serial.begin. With another, what comes makes no \
             sense.",
            "O número que o programa passa para Serial.begin. Com outro, o que chega não faz \
             sentido.",
        ));
        egui::Popup::menu(&response)
            .gap(6.0)
            .frame(egui::Frame::NONE)
            .show(|ui| {
                glass.panel(ui, 12, 6, |ui| {
                    ui.set_width(112.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    egui::ScrollArea::vertical()
                        .max_height(208.0)
                        .show(ui, |ui| {
                            for choice in RATES {
                                if rate_row(ui, choice, choice == rate) {
                                    self.talk.rate = Some(choice);
                                    ui.close();
                                }
                            }
                        });
                });
            });
    }

    /// The lines that came and went.
    fn said(&self, ui: &mut Ui, is_on: bool) {
        let t = theme::of(ui);
        let font = FontId::monospace(12.0);
        if self.heard().lines().next().is_none() {
            if self.talk.real {
                // Why is said under this.
                return;
            }
            let nothing = if is_on {
                tr("Nothing came yet.", "Ainda não chegou nada.")
            } else {
                tr(
                    "The program has not turned the serial port on.",
                    "O programa não ligou a porta serial.",
                )
            };
            ui.label(egui::RichText::new(nothing).color(t.ink_faint));
            return;
        }
        let mut job = LayoutJob::default();
        for (n, (line, typed)) in self.heard().lines().enumerate() {
            if n > 0 {
                job.append("\n", 0.0, TextFormat::simple(font.clone(), t.ink));
            }
            if typed {
                let format = TextFormat::simple(font.clone(), t.accent);
                job.append("› ", 0.0, format.clone());
                job.append(line, 0.0, format);
            } else {
                job.append(line, 0.0, TextFormat::simple(font.clone(), t.ink));
            }
        }
        ui.add(egui::Label::new(job).wrap().selectable(true));
    }

    /// The line being typed, and sending it.
    fn typing(&mut self, ui: &mut Ui, listens: bool) {
        let t = theme::of(ui);
        let (field, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
        ui.painter().rect_filled(field, 8.0, t.inset);
        let hint = if listens {
            tr(
                "Type a line and press Enter",
                "Digite uma linha e aperte Enter",
            )
        } else if self.talk.real {
            tr("No board is heard", "Nenhuma placa sendo ouvida")
        } else {
            tr(
                "The program is not listening",
                "O programa não está escutando",
            )
        };
        let mut inside = field.shrink2(vec2(0.0, 7.0));
        inside.min.x += 10.0;
        inside.max.x -= 34.0;
        let text = egui::TextEdit::singleline(&mut self.talk.line)
            .hint_text(egui::RichText::new(hint).color(t.ink_faint))
            .font(FontId::monospace(12.0))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .interactive(listens);
        let edit = ui.put(inside, text);
        if edit.has_focus() {
            let ring = Stroke::new(2.0, t.accent);
            ui.painter()
                .rect_stroke(field, 8.0, ring, StrokeKind::Inside);
        }
        let at =
            egui::Rect::from_center_size(field.right_center() - vec2(17.0, 0.0), Vec2::splat(24.0));
        let send = ui.interact(at, ui.scope_id().with("send"), Sense::click());
        let name = tr("Send", "Enviar");
        send.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, listens, name));
        let send = send.on_hover_text(name);
        let ink = match (listens, send.hovered()) {
            (false, _) => t.ink_faint.gamma_multiply(0.45),
            (true, true) => t.accent,
            (true, false) => t.ink_dim,
        };
        ui.painter().text(
            at.center(),
            Align2::CENTER_CENTER,
            icon::NEXT,
            theme::icons(15.0),
            ink,
        );
        let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if listens && (entered || send.clicked()) {
            let line = std::mem::take(&mut self.talk.line);
            if self.talk.real {
                self.states.get_mut::<Board>().type_line(&line);
            } else {
                self.sim.type_line(&line);
            }
            edit.request_focus();
        }
    }
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Span;

    use super::*;

    fn lines(heard: &Heard) -> Vec<(&str, bool)> {
        heard.lines().collect()
    }

    #[test]
    fn the_serial_monitor_is_found_by_its_words() {
        use crate::palette::tests::finds;
        finds(&[("monitor serial", "monitor"), ("serial monitor", "monitor")]);
    }

    #[test]
    fn bytes_become_lines() {
        let mut heard = Heard::default();
        heard.hear(b"Hel");
        assert_eq!(lines(&heard), [("Hel", false)]);
        assert!(heard.fresh);
        heard.hear(b"lo.\r\nA");
        heard.hear(b"gain.\n\n");
        assert_eq!(
            lines(&heard),
            [("Hello.", false), ("Again.", false), ("", false)]
        );
        assert_eq!(heard.said(), "Hello.\nAgain.\n");
    }

    #[test]
    fn a_character_cut_in_two_waits_for_its_other_half() {
        let mut heard = Heard::default();
        let text = "São 20 °C".as_bytes();
        for byte in text {
            heard.hear(&[*byte]);
        }
        assert_eq!(heard.said(), "São 20 °C");
        // What is not text is shown as such, and what follows is not lost.
        heard.hear(&[b'\n', 0xff, b'a', 0x07, b'b', 0xc3]);
        heard.hear(b"c");
        assert_eq!(heard.said(), "São 20 °C\n\u{fffd}a\u{fffd}b\u{fffd}c");
    }

    #[test]
    fn what_is_typed_gets_a_line_of_its_own() {
        let mut heard = Heard::default();
        heard.hear(b"The knob is");
        heard.typed("on");
        heard.hear(b" at 3.\nThe light is on.\n");
        assert_eq!(
            lines(&heard),
            [
                ("The knob is", false),
                ("on", true),
                (" at 3.", false),
                ("The light is on.", false),
            ]
        );
        heard.clear();
        assert_eq!(lines(&heard), []);
    }

    #[test]
    fn only_the_last_of_a_flood_is_kept() {
        let mut heard = Heard::default();
        for n in 0..3_000 {
            heard.hear(format!("line {n}\n").as_bytes());
        }
        assert_eq!(heard.lines().count(), LINES);
        assert_eq!(heard.lines().last(), Some(("line 2999", false)));
        // And a line with no end is cut, not grown for ever.
        let mut heard = Heard::default();
        for _ in 0..500 {
            heard.hear(&[b'x'; 100]);
        }
        assert!(heard.lines().all(|(line, _)| line.len() == LONGEST));
        assert_eq!(heard.chars, CHARS);
        assert_eq!(heard.lines().count(), CHARS / LONGEST);
    }

    #[test]
    fn a_rate_is_called_by_its_usual_name() {
        let framing = |cycles: u64, bits, odd, stops| Framing {
            bit: Span::from_ps(cycles * 62_500),
            bits,
            odd,
            stops,
            sends: true,
            listens: true,
        };
        // 16 MHz by 16 by 104 is 9615 bits a second: what `9600` gives.
        assert_eq!(setting(&framing(16 * 104, 8, None, 1)), "9600 baud · 8N1");
        assert_eq!(
            setting(&framing(8 * 17, 7, Some(false), 2)),
            "115200 baud · 7E2"
        );
        assert_eq!(
            setting(&framing(16 * 3, 9, Some(true), 1)),
            "333333 baud · 9O1"
        );
    }
}
