//! The circuit as an electrical diagram, beside the bench or, in a narrow
//! window, in its place. It is the same project: what is pointed at or
//! selected in one is marked in the other.

mod kicad;
mod still;

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Key, Layout, Modifiers, Painter, Pos2, Rect, Sense,
    Shape, Stroke, Ui, Vec2, epaint::PathShape, vec2,
};
use protobench_project::{Kind, LedColor, NetKind, Netlist, Project, Terminal, Unit};
use protobench_schematic::{
    self as drawing, Area, Fill, NOTE, Notes, Point, Schematic, Tone, What,
};
use protobench_view::Thing;

use crate::{
    app::{App, Carry, NARROW},
    bars::{Bar, OnBar},
    explain,
    feature::{Action, Feature, Section, Sign, on_desk},
    files,
    guide::{say, words_of},
    notes::margin::margin,
    select::row_name,
    sim::Sim,
    text::{Language, board_name, describe, language, quantity, tr},
    theme::{self, Glass, Tokens, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("schematic")
    .actions(ACTIONS)
    .tools(on_desk!(crate::mcp::schematic::TOOLS))
    .places(&[("schematic", "the schematic")])
    .shows(&[("the schematic", |app| app.states.get::<Diagram>().open)])
    .bar(&[OnBar::new("schematic", Bar::Views, 70).leaves(25)]);

const ACTIONS: &[Action] = &[
    Action::new(
        "schematic",
        Section::Panels,
        ["Schematic", "Esquemático"],
        "diagram circuit symbols electrical drawing esquema diagrama circuito simbolos eletrico \
         desenho",
        Sign::Drawn(ground),
        |app, _| app.toggle_schematic(),
    )
    .key(Modifiers::NONE, Key::S)
    .on(|app| app.states.get::<Diagram>().open)
    .at(120),
    Action::new(
        "measures",
        Section::Panels,
        ["Measure on the schematic", "Medir no esquemático"],
        "volts amperes voltage multimeter numbers tensao multimetro numeros medidas",
        Sign::Drawn(meter),
        |app, _| {
            let shows = app.states.get::<Diagram>().open && app.states.get::<Diagram>().measures;
            app.states.get_mut::<Diagram>().measures = !shows;
            if !app.states.get::<Diagram>().open {
                app.toggle_schematic();
            }
        },
    )
    .on(|app| app.states.get::<Diagram>().open && app.states.get::<Diagram>().measures)
    .at(130),
    Action::new(
        "schematic svg",
        Section::Panels,
        ["Save the schematic as SVG", "Salvar o esquemático como SVG"],
        "export download file vector drawing exportar baixar arquivo vetor desenho",
        Sign::Drawn(tray),
        |app, _| app.save_schematic(Kept::Svg),
    )
    .at(140),
    Action::new(
        "schematic png",
        Section::Panels,
        ["Save the schematic as PNG", "Salvar o esquemático como PNG"],
        "export download file picture image drawing exportar baixar arquivo imagem figura desenho",
        Sign::Drawn(tray),
        |app, _| app.save_schematic(Kept::Png),
    )
    .at(150),
    Action::new(
        "kicad",
        Section::Panels,
        ["Export to KiCad", "Exportar para o KiCad"],
        "pcb board printed circuit gerber save download placa impressa circuito impresso salvar \
         baixar",
        Sign::Drawn(tray),
        |app, _| app.save_for_kicad(),
    )
    .at(160),
];

pub(crate) use still::Kept;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use still::put_in;

/// How large the side of a square of the grid is at most when all of it is
/// shown, in points: a drawing of two parts does not fill the window.
const LARGEST: f32 = 13.0;
/// And at most when a person comes nearer.
const NEAREST: f32 = 48.0;
/// What is left empty around the drawing, in squares of the grid.
const AROUND: f32 = 2.0;
/// How far from a wire a pointer may be to be on it, in points.
const REACH: f32 = 7.0;
/// A current under this lights no LED, in amperes.
const DARK: f64 = 1e-4;

/// What is marked in the drawing and on the bench at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    /// The board.
    Board,
    /// A part, by index.
    Part(usize),
    /// All that is joined into one point, by its index in the netlist.
    Net(usize),
}

/// The drawing in the window.
#[derive(Debug, Default)]
pub(crate) struct Diagram {
    /// Whether it was asked for.
    pub(crate) open: bool,
    /// Whether what is measured shows on it.
    pub(crate) measures: bool,
    /// What the pointer is on.
    over: Option<Mark>,
    /// Where a person moved it to. All of it shows when nobody did.
    moved: Option<Sight>,
    made: Option<Made>,
    /// The folder it is saved in, when it is not where downloads go.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) folder: Option<std::path::PathBuf>,
}

/// The drawing of a project, for as long as it is the same.
#[derive(Debug)]
struct Made {
    project: Project,
    facts: Vec<Fact>,
    language: Language,
    netlist: Netlist,
    drawing: Schematic,
    notes: Notes,
}

impl Made {
    /// All that shows: the drawing, and what is measured when that does too.
    fn area(&self, measures: bool) -> Area {
        let notes = self.notes.nets.iter().chain(&self.notes.parts);
        let notes = notes.map(|(_, area)| *area).filter(|_| measures);
        notes.fold(self.drawing.area, Area::with)
    }
}

/// What of a part changes how it is drawn: what it is called, its value, what
/// it is, and whether each yes or no of it is one, as a switch is closed.
type Fact = (String, String, &'static str, Vec<bool>);

fn facts(project: &Project) -> Vec<Fact> {
    let fact = |part: &protobench_project::Part| {
        let package = part.kind.package();
        let settings = package.settings.iter().zip(part.kind.settings());
        let set = settings.filter(|(range, _)| range.unit == Some(Unit::YesOrNo));
        let set = set.map(|(_, (_, at))| at != 0.0).collect();
        let called = part.called().to_owned();
        (called, value(part.kind), package.id.as_str(), set)
    };
    project.parts.iter().map(fact).collect()
}

/// What a part is or measures, in the language of the window.
fn value(kind: Kind) -> String {
    let package = kind.package();
    let mut choices = package.choices.iter();
    let chosen = choices.find_map(|choice| {
        let is = kind.chosen(&choice.name)?;
        choice.of.iter().find(|one| one.is == is)
    });
    let told = chosen.map(|one| &one.told).or(package.guide.drawn.as_ref());
    told.map_or_else(
        || drawing::value(kind),
        |told| say(words_of(told)).to_owned(),
    )
}

/// Where the drawing is looked at from: what is in the middle, and how many
/// points the side of a square of the grid takes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sight {
    center: Vec2,
    scale: f32,
}

// A drawing is a few hundred squares wide at most.
#[allow(clippy::cast_possible_truncation)]
fn small(value: f64) -> f32 {
    value as f32
}

impl Sight {
    /// From where all of it shows.
    fn whole(area: Area, page: Rect) -> Self {
        let wide = small(area.width()) + 2.0 * AROUND;
        let high = small(area.height()) + 2.0 * AROUND;
        let scale = (page.width() / wide).min(page.height() / high);
        Self {
            center: vec2(
                small(f64::midpoint(area.from.x, area.to.x)),
                small(f64::midpoint(area.from.y, area.to.y)),
            ),
            scale: scale.clamp(0.5, LARGEST),
        }
    }

    /// Where a point of the drawing is on the page.
    fn at(self, page: Rect, point: Point) -> Pos2 {
        let from = vec2(small(point.x), small(point.y)) - self.center;
        page.center() + from * self.scale
    }

    /// What of the drawing is at a place of the page.
    fn under(self, page: Rect, at: Pos2) -> Point {
        let from = (at - page.center()) / self.scale + self.center;
        Point::new(f64::from(from.x), f64::from(from.y))
    }

    /// Moves it along with a hand.
    fn slide(&mut self, by: Vec2) {
        self.center -= by / self.scale;
    }

    /// Comes nearer or goes away, and what is `at` a place stays there.
    fn zoom(&mut self, page: Rect, at: Pos2, by: f32, least: f32) {
        let before = (at - page.center()) / self.scale;
        self.scale = (self.scale * by).clamp(least, NEAREST);
        self.center += before - (at - page.center()) / self.scale;
    }

    /// Keeps some of the drawing in the middle of the page.
    fn stay(&mut self, area: Area) {
        let from = vec2(small(area.from.x), small(area.from.y));
        let to = vec2(small(area.to.x), small(area.to.y));
        self.center = self.center.max(from).min(to);
    }
}

/// The voltage of each net as a meter on it reads it, from ground: the average
/// of the last pictures, told by the parts between it and the supply, or what
/// it is now where no part tells. `None` where nothing holds it.
fn volts(sim: &Sim, netlist: &Netlist) -> Vec<Option<f64>> {
    let parts = &sim.opened.project.parts;
    let instant = |net: &protobench_project::Net| {
        let leg = || {
            let (part, leg) = net.legs.first()?;
            parts.get(*part)?.legs.get(*leg).copied()
        };
        let at = net.pins.first().copied().or_else(leg)?;
        Some(sim.built.bench.voltage(sim.built.net(at)?)?.0)
    };
    let now: Vec<Option<f64>> = netlist.nets().iter().map(instant).collect();
    let is_held =
        |net: &protobench_project::Net| matches!(net.kind, NetKind::Ground | NetKind::Supply);
    let nets = netlist.nets().iter().zip(&now);
    let mut read: Vec<Option<f64>> = nets
        .map(|(net, now)| now.filter(|_| is_held(net)))
        .collect();
    // Each time around at least one more is known, or it is over.
    loop {
        let mut found = false;
        for (n, part) in parts.iter().enumerate() {
            let Some((from, to)) = part.kind.branches().first() else {
                continue;
            };
            let ends = (netlist.of_leg(n, *from), netlist.of_leg(n, *to));
            let (Some(from), Some(to)) = ends else {
                continue;
            };
            let across = sim.voltage(n);
            let (net, volts) = match (read[from], read[to]) {
                (Some(volts), None) => (to, volts - across),
                (None, Some(volts)) => (from, volts + across),
                _ => continue,
            };
            // What floats is not held by the part it hangs from.
            if now[net].is_some() {
                read[net] = Some(volts);
                found = true;
            }
        }
        if !found {
            break;
        }
    }
    read.iter()
        .zip(&now)
        .map(|(read, now)| read.or(*now))
        .collect()
}

/// A voltage in as few letters as there is room for.
fn in_volts(volts: f64) -> String {
    let volts = if volts.abs() < 0.005 { 0.0 } else { volts };
    format!("{volts:.2} V")
}

/// A resistor on its way to ground, around a point.
pub(crate) fn ground(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.4, ink);
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let body = Rect::from_min_max(at(-5.0, -6.5), at(2.5, -2.0));
    painter.rect_stroke(body, 0.5, stroke, egui::StrokeKind::Middle);
    painter.line_segment([at(-8.5, -4.25), at(-5.0, -4.25)], stroke);
    let way = vec![at(2.5, -4.25), at(5.5, -4.25), at(5.5, 2.5)];
    painter.add(Shape::line(way, stroke));
    for (down, half) in [(2.5, 3.5), (4.9, 2.2), (7.3, 0.9)] {
        painter.line_segment([at(5.5 - half, down), at(5.5 + half, down)], stroke);
    }
}

