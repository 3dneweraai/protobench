//! Which board a project is on: another one in the place of the one it has, and
//! a new project on one. How a circuit goes from one board to another is in
//! `docs/arrange.md`, and what a board is, in `library/boards`.

use eframe::egui::{Color32, Context, Painter, Pos2, Rect, Stroke, StrokeKind, vec2};
use protobench_project::{Board, Project};

use crate::{
    app::App,
    code::Turn,
    feature::{Action, Feature, Section, Sign},
    keys::hands_free,
    text::{board_name, tr},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("boards").actions(ACTIONS);

const ACTIONS: &[Action] = &[
    Action::new(
        "change board",
        Section::Bench,
        ["Change the board", "Trocar a placa"],
        "arduino uno nano mega esp32 other another switch microcontroller outra mudar microcontrolador",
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
    Action::new(
        "new mega",
        Section::Project,
        [
            "New project on an Arduino Mega 2560",
            "Projeto novo em um Arduino Mega 2560",
        ],
        "empty blank create board more pins criar vazio placa mais pinos",
        Sign::Drawn(sign),
        |app, _| {
            if let Some(board) = Board::named("mega") {
                app.start_on(board);
            }
        },
    )
    .at(13),
    Action::new(
        "new esp32c3_supermini",
        Section::Project,
        [
            "New project on an ESP32-C3 SuperMini",
            "Projeto novo em um ESP32-C3 SuperMini",
        ],
        "empty blank create board esp32 esp c3 wifi wi-fi wireless criar vazio placa sem fio",
        Sign::Drawn(sign),
        |app, _| {
            if let Some(board) = Board::named("esp32c3_supermini") {
                app.start_on(board);
            }
        },
    )
    .at(14),
];

/// Whether a program names pins by the ports of its chip, which are others on
/// another chip. What is left out of it by `//` does not count.
pub(crate) fn names_ports(code: &str) -> bool {
    let is_port = |word: &str| {
        let letters = ["PORT", "DDR", "PIN", "P"]
            .iter()
            .find_map(|of| word.strip_prefix(of));
        letters.is_some_and(|rest| {
            let mut rest = rest.chars();
            let is_letter = rest
                .next()
                .is_some_and(|letter| matches!(letter, 'A'..='L'));
            let digits = rest.as_str();
            is_letter && digits.len() <= 1 && digits.chars().all(|digit| digit.is_ascii_digit())
        })
    };
    let lines = code
        .lines()
        .map(|line| line.split("//").next().unwrap_or(line));
    let mut words = lines.flat_map(|line| line.split(|c: char| !c.is_alphanumeric() && c != '_'));
    words.any(is_port)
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
    /// Takes the circuit to a board with another chip. Its program is compiled
    /// for that one first, and both go on the bench together.
    pub(crate) fn go_to_chip(&mut self, ctx: &Context, to: Project) {
        let name = board_name(to.board);
        if !self.code.known && !self.code.is_edited() {
            return self.tell_for(
                &tr(
                    "{board} has another chip, and this program came without its code: there is \
                     nothing to compile again. The circuit stays where it was.",
                    "{board} tem outro chip, e este programa veio sem o código: não há o que \
                     compilar de novo. O circuito fica onde estava.",
                )
                .replace("{board}", name),
                10.0,
            );
        }
        if !self.code.can_build() {
            return self.tell_for(
                &tr(
                    "{board} has another chip, and there is no compiler here to make the program \
                     for it. The circuit stays where it was.",
                    "{board} tem outro chip, e aqui não há compilador para fazer o programa dele. \
                     O circuito fica onde estava.",
                )
                .replace("{board}", name),
                10.0,
            );
        }
        let from = self.sim.opened.project.clone();
        self.code.turn_to(Turn { from, to });
        self.build(ctx);
        self.tell_for(
            &tr(
                "{board} has another chip: the program is being compiled for it, and then the \
                 circuit goes.",
                "{board} tem outro chip: o programa está sendo compilado para ele, e aí o \
                 circuito vai.",
            )
            .replace("{board}", name),
            30.0,
        );
    }

    /// The program did not compile for the board the circuit was going to.
    pub(crate) fn stays_for_its_program(&mut self, board: Board) {
        self.tell_for(
            &tr(
                "The program did not compile for {board}, so the circuit stays where it was. The \
                 code panel tells why.",
                "O programa não compilou para {board}, então o circuito fica onde estava. O \
                 painel de código diz por quê.",
            )
            .replace("{board}", board_name(board)),
            12.0,
        );
    }

    /// The circuit that was on its way is not the one on the bench now.
    pub(crate) fn changed_on_the_way(&mut self) {
        self.tell_for(
            tr(
                "The circuit changed while its program was being compiled, so it stays on the \
                 board it is on. Change the board again.",
                "O circuito mudou enquanto o programa era compilado, então ele fica na placa em \
                 que está. Troque a placa de novo.",
            ),
            10.0,
        );
    }

    /// The circuit got to its board, with the program that was made from `code`.
    pub(crate) fn is_on_its_board(&mut self, code: &str) {
        self.see_all();
        let told = if names_ports(code) {
            tr(
                "Another board, and still the same circuit. But the program names its pins by \
                 the ports of the chip, as PB5, and here those are other pins: look at the code. \
                 One undo brings back what was there.",
                "Outra placa, e ainda é o mesmo circuito. Mas o programa chama os pinos pelas \
                 portas do chip, como PB5, e aqui elas são outros pinos: confira o código. Um \
                 desfazer traz de volta o que estava aqui.",
            )
        } else {
            tr(
                "Another board, and still the same circuit, with the program compiled for it. One \
                 undo brings back what was there.",
                "Outra placa, e ainda é o mesmo circuito, com o programa compilado para ela. Um \
                 desfazer traz de volta o que estava aqui.",
            )
        };
        self.tell_for(told, 14.0);
    }

    /// An empty bench with this board takes the place of what is there, which
    /// undo brings back.
    pub(crate) fn start_on(&mut self, board: Board) {
        let name = tr("Untitled", "Sem nome");
        // Its program does nothing until one is written.
        let project = Project::empty(name, crate::code::start_on(board)).on(board);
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
            assert!(name.contains(board_name(board)), "{name}");
        }
        finds(&[
            ("nano", "new nano"),
            ("mega", "new mega"),
            ("esp32", "new esp32c3_supermini"),
            ("wifi placa", "new esp32c3_supermini"),
            ("change board", "change board"),
            ("trocar placa", "change board"),
        ]);
    }

    #[test]
    fn a_program_that_names_the_ports_of_its_chip_is_known() {
        for code in [
            "DDRB |= 1 << 5;",
            "x = PIND & 4;",
            "cbi(PORTB, 2)",
            "a = 1 << PB5;",
        ] {
            assert!(names_ports(code), "{code}");
        }
        let sketch = "void loop() { digitalWrite(PIN, HIGH); } // as PORTB |= 1";
        assert!(!names_ports(sketch));
        assert!(!names_ports("int PINS = 2, PORT_A, P; analogRead(A0);"));
        assert!(names_ports(include_str!("../../../examples/blink/blink.c")));
        assert!(!names_ports(include_str!(
            "../../../examples/sketches/chaser.ino"
        )));
    }
}
