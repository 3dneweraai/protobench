//! What a visitor does with a project of someone else: presses its buttons,
//! turns its knobs, warms its sensors, and hears it. That is playing, and
//! changes nothing of what was built.
//!
//! The window of a visit draws a control for each here, and a page that has
//! the bench alone makes its own of the same ones: see `stage.rs`.

use eframe::egui::{self, Align2, Checkbox, Key, RichText, Sense, Slider, Ui, Vec2, vec2};
use protobench_project::{Good, Keys, Kind, Project};

use crate::{
    app::App,
    text::{self, tr},
    theme::{self, FINGER, Glass, icon},
};

/// One thing of a part that a visitor changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Way {
    /// In English and in Portuguese.
    pub(crate) name: [&'static str; 2],
    pub(crate) look: Look,
}

/// How it is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Look {
    /// Pressed while a finger is on it.
    Hold,
    /// The keys of a keypad, each pressed the same way.
    Keys,
    /// One of two ways.
    Tick(bool),
    /// Anywhere from the lowest to the highest.
    Slide {
        at: f64,
        ends: [f64; 2],
        step: f64,
        unit: &'static str,
    },
    /// A click at a time, for ever, to either side.
    Clicks(i32),
}

/// What of a part a visitor changes: what a hand or the weather would, and
/// nothing of how it was built.
pub(crate) fn ways(kind: Kind) -> Vec<Way> {
    let way = |english, portuguese, look| Way {
        name: [english, portuguese],
        look,
    };
    let slide = |at, ends, step, unit| Look::Slide {
        at,
        ends,
        step,
        unit,
    };
    let warm = |at, ends| way("Temperature", "Temperatura", slide(at, ends, 0.5, "°C"));
    let damp = |at, ends| way("Humidity", "Umidade", slide(at, ends, 1.0, "%"));
    match kind {
        Kind::Button => vec![way("Press", "Apertar", Look::Hold)],
        Kind::Keypad => vec![way("Keys", "Teclas", Look::Keys)],
        Kind::Switch { closed } => vec![way("On", "Ligada", Look::Tick(closed))],
        Kind::MotionSensor { moving } => {
            vec![way("Someone moves", "Alguém passando", Look::Tick(moving))]
        }
        Kind::LightSensor { light } => {
            let look = slide(light * 100.0, [0.0, 100.0], 1.0, "%");
            vec![way("Light", "Luz", look)]
        }
        Kind::Potentiometer { turn, .. } => {
            let look = slide(turn * 100.0, [0.0, 100.0], 1.0, "%");
            vec![way("Turned to", "Posição", look)]
        }
        Kind::TemperatureSensor { celsius } => vec![warm(celsius, [-10.0, 60.0])],
        Kind::DistanceSensor { cm } => {
            let look = slide(cm, [2.0, 150.0], 1.0, "cm");
            vec![way("Distance", "Distância", look)]
        }
        Kind::Dht11 { celsius, humidity } => {
            vec![warm(celsius, [0.0, 50.0]), damp(humidity, [20.0, 90.0])]
        }
        Kind::Dht22 { celsius, humidity } => {
            vec![warm(celsius, [-40.0, 80.0]), damp(humidity, [0.0, 100.0])]
        }
        Kind::Encoder { position } => vec![
            way("Turn", "Girar", Look::Clicks(position)),
            way("Press", "Apertar", Look::Hold),
        ],
        _ => Vec::new(),
    }
}

