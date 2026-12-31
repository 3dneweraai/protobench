//! Which board a project is on: another one in the place of the one it has, and
//! a new project on one. How a circuit goes from one board to another is in
//! `docs/arrange.md`, and what a board is, in `library/boards`.

use eframe::egui::{Color32, Painter, Pos2, Rect, Stroke, StrokeKind, vec2};
use protobench_project::{Board, Project};

use crate::{
    app::App,
    feature::{Action, Feature, Section, Sign},
    keys::hands_free,
    text::tr,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("boards").actions(ACTIONS);

const ACTIONS: &[Action] = &[
    Action::new(
        "change board",
        Section::Bench,
        ["Change the board", "Trocar a placa"],
        "arduino uno nano other another switch microcontroller outra mudar microcontrolador",
        Sign::Drawn(sign),
        |app, _| app.open_boards(),
    )
    .when(hands_free)
    .at(62),
    Action::new(
        "new nano",
        Section::Project,
        [
            "New project on an Arduino Nano",
            "Projeto novo em um Arduino Nano",
        ],
        "empty blank create board criar vazio placa",
        Sign::Drawn(sign),
        |app, _| {
            if let Some(board) = Board::named("nano") {
                app.start_on(board);
            }
        },
    )
    .at(12),
];

/// What a board is called.
pub(crate) fn called(board: Board) -> &'static str {
    let [english, portuguese] = board.called();
    tr(english, portuguese)
}

/// Where a board is on the bench, and what that is good for.
pub(crate) fn stands(board: Board) -> &'static str {
    if board.is_on_breadboard() {
        tr(
            "It stands on the breadboard. Parts can go straight to its pins, with fewer wires.",
            "Fica em pé na protoboard. Os componentes vão direto nos pinos, com menos fios.",
        )
    } else {
        tr(
            "It lies beside the breadboard, which is left whole for the parts.",
            "Fica ao lado da protoboard, que sobra inteira pros componentes.",
        )
    }
}

impl App {
    /// An empty bench with this board takes the place of what is there, which
    /// undo brings back.
    pub(crate) fn start_on(&mut self, board: Board) {
        let name = tr("Untitled", "Sem nome");
        // Its program does nothing until one is written.
        let project = Project::empty(name, crate::code::START).on(board);
        self.turn_to(project);
        self.tell(tr(
            "Empty bench. Drag a part from the list. Undo brings the last one back.",
            "Bancada vazia. Arraste um componente da lista. Desfazer traz o anterior de volta.",
        ));
    }
}

/// A board with its chip and a row of pins at each side.
pub(crate) fn sign(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.4, ink);
    let body = Rect::from_center_size(middle, vec2(17.0, 9.0));
    painter.rect_stroke(body, 1.5, stroke, StrokeKind::Middle);
    let chip = Rect::from_center_size(middle, vec2(5.0, 3.6));
    painter.rect_filled(chip, 0.8, ink);
    for x in [-6.0, -2.0, 2.0, 6.0] {
        for (from, to) in [(-7.4, -4.5), (4.5, 7.4)] {
            let pin = [middle + vec2(x, from), middle + vec2(x, to)];
            painter.line_segment(pin, stroke);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{feature, palette::tests::finds};

    #[test]
    fn a_new_project_can_be_on_any_board() {
        for board in Board::all().filter(|board| !board.is_usual()) {
            let action = feature::action(&format!("new {}", board.id())).unwrap();
            let name = action.called().0;
            assert!(name.contains(called(board)), "{name}");
        }
        finds(&[
            ("nano", "new nano"),
            ("change board", "change board"),
            ("trocar placa", "change board"),
        ]);
    }
}
