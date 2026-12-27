//! Building by hand: picking parts up, putting them down, and taking it back.

use eframe::egui::{self, CursorIcon, Key, Modifiers, Pos2, Rect, Shape, Stroke, Ui, Vec2, vec2};
use protobench_project::{Kind, Project, Refusal, Terminal};
use protobench_view::{Ghost, Ray, Scene, Thing, legs};

use crate::{app::App, panels, sim::Sim, store, text::tr, theme};

/// How many changes can be taken back.
const MEMORY: usize = 100;
/// The top of the breadboard, where parts are held.
const TOP: f32 = 8.5;

/// What is in the person's hand.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Carry {
    /// A part, new or already on the bench.
    Part {
        kind: Kind,
        /// In quarters.
        turn: u8,
        /// The one being moved, by index.
        moving: Option<usize>,
        /// It follows the pointer until a click, instead of until it is let go.
        follows: bool,
        /// Where it would go now.
        legs: Option<Vec<Terminal>>,
        /// Why it cannot, if it cannot.
        refused: Option<&'static str>,
    },
    /// A wire, by its loose end.
    Wire {
        from: Terminal,
        to: Option<Terminal>,
    },
}

fn reason(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::Taken(_) => tr(
            "That hole is taken. Any other hole of the same column is the same point.",
            "Esse furo já está ocupado. Qualquer outro da mesma coluna é o mesmo ponto.",
        ),
        Refusal::AlreadyJoined => tr(
            "Those holes are already joined inside the breadboard.",
            "Esses furos já são ligados por dentro da protoboard.",
        ),
    }
}

/// Where a ray meets the top of the breadboard.
fn on_top(ray: &Ray) -> Option<glam::Vec3> {
    let along = (TOP - ray.origin.y) / ray.direction.y;
    (along > 0.0 && along.is_finite()).then(|| ray.origin + ray.direction * along)
}

/// The middle of the legs of a part, where it is held.
fn middle(legs: &[Terminal]) -> glam::Vec3 {
    let places = legs.iter().map(|leg| Scene::place(*leg));
    let (low, high) = places.fold(
        (glam::Vec3::INFINITY, glam::Vec3::NEG_INFINITY),
        |(low, high), at| (low.min(at), high.max(at)),
    );
    (low + high) / 2.0
}

/// Quarters a part is turned by, from its legs.
fn turned(kind: Kind, legs: &[Terminal]) -> u8 {
    let middle = middle(legs);
    let same = |turn: &u8| protobench_view::legs(kind, middle, *turn).as_deref() == Some(legs);
    (0..4).find(same).unwrap_or_else(|| {
        // Put there by hand, its legs farther apart than usual.
        let way = Scene::place(legs[1]) - Scene::place(legs[0]);
        let across = way.x.abs() > way.z.abs();
        match (across, way.x > 0.0, way.z < 0.0) {
            (true, true, _) => 0,
            (true, false, _) => 2,
            (false, _, true) => 1,
            (false, _, false) => 3,
        }
    })
}

/// What shows over the bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shown {
    /// Names of pins and wires, and what sensors feel.
    pub(crate) labels: bool,
    /// Current moving, and the joints under the breadboard.
    pub(crate) current: bool,
}

impl App {
    pub(crate) fn tell(&mut self, text: &str) {
        self.said = Some((text.to_owned(), self.now + 4.5));
    }

    /// Changes what shows over the bench, and keeps it so for the next time.
    pub(crate) fn show(&mut self, change: impl FnOnce(&mut Shown)) {
        change(&mut self.shown);
        store::save_shown(self.shown);
    }

    /// Changes the project, in a way that can be taken back.
    pub(crate) fn change(&mut self, change: impl FnOnce(&mut Project)) {
        let mut project = self.sim.opened.project.clone();
        change(&mut project);
        self.swap(project);
    }

    /// Puts another project in place of this one.
    pub(crate) fn swap(&mut self, project: Project) {
        let before = self.sim.opened.project.clone();
        if project != before && self.put(project) {
            self.past.push(before);
            if self.past.len() > MEMORY {
                self.past.remove(0);
            }
            self.future.clear();
        }
    }