/// The part with one of those changed, and never past its ends. `None` when
/// there is no such thing in it to change.
pub(crate) fn changed(kind: Kind, way: usize, to: f64) -> Option<Kind> {
    if !to.is_finite() {
        return None;
    }
    let to = match ways(kind).get(way)?.look {
        Look::Slide { ends, .. } => to.clamp(ends[0], ends[1]),
        Look::Tick(_) => to,
        Look::Clicks(_) => to.clamp(-1e6, 1e6),
        Look::Hold | Look::Keys => return None,
    };
    let changed = match kind {
        Kind::Switch { .. } => Kind::Switch { closed: to > 0.5 },
        Kind::MotionSensor { .. } => Kind::MotionSensor { moving: to > 0.5 },
        Kind::LightSensor { .. } => Kind::LightSensor { light: to / 100.0 },
        Kind::Potentiometer { ohms, .. } => Kind::Potentiometer {
            ohms,
            turn: to / 100.0,
        },
        Kind::TemperatureSensor { .. } => Kind::TemperatureSensor { celsius: to },
        Kind::DistanceSensor { .. } => Kind::DistanceSensor { cm: to },
        Kind::Dht11 { celsius, humidity } => match way {
            0 => Kind::Dht11 {
                celsius: to,
                humidity,
            },
            _ => Kind::Dht11 {
                celsius,
                humidity: to,
            },
        },
        Kind::Dht22 { celsius, humidity } => match way {
            0 => Kind::Dht22 {
                celsius: to,
                humidity,
            },
            _ => Kind::Dht22 {
                celsius,
                humidity: to,
            },
        },
        // It is a whole number, and not a large one.
        #[allow(clippy::cast_possible_truncation)]
        Kind::Encoder { .. } => Kind::Encoder {
            position: to.round() as i32,
        },
        _ => return None,
    };
    Some(changed)
}

/// Whether a visitor has anything to press or to turn in it.
pub(crate) fn has_any(project: &Project) -> bool {
    let mut parts = project.parts.iter();
    parts.any(|part| !ways(part.kind).is_empty())
}

/// Whether something in it sounds.
pub(crate) fn has_a_voice(project: &Project) -> bool {
    let sounds = |kind| matches!(kind, Kind::Buzzer | Kind::PassiveBuzzer);
    project.parts.iter().any(|part| sounds(part.kind))
}

/// How much that is, as it is read: `23.5 °C`, `80%`.
fn amount(value: f64, step: f64, unit: &str) -> String {
    let value = if step < 1.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.0}")
    };
    let value = value.replace('.', tr(".", ","));
    match unit {
        "%" => format!("{value}%"),
        _ => format!("{value} {unit}"),
    }
}

/// A button that is down for as long as a finger, or the space bar, is on
/// it. Answers whether it is.
fn hold(ui: &mut Ui, size: Vec2, text: &str, name: &str) -> bool {
    let t = theme::of(ui);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let by_key = response.has_focus() && ui.input(|i| i.key_down(Key::Space));
    let is_down = response.is_pointer_button_down_on() || by_key;
    let (fill, ink) = match (is_down, response.hovered()) {
        (true, _) => (t.accent, t.surface),
        (false, true) => (t.rule_strong, t.ink),
        (false, false) => (t.raised, t.ink),
    };
    ui.painter().rect_filled(rect, 7.0, fill);
    if response.has_focus() {
        let ring = egui::Stroke::new(2.0, t.accent);
        ui.painter()
            .rect_stroke(rect, 7.0, ring, egui::StrokeKind::Inside);
    }
    let font = theme::medium(12.5);
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    is_down
}

impl App {
    /// Changes one of the things of a part that [`ways`] tells.
    pub(crate) fn turn_by_hand(&mut self, part: usize, way: usize, to: f64) {
        let kind = self.sim.opened.project.parts.get(part);
        let kind = kind.and_then(|part| changed(part.kind, way, to));
        if let Some(kind) = kind {
            self.set(part, kind);
        }
    }

    /// Time goes by on a bench that is only played with, as long as this. It
    /// is heard while it is a visit, and nothing else is with no account.
    pub(crate) fn time_of_a_visit(&mut self, seconds: f64) {
        if self.visit.here && !std::mem::replace(&mut self.visit.sound.began, true) {
            // From the start: what a browser waits for is a click, and it is
            // no use to ask for one more.
            self.muted = false;
        }
        // What is held on the bench itself goes before what is held in a list.
        let pressed = self.visit.pressed;
        let pressed = pressed.filter(|_| self.visit.here && self.held.is_none());
        if let Some((_, key)) = pressed {
            self.sim.key = key;
        }
        self.sim.hold(self.held.or(pressed.map(|(part, _)| part)));
        self.sim.frame(seconds);
        if self.visit.here {
            self.play();
        } else {
            self.speaker.play(&[]);
        }
    }

