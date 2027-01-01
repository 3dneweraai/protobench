//! The circuit board: what works on the bench as a board to stand on a real
//! Arduino, made with nobody drawing it, seen before it is saved, and with the
//! files a factory takes. Where it is ordered is on a page of ours: no address
//! of a factory is in here.

use std::sync::Arc;

use eframe::egui::{
    self, Align, ClippedPrimitive, Color32, Context, Id, Layout, Modal, OpenUrl, Painter, Pos2,
    ProgressBar, Rect, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    epaint::{ClippedShape, Primitive},
    pos2, vec2,
};
use protobench_pcb::{Board, CORNER, GREEN, Making, Side, stands_on};
use protobench_project::Project;
use protobench_publish::board_shop;
use web_time::{Duration, Instant};

use crate::{
    app::App,
    bars::{Bar, OnBar},
    feature::{Action, Feature, Section, Sheet, Sign, on_desk},
    shopping,
    text::tr,
    theme::{self, Glass, Tokens, icon},
};

#[cfg(not(target_arch = "wasm32"))]
mod tools;

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("pcb")
    .actions(ACTIONS)
    .shows(&[("the circuit board", |app| app.states.get::<Pcb>().open)])
    .sheet(Sheet::new(
        |app| app.states.get::<Pcb>().open,
        |app| app.states.get_mut::<Pcb>().open = false,
        App::pcb,
    ))
    .bar(&[OnBar::new("pcb", Bar::Project, 75).leaves(10)])
    .tools(on_desk!(tools::TOOLS));

const ACTIONS: &[Action] = &[
    Action::new(
        "pcb",
        Section::Panels,
        ["Circuit board", "Placa de circuito"],
        "pcb gerber factory manufacture order shield kicad fabrica fabricar pedir impresso pci",
        Sign::Drawn(sign),
        |app, _| app.open_pcb(),
    )
    .unless(is_refused)
    .at(125),
    Action::new(
        "save pcb",
        Section::Project,
        ["Save the circuit board", "Salvar a placa de circuito"],
        "download pcb gerber zip factory baixar fabrica",
        Sign::Drawn(down),
        |app, _| {
            app.open_pcb();
            app.states.get_mut::<Pcb>().saves = true;
        },
    )
    .unless(is_refused),
];

const EMPTY: [&str; 2] = [
    "There is nothing on the bench to make a board of",
    "Não há nada na bancada para virar uma placa",
];
const NO_UNO: [&str; 2] = [
    "A circuit board stands on an Arduino Uno, and this project is on another board",
    "A placa de circuito fica em cima de um Arduino Uno, e este projeto usa outra placa",
];

/// Why no board can be made of a project, when it cannot.
fn refusal(project: &Project) -> Option<[&'static str; 2]> {
    if project.parts.is_empty() {
        Some(EMPTY)
    } else if stands_on(project.board) {
        None
    } else {
        Some(NO_UNO)
    }
}

fn is_refused(app: &App) -> Option<&'static str> {
    refusal(&app.sim.opened.project).map(|[english, portuguese]| tr(english, portuguese))
}

/// For how long the board is made in each frame: the bench goes on moving.
const TURN: Duration = Duration::from_millis(12);
/// Narrower than this, the sheet is all of the window and one thing is under
/// the other.
const WHOLE: f32 = 760.0;
/// How wide what is told of the board is, beside it.
const TOLD: f32 = 300.0;
/// The most open connections that are told by name.
const MOST: usize = 6;

/// A side as it is drawn, for as long as it has the same place.
#[derive(Debug)]
struct Drawn {
    side: Side,
    rect: Rect,
    fine: f32,
    shapes: Vec<Shape>,
}

/// The board, and how it was left.
#[derive(Debug, Default)]
struct Pcb {
    open: bool,
    /// The project it is of.
    of: Option<Project>,
    making: Option<Box<Making>>,
    board: Option<Box<Board>>,
    is_back: bool,
    /// Whether it is saved as soon as there is one.
    saves: bool,
    drawn: Option<Drawn>,
}

