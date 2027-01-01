//! Running what is on the bench, and how fast time goes there.

use eframe::egui::{
    self, Align2, Key, Margin, Modifiers, Popup, Rect, RectAlign, Sense, Ui, WidgetInfo, vec2,
};

use crate::{
    app::App,
    bars::{Bar, OnBar, Own, Place, TALL},
    feature::{Action, Feature, Heard, Section, Sign, on_desk},
    text::tr,
    theme::{self, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("run")
    .actions(ACTIONS)
    .tools(on_desk!(crate::mcp::run::TOOLS))
    .places(&[("transport", "the bar of the run")])
    .bar(&[
        OnBar::new("restart", Bar::Run, 10).in_a_visit_too(),
        OnBar::new("run", Bar::Run, 20)
            .in_a_visit_too()
            .called(|app| {
                if is_running(app) {
                    tr("Pause", "Pausar")
                } else {
                    tr("Run", "Rodar")
                }
            })
            .signed(|app| {
                Sign::Icon(if is_running(app) {
                    icon::PAUSE
                } else {
                    icon::PLAY
                })
            })
            .lit(|app| !is_running(app))
            .does(|app, _| app.press_run()),
        OnBar::own(
            "clock",
            Bar::Run,
            30,
            Own::new(|_, _| CLOCK + 2.0 * AROUND, App::clock),
        )
        .in_a_visit_too(),
        OnBar::own(
            "speeds",
            Bar::Run,
            40,
            Own::new(|_, ui| theme::segmented_wide(ui, &SPEEDS), App::speeds)
                .short(50, |_, _| SPEED_ALONE),
        )
        .in_a_visit_too(),
    ]);

const ACTIONS: &[Action] = &[
    Action::new(
        "run",
        Section::Run,
        ["Run", "Rodar"],
        "start play go on resume simulate simulation iniciar comecar continuar simular simulacao \
         executar ligar",
        Sign::Icon(icon::PLAY),
        |app, _| app.press_run(),
    )
    .key(Modifiers::NONE, Key::Space)
    .unless(|app| is_running(app).then(|| tr("It is running already", "Já está rodando")))
    .at(10)
    .suggested(50),
    Action::new(
        "pause",
        Section::Run,
        ["Pause", "Pausar"],
        "stop halt freeze parar congelar simulation simulacao",
        Sign::Icon(icon::PAUSE),
        |app, _| app.press_run(),
    )
    .key(Modifiers::NONE, Key::Space)
    .unless(|app| (!is_running(app)).then(|| tr("It is standing still already", "Já está parado")))
    .at(20)
    .heard(Heard::By("run"))
    .suggested(60),
    Action::new(
        "restart",
        Section::Run,
        ["Start over", "Recomeçar"],
        "restart reset reboot power reiniciar resetar zerar religar simulation simulacao",
        Sign::Icon(icon::RESTART),
        |app, _| app.sim.restart(),
    )
    .at(30),
    Action::new(
        "speed 1/100",
        Section::Run,
        ["Speed 1/100×", "Velocidade 1/100×"],
        SPEED,
        Sign::Word("1/100"),
        |app, _| app.sim.speed = SPEEDS[0].0,
    )
    .on(|app| goes_at(app, 0))
    .at(40),
    Action::new(
        "speed 1/10",
        Section::Run,
        ["Speed 1/10×", "Velocidade 1/10×"],
        SPEED,
        Sign::Word("1/10"),
        |app, _| app.sim.speed = SPEEDS[1].0,
    )
    .on(|app| goes_at(app, 1))
    .at(50),
    Action::new(
        "speed 1",
        Section::Run,
        ["Speed 1×, real time", "Velocidade 1×, tempo real"],
        "normal usual pace ritmo",
        Sign::Word("1×"),
        |app, _| app.sim.speed = SPEEDS[2].0,
    )
    .on(|app| goes_at(app, 2))
    .at(60),
    Action::new(
        "speed 2",
        Section::Run,
        ["Speed 2×", "Velocidade 2×"],
        SPEED_UP,
        Sign::Word("2×"),
        |app, _| app.sim.speed = SPEEDS[3].0,
    )
    .on(|app| goes_at(app, 3))
    .at(70),
    Action::new(
        "speed 4",
        Section::Run,
        ["Speed 4×", "Velocidade 4×"],
        SPEED_UP,
        Sign::Word("4×"),
        |app, _| app.sim.speed = SPEEDS[4].0,
    )
    .on(|app| goes_at(app, 4))
    .at(80),
];

/// How wide the clock is, and what is around it.
const CLOCK: f32 = 80.0;
const AROUND: f32 = 4.0;
/// How wide the speed is where there is no room for all of them.
const SPEED_ALONE: f32 = 52.0;
/// How fast time can be made to go, and what each pace is called.
const SPEEDS: [(f64, &str); 5] = [
    (0.01, "1/100×"),
    (0.1, "1/10×"),
    (1.0, "1×"),
    (2.0, "2×"),
    (4.0, "4×"),
];

const SPEED: &str = "slow motion slower time pace devagar lento camera lenta ritmo";
const SPEED_UP: &str = "fast faster time pace rapido acelerar ritmo";

fn is_running(app: &App) -> bool {
    app.sim.running && app.sim.error.is_none() && !app.sim.waits()
}

/// Whether time goes at that one of the speeds.
fn goes_at(app: &App, n: usize) -> bool {
    let speed = SPEEDS.get(n).map(|(speed, _)| *speed);
    speed.is_some_and(|speed| (speed - app.sim.speed).abs() < 1e-9)
}

impl App {
    /// Runs what is on the bench, or pauses it.
    pub(crate) fn press_run(&mut self) {
        if self.sim.waits() {
            self.show_packs();
        } else if self.sim.error.is_some() {
            // What stopped it is gone with a start from power-on.
            self.sim.restart();
            self.sim.running = true;
        } else {
            self.sim.run_or_pause();
        }
    }

    /// The time that went by on the bench, on a screen of its own, and under
    /// it the pace it really goes at, when that is not the one asked for.
    fn clock(&mut self, ui: &mut Ui, place: Place) {
        let t = theme::of(ui);
        let running = is_running(self);
        let (room, _) = ui.allocate_exact_size(vec2(place.wide, TALL), Sense::hover());
        let screen = Rect::from_center_size(room.center(), vec2(CLOCK, 28.0));
        ui.painter().rect_filled(screen, 8.0, t.inset);
        let slow = self.sim.reached.filter(|_| running);
        let clock = format!("{:.3} s", self.sim.seconds());
        let (at, size) = match slow {
            Some(_) => (screen.right_top() + vec2(-8.0, 8.5), 11.0),
            // A long time still ends inside of it.
            None if clock.len() > 9 => (screen.right_center() - vec2(8.0, 0.0), 11.0),
            None => (screen.right_center() - vec2(10.0, 0.0), 13.0),
        };
        let ink = if running { t.ink } else { t.ink_dim };
        let font = egui::FontId::monospace(size);
        ui.painter()
            .text(at, Align2::RIGHT_CENTER, clock, font, ink);
        if let Some(reached) = slow {
            let under = Rect::from_min_max(screen.left_center(), screen.max);
            let under = under.shrink2(vec2(8.0, 0.0));
            self.pace(ui, under, Align2::RIGHT_CENTER, reached);
        }
    }

    /// How fast time goes: all the speeds, or the one it goes at, which opens
    /// the others.
    fn speeds(&mut self, ui: &mut Ui, place: Place) {
        if !place.is_short {
            if let Some(speed) = theme::segmented_as_tall(ui, TALL, &SPEEDS, self.sim.speed) {
                self.sim.speed = speed;
            }
            return;
        }
        let t = theme::of(ui);
        let now = (0..SPEEDS.len()).find(|n| goes_at(self, *n));
        let now = now.map_or("", |n| SPEEDS[n].1);
        let (room, open) = ui.allocate_exact_size(vec2(place.wide, TALL), Sense::click());
        let track = Rect::from_center_size(room.center(), vec2(place.wide - 4.0, 28.0));
        ui.painter().rect_filled(track, 8.0, t.inset);
        if open.has_focus() {
            let ring = egui::Stroke::new(2.0, t.accent);
            ui.painter()
                .rect_stroke(track, 8.0, ring, egui::StrokeKind::Inside);
        }
        let (center, font) = (Align2::CENTER_CENTER, theme::medium(12.0));
        let ink = if open.hovered() { t.ink } else { t.ink_dim };
        ui.painter().text(track.center(), center, now, font, ink);
        let name = format!("{} {now}", tr("Speed:", "Velocidade:"));
        open.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &name));
        let open = open.on_hover_text(&name);
        Popup::menu(&open)
            .align(RectAlign::TOP)
            .gap(12.0)
            .frame(egui::Frame::NONE)
            .show(|ui| {
                place.glass.panel(ui, 14, Margin::same(8), |ui| {
                    let chosen = theme::segmented_as_tall(ui, TALL, &SPEEDS, self.sim.speed);
                    if let Some(speed) = chosen {
                        self.sim.speed = speed;
                        ui.close();
                    }
                });
            });
    }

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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_runs_the_bench_is_found_by_its_words() {
        use crate::palette::tests::finds;
        finds(&[
            ("run", "run"),
            ("rodar", "run"),
            ("PAUSAR", "pause"),
            ("pause", "pause"),
            ("2x", "speed 2"),
            ("1/100", "speed 1/100"),
        ]);
    }

    #[test]
    fn each_pace_is_called_what_its_button_says() {
        let paces = ACTIONS
            .iter()
            .filter(|action| action.id.starts_with("speed"));
        let names: Vec<[&str; 2]> = paces.map(|action| action.names).collect();
        assert_eq!(names.len(), SPEEDS.len());
        for (names, (_, shown)) in names.iter().zip(SPEEDS) {
            for name in names {
                let says = name.split([' ', ',']).any(|word| word == shown);
                assert!(says, "{name} is not {shown}");
            }
        }
    }
}
