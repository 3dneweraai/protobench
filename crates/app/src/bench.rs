//! The bench as a whole: seeing all of it or a part up close, and the
//! breadboard on it.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2};

use crate::{
    feature::{Action, Feature, Section, Sign},
    select::select_a_part,
    text::tr,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("bench").actions(ACTIONS);

const ACTIONS: &[Action] = &[
    Action::new(
        "breadboard",
        Section::Bench,
        ["Breadboard", "Protoboard"],
        "matriz contatos placa holes furos add remove por tirar",
        Sign::Drawn(board),
        |app, _| app.toggle_breadboard(),
    )
    .on(|app| app.sim.opened.project.breadboard)
    .unless(|app| {
        let project = &app.sim.opened.project;
        if project.board.is_on_breadboard() {
            return Some(tr("The board stands on it", "A placa fica em pé nela"));
        }
        let full = || tr("There are things plugged in it", "Tem coisa encaixada nela");
        (project.breadboard && project.uses_breadboard()).then(full)
    })
    .at(60),
    Action::new(
        "see all",
        Section::Bench,
        ["See the whole bench", "Ver a bancada toda"],
        "zoom fit everything camera reset view home enquadrar tudo centralizar afastar visao",
        Sign::Drawn(|painter, at, ink| corners(painter, at, ink, 7.0)),
        |app, _| app.see_all(),
    )
    .unless(|app| {
        let is_there = || tr("All of it shows already", "Ela já aparece toda");
        app.is_seeing_all().then(is_there)
    })
    .at(70),
    Action::new(
        "see selected",
        Section::Selected,
        ["See it up close", "Ver de perto"],
        "zoom focus frame closer selected selection part aproximar enquadrar selecionado \
         componente",
        Sign::Drawn(|painter, at, ink| {
            corners(painter, at, ink, 7.0);
            painter.circle_filled(at, 2.6, ink);
        }),
        |app, _| {
            if let Some(thing) = app.asked {
                app.see_up_close(thing);
            }
        },
    )
    .unless(|app| {
        let place = app.asked.and_then(|thing| app.sim.scene.body(thing));
        place.is_none().then(select_a_part)
    })
    .at(10),
];

/// A breadboard from above.
pub(crate) fn board(painter: &Painter, middle: Pos2, ink: Color32) {
    let body = Rect::from_center_size(middle, vec2(17.0, 12.0));
    let stroke = Stroke::new(1.4, ink);
    painter.rect_stroke(body, 2.0, stroke, StrokeKind::Middle);
    for x in [-5.0, -1.7, 1.7, 5.0] {
        for y in [-3.0, 3.0] {
            painter.circle_filled(middle + vec2(x, y), 0.9, ink);
        }
    }
    let ditch = [middle - vec2(5.5, 0.0), middle + vec2(5.5, 0.0)];
    painter.line_segment(ditch, Stroke::new(1.0, ink));
}

/// The four corners of a frame, that far from the middle.
fn corners(painter: &Painter, middle: Pos2, ink: Color32, far: f32) {
    let stroke = Stroke::new(1.5, ink);
    let long = far * 0.55;
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let corner = middle + vec2(x, y) * far;
        let line = vec![
            corner - vec2(x * long, 0.0),
            corner,
            corner - vec2(0.0, y * long),
        ];
        painter.add(Shape::line(line, stroke));
    }
}