    fn put(&mut self, project: Project) -> bool {
        if let Err(error) = self.sim.replace(project) {
            self.tell(&error);
            return false;
        }
        self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
        store::save(&self.sim.opened.project);
        let project = &self.sim.opened.project;
        let is_there = |thing: &Thing| match *thing {
            Thing::Part(n) => n < project.parts.len(),
            Thing::Wire(n) => n < project.wires.len(),
            _ => true,
        };
        self.asked = self.asked.filter(is_there);
        self.pointed = None;
        self.held = None;
        self.chosen = self.chosen.min(project.parts.len().saturating_sub(1));
        true
    }

    pub(crate) fn undo(&mut self) {
        if let Some(before) = self.past.pop() {
            let now = self.sim.opened.project.clone();
            if self.put(before) {
                self.future.push(now);
            }
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(after) = self.future.pop() {
            let now = self.sim.opened.project.clone();
            if self.put(after) {
                self.past.push(now);
            }
        }
    }

    /// Sets a switch or a light sensor. Nothing restarts, and there is nothing
    /// to take back.
    pub(crate) fn set(&mut self, part: usize, kind: Kind) {
        self.sim.set(part, kind);
        if matches!(kind, Kind::Switch { .. }) {
            self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
        }
        store::save(&self.sim.opened.project);
    }

    pub(crate) fn remove(&mut self, thing: Thing) {
        self.asked = None;
        match thing {
            Thing::Part(n) => self.change(|project| drop(project.parts.remove(n))),
            Thing::Wire(n) => self.change(|project| drop(project.wires.remove(n))),
            _ => {}
        }
    }

    /// Turns a part where it is, to the next way it fits.
    pub(crate) fn turn(&mut self, part: usize) {
        let Some(what) = self.sim.opened.project.parts.get(part).cloned() else {
            return;
        };
        let middle = middle(&what.legs);
        let now = turned(what.kind, &what.legs);
        let next = (1..4)
            .filter_map(|quarters| legs(what.kind, middle, now + quarters))
            .find(|legs| *legs != what.legs && self.refusal(what.kind, legs, Some(part)).is_none());
        match next {
            Some(legs) => self.change(|project| project.parts[part].legs = legs),
            None => self.tell(tr(
                "There is no room to turn it here.",
                "Não tem espaço pra girar aqui.",
            )),
        }
    }

    pub(crate) fn pick_up(&mut self, kind: Kind, follows: bool) {
        self.asked = None;
        self.said = None;
        self.carry = Some(Carry::Part {
            kind,
            turn: 0,
            moving: None,
            follows,
            legs: None,
            refused: None,
        });
    }

    /// Takes in hand something of the bench: a part to move it, a hole or a
    /// pin to start a wire. Answers whether there was anything to take.
    pub(crate) fn grab(&mut self, thing: Thing) -> bool {
        self.carry = match thing {
            Thing::Part(n) => {
                let part = &self.sim.opened.project.parts[n];
                Some(Carry::Part {
                    kind: part.kind,
                    turn: turned(part.kind, &part.legs),
                    moving: Some(n),
                    follows: false,
                    legs: Some(part.legs.clone()),
                    refused: None,
                })
            }
            Thing::Pin(from) | Thing::Hole(from) => Some(Carry::Wire { from, to: None }),
            _ => return false,
        };
        self.said = None;
        self.asked = None;
        true
    }

    fn refusal(
        &self,
        kind: Kind,
        legs: &[Terminal],
        moving: Option<usize>,
    ) -> Option<&'static str> {
        if let Err(refusal) = self.sim.opened.project.allows(legs, moving) {
            return Some(reason(refusal));
        }
        let bodies = self.sim.scene.bodies.iter().enumerate();
        let others = bodies
            .filter(|(n, _)| Some(*n) != moving)
            .map(|(_, body)| body);
        Ghost::new(kind, legs, true).is_inside(others).then(|| {
            tr(
                "There is another part in the way.",
                "Tem outro componente no caminho.",
            )
        })
    }

