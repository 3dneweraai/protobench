//! A real board on a table against the project: whether it is wired as the
//! project says, and where what it does parts from the simulated one.

use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke, vec2};
use protobench_project::{Part, Pick};
use protobench_selftest::compare::Parting;

use crate::{
    app::App,
    feature::{Action, Feature, Section, Sign, on_desk},
};

pub(crate) mod errand;
mod letter;
mod marks;
mod panel;
#[cfg(test)]
pub(crate) use panel::tests::Desk;
#[cfg(not(target_arch = "wasm32"))]
mod tools;

/// What it adds to the window. Its place is in the panel of the real board.
pub(crate) const FEATURE: Feature = Feature::new("selftest")
    .actions(ACTIONS)
    .tools(on_desk!(tools::TOOLS))
    .each_frame(App::selftest_frame);

const ACTIONS: &[Action] = &[Action::new(
    "selftest",
    Section::Panels,
    [
        "Test and compare the real board",
        "Testar e comparar a placa de verdade",
    ],
    "wiring breadboard check self test simulated wrong wire montagem protoboard teste conferir \
     simulada fio errado",
    Sign::Drawn(waves),
    |app, _| {
        if !app.shows_board() {
            app.toggle_board();
        }
    },
)
.only(crate::board::has_a_way)];

/// Two lines that go up and down, one after the other.
fn waves(painter: &Painter, middle: Pos2, ink: Color32) {
    for (down, along) in [(-3.5, 0.0), (4.5, 2.0)] {
        let at = |x: f32, y: f32| middle + vec2(x, y + down);
        let line = [
            at(-7.0, 2.0),
            at(-4.0 + along, 2.0),
            at(-4.0 + along, -2.5),
            at(1.0 + along, -2.5),
            at(1.0 + along, 2.0),
            at(7.0, 2.0),
        ];
        painter.add(Shape::line(line.to_vec(), Stroke::new(1.5, ink)));
    }
}

/// What a part is called, for the words of the tests.
fn name(part: &Part) -> &str {
    &part.id
}

/// How a pin of the real board is not as the simulated one, in the words that
/// `pick` chooses.
fn parting(parting: Parting, pick: Pick) -> String {
    let level = |high: bool| {
        if high {
            pick("high", "em nível alto")
        } else {
            pick("low", "em nível baixo")
        }
    };
    match parting {
        Parting::Same => pick("the same", "igual").to_owned(),
        Parting::Level { high } => pick(
            "always {real} on the real board, and always {simulated} on the simulated one",
            "sempre {real} na de verdade, e sempre {simulated} na simulada",
        )
        .replace("{real}", level(high))
        .replace("{simulated}", level(!high)),
        Parting::Still { high } => pick(
            "always {real} on the real board, and it changes on the simulated one",
            "sempre {real} na de verdade, e muda na simulada",
        )
        .replace("{real}", level(high)),
        Parting::Restless => pick(
            "changes on the real board, and never on the simulated one",
            "muda na de verdade, e nunca na simulada",
        )
        .to_owned(),
        Parting::Share { by } => {
            let text = if by > 0.0 {
                pick(
                    "goes up and down fast on both, and is high for {n}% more of the time on the \
                     real one",
                    "sobe e desce rápido nas duas, e fica em nível alto {n}% a mais do tempo na de \
                     verdade",
                )
            } else {
                pick(
                    "goes up and down fast on both, and is high for {n}% less of the time on the \
                     real one",
                    "sobe e desce rápido nas duas, e fica em nível alto {n}% a menos do tempo na \
                     de verdade",
                )
            };
            text.replace("{n}", &format!("{:.0}", by.abs() * 100.0))
        }
        Parting::Timing { by } => {
            let text = if by > 0.0 {
                pick(
                    "does the same, {n}% slower on the real board",
                    "faz o mesmo, {n}% mais devagar na de verdade",
                )
            } else {
                pick(
                    "does the same, {n}% faster on the real board",
                    "faz o mesmo, {n}% mais rápido na de verdade",
                )
            };
            text.replace("{n}", &format!("{:.1}", by.abs() * 100.0))
        }
        Parting::Unlike { at } => pick("the same until {n} s", "igual até {n} s")
            .replace("{n}", &format!("{:.2}", at.as_secs_f64())),
        _ => pick("not the same", "diferente").to_owned(),
    }
}
