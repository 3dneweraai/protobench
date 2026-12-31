//! What is under the screen of the scope: what each channel reads, or what
//! the bus said.

use eframe::egui::{self, Popup, RichText, ScrollArea};

use super::{
    Align2, App, CHANNELS, FontId, Glass, LETTERS, LISTED, Look, Protocol, Rect, Sense, Stroke,
    Terminal, Ui, color, leg_name, name_of, name_within, points, pos2, secs, signed, tag, theme,
    vec2,
};
use crate::{
    monitor::USUAL,
    text::{describe, short, tr},
    theme::icon,
};

/// How tall a line is.
const ROW: f32 = 21.0;

impl App {
    /// A line for each channel, and one to add another.
    pub(super) fn figures(&mut self, ui: &mut Ui, glass: Glass) {
        let t = theme::of(ui);
        let wide = ui.available_width();
        let name = (wide * 0.2).clamp(64.0, 130.0);
        let column = (wide - name) / 5.0;
        let heads = [
            tr("Frequency", "Frequência"),
            tr(
                "Duty",
                if column < 60.0 {
                    "Ciclo"
                } else {
                    "Ciclo ativo"
                },
            ),
            tr("High for", "Alto por"),
            tr("Lowest", "Mínimo"),
            tr("Highest", "Máximo"),
        ];
        let (head, _) = ui.allocate_exact_size(vec2(wide, 17.0), Sense::hover());
        for (n, text) in (1_u8..).zip(heads) {
            let at = pos2(
                head.left() + name + column * f32::from(n) - 4.0,
                head.center().y,
            );
            let font = theme::medium(10.5);
            ui.painter()
                .text(at, Align2::RIGHT_CENTER, text, font, t.ink_faint);
        }
        let channels: Vec<Terminal> = self.sim.channels.iter().map(|c| c.at).collect();
        for (n, at) in channels.iter().enumerate() {
            let (row, _) = ui.allocate_exact_size(vec2(wide, ROW), Sense::hover());
            let place = Rect::from_min_size(row.min, vec2(name, ROW));
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(place));
            let called = name_of(*at, &self.sim);
            let hint = tr(
                "Change or take away this point",
                "Trocar ou tirar este ponto",
            );
            let whole = name_within(*at, &self.sim, usize::MAX);
            let button = small(&mut inside, Some(color(t, n)), &called);
            let button = button.on_hover_text(format!("{whole}\n{hint}"));
            self.choose(&button, glass, n, Some(*at));
            let Some(figures) = self.scope.figures.1.get(n) else {
                continue;
            };
            for (n, text) in (1_u8..).zip(figures) {
                let at = pos2(
                    row.left() + name + column * f32::from(n) - 4.0,
                    row.center().y,
                );
                let font = FontId::monospace(if wide < 400.0 { 10.0 } else { 11.5 });
                ui.painter()
                    .text(at, Align2::RIGHT_CENTER, text, font, t.ink);
            }
        }
        if channels.len() < CHANNELS {
            let (row, _) = ui.allocate_exact_size(vec2(wide, ROW), Sense::hover());
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(row));
            let button = small(&mut inside, None, tr("Add a point", "Adicionar um ponto"));
            self.choose(&button, glass, channels.len(), None);
        }
    }

    /// What a channel is put on, from a list or from the bench.
    fn choose(&mut self, button: &egui::Response, glass: Glass, n: usize, at: Option<Terminal>) {
        let popup = Popup::menu(button).gap(8.0).frame(egui::Frame::NONE);
        popup.show(|ui| {
            glass.panel(ui, 14, 8, |ui| {
                ui.set_width(210.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                let t = theme::of(ui);
                if let Some(at) = at {
                    let looks = [
                        (Look::Auto, "Auto"),
                        (Look::Volts, "Volts"),
                        (Look::Logic, tr("Logic", "Lógica")),
                    ];
                    let look = self.scope.look(at);
                    if let Some(look) = theme::segmented(ui, &looks, look) {
                        self.scope.set_look(at, look);
                        ui.close();
                    }
                    ui.add_space(4.0);
                }
                let point = tr("Point at it on the bench", "Apontar na bancada");
                if entry(ui, point, "", t.accent) {
                    self.scope.picking = Some(n);
                    ui.close();
                }
                let (pins, legs) = points(&self.sim);
                ScrollArea::vertical()
                    .max_height(190.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for pin in pins {
                            if entry(ui, &pin.to_string(), &self.beside(pin), t.ink) {
                                self.put_channel(n, pin);
                                ui.close();
                            }
                        }
                        for part in 0..self.sim.opened.project.parts.len() {
                            let part = &self.sim.opened.project.parts[part];
                            // By its own name, and then by what it is known
                            // by everywhere else.
                            let what = match part.name {
                                Some(_) => format!("{} · {}", part.id, describe(part.kind)),
                                None => describe(part.kind),
                            };
                            let called = short(part.called(), LETTERS);
                            let ends = part.legs.iter().zip(part.kind.legs());
                            let ends: Vec<(Terminal, String)> = ends
                                .enumerate()
                                .filter(|(_, (at, _))| legs.contains(at))
                                .map(|(n, (at, name))| (*at, leg_name(&called, name, n)))
                                .collect();
                            for (at, name) in ends {
                                if entry(ui, &name, &what, t.ink) {
                                    self.put_channel(n, at);
                                    ui.close();
                                }
                            }
                        }
                    });
                if let Some(at) = at {
                    ui.add_space(4.0);
                    let name = tr("Take it away", "Tirar daqui");
                    if theme::button(ui, icon::TRASH, name, t.ink).clicked() {
                        self.remove_channel(at);
                        ui.close();
                    }
                }
            });
        });
    }

    /// The parts a pin goes to, by their names.
    fn beside(&self, pin: Terminal) -> String {
        let parts = self.sim.paths.parts_at(pin);
        let parts = parts
            .iter()
            .map(|n| self.sim.opened.project.parts[*n].called());
        parts.collect::<Vec<_>>().join(", ")
    }

    /// The lines of the bus, how it is read, and each thing it said.
    pub(super) fn said_on_bus(&mut self, ui: &mut Ui, glass: Glass) {
        let t = theme::of(ui);
        let Some(bus) = self.scope.bus else { return };
        ui.horizontal(|ui| {
            ui.set_height(26.0);
            ui.spacing_mut().item_spacing.x = 5.0;
            for (n, (name, _)) in bus.protocol.lines().iter().enumerate() {
                self.line(ui, n, name);
            }
            match bus.protocol {
                Protocol::Uart => self.rate(ui, glass),
                Protocol::I2c => {}
                Protocol::Spi => self.mode(ui),
            }
        });
        ui.add_space(3.0);
        let tall = ui.available_height();
        let ways = self.ways();
        let rows = &self.scope.read.rows;
        let rows = &rows[rows.len().saturating_sub(LISTED)..];
        let mut clicked = None;
        ScrollArea::vertical()
            .max_height(tall)
            .auto_shrink([false, false])
            .stick_to_bottom(!self.scope.held)
            .show_rows(ui, 17.0, rows.len().max(1), |ui, shown| {
                if rows.is_empty() {
                    let has = bus.lines.iter().flatten().count() >= bus.protocol.needs();
                    let nothing = if has {
                        tr("Nothing was said yet.", "Ainda não foi dito nada.")
                    } else {
                        tr(
                            "Click a line above to say which channel it is.",
                            "Clique numa linha acima pra dizer qual canal ela é.",
                        )
                    };
                    ui.label(RichText::new(nothing).color(t.ink_faint));
                    return;
                }
                for row in &rows[shown] {
                    let size = vec2(ui.available_width(), 17.0);
                    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                    if response.hovered() {
                        ui.painter().rect_filled(rect, 4.0, t.raised);
                    }
                    let left = Align2::LEFT_CENTER;
                    let mono = |size| FontId::monospace(size);
                    let when = format!("{:.6}", secs(signed(row.from)));
                    let mut at = rect.left_center() + vec2(4.0, 0.0);
                    let painter = ui.painter_at(rect);
                    painter.text(at, left, when, mono(10.5), t.ink_faint);
                    at.x += 76.0;
                    if ways.len() > 1 {
                        let way = ways.iter().find(|(lane, _)| *lane == row.lane);
                        let way = way.map_or("", |(_, name)| name);
                        painter.text(at, left, way, theme::medium(10.5), t.ink_dim);
                        at.x += 38.0;
                    }
                    painter.text(at, left, &row.text, mono(11.0), t.ink);
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, &row.text)
                    });
                    if response.clicked() {
                        clicked = Some((row.from, row.to));
                    }
                }
            });
        if let Some((from, to)) = clicked {
            self.show_said(from, to);
        }
    }

    /// Holds the picture where something was said, all of it on the screen.
    fn show_said(&mut self, from: u64, to: u64) {
        let wanted = (to - from).max(1);
        let base = super::BASES.iter().position(|b| b * 8 >= wanted);
        self.scope.base = base.unwrap_or(super::BASES.len() - 1);
        self.scope.sets_itself = false;
        self.scope.held = true;
        self.scope.armed = None;
        self.scope.fired = None;
        self.scope.zero = signed(from);
        self.scope.start = signed(from) - signed(self.scope.span() / 10);
    }

    /// Which channel a line of the bus is: a click goes to the next.
    fn line(&mut self, ui: &mut Ui, n: usize, name: &str) {
        let t = theme::of(ui);
        let Some(bus) = &mut self.scope.bus else {
            return;
        };
        let channel = |at| self.sim.channels.iter().position(|c| c.at == at);
        let on = bus.lines[n].and_then(channel);
        let ink = on.map_or(t.ink_faint, |on| color(t, on));
        let hint = tr(
            "The channel this line is on: click for the next",
            "O canal em que esta linha está: clique pro próximo",
        );
        if tag(ui, ink, name).on_hover_text(hint).clicked() {
            let next = on.map_or(0, |on| on + 1);
            // After the last, none.
            bus.lines[n] = self.sim.channels.get(next).map(|c| c.at);
            self.scope.stale = true;
        }
    }

    /// How fast a serial line goes: found, or picked.
    fn rate(&mut self, ui: &mut Ui, glass: Glass) {
        let t = theme::of(ui);
        let Some(bus) = &mut self.scope.bus else {
            return;
        };
        let found = self.scope.read.baud;
        let shown = match (bus.baud, found) {
            (Some(baud), _) => format!("{baud:.0} baud"),
            (None, Some(found)) => format!("auto · {found:.0} baud"),
            (None, None) => "auto".to_owned(),
        };
        let button = small(ui, None, &shown).on_hover_text(tr(
            "How fast it goes, in bits a second",
            "A velocidade, em bits por segundo",
        ));
        let popup = Popup::menu(&button).gap(8.0).frame(egui::Frame::NONE);
        popup.show(|ui| {
            glass.panel(ui, 14, 8, |ui| {
                ui.set_width(130.0);
                ui.spacing_mut().item_spacing.y = 1.0;
                ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    if entry(ui, tr("Find out", "Descobrir"), "", t.accent) {
                        bus.baud = None;
                        self.scope.stale = true;
                        ui.close();
                    }
                    for usual in USUAL {
                        if entry(ui, &format!("{usual:.0}"), "", t.ink) {
                            bus.baud = Some(usual);
                            self.scope.stale = true;
                            ui.close();
                        }
                    }
                });
            });
        });
    }

    /// Which edge of SPI is read at, and which bit goes first.
    fn mode(&mut self, ui: &mut Ui) {
        let Some(bus) = &mut self.scope.bus else {
            return;
        };
        let name = format!("{} {}", tr("mode", "modo"), bus.mode);
        let hint = tr(
            "Where the clock rests and which edge reads, 0 to 3: click for the next",
            "Onde o clock descansa e em qual borda se lê, de 0 a 3: clique pro próximo",
        );
        if small(ui, None, &name).on_hover_text(hint).clicked() {
            bus.mode = (bus.mode + 1) % 4;
            self.scope.stale = true;
        }
        let name = if bus.lowest_first { "LSB" } else { "MSB" };
        let hint = tr("The bit that goes first", "O bit que vai primeiro");
        if small(ui, None, name).on_hover_text(hint).clicked() {
            bus.lowest_first ^= true;
            self.scope.stale = true;
        }
    }
}

