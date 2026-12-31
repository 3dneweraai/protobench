//! Running what is on the bench, and how fast time goes there.

use eframe::egui::{Key, Modifiers};

use crate::{
    app::App,
    feature::{Action, Feature, Heard, Section, Sign, on_desk},
    panels::SPEEDS,
    text::tr,
    theme::icon,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("run")
    .actions(ACTIONS)
    .tools(on_desk!(crate::mcp::run::TOOLS))
    .places(&[("transport", "the bar of the run")]);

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

const SPEED: &str = "slow motion slower time pace devagar lento camera lenta ritmo";
const SPEED_UP: &str = "fast faster time pace rapido acelerar ritmo";

fn is_running(app: &App) -> bool {
    app.sim.running && app.sim.error.is_none()
}

/// Whether time goes at that one of the speeds.
fn goes_at(app: &App, n: usize) -> bool {
    let speed = SPEEDS.get(n).map(|(speed, _)| *speed);
    speed.is_some_and(|speed| (speed - app.sim.speed).abs() < 1e-9)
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