impl Pcb {
    fn side(&self) -> Side {
        if self.is_back {
            Side::Back
        } else {
            Side::Front
        }
    }

    /// Makes a little more of it. Answers whether there is more to do.
    fn go_on(&mut self) -> bool {
        let until = Instant::now() + TURN;
        while let Some(making) = &mut self.making {
            if let Some(board) = making.step() {
                self.board = Some(Box::new(board));
                self.making = None;
            } else if Instant::now() >= until {
                return true;
            }
        }
        false
    }

    /// Paints the side that is seen, in all of the place.
    fn paint(&mut self, painter: &Painter, rect: Rect) {
        let (side, fine) = (self.side(), painter.ctx().pixels_per_point());
        let Some(board) = &self.board else {
            return;
        };
        let is_it = |drawn: &Drawn| {
            drawn.side == side && drawn.rect == rect && (drawn.fine - fine).abs() < f32::EPSILON
        };
        if !self.drawn.iter().any(is_it) {
            let shapes = painted(painter, board, side, rect);
            self.drawn = Some(Drawn {
                side,
                rect,
                fine,
                shapes,
            });
        }
        if let Some(drawn) = &self.drawn {
            painter.extend(drawn.shapes.iter().cloned());
        }
    }
}

/// A side of a board as triangles, so that it is not cut in them again in
/// every frame: there are thousands of shapes.
fn painted(painter: &Painter, board: &Board, side: Side, rect: Rect) -> Vec<Shape> {
    let scale = f64::from(rect.width()) / board.size().0;
    #[allow(
        clippy::cast_possible_truncation,
        reason = "they are points of a window"
    )]
    let at = |(x, y): &(f64, f64)| rect.min + vec2((x * scale) as f32, (y * scale) as f32);
    #[allow(
        clippy::cast_possible_truncation,
        reason = "they are points of a window"
    )]
    let corner = (CORNER * scale) as f32;
    let shade = |[red, green, blue]: [u8; 3]| Color32::from_rgb(red, green, blue);
    let mut shapes = vec![Shape::rect_filled(rect, corner, shade(GREEN))];
    for (color, edge) in board.painted(side) {
        let edge: Vec<Pos2> = edge.iter().map(at).collect();
        shapes.push(Shape::convex_polygon(edge, shade(color), Stroke::NONE));
    }
    let clip = |shape| ClippedShape::new(Rect::EVERYTHING, shape);
    let shapes = shapes.into_iter().map(clip).collect();
    let ctx = painter.ctx();
    let cut = ctx.tessellate(shapes, ctx.pixels_per_point()).into_iter();
    let mesh = |cut: ClippedPrimitive| match cut.primitive {
        Primitive::Mesh(mesh) => Some(Shape::Mesh(Arc::new(mesh))),
        Primitive::Callback(_) | Primitive::Clear(_) => None,
    };
    cut.filter_map(mesh).collect()
}

/// Its sign: a board with two pads and the track between them.
fn sign(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.4, ink);
    let whole = Rect::from_center_size(middle, vec2(15.0, 13.0));
    painter.rect_stroke(whole, 2.5, stroke, StrokeKind::Middle);
    let at = |x: f32, y: f32| middle + vec2(x, y);
    for pad in [at(-4.0, -3.0), at(4.0, 3.0)] {
        painter.circle_stroke(pad, 1.6, stroke);
    }
    let track = [at(-2.4, -3.0), at(0.0, -3.0), at(0.0, 3.0), at(2.4, 3.0)];
    painter.add(Shape::line(track.to_vec(), stroke));
}

/// An arrow down to a line: what is saved.
fn down(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    let at = |x: f32, y: f32| middle + vec2(x, y);
    painter.line_segment([at(0.0, -6.0), at(0.0, 2.5)], stroke);
    let head = [at(-3.5, -1.0), at(0.0, 2.5), at(3.5, -1.0)];
    painter.add(Shape::line(head.to_vec(), stroke));
    painter.line_segment([at(-5.5, 6.0), at(5.5, 6.0)], stroke);
}