    /// Follows the pointer with what is in hand, and puts it down.
    pub(crate) fn carrying(&mut self, ui: &Ui, ray: impl Fn(Pos2) -> Ray) {
        let Some(mut carry) = self.carry.take() else {
            return;
        };
        let (pointer, down, released, pressed) = ui.input(|i| {
            let pointer = &i.pointer;
            let pressed = pointer.primary_pressed();
            (
                pointer.latest_pos(),
                pointer.any_down(),
                pointer.any_released(),
                pressed,
            )
        });
        let (cancel, turn) = ui.input(|i| {
            let away = i.pointer.secondary_pressed();
            (
                away || i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::R),
            )
        });
        if cancel {
            self.renderer.set_ghost(&self.gpu.device, None);
            return;
        }
        let over = pointer.filter(|at| !self.is_covered(*at));
        let under = over.map(&ray);
        let before = carry.clone();
        let done = match &mut carry {
            Carry::Part {
                kind,
                turn: quarters,
                moving,
                follows,
                legs: place,
                refused,
            } => {
                if turn {
                    *quarters = (*quarters + 1) % 4;
                }
                let at = under.as_ref().and_then(on_top);
                *place = at.and_then(|at| legs(*kind, at, *quarters));
                if before
                    != carry_with(*kind, *quarters, *moving, *follows, place.clone(), *refused)
                {
                    *refused = place
                        .as_ref()
                        .and_then(|legs| self.refusal(*kind, legs, *moving));
                    let ghost = place
                        .as_ref()
                        .map(|legs| Ghost::new(*kind, legs, refused.is_none()));
                    self.renderer.set_ghost(&self.gpu.device, ghost.as_ref());
                }
                if *follows {
                    pressed && over.is_some()
                } else {
                    released || !down
                }
            }
            Carry::Wire { from, to } => {
                *to = under
                    .as_ref()
                    .and_then(|ray| self.end_under(ray))
                    .filter(|to| to != from);
                released || !down
            }
        };
        if done {
            self.renderer.set_ghost(&self.gpu.device, None);
            self.put_down(&carry);
        } else {
            self.carry = Some(carry);
        }
    }

    /// The hole or pin a wire would go in.
    fn end_under(&self, ray: &Ray) -> Option<Terminal> {
        let end = |thing| match thing {
            Thing::Pin(end) | Thing::Hole(end) => Some(end),
            _ => None,
        };
        let picked = self.sim.scene.pick(ray).and_then(|(thing, _)| end(thing));
        // A part in front does not hide the hole.
        picked.or_else(|| Scene::hole(on_top(ray)?))
    }

    fn put_down(&mut self, carry: &Carry) {
        match carry.clone() {
            Carry::Part {
                kind,
                moving,
                legs: Some(legs),
                refused,
                ..
            } => {
                if let Some(why) = refused {
                    self.tell(why);
                    return;
                }
                let index = moving.unwrap_or(self.sim.opened.project.parts.len());
                self.change(|project| match moving {
                    Some(part) => project.parts[part].legs = legs,
                    None => {
                        project.add_part(kind, legs);
                    }
                });
                self.chosen = index;
                self.fresh = true;
                self.asked = Some(Thing::Part(index));
            }
            Carry::Wire { from, to: Some(to) } => {
                if let Err(refusal) = self.sim.opened.project.allows(&[from, to], None) {
                    self.tell(reason(refusal));
                    return;
                }
                let index = self.sim.opened.project.wires.len();
                self.change(|project| {
                    project.add_wire(from, to);
                });
                self.fresh = true;
                self.asked = Some(Thing::Wire(index));
            }
            _ => {}
        }
    }

    /// Draws what is in hand and is not on the bench itself.
    pub(crate) fn in_hand(&self, ui: &Ui, rect: Rect) {
        let t = theme::of(ui);
        let Some(pointer) = ui.ctx().pointer_latest_pos() else {
            return;
        };
        // Over the panels, too.
        let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("in hand"));
        let painter = ui.ctx().layer_painter(layer);
        match &self.carry {
            Some(Carry::Part { kind, legs, .. }) => {
                ui.set_cursor_icon(CursorIcon::Grabbing);
                if legs.is_none()
                    && let Some(picture) = panels::picture_of(*kind)
                {
                    let at = Rect::from_center_size(pointer - vec2(0.0, 6.0), Vec2::splat(76.0));
                    let tint = egui::Color32::from_white_alpha(225);
                    panels::portrait(&painter, self.portraits[picture], at, tint);
                }
            }
            Some(Carry::Wire { from, to }) => {
                ui.set_cursor_icon(CursorIcon::Crosshair);
                let project = self.projection(rect);
                let Some((start, scale)) = project(Scene::place(*from)) else {
                    return;
                };
                let fits = to.map(|to| self.sim.opened.project.allows(&[*from, to], None).is_ok());
                let ink = if fits == Some(false) {
                    t.danger
                } else {
                    t.accent
                };
                let end = to.and_then(|to| project(Scene::place(to)));
                let end = end.map_or(pointer, |(at, _)| at);
                // It hangs up in an arc, so what is under it can be seen.
                let lift = vec2(0.0, (start.distance(end) * 0.28).min(70.0));
                let curve = [start, start - lift, end - lift, end];
                let wide = (scale * 1.3).clamp(3.0, 12.0);
                let bezier = |width, color| {
                    let none = egui::Color32::TRANSPARENT;
                    let stroke = Stroke::new(width, color);
                    egui::epaint::CubicBezierShape::from_points_stroke(curve, false, none, stroke)
                };
                let under = egui::Color32::from_black_alpha(110);
                painter.add(Shape::CubicBezier(bezier(wide + 3.0, under)));
                painter.add(Shape::CubicBezier(bezier(wide, ink)));
                for at in [Some(start), to.map(|_| end)].into_iter().flatten() {
                    let ring = Stroke::new(2.5, ink);
                    painter.circle_stroke(at, (scale * 1.7).clamp(6.0, 18.0), ring);
                }
            }
            None => {}
        }
    }

    /// What the keys do to what is selected.
    pub(crate) fn keys(&mut self, ui: &Ui) {
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let again = Modifiers::COMMAND | Modifiers::SHIFT;
        let hit = |modifiers, key| ui.input_mut(|i| i.consume_key(modifiers, key));
        // The longer one first: undo is part of redo.
        if hit(again, Key::Z) || hit(Modifiers::COMMAND, Key::Y) {
            self.redo();
        } else if hit(Modifiers::COMMAND, Key::Z) {
            self.undo();
        }
        if hit(Modifiers::NONE, Key::Space) {
            self.sim.running = !self.sim.running;
        }
        if hit(Modifiers::NONE, Key::L) {
            self.show(|shown| shown.labels ^= true);
        }
        if hit(Modifiers::NONE, Key::E) {
            self.show(|shown| shown.current ^= true);
        }
        if self.carry.is_some() {
            return;
        }
        if hit(Modifiers::NONE, Key::Escape) {
            self.asked = None;
        }
        if hit(Modifiers::NONE, Key::R)
            && let Some(Thing::Part(part)) = self.asked
        {
            self.turn(part);
        }
        if (hit(Modifiers::NONE, Key::Delete) || hit(Modifiers::NONE, Key::Backspace))
            && let Some(thing @ (Thing::Part(_) | Thing::Wire(_))) = self.asked
        {
            self.remove(thing);
        }
    }
}

fn carry_with(
    kind: Kind,
    turn: u8,
    moving: Option<usize>,
    follows: bool,
    legs: Option<Vec<Terminal>>,
    refused: Option<&'static str>,
) -> Carry {
    Carry::Part {
        kind,
        turn,
        moving,
        follows,
        legs,
        refused,
    }
}

/// Whether a part is one a click flips.
pub(crate) fn flips(sim: &Sim, thing: Thing) -> Option<(usize, Kind)> {
    let Thing::Part(n) = thing else {
        return None;
    };
    match sim.opened.project.parts.get(n)?.kind {
        Kind::Switch { closed } => Some((n, Kind::Switch { closed: !closed })),
        _ => None,
    }
}