/// The dial of a meter, around a point.
pub(crate) fn meter(painter: &Painter, middle: Pos2, ink: Color32) {
    painter.circle_stroke(middle, 7.5, Stroke::new(1.4, ink));
    let font = theme::bold(9.5);
    painter.text(middle, Align2::CENTER_CENTER, "V", font, ink);
}

/// A sign of more or less.
fn step_button(ui: &mut Ui, name: &str, is_more: bool) -> egui::Response {
    theme::drawn_button(ui, name, false, |painter, middle, ink| {
        let stroke = Stroke::new(1.6, ink);
        painter.line_segment([middle - vec2(5.5, 0.0), middle + vec2(5.5, 0.0)], stroke);
        if is_more {
            painter.line_segment([middle - vec2(0.0, 5.5), middle + vec2(0.0, 5.5)], stroke);
        }
    })
}

/// The four corners of a frame.
fn whole_button(ui: &mut Ui, name: &str) -> egui::Response {
    theme::drawn_button(ui, name, false, |painter, middle, ink| {
        let stroke = Stroke::new(1.5, ink);
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let at = |along: f32, down: f32| middle + vec2(x * along, y * down);
            let corner = vec![at(2.5, 6.5), at(6.5, 6.5), at(6.5, 2.5)];
            painter.add(Shape::line(corner, stroke));
        }
    })
}

/// What is saved, around a point: an arrow into a tray.
pub(crate) fn tray(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    let line = |points: &[(f32, f32)]| {
        let points = points.iter().map(|(x, y)| middle + vec2(*x, *y));
        painter.add(Shape::line(points.collect(), stroke));
    };
    line(&[(0.0, -7.0), (0.0, 2.5)]);
    line(&[(-3.6, -1.0), (0.0, 2.6), (3.6, -1.0)]);
    line(&[(-6.5, 2.5), (-6.5, 6.5), (6.5, 6.5), (6.5, 2.5)]);
}

impl App {
    /// Shows the schematic, or the bench alone again. The files, which stand
    /// in the same place, give it to it.
    pub(crate) fn toggle_schematic(&mut self) {
        self.states.get_mut::<Diagram>().open = !self.states.get::<Diagram>().open;
        self.states.get_mut::<Diagram>().moved = None;
        if self.states.get::<Diagram>().open {
            self.files.open = false;
            if self.whole_rect.width() < NARROW {
                // They would be over it.
                self.listed = false;
            }
        }
        self.see_all();
    }

    /// The files, when they were opened over the schematic, take its place.
    pub(crate) fn one_beside(&mut self) {
        self.states.get_mut::<Diagram>().open &= !self.files.open;
    }

    /// Whether something stands beside the bench: the files or the schematic.
    pub(crate) fn has_beside(&self) -> bool {
        self.files.open || self.states.get::<Diagram>().open
    }

    /// What of a window is left to the bench: all of it, but in a wide one
    /// with something beside.
    pub(crate) fn room_beside(&self, whole: Rect) -> Rect {
        if self.has_beside() {
            files::rest(whole)
        } else {
            whole
        }
    }

    /// Whether the schematic shows. In a narrow window it is where the bench
    /// is, and gives it back while a part is chosen and put down.
    pub(crate) fn has_schematic(&self, narrow: bool) -> bool {
        let in_hand = matches!(
            self.carry,
            Some(Carry::Part { .. } | Carry::Several(_) | Carry::Copies(_))
        );
        let is_building = self.listed || in_hand;
        self.states.get::<Diagram>().open && !self.files.open && !(narrow && is_building)
    }

    /// With no schematic there is nothing on it a pointer is on.
    pub(crate) fn nothing_pointed(&mut self) {
        self.states.get_mut::<Diagram>().over = None;
    }