/// A number with one decimal, as it is written in the language being spoken.
fn number(of: f64) -> String {
    format!("{of:.1}").replace('.', tr(".", ","))
}

/// How large a board is, and what is soldered on it.
fn about(board: &Board) -> String {
    let (wide, high) = board.size();
    // The pins that go in the Arduino are not a part.
    let parts = board.placed.len().saturating_sub(1);
    let layers = tr("2 layers", "2 camadas");
    let parts = match parts {
        1 => tr("1 part to solder", "1 peça para soldar").to_owned(),
        n => format!("{n} {}", tr("parts to solder", "peças para soldar")),
    };
    format!(
        "{} × {} mm · {layers} · {parts}",
        number(wide),
        number(high)
    )
}

/// What is still open of a board, by the pads of its parts.
fn still_open(board: &Board) -> Vec<String> {
    let pad = tr("pad", "pino");
    let to = tr("to", "a");
    let line = |open: &protobench_pcb::Open| {
        let ((from, one), (other, two)) = (&open.from, &open.to);
        format!("{from} {pad} {one} {to} {other} {pad} {two}")
    };
    let mut lines: Vec<String> = board.open.iter().take(MOST).map(line).collect();
    if let Some(more @ 1..) = board.open.len().checked_sub(MOST) {
        lines.push(format!("{} {more}", tr("and more:", "e mais:")));
    }
    lines
}

impl App {
    /// Shows the board of what is on the bench, and makes it when it is not of
    /// that yet.
    fn open_pcb(&mut self) {
        let project = &self.sim.opened.project;
        let pcb = self.states.get_mut::<Pcb>();
        pcb.open = true;
        if pcb.of.as_ref() != Some(project) {
            *pcb = Pcb {
                open: true,
                of: Some(project.clone()),
                making: Making::new(project).map(Box::new),
                ..Pcb::default()
            };
        }
    }