/// A button of one line, with a dot of a color before its name.
fn small(ui: &mut Ui, dot: Option<egui::Color32>, name: &str) -> egui::Response {
    let t = theme::of(ui);
    let font = theme::medium(11.5);
    let before = if dot.is_some() { 17.0 } else { 8.0 };
    let free = ui.available_width() - before - 8.0;
    let text = crate::files::one_line(ui, name, font, t.ink, free);
    let wide = (text.size().x + before + 8.0).min(ui.available_width());
    let (rect, response) = ui.allocate_exact_size(vec2(wide, 19.0), Sense::click());
    let fill = if response.hovered() {
        t.rule_strong
    } else {
        t.raised
    };
    ui.painter().rect_filled(rect, 6.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(2.0, t.accent);
        let inside = egui::StrokeKind::Inside;
        ui.painter().rect_stroke(rect, 6.0, ring, inside);
    }
    if let Some(dot) = dot {
        let at = rect.left_center() + vec2(9.0, 0.0);
        ui.painter().circle_filled(at, 3.5, dot);
    }
    let at = pos2(rect.left() + before, rect.center().y - text.size().y / 2.0);
    ui.painter_at(rect).galley(at, text, t.ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    response
}

/// One of a list, and what goes with it. Answers whether it was clicked.
pub(crate) fn entry(ui: &mut Ui, name: &str, beside: &str, ink: egui::Color32) -> bool {
    let t = theme::of(ui);
    let size = vec2(ui.available_width(), 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 6.0, t.raised);
    }
    let left = rect.left_center() + vec2(8.0, 0.0);
    let painter = ui.painter_at(rect);
    let name_at = painter.text(left, Align2::LEFT_CENTER, name, theme::medium(12.0), ink);
    let at = pos2(name_at.right() + 8.0, rect.center().y);
    let font = theme::regular(11.0);
    painter.text(at, Align2::LEFT_CENTER, beside, font, t.ink_dim);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    response.clicked()
}