    /// Marks on the bench what the pointer is on in the schematic.
    pub(crate) fn mark_on_bench(&self, ui: &Ui) {
        let Some(made) = self
            .states
            .get::<Diagram>()
            .made
            .as_ref()
            .filter(|_| self.states.get::<Diagram>().open)
        else {
            return;
        };
        let stroke = Stroke::new(1.6, theme::of(ui).accent);
        match self.states.get::<Diagram>().over {
            Some(Mark::Board) => self.outline(ui, Thing::Board, stroke),
            Some(Mark::Part(part)) => self.outline(ui, Thing::Part(part), stroke),
            Some(Mark::Net(net)) => {
                for (n, wire) in made.project.wires.iter().enumerate() {
                    if made.netlist.of_terminal(wire.from) == Some(net) {
                        self.outline(ui, Thing::Wire(n), stroke);
                    }
                }
                for pin in made
                    .netlist
                    .nets()
                    .get(net)
                    .into_iter()
                    .flat_map(|net| &net.pins)
                {
                    self.outline(ui, Thing::Pin(*pin), stroke);
                }
            }
            None => {}
        }
    }

    /// Draws the project again when it is not the one that was drawn.
    fn draw_schematic(&mut self) {
        let project = &self.sim.opened.project;
        let language = language();
        if let Some(made) = &self.states.get::<Diagram>().made
            && made.project == *project
            && made.language == language
        {
            return;
        }
        let facts = facts(project);
        let netlist = Netlist::of(project, &self.sim.paths);
        if let Some(made) = &mut self.states.get_mut::<Diagram>().made
            && made.facts == facts
            && made.netlist == netlist
            && made.language == language
        {
            // Something moved on the desk, and joins what it joined.
            made.project = project.clone();
            return;
        }
        let drawing = Schematic::new(project, &netlist, &value);
        self.states.get_mut::<Diagram>().made = Some(Made {
            project: project.clone(),
            facts,
            language,
            notes: drawing.notes(),
            netlist,
            drawing,
        });
    }

    /// The panel: a line of buttons, and the page the schematic is on.
    pub(crate) fn schematic(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        ui.set_max_height(size.y);
        glass.panel(ui, 16, 10, |ui| {
            let inside = size - Vec2::splat(20.0);
            ui.set_width(inside.x);
            ui.set_height(inside.y);
            ui.spacing_mut().item_spacing.y = 8.0;
            self.draw_schematic();
            let step = self.schematic_bar(ui, glass);
            let (page, response) =
                ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
            self.schematic_page(ui, page, &response, step);
        });
    }

