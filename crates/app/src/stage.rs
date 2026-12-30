//! The bench alone, for a page that shows a project: `web/embed/`.
//!
//! It draws the bench a visitor plays with and nothing of the window: what
//! runs it, pauses it, shows its serial port and turns its knobs are buttons
//! of the page, which stay sharp, are read aloud and follow the page it is
//! in. They get here by what is exported at the end of this file.
//!
//! It is someone else's project, and it is only looked at: nothing of it is
//! kept in the browser, and nothing is asked of GitHub.

use eframe::egui::{self, Rect, Theme, Ui};
use protobench_project::{Good, Keys, Kind};
use protobench_view::Camera;
use serde_json::{Value, json};

use crate::{App, Opened, sim::Sim};

/// One thing of a part that a visitor changes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Way {
    /// In English and in Portuguese.
    name: [&'static str; 2],
    look: Look,
}

/// How the page shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Look {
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
fn ways(kind: Kind) -> Vec<Way> {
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
fn changed(kind: Kind, way: usize, to: f64) -> Option<Kind> {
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

/// Everything on the bench that a visitor changes, for the page to make a
/// control of each.
fn controls(sim: &Sim) -> Value {
    let parts = sim.opened.project.parts.iter().enumerate();
    let all = parts.flat_map(|(part, what)| {
        let title = what.titled();
        let kind = Good::Part(what.kind).name();
        ways(what.kind)
            .into_iter()
            .enumerate()
            .map(move |(n, way)| {
                let mut told = json!({
                    "part": part, "way": n, "title": title, "what": kind, "name": way.name,
                });
                let look = match way.look {
                    Look::Hold => json!({"look": "hold"}),
                    Look::Keys => {
                        let keys = Keys::NAMES.map(String::from);
                        json!({"look": "keys", "keys": keys, "across": Keys::ACROSS})
                    }
                    Look::Tick(at) => json!({"look": "tick", "at": at}),
                    Look::Clicks(at) => json!({"look": "clicks", "at": at}),
                    Look::Slide {
                        at,
                        ends,
                        step,
                        unit,
                    } => json!({
                        "look": "slide", "at": at, "ends": ends, "step": step, "unit": unit,
                    }),
                };
                if let (Value::Object(told), Value::Object(look)) = (&mut told, look) {
                    told.extend(look);
                }
                told
            })
            .collect::<Vec<_>>()
    });
    all.collect()
}

/// The bench, with what the page asked of it.
pub(crate) struct Stage {
    app: App,
    ctx: egui::Context,
    /// Whether nobody sees it: then no time goes by on it.
    rests: bool,
    /// Whether the visitor left the view as it was: then all of the bench
    /// goes on showing, whatever becomes of the size of the page.
    is_framed: bool,
    /// The part a button of the page holds down, and which key of it.
    held: Option<(usize, usize)>,
    /// Whether the browser took a finger to scroll the page with: it is not
    /// on the bench any more, and nothing else says so.
    lets_go: bool,
}

// The page is what calls most of it.
#[cfg_attr(test, allow(dead_code))]
impl Stage {
    pub(crate) fn new(cc: &eframe::CreationContext<'_>, opened: Opened) -> Result<Self, String> {
        let project = opened.project.clone();
        let mut app = App::new(cc, opened)?;
        // It came by a link, and it stays that way: what is only looked at
        // does not take the place of what the person has on their own bench.
        app.visit.linked = Some(project);
        app.visit.here = true;
        app.github.account = None;
        // Somebody pressed play to be here, and it is heard from then on.
        app.muted = false;
        Ok(Self {
            app,
            ctx: cc.egui_ctx.clone(),
            rests: false,
            is_framed: true,
            held: None,
            lets_go: false,
        })
    }

    /// Runs it, from the start if it had stopped for good, or pauses it.
    pub(crate) fn run(&mut self, on: bool) {
        let sim = &mut self.app.sim;
        if on && sim.error.is_some() {
            sim.restart();
        }
        sim.running = on;
        self.ctx.request_repaint();
    }

    pub(crate) fn restart(&mut self) {
        self.app.sim.restart();
        self.app.sim.running = true;
        self.ctx.request_repaint();
    }

    pub(crate) fn rest(&mut self, on: bool) {
        self.rests = on;
        self.ctx.request_repaint();
    }

    pub(crate) fn day(&mut self, on: bool) {
        self.ctx
            .set_theme(if on { Theme::Light } else { Theme::Dark });
    }

    pub(crate) fn mute(&mut self, on: bool) {
        self.app.muted = on;
        self.ctx.request_repaint();
    }

    /// The finger the page saw last is scrolling it.
    pub(crate) fn let_go(&mut self) {
        self.lets_go = true;
        self.ctx.request_repaint();
    }

    /// Holds a button down, or a key of a keypad, or lets go of it.
    pub(crate) fn press(&mut self, part: usize, key: usize, down: bool) {
        let is_one = self.app.sim.is_button(part) && key < Keys::COUNT;
        self.held = (down && is_one).then_some((part, key));
        self.ctx.request_repaint();
    }

    /// Changes one of the things of a part that [`controls`] tells.
    pub(crate) fn turn(&mut self, part: usize, way: usize, to: f64) {
        let kind = self.app.sim.opened.project.parts.get(part);
        let kind = kind.and_then(|part| changed(part.kind, way, to));
        if let Some(kind) = kind {
            self.app.set(part, kind);
        }
        self.ctx.request_repaint();
    }

    pub(crate) fn type_line(&mut self, line: &str) {
        self.app.sim.type_line(line);
        self.ctx.request_repaint();
    }

    /// How it goes, as JSON.
    pub(crate) fn state(&self) -> String {
        let sim = &self.app.sim;
        let sounds = |part: &protobench_project::Part| {
            matches!(part.kind, Kind::Buzzer | Kind::PassiveBuzzer)
        };
        json!({
            "running": sim.running && sim.error.is_none(),
            "seconds": sim.seconds(),
            "error": sim.error,
            "pace": sim.reached,
            "sounds": sim.opened.project.parts.iter().any(sounds),
            "held_back": self.app.speaker.is_held_back(),
        })
        .to_string()
    }

    /// What went over the serial port, line by line, and whether each was
    /// typed by the visitor, as JSON.
    pub(crate) fn serial(&self) -> String {
        let lines: Vec<_> = self.app.sim.heard.lines().collect();
        json!(lines).to_string()
    }

    /// The curves of the numbers it says, as JSON.
    pub(crate) fn plot(&self) -> String {
        self.app.sim.heard.plot.told().to_string()
    }

    pub(crate) fn controls(&self) -> String {
        controls(&self.app.sim).to_string()
    }

    /// All of the bench, in this much room.
    fn all(&self, room: Rect) -> Camera {
        let aspect = room.width() / room.height().max(1.0);
        Camera::whole(aspect).holding(&self.app.sim.scene.extent(), aspect)
    }
}

impl eframe::App for Stage {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        if !std::mem::take(&mut self.lets_go) {
            return;
        }
        // It is let go far away, for this to be no click.
        let away = egui::pos2(-10_000.0, -10_000.0);
        input.events.push(egui::Event::PointerMoved(away));
        input.events.push(egui::Event::PointerButton {
            pos: away,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        input.events.push(egui::Event::PointerGone);
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let all = self.all(ui.max_rect());
        let app = &mut self.app;
        app.now = ui.input(|i| i.time);
        if let Some((_, key)) = self.held.filter(|_| app.held.is_none()) {
            app.sim.key = key;
        }
        app.sim.hold(app.held.or(self.held.map(|(part, _)| part)));
        if self.rests {
            app.speaker.play(&[]);
        } else {
            app.sim.frame(f64::from(ui.input(|i| i.stable_dt)));
            app.play();
        }

        if self.is_framed {
            app.camera = Some(all);
        }
        let (before, was_going_back) = (app.camera, app.flight.is_some());
        app.look(ui);
        if app.flight.is_some() {
            // Back to where everything shows, by a double click: here that is
            // with no panels around.
            app.flight = Some(all);
            self.is_framed = false;
        } else if was_going_back {
            // It got there, or was turned on the way.
            self.is_framed = app.camera.is_some_and(|camera| {
                (camera.distance - all.distance).abs() < 0.5
                    && camera.target.distance(all.target) < 0.5
            });
        } else if app.camera != before {
            self.is_framed = false;
        }
        let runs = app.sim.running && app.sim.error.is_none();
        if runs && !self.rests {
            ui.ctx().request_repaint();
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(&mut *self)
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefMut;

    use eframe::{
        egui::Event,
        wasm_bindgen::{self, JsValue, prelude::*},
    };

    use super::Stage;
    use crate::{
        Opened,
        text::{self, Language},
    };

    /// A bench in a canvas of a page. Each of its functions is one of
    /// [`Stage`], and does nothing once the bench has stopped for good.
    #[wasm_bindgen]
    #[allow(unreachable_pub, missing_debug_implementations)] // The page has it.
    pub struct Bench {
        runner: eframe::WebRunner,
    }

    impl Bench {
        fn stage(&self) -> Option<RefMut<'_, Stage>> {
            self.runner.app_mut::<Stage>()
        }

        fn ask(&self, what: impl FnOnce(&mut Stage)) {
            if let Some(mut stage) = self.stage() {
                what(&mut stage);
            }
        }
    }

    #[wasm_bindgen]
    #[allow(unreachable_pub)]
    impl Bench {
        /// Puts a project on a bench in `canvas`, and turns it on: the text of
        /// its `project.json`, and of its program. `language` is `en` or `pt`.
        #[allow(clippy::needless_pass_by_value)] // What waits has them whole.
        pub async fn open(
            canvas: web_sys::HtmlCanvasElement,
            project: String,
            hex: String,
            language: String,
        ) -> Result<Bench, JsValue> {
            console_error_panic_hook::set_once();
            if let Some(language) = Language::read(&language) {
                text::set(language);
            }
            let opened = Opened::read(&project, |_| Ok(hex));
            let opened = opened.map_err(|error| JsValue::from_str(&error))?;
            let options = eframe::WebOptions {
                // A finger that goes up or down scrolls the page, which the
                // browser only does when nobody takes the touch from it.
                should_prevent_default: Box::new(|event| {
                    !matches!(
                        event,
                        Event::PointerButton { .. } | Event::PointerMoved(_) | Event::PointerGone
                    )
                }),
                ..eframe::WebOptions::default()
            };
            let runner = eframe::WebRunner::new();
            let made = runner.start(
                canvas,
                options,
                Box::new(move |cc| Ok(Box::new(Stage::new(cc, opened)?))),
            );
            made.await?;
            Ok(Bench { runner })
        }

        pub fn run(&self, on: bool) {
            self.ask(|stage| stage.run(on));
        }

        pub fn restart(&self) {
            self.ask(Stage::restart);
        }

        pub fn rest(&self, on: bool) {
            self.ask(|stage| stage.rest(on));
        }

        pub fn day(&self, on: bool) {
            self.ask(|stage| stage.day(on));
        }

        pub fn mute(&self, on: bool) {
            self.ask(|stage| stage.mute(on));
        }

        pub fn let_go(&self) {
            self.ask(Stage::let_go);
        }

        pub fn press(&self, part: usize, key: usize, down: bool) {
            self.ask(|stage| stage.press(part, key, down));
        }

        pub fn turn(&self, part: usize, way: usize, to: f64) {
            self.ask(|stage| stage.turn(part, way, to));
        }

        pub fn type_line(&self, line: &str) {
            self.ask(|stage| stage.type_line(line));
        }

        /// `None` once the bench has stopped for good.
        pub fn state(&self) -> Option<String> {
            self.stage().map(|stage| stage.state())
        }

        pub fn serial(&self) -> Option<String> {
            self.stage().map(|stage| stage.serial())
        }

        pub fn plot(&self) -> Option<String> {
            self.stage().map(|stage| stage.plot())
        }

        pub fn controls(&self) -> Option<String> {
            self.stage().map(|stage| stage.controls())
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{pos2, vec2};
    use egui_kittest::Harness;

    use super::*;
    use crate::store::kept;

    fn example(name: &str) -> Opened {
        let found = crate::EXAMPLES.iter().find(|e| e.firmware == name).unwrap();
        Opened::read(found.project, |_| Ok(found.hex.to_owned())).unwrap()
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
    fn the_page_is_told_of_every_control_in_both_languages() {
        let sim = Sim::new(example("safe.hex")).unwrap();
        let told = controls(&sim);
        let [keypad] = told.as_array().unwrap().as_slice() else {
            panic!("{told}");
        };
        assert_eq!(keypad["part"], 4);
        assert_eq!(keypad["title"], "KP1");
        assert_eq!(keypad["name"], json!(["Keys", "Teclas"]));
        assert_eq!(keypad["look"], "keys");
        assert_eq!(keypad["keys"].as_array().unwrap().len(), Keys::COUNT);

        let sim = Sim::new(example("crossing.hex")).unwrap();
        let told = controls(&sim);
        let looks: Vec<_> = told
            .as_array()
            .unwrap()
            .iter()
            .map(|c| &c["look"])
            .collect();
        assert_eq!(looks, ["hold", "slide"]);
        assert_eq!(told[1]["unit"], "%");
        assert_eq!(told[1]["what"].as_array().unwrap().len(), 2);
    }

    fn stage(size: egui::Vec2) -> Harness<'static, Stage> {
        Harness::builder()
            .with_size(size)
            .with_theme(Theme::Dark)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(|cc| Stage::new(cc, Opened::blink().unwrap()).unwrap())
    }

    fn shot(harness: &mut Harness<'static, Stage>, name: &str) {
        if let Some(folder) = std::env::var_os("PROTOBENCH_PICTURES") {
            let path = std::path::Path::new(&folder).join(name);
            harness.render().unwrap().save(path).unwrap();
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_button_of_the_page_presses_the_one_on_the_bench() {
        let mut harness = stage(vec2(640.0, 400.0));
        harness.run_steps(6);
        shot(&mut harness, "stage.png");
        assert!(harness.state().app.sim.lamps[0] < 0.01);
        harness.state_mut().press(2, 0, true);
        harness.run_steps(4);
        assert!(harness.state().app.sim.lamps[0] > 0.3);
        shot(&mut harness, "stage pressed.png");
        harness.state_mut().press(2, 0, false);
        harness.run_steps(4);
        assert!(harness.state().app.sim.lamps[0] < 0.01);
        // One that is not a button is not held.
        harness.state_mut().press(0, 0, true);
        harness.state_mut().press(99, 0, true);
        assert_eq!(harness.state().held, None);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn it_pauses_rests_and_starts_over() {
        let mut harness = stage(vec2(640.0, 400.0));
        harness.run_steps(6);
        let seconds = |harness: &Harness<'static, Stage>| harness.state().app.sim.seconds();
        let is_still = |harness: &mut Harness<'static, Stage>| {
            let before = seconds(harness);
            harness.run_steps(3);
            (seconds(harness) - before).abs() < 1e-12
        };
        assert!(seconds(&harness) > 0.05 && !is_still(&mut harness));
        harness.state_mut().run(false);
        assert!(is_still(&mut harness));
        harness.state_mut().run(true);
        assert!(!is_still(&mut harness));
        // With nobody looking no time goes by, and it still says it runs.
        harness.state_mut().rest(true);
        assert!(is_still(&mut harness));
        let told: Value = serde_json::from_str(&harness.state().state()).unwrap();
        assert_eq!(told["running"], true);
        harness.state_mut().rest(false);
        let before = seconds(&harness);
        harness.state_mut().restart();
        harness.run_steps(1);
        assert!(seconds(&harness) < before);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_buzzer_is_heard_from_the_start_and_until_it_is_muted() {
        let mut harness = Harness::builder()
            .with_size(vec2(640.0, 400.0))
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(|cc| Stage::new(cc, example("melody.hex")).unwrap());
        harness.state_mut().app.sim.budget = f64::INFINITY;
        harness.run_steps(8);
        let voices =
            |harness: &Harness<'static, Stage>| harness.state().app.speaker.playing().len();
        assert_eq!(voices(&harness), 1);
        let told = |harness: &Harness<'static, Stage>, what: &str| {
            let told: Value = serde_json::from_str(&harness.state().state()).unwrap();
            told[what].clone()
        };
        assert_eq!(told(&harness, "sounds"), true);
        assert_eq!(told(&harness, "held_back"), false);
        harness.state_mut().app.speaker.is_held_back = true;
        assert_eq!(told(&harness, "held_back"), true);
        harness.state_mut().mute(true);
        harness.run_steps(2);
        assert_eq!(voices(&harness), 0);
        harness.state_mut().mute(false);
        harness.run_steps(2);
        assert_eq!(voices(&harness), 1);
        // Nobody hears one that is out of sight.
        harness.state_mut().rest(true);
        harness.run_steps(2);
        assert_eq!(voices(&harness), 0);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn all_of_it_shows_until_it_is_turned_and_after_a_double_click() {
        let mut harness = stage(vec2(640.0, 400.0));
        harness.run_steps(4);
        let camera = |harness: &Harness<'static, Stage>| {
            let stage = harness.state();
            (stage.app.camera, stage.all(stage.app.whole_rect))
        };
        let (now, all) = camera(&harness);
        assert!(harness.state().is_framed && now == Some(all));
        // On the desk, where there is nothing.
        let (from, to) = (pos2(20.0, 380.0), pos2(120.0, 360.0));
        harness.hover_at(from);
        harness.drag_at(from);
        harness.run_steps(2);
        harness.hover_at(to);
        harness.run_steps(2);
        harness.drop_at(to);
        harness.run_steps(2);
        let (now, all) = camera(&harness);
        assert!(!harness.state().is_framed && now != Some(all));
        shot(&mut harness, "stage turned.png");

        for _ in 0..2 {
            harness.drag_at(from);
            harness.run_steps(1);
            harness.drop_at(from);
            harness.run_steps(1);
        }
        harness.run_steps(120);
        let (now, all) = camera(&harness);
        assert!(harness.state().is_framed && now == Some(all));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn nothing_of_it_takes_the_place_of_the_persons_own_project() {
        let opened = example("dimmer.hex");
        let knob = opened.project.parts.iter();
        let knob = knob
            .map(|part| part.kind)
            .position(|kind| matches!(kind, Kind::Potentiometer { .. }))
            .unwrap();
        let mut harness = Harness::builder()
            .with_size(vec2(640.0, 400.0))
            .with_max_steps(2)
            .wgpu()
            .build_eframe(|cc| Stage::new(cc, opened).unwrap());
        harness.run_steps(3);
        let before = kept::project();
        harness.state_mut().turn(knob, 0, 73.0);
        harness.run_steps(3);
        let told: Value = serde_json::from_str(&harness.state().controls()).unwrap();
        let told = told.as_array().unwrap().iter();
        let at = told.filter(|c| c["part"] == knob).map(|c| c["at"].clone());
        assert_eq!(at.collect::<Vec<_>>(), [json!(73.0)]);
        assert_eq!(kept::project(), before);
    }
}