    /// The sheet, while it is open.
    fn pcb(&mut self, ctx: &Context, glass: Glass) {
        let pcb = self.states.get_mut::<Pcb>();
        if !pcb.open {
            return;
        }
        if pcb.go_on() {
            ctx.request_repaint();
        } else if std::mem::take(&mut pcb.saves) {
            self.save_pcb();
        }
        let whole = ctx.content_rect();
        let is_whole = whole.width() < WHOLE;
        let size = if is_whole {
            whole.size()
        } else {
            let room = whole.size() - vec2(48.0, 48.0);
            vec2(room.x.min(1_040.0), room.y.min(680.0))
        };
        let shown = Modal::new(Id::unique("circuit board"))
            .backdrop_color(Color32::from_black_alpha(130))
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let (sheet, _) = ui.allocate_exact_size(size, Sense::hover());
                glass.sheet(ui, sheet, if is_whole { 0 } else { 20 });
                let inside = sheet.shrink(if is_whole { 16.0 } else { 24.0 });
                ui.scope_builder(UiBuilder::new().max_rect(inside), |ui| {
                    self.pcb_sheet(ui, is_whole)
                })
                .inner
            });
        if shown.inner || shown.should_close() {
            self.states.get_mut::<Pcb>().open = false;
        }
    }

    /// All that is on the sheet. Answers whether it is to be put away.
    fn pcb_sheet(&mut self, ui: &mut Ui, is_small: bool) -> bool {
        /// The buttons, and what is over them.
        const FOOT: f32 = 48.0;
        let t = theme::of(ui);
        ui.spacing_mut().item_spacing.y = 8.0;
        let mut is_done = false;
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            let title = tr("Circuit board", "Placa de circuito");
            ui.label(RichText::new(title).font(theme::bold(18.0)).color(t.ink));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let name = tr("Close the circuit board", "Fechar a placa de circuito");
                is_done = theme::icon_button(ui, icon::CLOSE, name, false).clicked();
            });
        });
        if self.states.get::<Pcb>().board.is_none() {
            self.pcb_waiting(ui, t);
            return is_done;
        }
        let room = ui.available_size() - vec2(0.0, FOOT);
        if is_small {
            ScrollArea::vertical()
                .id_salt("circuit board")
                .max_height(room.y)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let wide = ui.available_width();
                    self.pcb_picture(ui, vec2(wide, wide + 44.0));
                    self.pcb_told(ui, t);
                });
        } else {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                let left = vec2(room.x - TOLD - 24.0, room.y);
                ui.allocate_ui_with_layout(left, Layout::top_down(Align::Min), |ui| {
                    ui.set_min_size(left);
                    self.pcb_picture(ui, left);
                });
                ScrollArea::vertical()
                    .id_salt("circuit board")
                    .max_height(room.y)
                    .auto_shrink([false, false])
                    .show(ui, |ui| ui.vertical(|ui| self.pcb_told(ui, t)));
            });
        }
        self.pcb_foot(ui);
        is_done
    }

    /// While it is being made, and when there is nothing to make it of.
    fn pcb_waiting(&self, ui: &mut Ui, t: Tokens) {
        ui.add_space(ui.available_height() * 0.36);
        ui.vertical_centered(|ui| {
            let Some(making) = &self.states.get::<Pcb>().making else {
                let [english, portuguese] = refusal(&self.sim.opened.project).unwrap_or(EMPTY);
                ui.label(RichText::new(tr(english, portuguese)).color(t.ink_dim));
                return;
            };
            let words = tr(
                "Placing the parts and laying the copper",
                "Posicionando as peças e traçando o cobre",
            );
            ui.label(RichText::new(words).size(14.0).color(t.ink));
            ui.add_space(6.0);
            let bar = ProgressBar::new(making.done()).fill(t.accent);
            ui.add(bar.desired_width(240.0).desired_height(6.0));
        });
    }

    /// The side that is seen, as large as it goes in that room, with what
    /// turns it over on top.
    fn pcb_picture(&mut self, ui: &mut Ui, room: Vec2) {
        const OVER: f32 = 40.0;
        let pcb = self.states.get_mut::<Pcb>();
        let sides = [(false, tr("Front", "Frente")), (true, tr("Back", "Verso"))];
        if let Some(is_back) = theme::segmented(ui, &sides, pcb.is_back) {
            pcb.is_back = is_back;
        }
        let Some((wide, high)) = pcb.board.as_ref().map(|board| board.size()) else {
            return;
        };
        #[allow(clippy::cast_possible_truncation, reason = "it is about one")]
        let tall = (high / wide) as f32;
        let most = vec2(room.x, (room.y - OVER).max(80.0));
        let across = most.x.min(most.y / tall);
        let size = vec2(across, across * tall);
        let (place, response) = ui.allocate_exact_size(vec2(most.x, size.y), Sense::hover());
        let left = pos2(place.center().x - size.x / 2.0, place.top());
        pcb.paint(ui.painter(), Rect::from_min_size(left, size));
        let name = if pcb.is_back {
            tr("The back of the board", "O verso da placa")
        } else {
            tr("The front of the board", "A frente da placa")
        };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, name));
    }

    /// What there is to know of it before it is ordered.
    fn pcb_told(&self, ui: &mut Ui, t: Tokens) {
        let Some(board) = &self.states.get::<Pcb>().board else {
            return;
        };
        let line = |ui: &mut Ui, text: &str, ink: Color32| {
            ui.add(egui::Label::new(RichText::new(text).size(13.0).color(ink)).wrap());
        };
        let (title, ink) = if board.is_done() {
            let done = tr("Every connection is made", "Todas as ligações estão feitas");
            (done.to_owned(), t.ok)
        } else {
            let open = match board.open.len() {
                1 => tr("1 connection is missing", "Falta 1 ligação").to_owned(),
                n => format!(
                    "{} {n} {}",
                    tr("There are", "Faltam"),
                    tr("connections missing", "ligações")
                ),
            };
            (open, t.warn)
        };
        ui.label(RichText::new(title).font(theme::medium(15.0)).color(ink));
        line(ui, &about(board), t.ink_dim);
        if !board.is_done() {
            let why = tr(
                "There was no room for all of the copper, so this board cannot be ordered yet. \
                 What is saved opens in KiCad with the parts in place, to draw what is missing:",
                "Não houve espaço para todo o cobre, então esta placa ainda não pode ser pedida. \
                 O que é salvo abre no KiCad com as peças no lugar, para desenhar o que falta:",
            );
            line(ui, why, t.ink);
            for open in still_open(board) {
                line(ui, &open, t.ink);
            }
        }
        ui.add_space(4.0);
        let stands = tr(
            "It stands on the Arduino Uno as a shield, with the same pins: the program does not \
             change. Every part is soldered by hand.",
            "Ela encaixa em cima do Arduino Uno como um shield, com os mesmos pinos: o programa \
             não muda. Toda peça é soldada à mão.",
        );
        line(ui, stands, t.ink);
        for note in &board.notes {
            let [english, portuguese] = note.words();
            line(ui, tr(english, portuguese), t.ink);
        }
        let hold = tr(
            "Before you order, hold your parts against the picture printed at its real size: \
             modules of the same name may have their pins in another order.",
            "Antes de pedir, compare suas peças com a imagem impressa no tamanho real: módulos \
             do mesmo nome podem ter os pinos em outra ordem.",
        );
        line(ui, hold, t.ink_dim);
    }

    /// What can be done with it.
    fn pcb_foot(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let size = vec2(ui.available_width(), 40.0);
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let Some(board) = &self.states.get::<Pcb>().board else {
                return;
            };
            let (is_done, size) = (board.is_done(), board.size());
            let save = if is_done {
                tr("Save the board", "Salvar a placa")
            } else {
                tr("Save for KiCad", "Salvar para o KiCad")
            };
            if theme::main_button_with(ui, save, down).clicked() {
                self.save_pcb();
            }
            if !is_done {
                return;
            }
            let order = tr("Where to order", "Onde pedir");
            if theme::button_with(ui, order, t.ink, shopping::cart).clicked() {
                ui.ctx().open_url(OpenUrl::new_tab(board_shop(size)));
            }
        });
    }

    /// Saves all there is of the board, in one file.
    fn save_pcb(&mut self) {
        let board = self.states.get::<Pcb>().board.as_ref();
        let Some((name, zip)) = board.and_then(|board| Some((board.folder(), board.zip()?))) else {
            return;
        };
        let folder = self.folder_to_keep_in();
        self.save_file(&name, "zip", &zip, folder.as_deref());
    }
}