    /// The buttons over the page. Answers how much nearer one of them asks to
    /// come.
    fn schematic_bar(&mut self, ui: &mut Ui, glass: Glass) -> Option<f32> {
        let t = theme::of(ui);
        let mut step = None;
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let name = tr("Close the schematic", "Fechar o esquemático");
                if theme::icon_button(ui, icon::CLOSE, name, false).clicked() {
                    self.toggle_schematic();
                }
                let open = {
                    let name = tr("Save the schematic", "Salvar o esquemático");
                    theme::drawn_button(ui, name, false, tray)
                };
                egui::Popup::menu(&open)
                    .gap(8.0)
                    .frame(egui::Frame::NONE)
                    .show(|ui| glass.panel(ui, 14, 8, |ui| self.schematic_files(ui)));
                let name = tr("Show the whole schematic", "Mostrar o esquemático inteiro");
                if whole_button(ui, name).clicked() {
                    self.states.get_mut::<Diagram>().moved = None;
                }
                let name = tr("Come nearer to the schematic", "Aproximar o esquemático");
                if step_button(ui, name, true).clicked() {
                    step = Some(1.3);
                }
                let name = tr("Go away from the schematic", "Afastar o esquemático");
                if step_button(ui, name, false).clicked() {
                    step = Some(1.0 / 1.3);
                }
                theme::divider(ui);
                let name = tr("Voltages and currents", "Tensões e correntes");
                if theme::drawn_button(ui, name, self.states.get::<Diagram>().measures, meter)
                    .clicked()
                {
                    self.states.get_mut::<Diagram>().measures =
                        !self.states.get::<Diagram>().measures;
                }
                // The title has what the buttons leave, and on the smallest
                // phones that is too little: the drawing says what it is.
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(6.0);
                    let title = tr("Schematic", "Esquemático").to_owned();
                    let title = ui.painter().layout_no_wrap(title, theme::bold(14.0), t.ink);
                    if title.size().x <= ui.available_width() {
                        ui.label(title);
                    }
                });
            });
        });
        step
    }

    /// The page: moved, pointed at and clicked, and then drawn.
    fn schematic_page(
        &mut self,
        ui: &mut Ui,
        page: Rect,
        response: &egui::Response,
        step: Option<f32>,
    ) {
        let measures = self.states.get::<Diagram>().measures;
        let made = self.states.get::<Diagram>().made.as_ref();
        let Some(area) = made.map(|made| made.area(measures)) else {
            return;
        };
        // The notes have the margin, when there are any.
        let has_notes = self.sim.opened.project.all_notes().next().is_some();
        let margin = margin(has_notes, page);
        let mut whole = Sight::whole(area, page.with_max_x(page.right() - margin));
        whole.center.x += margin / 2.0 / whole.scale;
        let mut sight = self.states.get::<Diagram>().moved.unwrap_or(whole);
        let before = sight;
        let least = whole.scale * 0.6;
        if let Some(by) = step {
            sight.zoom(page, page.center(), by, least);
        }
        let fingers = ui.input(egui::InputState::multi_touch);
        if response.dragged() || response.hovered() {
            let slide = fingers.map(|fingers| fingers.translation_delta);
            sight.slide(slide.unwrap_or_else(|| response.drag_delta()));
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let by = (scroll * 0.0025).exp() * pinch;
            let at = fingers.map(|fingers| fingers.center_pos);
            let at = at.or_else(|| response.hover_pos());
            if (by - 1.0).abs() > 1e-4 {
                sight.zoom(page, at.unwrap_or(page.center()), by, least);
            }
        }
        if sight != before {
            sight.stay(area);
            self.states.get_mut::<Diagram>().moved = Some(sight);
        }

        // A finger that lifts is nowhere any more, and what it tapped still
        // has a place.
        let tapped = response.interact_pointer_pos();
        let tapped = tapped.filter(|_| response.clicked() || response.double_clicked());
        let at = response.hover_pos().or(tapped);
        let over = at.and_then(|at| self.mark_at(sight.under(page, at), sight.scale));
        if over != self.states.get::<Diagram>().over {
            // The bench, which is drawn before, marks it in the next picture.
            self.states.get_mut::<Diagram>().over = over;
            ui.ctx().request_repaint();
        }
        if response.dragged() {
            ui.set_cursor_icon(CursorIcon::Grabbing);
        } else if over.is_some() {
            ui.set_cursor_icon(CursorIcon::PointingHand);
        }
        if response.double_clicked() && over.is_none() {
            self.states.get_mut::<Diagram>().moved = None;
        }
        if response.clicked() {
            let adds = ui.input(|i| i.modifiers.shift || i.modifiers.command);
            self.click_schematic(over, adds);
        }

        self.paint_schematic(ui, page, sight);
        if let Some(mark) = over.filter(|_| !response.dragged()) {
            let words = self.told_of(mark);
            response.clone().on_hover_text_at_pointer(words);
        }
    }

    /// What is under a point of the drawing.
    fn mark_at(&self, point: Point, scale: f32) -> Option<Mark> {
        let drawing = &self.states.get::<Diagram>().made.as_ref()?.drawing;
        if let Some(symbol) = drawing.symbol_at(point) {
            return Some(match symbol.what {
                What::Board => Mark::Board,
                What::Part(part) => Mark::Part(part),
            });
        }
        let reach = f64::from(REACH / scale).clamp(0.3, 1.2);
        drawing.net_at(point, reach).map(Mark::Net)
    }

    /// Selects what was clicked, as a click on the bench does.
    fn click_schematic(&mut self, mark: Option<Mark>, adds: bool) {
        let thing = mark.and_then(|mark| self.thing_of(mark));
        if self.picked(thing, None) {
            // It was for the scope.
        } else if adds {
            if let Some(Mark::Part(part)) = mark {
                self.toggle_selected(part);
            }
        } else {
            self.fresh = false;
            self.group.parts.clear();
            self.asked = thing;
            if let Some(Thing::Part(part)) = thing {
                self.chosen = part;
            }
        }
    }

    /// What on the bench is what is marked. Of a net it is the pin of the
    /// board, or a wire, or the hole a leg is in.
    fn thing_of(&self, mark: Mark) -> Option<Thing> {
        let net = match mark {
            Mark::Board => return Some(Thing::Board),
            Mark::Part(part) => return Some(Thing::Part(part)),
            Mark::Net(net) => net,
        };
        let made = self.states.get::<Diagram>().made.as_ref()?;
        let on = made.netlist.nets().get(net)?;
        if let Some(pin) = on.pins.first() {
            return Some(Thing::Pin(*pin));
        }
        let is_on = |at: Terminal| made.netlist.of_terminal(at) == Some(net);
        let wire = made.project.wires.iter().position(|wire| is_on(wire.from));
        if let Some(wire) = wire {
            return Some(Thing::Wire(wire));
        }
        let (part, leg) = *on.legs.first()?;
        let end = *made.project.parts.get(part)?.legs.get(leg)?;
        Some(match end {
            Terminal::Loose(_) => Thing::Leg { part, leg },
            end => Thing::Hole(end),
        })
    }

    /// What in the drawing is something of the bench.
    fn mark_of(&self, thing: Thing) -> Option<Mark> {
        let made = self.states.get::<Diagram>().made.as_ref()?;
        let net = match thing {
            Thing::Part(part) => return Some(Mark::Part(part)),
            Thing::Board | Thing::Chip => return Some(Mark::Board),
            Thing::Wire(n) => made.netlist.of_terminal(made.project.wires.get(n)?.from),
            Thing::Pin(at) | Thing::Hole(at) => made.netlist.of_terminal(at),
            Thing::Leg { part, leg } => made.netlist.of_leg(part, leg),
            _ => None,
        };
        net.map(Mark::Net)
    }

    /// What something in the drawing is called, and what a meter reads there.
    fn told_of(&self, mark: Mark) -> String {
        let made = self.states.get::<Diagram>().made.as_ref();
        match mark {
            Mark::Board => board_name(self.sim.opened.project.board).to_owned(),
            Mark::Part(part) => {
                let name = explain::name(Thing::Part(part), &self.sim);
                format!("{name} · {}", self.amperes(part))
            }
            Mark::Net(net) => made.map_or_else(String::new, |made| {
                let name = made.netlist.nets().get(net).map_or("", |net| &net.name);
                let volts = volts(&self.sim, &made.netlist);
                let volts = volts.get(net).copied().flatten();
                let volts = volts.map_or_else(|| tr("floating", "solto").to_owned(), in_volts);
                format!("{name} · {volts}")
            }),
        }
    }

    /// The current of a part, as its inspector tells it.
    fn amperes(&self, part: usize) -> String {
        let kind = self.sim.opened.project.parts.get(part).map(|p| p.kind);
        let current = self.sim.current(part);
        let current = kind.map_or(current, |kind| explain::metered(kind, current, 0.0).0);
        quantity(current, "A")
    }

    /// Draws the page and all that is on it.
    fn paint_schematic(&self, ui: &Ui, page: Rect, sight: Sight) {
        let Some(made) = &self.states.get::<Diagram>().made else {
            return;
        };
        let t = theme::of(ui);
        let painter = ui.painter().with_clip_rect(page.intersect(ui.clip_rect()));
        painter.rect_filled(page, 10.0, t.surface);
        let easel = Easel {
            painter: &painter,
            page,
            sight,
            t,
        };
        easel.squares();

        let mut chosen: Vec<Mark> = self.several().iter().copied().map(Mark::Part).collect();
        chosen.extend(self.asked.and_then(|thing| self.mark_of(thing)));
        // What the pointer is on, here or on the bench.
        let near = self.pointed.and_then(|thing| self.mark_of(thing));
        let over = self.states.get::<Diagram>().over.or(near);
        let is_marked = |mark: Mark| over == Some(mark) || chosen.contains(&mark);

        for symbol in &made.drawing.symbols {
            let mark = match symbol.what {
                What::Board => Mark::Board,
                What::Part(part) => Mark::Part(part),
            };
            let place = easel.area(symbol.area);
            let name = match symbol.what {
                What::Board => board_name(made.project.board).to_owned(),
                What::Part(part) => self.symbol_name(part),
            };
            // For whoever cannot see it, and only while it is on the page.
            let seen = place.intersect(page);
            if seen.is_positive() {
                let id = ui.scope_id().with(("symbol", &name));
                let response = ui.interact(seen, id, Sense::hover());
                let info = || egui::WidgetInfo::labeled(egui::Role::Label, true, &name);
                response.widget_info(info);
            }
            if chosen.contains(&mark) {
                painter.rect_filled(place.expand(5.0), 8.0, t.accent_soft);
            }
        }
        easel.draw(&made.drawing, &is_marked, &|part| self.shine(part));
        self.notes_in_margin(ui, &painter, page, &|part| {
            let what = part.map_or(What::Board, What::Part);
            let mut symbols = made.drawing.symbols.iter();
            let symbol = symbols.find(|symbol| symbol.what == what)?;
            Some(easel.area(symbol.area))
        });
        if self.states.get::<Diagram>().measures {
            let read = volts(&self.sim, &made.netlist);
            for (net, area) in &made.notes.nets {
                if let Some(volts) = read.get(*net).copied().flatten() {
                    easel.note(*area, &in_volts(volts), t.accent);
                }
            }
            for (part, area) in &made.notes.parts {
                easel.note(*area, &self.amperes(*part), t.warn);
            }
        }
    }

    /// What a symbol is called for whoever cannot see it.
    fn symbol_name(&self, part: usize) -> String {
        let part = self.sim.opened.project.parts.get(part);
        part.map_or_else(String::new, |part| {
            let symbol = tr("Symbol of", "Símbolo de");
            format!("{symbol} {}: {}", row_name(part), describe(part.kind))
        })
    }

    /// How much an LED shines, from 0 to 1.
    fn shine(&self, part: usize) -> f32 {
        let current = self.sim.current(part);
        if current < DARK {
            return 0.0;
        }
        small((current / 0.01).sqrt().clamp(0.35, 1.0))
    }
}

/// What the drawing is painted with.
struct Easel<'a> {
    painter: &'a Painter,
    page: Rect,
    sight: Sight,
    t: Tokens,
}

