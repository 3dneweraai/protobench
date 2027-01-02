//! What a visitor does with a project of someone else: presses its buttons,
//! turns its knobs, warms its sensors, and hears it. That is playing, and
//! changes nothing of what was built.
//!
//! The window of a visit draws a control for each here, and a page that has
//! the bench alone makes its own of the same ones: see `stage.rs`.

use eframe::egui::{self, Align2, Checkbox, Key, RichText, Sense, Slider, Ui, Vec2, vec2};
use protobench_project::{Good, Hand, Kind, Project, Range, Shows, Unit};

use crate::{
    app::App,
    dated,
    guide::words_of,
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
    /// A date and a time, in seconds since 2000.
    Date { at: f64, ends: [f64; 2] },
}

/// What of a part a visitor changes: what a hand or the weather would, and
/// nothing of how it was built.
pub(crate) fn ways(kind: Kind) -> Vec<Way> {
    let package = kind.package();
    let set = settings(kind).map(|(range, hand, at)| {
        let look = match range.unit {
            Some(Unit::YesOrNo) => Look::Tick(at != 0.0),
            // It is a whole number, and not a large one.
            #[allow(clippy::cast_possible_truncation)]
            Some(Unit::Clicks) => Look::Clicks(at as i32),
            Some(Unit::Date) => Look::Date {
                at,
                ends: range.reach().unwrap_or_default(),
            },
            unit => {
                let times = shown(range);
                Look::Slide {
                    at: at * times,
                    ends: range.reach().unwrap_or_default().map(|end| end * times),
                    step: hand.step,
                    unit: sign(unit),
                }
            }
        };
        Way {
            name: words_of(&hand.name),
            look,
        }
    });
    let mut all: Vec<Way> = set.collect();
    if !package.keys.is_empty() {
        all.push(Way {
            name: ["Keys", "Teclas"],
            look: Look::Keys,
        });
    } else if package.presses.is_some() {
        all.push(Way {
            name: ["Press", "Apertar"],
            look: Look::Hold,
        });
    }
    all
}

/// What of a part a hand sets, how, and what each is at.
fn settings(kind: Kind) -> impl Iterator<Item = (&'static Range, &'static Hand, f64)> {
    let all = kind.package().settings.iter().zip(kind.settings());
    all.filter_map(|(range, (_, at))| Some((range, range.hand.as_ref()?, at)))
}

/// How many of what is read there are in one of what is set: a share is read in
/// percent.
fn shown(range: &Range) -> f64 {
    match range.unit {
        Some(Unit::Share) => 100.0,
        _ => 1.0,
    }
}

/// What is written after an amount of it.
fn sign(unit: Option<Unit>) -> &'static str {
    match unit {
        Some(Unit::Share | Unit::Percent) => "%",
        Some(Unit::Celsius) => "°C",
        Some(Unit::Centimeters) => "cm",
        Some(Unit::Volt) => "V",
        Some(Unit::Ampere) => "A",
        Some(Unit::Ohm) => "Ω",
        Some(Unit::Farad) => "F",
        Some(Unit::Henry) => "H",
        Some(Unit::YesOrNo | Unit::Clicks | Unit::Date) | None => "",
    }
}

/// The part with one of those changed, and never past its ends. `None` when
/// there is no such thing in it to change.
pub(crate) fn changed(kind: Kind, way: usize, to: f64) -> Option<Kind> {
    if !to.is_finite() {
        return None;
    }
    let to = match ways(kind).get(way)?.look {
        Look::Slide { ends, .. } | Look::Date { ends, .. } => to.clamp(ends[0], ends[1]),
        Look::Tick(_) => f64::from(u8::from(to > 0.5)),
        Look::Clicks(_) => to.clamp(-1e6, 1e6).round(),
        Look::Hold | Look::Keys => return None,
    };
    let (range, ..) = settings(kind).nth(way)?;
    Some(kind.with(&range.name, to / shown(range)))
}

/// Whether a visitor has anything to press or to turn in it.
pub(crate) fn has_any(project: &Project) -> bool {
    let mut parts = project.parts.iter();
    parts.any(|part| !ways(part.kind).is_empty())
}