#[cfg(test)]
mod tests {
    use crate::palette::tests::finds;

    #[test]
    fn the_board_is_found_by_its_words() {
        finds(&[
            ("placa de circuito", "pcb"),
            ("circuit board", "pcb"),
            ("gerber", "pcb"),
            ("salvar a placa", "save pcb"),
        ]);
    }

    /// As with the stores, what is told here opens a page of ours.
    #[test]
    fn no_address_of_a_factory_is_in_the_window() {
        let own = include_str!("pcb.rs");
        let tools = include_str!("pcb/tools.rs");
        for factory in ["jlcpcb", "pcbway", "pcbmarket"] {
            let address = format!("{factory}.com");
            assert!(
                !own.contains(&address) && !tools.contains(&address),
                "{address}"
            );
        }
    }
}

// A test runner on a pull request may have no GPU, so these wait to be asked
// for, like the others that open a window.
#[cfg(test)]
mod window_tests {
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::{
        app::tests::{picture, window},
        text::{self, Language},
    };

    type Window = Harness<'static, App>;

    fn board_of(harness: &mut Window, example: &str) {
        let example = crate::EXAMPLES.iter().find(|e| e.name[0] == example);
        harness.state_mut().open_example(example.unwrap());
        harness.run_steps(3);
        harness.state_mut().open_pcb();
        for _ in 0..4_000 {
            harness.run_steps(1);
            if harness.state().states.get::<Pcb>().board.is_some() {
                break;
            }
        }
        harness.run_steps(3);
        assert!(harness.state().states.get::<Pcb>().board.is_some());
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_board_is_seen_on_both_sides_in_every_window_and_either_language() {
        let system = text::language();
        for (size, theme, tag) in [
            (vec2(1360.0, 860.0), egui::Theme::Dark, "1360-night"),
            (vec2(1000.0, 700.0), egui::Theme::Light, "1000-day"),
            (vec2(390.0, 760.0), egui::Theme::Dark, "phone-night"),
        ] {
            for language in Language::ALL {
                text::speak(language);
                let tag = format!("{tag}-{}", language.code());
                let mut harness = window(size, theme);
                harness.run_steps(4);
                board_of(&mut harness, "Automatic fan");
                let whole = harness.ctx.content_rect();
                for name in [
                    tr("Save the board", "Salvar a placa"),
                    tr("Where to order", "Onde pedir"),
                    tr("Close the circuit board", "Fechar a placa de circuito"),
                    tr("The front of the board", "A frente da placa"),
                ] {
                    let rect = harness.get_by_label(name).rect();
                    assert!(whole.contains_rect(rect), "{tag}: {name} at {rect:?}");
                }
                // What is told of it is read in lines, inside of the sheet.
                let told = tr("It stands on the Arduino", "Ela encaixa em cima");
                let told = harness.get_by_label_contains(told).rect();
                assert!(told.width() > 200.0, "{tag}: {told:?}");
                assert!(whole.x_range().contains(told.right()), "{tag}: {told:?}");
                picture(&mut harness, &format!("pcb-front-{tag}.png"));
                harness.get_by_label(tr("Back", "Verso")).click();
                harness.run_steps(4);
                harness.get_by_label(tr("The back of the board", "O verso da placa"));
                picture(&mut harness, &format!("pcb-back-{tag}.png"));
                harness
                    .get_by_label(tr("Close the circuit board", "Fechar a placa de circuito"))
                    .click();
                harness.run_steps(4);
                assert!(!harness.state().states.get::<Pcb>().open);
            }
        }
        text::speak(system);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_board_with_something_missing_is_not_for_a_factory() {
        let mut harness = window(vec2(1360.0, 860.0), egui::Theme::Dark);
        harness.run_steps(4);
        board_of(&mut harness, "Blink with a button");
        let pcb = harness.state_mut().states.get_mut::<Pcb>();
        let board = pcb.board.as_mut().unwrap();
        board.tracks.clear();
        board.open = protobench_pcb::open(board);
        pcb.drawn = None;
        harness.run_steps(4);
        assert!(
            harness
                .query_by_label(tr("Where to order", "Onde pedir"))
                .is_none()
        );
        harness.get_by_label(tr("Save for KiCad", "Salvar para o KiCad"));
        picture(&mut harness, "pcb-missing.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn another_circuit_has_another_board() {
        let mut harness = window(vec2(1360.0, 860.0), egui::Theme::Dark);
        harness.run_steps(4);
        let mut parts = Vec::new();
        for example in ["Blink with a button", "Dimmer", "Blink with a button"] {
            board_of(&mut harness, example);
            let pcb = harness.state_mut().states.get_mut::<Pcb>();
            pcb.open = false;
            parts.push(pcb.board.as_ref().unwrap().placed.len());
        }
        assert!(parts[0] == parts[2] && parts[0] != parts[1], "{parts:?}");
    }
}