/// Lays a line that only goes across and down on whole pixels, and takes its
/// ends half its width further: where two of them meet there is no mark, and
/// a corner is whole. Any other line stays as it is.
fn sharp(mut points: Vec<Pos2>, wide: f32, closed: bool, pixels: f32) -> Vec<Pos2> {
    let is_straight = |ends: &[Pos2; 2]| {
        let way = ends[1] - ends[0];
        way.x.abs().min(way.y.abs()) < 1e-3
    };
    if points.len() < 2 || !points.array_windows().all(is_straight) {
        return points;
    }
    // One of an odd number of pixels has its middle in the middle of one.
    let is_odd = (wide * pixels).round() % 2.0 > 0.5;
    let shift = if is_odd { 0.5 } else { 0.0 };
    let snap = |at: f32| ((at * pixels - shift).round() + shift) / pixels;
    for point in &mut points {
        *point = Pos2::new(snap(point.x), snap(point.y));
    }
    if !closed && let [first, second, ..] = points[..] {
        let further = |end: Pos2, from: Pos2| end + (end - from).normalized() * (wide / 2.0);
        points[0] = further(first, second);
        if let [.., before, last] = &mut points[..] {
            // Of a line of two points the first has moved, and not its way.
            *last = further(*last, *before);
        }
    }
    points
}