    /// Everything on the bench that a visitor changes, each with what changes
    /// it, in a panel no larger than this.
    pub(crate) fn hands(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        let t = theme::of(ui);
        let parts = self.sim.opened.project.parts.iter().enumerate();
        let parts = parts.map(|(part, what)| (part, what.kind, what.titled()));
        let parts: Vec<_> = parts
            .filter(|(_, kind, _)| !ways(*kind).is_empty())
            .collect();
        self.visit.pressed = None;
        glass.panel(ui, 16, 12, |ui| {
            ui.set_width(size.x - 24.0);
            ui.horizontal(|ui| {
                ui.set_height(30.0);
                let name = RichText::new(tr("Controls", "Controles")).font(theme::bold(13.0));
                ui.label(name.color(t.ink));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let close = tr("Close", "Fechar");
                    if theme::icon_button(ui, icon::CLOSE, close, false).clicked() {
                        self.visit.hands = Some(false);
                    }
                });
            });
            let tall = (size.y - 24.0 - 34.0).max(60.0);
            egui::ScrollArea::vertical()
                .max_height(tall)
                // And not the little that the first picture took it for.
                .min_scrolled_height(tall)
                .show(ui, |ui| {
                    for (n, (part, kind, title)) in parts.iter().enumerate() {
                        if n > 0 {
                            theme::rule(ui);
                        }
                        ui.push_id(part, |ui| self.control(ui, *part, *kind, title));
                    }
                });
        });
    }

    /// The controls of one part.
    fn control(&mut self, ui: &mut Ui, part: usize, kind: Kind, title: &str) {
        let t = theme::of(ui);
        ui.spacing_mut().item_spacing.y = 5.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let title = RichText::new(title).font(theme::medium(12.5));
            ui.add(egui::Label::new(title.color(t.ink)).truncate());
            let what = text::of(Good::Part(kind).name());
            let what = RichText::new(what).font(theme::regular(12.0));
            ui.add(egui::Label::new(what.color(t.ink_dim)).truncate());
        });
        for (n, way) in ways(kind).into_iter().enumerate() {
            let name = tr(way.name[0], way.name[1]);
            let called = format!("{title}, {name}");
            let wide = ui.available_width();
            let value = |ui: &mut Ui, value: String| {
                let label = ui.horizontal(|ui| {
                    let name = RichText::new(name).font(theme::regular(12.0));
                    let label = ui.label(name.color(t.ink_dim));
                    let end = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(end, |ui| ui.label(theme::figure(value, 12.0, t.ink)));
                    label
                });
                label.inner
            };
            let mut to = None;
            match way.look {
                Look::Hold => {
                    if hold(ui, vec2(wide, FINGER), name, &called) {
                        self.visit.pressed = Some((part, 0));
                    }
                }
                Look::Keys => {
                    let apart = 5.0;
                    #[allow(clippy::cast_precision_loss)] // There are four.
                    let across = Keys::ACROSS as f32;
                    let key = vec2((wide - (across - 1.0) * apart) / across, FINGER);
                    ui.spacing_mut().item_spacing = Vec2::splat(apart);
                    let keys: Vec<_> = Keys::NAMES.into_iter().enumerate().collect();
                    for row in keys.chunks(Keys::ACROSS) {
                        ui.horizontal(|ui| {
                            for (at, text) in row {
                                let text = text.to_string();
                                if hold(ui, key, &text, &format!("{title}, {text}")) {
                                    self.visit.pressed = Some((part, *at));
                                }
                            }
                        });
                    }
                }
                Look::Tick(at) => {
                    let mut is_on = at;
                    if ui.add(Checkbox::new(&mut is_on, name)).changed() {
                        to = Some(f64::from(u8::from(is_on)));
                    }
                }
                Look::Slide {
                    at,
                    ends,
                    step,
                    unit,
                } => {
                    let label = value(ui, amount(at, step, unit));
                    let mut now = at;
                    ui.spacing_mut().slider_width = wide;
                    let slider = Slider::new(&mut now, ends[0]..=ends[1]);
                    let slider = slider.step_by(step).show_value(false);
                    if ui.add(slider).labelled_by(label.id).changed() {
                        to = Some(now);
                    }
                }
                Look::Clicks(at) => {
                    value(ui, at.to_string());
                    ui.horizontal(|ui| {
                        let steps = [(-1, "−"), (1, "+")];
                        for (by, sign) in steps {
                            let click = tr("click", "clique");
                            let words = format!("{sign} 1 {click}");
                            let size = vec2((wide - ui.spacing().item_spacing.x) / 2.0, FINGER);
                            let button = egui::Button::new(words).min_size(size);
                            if ui.add(button).clicked() {
                                to = Some(f64::from(at.saturating_add(by)));
                            }
                        }
                    });
                }
            }
            if let Some(to) = to {
                self.turn_by_hand(part, n, to);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Opened;

    /// Every value of a slider, from one end past the other, stays within.
    #[test]
    fn what_a_visitor_changes_never_leaves_its_ends() {
        let mut slides = 0;
        for example in &crate::EXAMPLES {
            let opened = Opened::read(example.project, |_| Ok(example.hex.to_owned())).unwrap();
            for part in &opened.project.parts {
                for (n, way) in ways(part.kind).into_iter().enumerate() {
                    assert_eq!(changed(part.kind, n, f64::NAN), None);
                    let Look::Slide { ends, .. } = way.look else {
                        continue;
                    };
                    slides += 1;
                    for (asked, wanted) in [
                        (-1e9, ends[0]),
                        (ends[0], ends[0]),
                        (ends[1], ends[1]),
                        (1e9, ends[1]),
                    ] {
                        let now = changed(part.kind, n, asked).unwrap();
                        let Look::Slide { at, .. } = ways(now)[n].look else {
                            panic!("{now:?} is no slider any more");
                        };
                        assert!((at - wanted).abs() < 1e-9, "{now:?} for {asked}");
                    }
                }
            }
        }
        assert!(slides >= 6);
    }

    #[test]
    fn nothing_that_was_built_is_changed() {
        let resistor = Kind::Resistor { ohms: 220.0 };
        assert_eq!(ways(resistor), [] as [Way; 0]);
        assert_eq!(changed(resistor, 0, 1.0), None);
        // A button is held, and not turned.
        assert_eq!(changed(Kind::Button, 0, 1.0), None);
        assert_eq!(changed(Kind::Button, 7, 1.0), None);
        let knob = Kind::Potentiometer {
            ohms: 10_000.0,
            turn: 0.0,
        };
        let half = Kind::Potentiometer {
            ohms: 10_000.0,
            turn: 0.5,
        };
        assert_eq!(changed(knob, 0, 50.0), Some(half));
        let weather = Kind::Dht11 {
            celsius: 20.0,
            humidity: 50.0,
        };
        let damp = Kind::Dht11 {
            celsius: 20.0,
            humidity: 90.0,
        };
        assert_eq!(changed(weather, 1, 100.0), Some(damp));
        let clicked = changed(Kind::Encoder { position: 3 }, 0, 4.0);
        assert_eq!(clicked, Some(Kind::Encoder { position: 4 }));
    }

    #[test]
    fn how_much_it_is_reads_as_its_unit_does() {
        assert_eq!(amount(80.4, 1.0, "%"), "80%");
        assert_eq!(amount(23.5, 0.5, "°C"), tr("23.5 °C", "23,5 °C"));
        assert_eq!(amount(-10.0, 1.0, "cm"), "-10 cm");
    }
}
