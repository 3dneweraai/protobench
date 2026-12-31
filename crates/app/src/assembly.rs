//! Building the project on a real table, led one step at a time: the bench
//! with only what is built so far, and what goes in now. The steps and their
//! order are of `protobench-assembly`, and written down in `docs/assembly.md`.

use eframe::egui::{Color32, Key, Modifiers, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2};

use crate::{
    app::App,
    bars::{Bar, OnBar},
    feature::{Action, Feature, Heard, Section, Sign, on_desk},
    keys::hands_free,
    text::tr,
};

mod bench;
mod panel;
#[cfg(test)]
mod tests;
#[cfg(not(target_arch = "wasm32"))]
mod tools;

/// What it adds. In a wide window its button is in the panel beside the bench,
/// in words: on the bar it would take the room of another.
pub(crate) const FEATURE: Feature = Feature::new("assembly")
    .actions(ACTIONS)
    .places(&[("assembly", "building it for real")])
    .shows(&[("building it for real", App::is_building)])
    .each_frame(App::assembly_watch)
    .stands_in(App::assembly_frame)
    .tools(on_desk!(tools::TOOLS))
    .bar(&[OnBar::new("assembly", Bar::Views, 23)
        .when_narrow()
        .leaves(7)]);

/// The ids of the keys that go from step to step.
const NEXT: &str = "next step";
const BACK: &str = "step back";

const ACTIONS: &[Action] = &[
    Action::new(
        "assembly",
        Section::Panels,
        ["Build it for real", "Montar de verdade"],
        "assemble real breadboard step by step guide instructions wire table hardware make \
         montagem passo a passo guiada protoboard real placa instrucoes ligar construir",
        Sign::Drawn(plugged),
        |app, _| app.open_assembly(),
    )
    .key(Modifiers::NONE, Key::M)
    .when(hands_free)
    .unless(|app| {
        let project = &app.sim.opened.project;
        let is_empty = project.parts.is_empty() && project.wires.is_empty();
        let nothing = || {
            tr(
                "There is nothing on the bench yet",
                "Ainda não tem nada na bancada",
            )
        };
        is_empty.then(nothing)
    })
    .at(82),
    // They are only keys, and only while it is being built: there is nothing to
    // move with the arrows then.
    Action::new(
        NEXT,
        Section::Panels,
        ["Next step of building it", "Próximo passo da montagem"],
        "",
        Sign::Word("→"),
        |app, _| app.go_on_building(true),
    )
    .key(Modifiers::NONE, Key::ArrowRight)
    .heard(Heard::By("move right"))
    .untold()
    .unlisted(),
    Action::new(
        BACK,
        Section::Panels,
        ["One step back in building it", "Um passo atrás na montagem"],
        "",
        Sign::Word("←"),
        |app, _| app.go_on_building(false),
    )
    .key(Modifiers::NONE, Key::ArrowLeft)
    .heard(Heard::By("move left"))
    .untold()
    .unlisted(),
];

/// A sheet of paper coming out of a printer.
fn printer(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.5, ink);
    let feed = [(-4.0, -3.0), (-4.0, -7.0), (4.0, -7.0), (4.0, -3.0)];
    let feed = feed.map(|(x, y)| at(x, y)).to_vec();
    painter.add(Shape::line(feed, stroke));
    let sides = [
        (-4.0, 3.5),
        (-7.0, 3.5),
        (-7.0, -3.0),
        (7.0, -3.0),
        (7.0, 3.5),
        (4.0, 3.5),
    ];
    let sides = sides.map(|(x, y)| at(x, y)).to_vec();
    painter.add(Shape::line(sides, stroke));
    let sheet = Rect::from_min_max(at(-4.0, 1.0), at(4.0, 7.0));
    painter.rect_stroke(sheet, 0.5, stroke, StrokeKind::Middle);
}

/// A part on its way into two holes.
fn plugged(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.5, ink);
    let body = Rect::from_min_max(at(-6.0, -7.5), at(6.0, -2.5));
    painter.rect_stroke(body, 1.5, stroke, StrokeKind::Middle);
    for side in [-3.5, 3.5] {
        painter.line_segment([at(side, -2.5), at(side, 2.0)], stroke);
    }
    for hole in [-7.0, -3.5, 0.0, 3.5, 7.0] {
        painter.circle_filled(at(hole, 6.0), 1.2, ink);
    }
}