impl Easel<'_> {
    fn at(&self, point: Point) -> Pos2 {
        self.sight.at(self.page, point)
    }

    fn long(&self, size: f64) -> f32 {
        small(size) * self.sight.scale
    }

    fn area(&self, area: Area) -> Rect {
        Rect::from_min_max(self.at(area.from), self.at(area.to))
    }

    /// All of a drawing, with what is marked in another color and the lamps
    /// as they shine.
    fn draw(
        &self,
        drawing: &Schematic,
        is_marked: &dyn Fn(Mark) -> bool,
        shine: &dyn Fn(usize) -> f32,
    ) {
        let is_net = |net: Option<usize>| net.is_some_and(|net| is_marked(Mark::Net(net)));
        let ink = |is_on: bool| if is_on { self.t.accent } else { self.t.ink };
        for wire in &drawing.wires {
            let is_on = is_net(Some(wire.net));
            self.wire(&wire.points, ink(is_on), is_on);
        }
        for symbol in &drawing.symbols {
            let (is_on, light) = match symbol.what {
                What::Board => (is_marked(Mark::Board), 0.0),
                What::Part(part) => (is_marked(Mark::Part(part)), shine(part)),
            };
            for stroke in &symbol.strokes {
                let wide = is_net(stroke.net);
                self.stroke(stroke, ink(is_on || wide), wide, light);
            }
            for text in &symbol.texts {
                self.text(text, is_on);
            }
        }
        for flag in &drawing.flags {
            let is_on = is_net(Some(flag.net));
            for stroke in &flag.strokes {
                self.stroke(stroke, ink(is_on), is_on, 0.0);
            }
            for text in &flag.texts {
                self.text(text, is_on);
            }
        }
        for dot in &drawing.dots {
            let radius = self.long(drawing::DOT).max(1.6);
            let ink = ink(is_net(Some(dot.net)));
            self.painter.circle_filled(self.at(dot.at), radius, ink);
        }
    }

    /// The faint points of squared paper.
    fn squares(&self) {
        let mut step = 2.0 * self.sight.scale;
        while step < 18.0 {
            step *= 2.0;
        }
        let from = self.at(Point::new(0.0, 0.0)) - self.page.min;
        let first = |from: f32| from.rem_euclid(step);
        let color = self.t.rule;
        let mut y = first(from.y);
        while y < self.page.height() {
            let mut x = first(from.x);
            while x < self.page.width() {
                let at = self.page.min + vec2(x, y);
                let point = Rect::from_center_size(at, Vec2::splat(1.4));
                self.painter.rect_filled(point, 0.0, color);
                x += step;
            }
            y += step;
        }
    }

    /// How wide a line is drawn: a whole number of the pixels of the screen,
    /// and wider when it is marked.
    fn breadth(&self, size: f64, is_on: bool) -> f32 {
        let wide = self.long(size);
        let wide = if is_on { (wide * 1.7).max(2.2) } else { wide };
        let pixels = self.painter.pixels_per_point();
        (wide * pixels).round().max(1.0) / pixels
    }

    fn wire(&self, points: &[Point], ink: Color32, is_on: bool) {
        let pen = Stroke::new(self.breadth(drawing::PEN, is_on), ink);
        let points = points.iter().map(|point| self.at(*point)).collect();
        let points = sharp(points, pen.width, false, self.painter.pixels_per_point());
        self.painter.add(Shape::line(points, pen));
    }

    fn stroke(&self, stroke: &drawing::Stroke, ink: Color32, is_on: bool, light: f32) {
        let pen = Stroke::new(self.breadth(stroke.width, is_on), ink);
        let fill = self.fill(stroke.fill, ink, light);
        match &stroke.shape {
            drawing::Shape::Line { points, closed } => {
                let points: Vec<Pos2> = points.iter().map(|point| self.at(*point)).collect();
                if let (Fill::Light(_), true) = (stroke.fill, light > 0.0) {
                    let sum = |sum: Vec2, at: &Pos2| sum + at.to_vec2();
                    let middle = points.iter().fold(Vec2::ZERO, sum);
                    let middle = (middle / 3.0).to_pos2();
                    let glow = fill.gamma_multiply(0.22 * light);
                    self.painter.circle_filled(middle, self.long(2.0), glow);
                }
                let points = sharp(points, pen.width, *closed, self.painter.pixels_per_point());
                let shape = match (*closed, stroke.fill) {
                    (false, _) => PathShape::line(points, pen),
                    (true, Fill::Empty) => PathShape::closed_line(points, pen),
                    (true, _) => PathShape::convex_polygon(points, fill, pen),
                };
                self.painter.add(shape);
            }
            drawing::Shape::Circle { center, radius } => {
                let (center, radius) = (self.at(*center), self.long(*radius));
                self.painter.circle(center, radius, fill, pen);
            }
        }
    }

    fn fill(&self, fill: Fill, ink: Color32, light: f32) -> Color32 {
        let rgb = Color32::from_rgb;
        let dark = self.t.dark;
        match fill {
            Fill::Empty => Color32::TRANSPARENT,
            Fill::Page => self.t.surface,
            Fill::Body if dark => rgb(54, 54, 59),
            Fill::Body => rgb(243, 241, 235),
            Fill::Board if dark => rgb(32, 58, 68),
            Fill::Board => rgb(222, 237, 242),
            Fill::Name if dark => rgb(74, 62, 30),
            Fill::Name => rgb(255, 244, 212),
            Fill::Ink => ink,
            Fill::Light(color) => {
                let lit = match color {
                    LedColor::Red => rgb(240, 72, 72),
                    LedColor::Yellow => rgb(247, 190, 44),
                    LedColor::Green => rgb(52, 190, 96),
                    LedColor::Blue => rgb(66, 134, 245),
                    LedColor::White if dark => rgb(250, 250, 240),
                    LedColor::White => rgb(255, 246, 200),
                };
                self.t.surface.lerp_to_gamma(lit, 0.25 + 0.75 * light)
            }
        }
    }

    fn write(&self, at: Pos2, side: Align2, text: &str, font: egui::FontId, ink: Color32) {
        // Too small to be read, it is only dirt.
        if font.size >= 3.0 {
            self.painter.text(at, side, text, font, ink);
        }
    }

    /// The size of letters: not one more for each hair a hand moves.
    fn letters(&self, size: f64) -> f32 {
        (self.long(size) * 4.0).round() / 4.0
    }

    fn text(&self, text: &drawing::Text, is_on: bool) {
        let side = match text.anchor {
            drawing::Anchor::Start => Align2::LEFT_CENTER,
            drawing::Anchor::Middle => Align2::CENTER_CENTER,
            drawing::Anchor::End => Align2::RIGHT_CENTER,
        };
        let size = self.letters(text.size);
        let (font, ink) = match text.tone {
            Tone::Strong if is_on => (theme::bold(size), self.t.accent),
            Tone::Strong => (theme::bold(size), self.t.ink),
            Tone::Plain => (theme::regular(size), self.t.ink),
            Tone::Faint => (theme::regular(size), self.t.ink_dim),
        };
        self.write(self.at(text.at), side, &text.text, font, ink);
    }

    /// What a meter reads, in the room there is for it.
    fn note(&self, area: Area, text: &str, ink: Color32) {
        let middle = self.area(area).center();
        let font = theme::medium(self.letters(NOTE));
        self.write(middle, Align2::CENTER_CENTER, text, font, ink);
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, PointerButton, Theme};
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_project::LedColor;

    use super::*;
    use crate::{
        Opened,
        app::{
            BAR, EDGE,
            tests::{picture, place, window},
        },
    };

    const PAGE: Rect = Rect {
        min: Pos2::new(20.0, 100.0),
        max: Pos2::new(620.0, 700.0),
    };
    const DRAWING: Area = Area {
        from: Point { x: -10.0, y: -5.0 },
        to: Point { x: 90.0, y: 35.0 },
    };

    #[test]
    fn the_schematic_is_found_by_its_words() {
        use crate::palette::tests::finds;
        finds(&[
            ("schematic", "schematic"),
            ("esquematico", "schematic"),
            ("diagrama", "schematic"),
            ("multimetro", "measures"),
            ("esquematico svg", "schematic svg"),
            ("save as png", "schematic png"),
            ("kicad", "kicad"),
            ("placa impressa", "kicad"),
        ]);
    }

    #[test]
    fn all_of_a_drawing_shows_and_what_is_nearer_stays_under_the_hand() {
        let mut sight = Sight::whole(DRAWING, PAGE);
        for corner in [DRAWING.from, DRAWING.to] {
            assert!(PAGE.shrink(5.0).contains(sight.at(PAGE, corner)));
        }
        let hand = Pos2::new(130.0, 380.0);
        let under = sight.under(PAGE, hand);
        assert!(sight.at(PAGE, under).distance(hand) < 1e-2);
        let before = sight.scale;
        sight.zoom(PAGE, hand, 2.0, 1.0);
        assert!((sight.scale - before * 2.0).abs() < 1e-3);
        assert!(sight.at(PAGE, under).distance(hand) < 1e-2);
        // It is not lost by going too near, too far or out of the page.
        sight.zoom(PAGE, hand, 1e6, 1.0);
        assert!((sight.scale - NEAREST).abs() < 1e-3);
        sight.zoom(PAGE, hand, 1e-6, 1.0);
        assert!((sight.scale - 1.0).abs() < 1e-3);
        sight.slide(vec2(9_000.0, 0.0));
        sight.stay(DRAWING);
        assert!((sight.center.x + 10.0).abs() < 1e-3);
        // Two parts do not fill a window.
        let few = Area {
            from: Point::new(0.0, 0.0),
            to: Point::new(9.0, 6.0),
        };
        assert!((Sight::whole(few, PAGE).scale - LARGEST).abs() < 1e-3);
    }

    #[test]
    fn a_straight_line_is_whole_pixels_and_another_is_left_as_it_is() {
        let line = |points: &[(f32, f32)]| -> Vec<Pos2> {
            points.iter().map(|(x, y)| Pos2::new(*x, *y)).collect()
        };
        // Two pixels wide, its middle is between two of them.
        let across = sharp(line(&[(3.3, 7.4), (9.2, 7.4)]), 2.0, false, 1.0);
        assert_eq!(across, line(&[(2.0, 7.0), (10.0, 7.0)]));
        // And of one, in the middle of one.
        let corner = line(&[(3.3, 7.4), (9.2, 7.4), (9.2, 11.9)]);
        let corner = sharp(corner, 1.0, false, 1.0);
        assert_eq!(corner, line(&[(3.0, 7.5), (9.5, 7.5), (9.5, 12.0)]));
        // A box keeps its corners, and a slanted line its places.
        let around = [(1.2, 1.2), (5.2, 1.2), (5.2, 4.2), (1.2, 4.2)];
        let whole = [(1.0, 1.0), (5.0, 1.0), (5.0, 4.0), (1.0, 4.0)];
        assert_eq!(sharp(line(&around), 2.0, true, 1.0), line(&whole));
        let slanted = line(&[(1.2, 1.2), (5.2, 4.1)]);
        assert_eq!(sharp(slanted.clone(), 2.0, false, 1.0), slanted);
        assert_eq!(sharp(Vec::new(), 2.0, false, 1.0), Vec::new());
    }

    #[test]
    fn a_net_is_read_as_a_meter_reads_it_and_not_by_the_instant() {
        let mut sim = Sim::new(Opened::from_example("dimmer").unwrap()).unwrap();
        sim.budget = 60.0;
        for _ in 0..90 {
            sim.frame(1.0 / 60.0);
        }
        let netlist = Netlist::new(&sim.opened.project);
        let read = volts(&sim, &netlist);
        let of = |name: &str| {
            let net = netlist.nets().iter().position(|net| net.name == name);
            read[net.unwrap()].unwrap()
        };
        assert!(of("GND").abs() < 1e-3 && (of("5V") - 5.0).abs() < 0.1);
        // The knob is at three tenths of its way, from one end or the other.
        let knob = of("A0");
        assert!(
            (knob - 1.5).abs() < 0.1 || (knob - 3.5).abs() < 0.1,
            "{knob}"
        );
        // A pin that goes from 0 to 5 V and back shows its average, and the
        // light after the resistor has less.
        let (pin, light) = (of("D9"), of("N1"));
        assert!(pin > 0.3 && pin < 4.7, "{pin}");
        assert!(light > 0.1 && light < pin, "{light} of {pin}");
        assert_eq!(in_volts(-0.001), "0.00 V");
        assert_eq!(in_volts(4.987), "4.99 V");
    }

    #[test]
    fn a_net_nothing_holds_has_no_voltage() {
        let mut opened = Opened::blink().unwrap();
        let legs = opened.project.loose(2);
        let color = LedColor::Red;
        opened
            .project
            .add_part(Kind::ours("led").with_chosen("color", color.word()), legs);
        let sim = Sim::new(opened).unwrap();
        let netlist = Netlist::new(&sim.opened.project);
        let part = sim.opened.project.parts.len() - 1;
        let read = volts(&sim, &netlist);
        let net = netlist.of_leg(part, 0).unwrap();
        assert_eq!(read[net], None);
    }

    type Window = Harness<'static, App>;

    const WIDE: Vec2 = Vec2::new(1360.0, 860.0);
    const PHONE: Vec2 = Vec2::new(390.0, 760.0);

    /// A window with an example on the bench and its schematic beside it.
    fn shown(example: &str, size: Vec2, theme: Theme) -> Window {
        let mut harness = window(size, theme);
        harness.run_steps(4);
        let mut all = crate::EXAMPLES.iter().rev();
        let example = all.find(|e| e.firmware == format!("{example}.hex"));
        harness.state_mut().open_example(example.unwrap());
        harness.state_mut().sim.budget = 60.0;
        harness.run_steps(4);
        assert!(!harness.state().states.get::<Diagram>().open);
        let name = tr("Schematic (S)", "Esquemático (S)");
        if size.x >= NARROW && harness.query_by_label(name).is_none() {
            harness.key_press(Key::S);
        } else {
            crate::bars::tests::press(&mut harness, name);
        }
        harness.run_steps(40);
        assert!(harness.state().states.get::<Diagram>().open);
        harness
    }

    /// Where the page is with nothing from below.
    fn page(size: Vec2) -> Rect {
        let whole = Rect::from_min_size(Pos2::ZERO, size);
        let (_, offset, size) = files::place(whole, false);
        let left = if whole.width() < NARROW {
            EDGE
        } else {
            offset.x
        };
        let panel = Rect::from_min_size(Pos2::new(left, offset.y), size).shrink(10.0);
        panel.with_min_y(panel.top() + 38.0)
    }

    /// Where a point of the drawing is in the window.
    fn on_page(harness: &Window, size: Vec2, point: Point) -> Pos2 {
        let diagram = &harness.state().states.get::<Diagram>();
        let area = diagram.made.as_ref().unwrap().drawing.area;
        let sight = diagram.moved.unwrap_or(Sight::whole(area, page(size)));
        sight.at(page(size), point)
    }

    fn click(harness: &mut Window, at: Pos2) {
        harness.hover_at(at);
        harness.run_steps(2);
        for pressed in [true, false] {
            harness.event(Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            harness.run_steps(1);
        }
        // Longer than a second click of the same hand would take.
        harness.run_steps(24);
    }

    /// The index of a part by what it is known by.
    fn part(harness: &Window, id: &str) -> usize {
        let parts = &harness.state().sim.opened.project.parts;
        parts.iter().position(|part| part.id == id).unwrap()
    }

    fn symbol(harness: &Window, id: &str) -> Rect {
        let name = harness.state().symbol_name(part(harness, id));
        harness.get_by_label(&name).rect()
    }

    /// Every panel is in the window, and none is over another.
    fn is_tidy(harness: &Window, size: Vec2) {
        let panels = &harness.state().panels;
        let whole = Rect::from_min_size(Pos2::ZERO, size).expand(0.5);
        for (n, one) in panels.iter().enumerate() {
            assert!(whole.contains_rect(*one), "{one:?} in {size:?}");
            for other in &panels[..n] {
                let over = one.shrink(0.5).intersect(other.shrink(0.5));
                assert!(!over.is_positive(), "{one:?} over {other:?} in {size:?}");
            }
        }
    }

    // A test runner on a pull request may have no GPU, so these wait to be
    // asked for, like the others that open a window.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_schematic_shows_beside_the_bench_and_what_is_in_one_is_marked_in_the_other() {
        let mut harness = shown("blink", WIDE, Theme::Light);
        is_tidy(&harness, WIDE);
        picture(&mut harness, "schematic-blink-day.png");

        // A symbol opens the inspector of its part, and lights up.
        let light = part(&harness, "D1");
        let at = symbol(&harness, "D1").center();
        harness.hover_at(at);
        harness.run_steps(3);
        assert_eq!(
            harness.state().states.get::<Diagram>().over,
            Some(Mark::Part(light))
        );
        click(&mut harness, at);
        assert_eq!(harness.state().asked, Some(Thing::Part(light)));
        is_tidy(&harness, WIDE);
        picture(&mut harness, "schematic-selected-day.png");

        // A wire is the pin of the board it goes to.
        let made = harness
            .state()
            .states
            .get::<Diagram>()
            .made
            .as_ref()
            .unwrap();
        let wire = made
            .drawing
            .wires
            .iter()
            .find(|wire| made.netlist.nets()[wire.net].name == "D8");
        let ends = &wire.unwrap().points;
        let middle = Point::new(f64::midpoint(ends[0].x, ends[1].x), ends[0].y);
        let at = on_page(&harness, WIDE, middle);
        click(&mut harness, at);
        let pin = Terminal::Digital(8);
        assert_eq!(harness.state().asked, Some(Thing::Pin(pin)));
        let over = harness.state().states.get::<Diagram>().over;
        assert!(matches!(over, Some(Mark::Net(_))));
        picture(&mut harness, "schematic-wire-day.png");
        // Nothing is asked about the empty page.
        let corner = page(WIDE).left_bottom() + vec2(12.0, -12.0);
        click(&mut harness, corner);
        assert_eq!(harness.state().asked, None);

        // And from the bench: what the pointer is on is found in the drawing.
        for thing in [Thing::Part(light), Thing::Wire(0)] {
            let at = place(&harness, thing, WIDE);
            assert!(!harness.state().is_covered(at));
            harness.hover_at(at);
            harness.run_steps(2);
            let app = harness.state();
            assert_eq!(app.pointed, Some(thing));
            let mark = app.pointed.and_then(|thing| app.mark_of(thing));
            let back = mark.and_then(|mark| app.thing_of(mark));
            assert!(mark.is_some() && back.is_some(), "{thing:?}");
        }
        picture(&mut harness, "schematic-from-bench-day.png");

        // The same key puts it away.
        harness.key_press(Key::S);
        harness.run_steps(3);
        assert!(!harness.state().states.get::<Diagram>().open);
        assert!(!harness.state().has_schematic(false));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_schematics_of_the_examples_fit_every_window() {
        for (example, size, theme) in [
            ("crossing", WIDE, Theme::Dark),
            ("nightlight", WIDE, Theme::Light),
            ("safe", WIDE, Theme::Light),
            ("weather", WIDE, Theme::Dark),
            ("fan", vec2(1000.0, 760.0), Theme::Light),
            ("thermometer", vec2(1000.0, 760.0), Theme::Dark),
            ("blink", PHONE, Theme::Light),
            ("crossing", PHONE, Theme::Dark),
            ("parking", vec2(820.0, 1100.0), Theme::Light),
        ] {
            let mut harness = shown(example, size, theme);
            is_tidy(&harness, size);
            let ids: Vec<String> = {
                let parts = harness.state().sim.opened.project.parts.iter();
                parts.map(|part| part.id.clone()).collect()
            };
            for id in ids {
                let symbol = symbol(&harness, &id);
                assert!(
                    page(size).contains_rect(symbol),
                    "{example} {id}: {symbol:?}"
                );
            }
            let theme = if theme == Theme::Dark { "night" } else { "day" };
            let name = format!("schematic-{example}-{}-{theme}.png", size.x);
            picture(&mut harness, &name);
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_is_measured_shows_on_the_schematic_when_asked() {
        for (example, theme) in [("dimmer", Theme::Dark), ("crossing", Theme::Light)] {
            let mut harness = shown(example, WIDE, theme);
            let name = tr("Voltages and currents", "Tensões e correntes");
            assert!(!harness.state().states.get::<Diagram>().measures);
            harness.get_by_label(name).click();
            harness.run_steps(30);
            assert!(harness.state().states.get::<Diagram>().measures);
            // None of it is cut by the edge of the page.
            let made = harness
                .state()
                .states
                .get::<Diagram>()
                .made
                .as_ref()
                .unwrap();
            let sight = Sight::whole(made.area(true), page(WIDE));
            let notes = made.notes.nets.iter().chain(&made.notes.parts);
            for (_, area) in notes {
                for corner in [area.from, area.to] {
                    assert!(page(WIDE).contains(sight.at(page(WIDE), corner)));
                }
            }
            assert_eq!(harness.state().states.get::<Diagram>().moved, None);
            let theme = if theme == Theme::Dark { "night" } else { "day" };
            picture(
                &mut harness,
                &format!("schematic-measures-{example}-{theme}.png"),
            );
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_schematic_is_saved_as_a_file_and_the_window_says_where() {
        let folder = std::env::temp_dir().join(format!("protobench-saved-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for (size, theme) in [(WIDE, Theme::Light), (PHONE, Theme::Dark)] {
            let mut harness = shown("dimmer", size, theme);
            harness.state_mut().states.get_mut::<Diagram>().folder = Some(folder.clone());
            for ending in ["svg", "png"] {
                let name = tr("Save the schematic", "Salvar o esquemático");
                harness.get_by_label(name).click();
                harness.run_steps(4);
                picture(&mut harness, &format!("schematic-save-{}.png", size.x));
                let name = tr("Save as", "Salvar como");
                let name = format!("{name} {}", ending.to_uppercase());
                harness.get_by_label(&name).click();
                harness.run_steps(4);
                let said = harness.state().said.clone().unwrap().0;
                assert!(said.contains("dimmer") && said.ends_with(ending), "{said}");
            }
        }
        // What a dark window saved is the same white page.
        let name = tr("dimmer-schematic", "dimmer-esquematico");
        let saved = folder.join(format!("{name}.png"));
        let other = std::fs::read(folder.join(format!("{name}-2.png"))).unwrap();
        assert!(std::fs::read(&saved).unwrap() == other);
        if let Some(pictures) = std::env::var_os("PROTOBENCH_PICTURES") {
            let to = std::path::Path::new(&pictures).join("schematic-saved.png");
            std::fs::copy(&saved, to).unwrap();
        }
        // It can be asked for by its name too, with the drawing not in sight.
        let mut harness = window(WIDE, Theme::Light);
        harness.state_mut().states.get_mut::<Diagram>().folder = Some(folder.clone());
        harness.run_steps(4);
        for text in ["schematic svg", "esquematico png"] {
            harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
            harness.run_steps(3);
            harness.event(Event::Text(text.into()));
            harness.run_steps(3);
            harness.key_press(Key::Enter);
            harness.run_steps(3);
        }
        assert!(!harness.state().states.get::<Diagram>().open);
        // Three windows saved two files each, and none over another.
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 6);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_project_goes_to_kicad_from_the_menu_and_the_window_says_what_to_open() {
        let folder =
            std::env::temp_dir().join(format!("protobench-to-kicad-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for (size, theme) in [
            (WIDE, Theme::Light),
            (Vec2::new(1000.0, 700.0), Theme::Dark),
            (PHONE, Theme::Dark),
        ] {
            let mut harness = shown("dimmer", size, theme);
            let diagram = harness.state_mut().states.get_mut::<Diagram>();
            diagram.folder = Some(folder.clone());
            let name = tr("Save the schematic", "Salvar o esquemático");
            harness.get_by_label(name).click();
            harness.run_steps(4);
            picture(&mut harness, &format!("kicad-menu-{}.png", size.x));
            let name = tr("Export to KiCad", "Exportar para o KiCad");
            harness.get_by_label(name).click();
            harness.run_steps(4);
            let said = harness.state().said.clone().unwrap().0;
            assert!(said.ends_with(".kicad_pro"), "{said}");
            picture(&mut harness, &format!("kicad-said-{}.png", size.x));
        }
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 3);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_schematic_is_moved_and_seen_from_nearer_and_whole_again() {
        let mut harness = shown("crossing", WIDE, Theme::Dark);
        let before = symbol(&harness, "R1");
        let empty = page(WIDE).left_bottom() + vec2(20.0, -20.0);
        harness.hover_at(empty);
        harness.drag_at(empty);
        harness.run_steps(1);
        harness.hover_at(empty + vec2(40.0, -30.0));
        harness.run_steps(1);
        harness.drop_at(empty + vec2(40.0, -30.0));
        harness.run_steps(2);
        let after = symbol(&harness, "R1");
        let by = after.center() - before.center();
        assert!((by - vec2(40.0, -30.0)).length() < 8.0, "{by:?}");
        // It moved the page, and neither the bench nor what is selected.
        assert_eq!(harness.state().asked, None);

        let name = tr("Come nearer to the schematic", "Aproximar o esquemático");
        for _ in 0..3 {
            harness.get_by_label(name).click();
            harness.run_steps(2);
        }
        assert!(harness.state().states.get::<Diagram>().moved.unwrap().scale > 8.0);
        picture(&mut harness, "schematic-near-night.png");
        let name = tr("Show the whole schematic", "Mostrar o esquemático inteiro");
        harness.get_by_label(name).click();
        harness.run_steps(2);
        assert_eq!(harness.state().states.get::<Diagram>().moved, None);
        let whole = symbol(&harness, "R1");
        assert!(whole.center().distance(before.center()) < 0.5);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn there_is_one_button_for_the_schematic_in_a_window_of_any_width() {
        let name = tr("Schematic (S)", "Esquemático (S)");
        for wide in [320.0, 390.0, 820.0, 1000.0, 1360.0] {
            let mut harness = window(vec2(wide, 760.0), Theme::Light);
            harness.run_steps(4);
            crate::bars::tests::press(&mut harness, name);
            assert!(harness.state().states.get::<Diagram>().open, "{wide}");
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_title_of_the_schematic_is_whole_or_is_not_there() {
        for (wide, has_title) in [(320.0, false), (390.0, true), (1000.0, true)] {
            let harness = shown("blink", vec2(wide, 760.0), Theme::Light);
            let meter = harness.get_by_label(tr("Voltages and currents", "Tensões e correntes"));
            let title = harness.query_by_label(tr("Schematic", "Esquemático"));
            assert_eq!(title.is_some(), has_title, "{wide}");
            if let Some(title) = title {
                let [title, meter] = [title.rect(), meter.rect()];
                assert!(title.right() <= meter.left(), "{title:?} {meter:?}");
            }
            assert!(meter.rect().left() > EDGE, "{wide}");
            let mut harness = harness;
            picture(&mut harness, &format!("schematic-title-{wide}.png"));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn on_a_phone_the_schematic_takes_the_place_of_the_bench_and_gives_it_back() {
        let mut harness = shown("blink", PHONE, Theme::Dark);
        is_tidy(&harness, PHONE);
        let above = page(PHONE).height();
        // The inspector comes from below, and the drawing goes over it whole.
        let at = symbol(&harness, "R1").center();
        click(&mut harness, at);
        let resistor = part(&harness, "R1");
        assert_eq!(harness.state().asked, Some(Thing::Part(resistor)));
        is_tidy(&harness, PHONE);
        let [bottom, top] = [symbol(&harness, "R1").bottom(), page(PHONE).top()];
        assert!(bottom - top < above * 0.7, "{bottom} {top} {above}");
        picture(&mut harness, "schematic-phone-selected-night.png");
        // The list of parts needs the bench to put them on.
        let name = tr("List of parts", "Lista de componentes");
        harness.get_by_label(name).click();
        harness.run_steps(3);
        assert!(harness.state().listed && !harness.state().has_schematic(true));
        is_tidy(&harness, PHONE);
        harness.get_by_label(name).click();
        harness.run_steps(3);
        assert!(harness.state().has_schematic(true));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_schematic_follows_the_bench_and_shares_its_place_with_the_files() {
        let mut harness = shown("blink", WIDE, Theme::Light);
        let parts = harness.state().sim.opened.project.parts.len();
        let mut project = harness.state().sim.opened.project.clone();
        let legs = project.loose(2);
        project.add_wire(Terminal::Digital(5), legs[0]);
        project.add_part(Kind::ours("button"), legs);
        harness.state_mut().turn_to(project);
        harness.run_steps(3);
        let id = harness.state().sim.opened.project.parts[parts].id.clone();
        assert!(symbol(&harness, &id).is_positive());

        // The files take its place, and it takes theirs.
        harness.key_press(Key::F);
        harness.run_steps(3);
        let app = harness.state();
        assert!(app.files.open && !app.states.get::<Diagram>().open);
        harness.key_press(Key::S);
        harness.run_steps(3);
        let app = harness.state();
        assert!(!app.files.open && app.states.get::<Diagram>().open);
        assert!(app.panels.iter().all(|panel| panel.top() + BAR < WIDE.y));
        is_tidy(&harness, WIDE);
    }
}