/// Whether something in it sounds.
pub(crate) fn has_a_voice(project: &Project) -> bool {
    let sounds = |kind: Kind| kind.package().shows.contains(&Shows::Sound);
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
    /// The keys of a part as they are on it, each held down for as long as a
    /// finger is on it.
    pub(crate) fn keys(&mut self, ui: &mut Ui, part: usize, kind: Kind, title: &str) {
        let (apart, wide) = (5.0, ui.available_width());
        let all = &kind.package().keys;
        #[allow(clippy::cast_precision_loss)] // There are a few.
        let across = all.across as f32;
        let key = vec2((wide - (across - 1.0) * apart) / across, FINGER);
        ui.spacing_mut().item_spacing = Vec2::splat(apart);
        let keys: Vec<_> = all.names.iter().enumerate().collect();
        for row in keys.chunks(all.across) {
            ui.horizontal(|ui| {
                for (at, text) in row {
                    if hold(ui, key, text, &format!("{title}, {text}")) {
                        self.visit.pressed = Some((part, *at));
                    }
                }
            });
        }
    }

    /// Holds down what a finger is on: on the bench itself before what is in a
    /// list, which says it again each time it is drawn.
    pub(crate) fn hold_what_is_pressed(&mut self) {
        let pressed = self.visit.pressed.take();
        let pressed = pressed.filter(|_| self.held.is_none());
        if let Some((_, key)) = pressed {
            self.sim.key = key;
        }
        self.sim.hold(self.held.or(pressed.map(|(part, _)| part)));
    }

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
        if !self.visit.here {
            self.visit.pressed = None;
        }
        self.hold_what_is_pressed();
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
                Look::Keys => self.keys(ui, part, kind, title),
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
                Look::Date { at, ends } => {
                    value(ui, String::new());
                    to = dated::field(ui, &called, at, ends);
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
    use eframe::egui::Theme;
    use egui_kittest::kittest::Queryable;
    use protobench_library::{pack_folder, shelve};
    use protobench_project::Project;
    use protobench_view::Thing;

    use super::*;
    use crate::{
        Opened,
        app::tests::{picture, window},
        sim::Sim,
    };

    /// A part whose code hears its keys, none of them drawn, and a button after
    /// it.
    fn with_a_remote() -> Opened {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/tests/remote");
        let file = pack_folder(folder.as_ref()).unwrap();
        let (sha256, _) = shelve("ugo/remotes", &file).unwrap();
        let text = serde_json::json!({
            "format": 2, "name": "Remote", "license": "MIT", "firmware": "blink.hex",
            "libraries": [{"from": "ugo/remotes", "commit": "1".repeat(40), "sha256": sha256}],
            "parts": [
                {"id": "U1", "kind": "ugo/remotes:remote", "legs": ["a10", "a11", "a12"]},
                {"id": "S1", "kind": "button", "legs": ["e20", "f22"]},
            ],
            "wires": [
                {"from": "5V", "to": "b10", "color": "#ff0000"},
                {"from": "GND", "to": "b12", "color": "#000000"},
            ],
        });
        // A program that jumps to itself.
        Opened {
            project: Project::read(&text.to_string()).unwrap(),
            program: vec![0xcfff],
        }
    }

    #[test]
    fn keys_that_are_not_drawn_are_counted_with_the_buttons_of_the_bench() {
        let mut sim = Sim::new(with_a_remote()).unwrap();
        assert_eq!((sim.scene.buttons, sim.pressed.len()), (7, 7));
        sim.press(1, true);
        assert!(sim.pressed[6] && sim.is_held(1) && !sim.is_held(0));
        sim.press_key(0, 4, true);
        assert!(sim.is_held(0) && sim.built.keys(0).unwrap().is_held(4));
        assert_eq!(sim.error, None);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_key_that_is_not_drawn_is_held_down_in_the_inspector() {
        let mut harness = window(vec2(1360.0, 860.0), Theme::Dark);
        harness.run_steps(4);
        harness.state_mut().exchange(with_a_remote());
        harness.state_mut().asked = Some(Thing::Part(0));
        harness.run_steps(6);
        harness.get_by_label("U1, VOL+").scroll_to_me();
        harness.run_steps(4);
        picture(&mut harness, "keys-of-a-remote.png");
        let held = |harness: &egui_kittest::Harness<'static, App>| {
            let keys = harness.state().sim.built.keys(0).unwrap();
            keys.held().collect::<Vec<_>>()
        };
        for (name, key) in [("U1, VOL+", 4), ("U1, 1", 0)] {
            let at = harness.get_by_label(name).rect().center();
            harness.hover_at(at);
            harness.drag_at(at);
            harness.run_steps(6);
            assert_eq!(held(&harness), [key], "{name}");
            harness.drop_at(at);
            harness.run_steps(4);
            assert_eq!(held(&harness), [0_usize; 0], "{name}");
        }
        assert_eq!(harness.state().sim.error, None);
    }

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
        let resistor = Kind::ours("resistor").with("ohms", 220.0);
        assert_eq!(ways(resistor), [] as [Way; 0]);
        assert_eq!(changed(resistor, 0, 1.0), None);
        // A button is held, and not turned.
        assert_eq!(changed(Kind::ours("button"), 0, 1.0), None);
        assert_eq!(changed(Kind::ours("button"), 7, 1.0), None);
        let knob = Kind::ours("potentiometer")
            .with("ohms", 10_000.0)
            .with("turn", 0.0);
        let half = Kind::ours("potentiometer")
            .with("ohms", 10_000.0)
            .with("turn", 0.5);
        assert_eq!(changed(knob, 0, 50.0), Some(half));
        let weather = Kind::ours("dht11")
            .with("celsius", 20.0)
            .with("humidity", 50.0);
        let damp = Kind::ours("dht11")
            .with("celsius", 20.0)
            .with("humidity", 90.0);
        assert_eq!(changed(weather, 1, 100.0), Some(damp));
        let clicked = changed(Kind::ours("encoder").with("position", 3.0), 0, 4.0);
        assert_eq!(clicked, Some(Kind::ours("encoder").with("position", 4.0)));
    }

    #[test]
    fn how_much_it_is_reads_as_its_unit_does() {
        assert_eq!(amount(80.4, 1.0, "%"), "80%");
        assert_eq!(amount(23.5, 0.5, "°C"), tr("23.5 °C", "23,5 °C"));
        assert_eq!(amount(-10.0, 1.0, "cm"), "-10 cm");
    }

    #[test]
    fn a_clock_is_set_to_a_date_and_never_past_its_ends() {
        let clock = Kind::ours("ds3231");
        let at = clock.at("time").unwrap();
        let Look::Date { at: now, ends } = ways(clock)[0].look else {
            panic!("no date in {clock:?}");
        };
        assert_eq!(now.to_bits(), at.to_bits());
        let set = |to| changed(clock, 0, to).unwrap().written("time").unwrap();
        assert_eq!(set(at + 60.0), "2027-01-01 08:31:00");
        assert_eq!(set(-1e12), "2000-01-01 00:00:00");
        assert_eq!(set(ends[1] + 1.0), "2099-12-31 23:59:59");
    }
}
