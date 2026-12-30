//! Moving several parts at once: all of them under the pointer, or a hole at a
//! time with the arrows. They go where they fit with their arrangement, or
//! none of them goes.

use eframe::egui::{
    Align2, Color32, CursorIcon, Key, Modifiers, Painter, Popup, Pos2, Rect, Ui, Vec2, vec2,
};
use glam::Vec3;
use protobench_project::{Kind, Part, Project, Terminal};
use protobench_view::{
    Foot, Ghost, Ray, Shift, Thing, have_room, is_over_breadboard, shift_along, shift_to,
    shown_color, slide, stand_near,
};

use crate::{
    app::App,
    carry::{Carry, PINS, TOP, at_height, middle, reason},
    library, panels,
    select::stays_there,
    text::tr,
    theme,
};

/// Between two holes, in millimeters.
const PITCH: f32 = 2.54;
/// How many holes the arrows go with Shift held.
const LEAP: f32 = 5.0;
/// How far from where they fit a hand may hold them, away from the
/// breadboard, for them to go there.
pub(crate) const PULL: f32 = 6.0;

/// Several parts in hand.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Load {
    /// Which, by index. None of them is locked.
    pub(crate) parts: Vec<usize>,
    /// Where the hand took hold of them.
    from: Vec3,
    /// How far it has taken them. `None` where there is no bench under it.
    by: Option<Vec3>,
    /// Where they would go now.
    placed: Option<Placed>,
}

/// The bench with several parts somewhere else.
#[derive(Debug, Clone, PartialEq)]
struct Placed {
    project: Project,
    /// Why they cannot stay there, if they cannot.
    refused: Option<&'static str>,
    /// How far from where `project` has them they are shown: where they fit
    /// nowhere, they stay under the hand.
    off: Vec3,
}

/// What moves them.
#[derive(Debug, Clone, Copy)]
enum Push {
    /// A hand, that far.
    Hand(Vec3),
    /// A key, so many holes along one of the ways of the breadboard.
    Key(Vec3, f32),
}

impl Load {
    /// The same hand with these parts in it: where they go is looked for
    /// again. `None` with none.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn with(mut self: Box<Self>, parts: Vec<usize>) -> Option<Box<Self>> {
        (self.parts, self.by, self.placed) = (parts, None, None);
        (!self.parts.is_empty()).then_some(self)
    }

    /// Why they cannot be put down where they are held.
    pub(crate) fn refused(&self) -> Option<&'static str> {
        self.placed.as_ref()?.refused
    }
}

/// Said when some of what was to be moved is locked.
fn locked_stay() -> &'static str {
    tr(
        "What is locked stays. Unlock it to move it.",
        "O que está travado fica. Destrave pra mover.",
    )
}

fn no_holes_left() -> &'static str {
    tr(
        "They fit nowhere farther that way.",
        "Pra esse lado não tem mais onde encaixar.",
    )
}

fn only_one_at_a_time() -> &'static str {
    tr(
        "Together they stay plugged in. To lay one on the desk, drag it by itself.",
        "Juntos eles continuam encaixados. Pra pôr um na mesa, arraste só ele.",
    )
}

pub(crate) fn no_room_there() -> &'static str {
    tr(
        "There is no room for them there.",
        "Não tem espaço pra eles ali.",
    )
}

/// A direction of the desk, straightened along the holes.
fn straight(way: Vec3) -> Vec3 {
    if way.x.abs() >= way.z.abs() {
        Vec3::X * way.x.signum()
    } else {
        Vec3::Z * way.z.signum()
    }
}

#[allow(clippy::cast_possible_truncation)]
pub(crate) fn point([x, z]: [f64; 2]) -> Vec3 {
    Vec3::new(x as f32, 0.0, z as f32)
}

pub(crate) fn stand_of(at: Vec3) -> [f64; 2] {
    [f64::from(at.x), f64::from(at.z)]
}

impl App {
    /// The parts and the wires that are in hand, and so are not drawn where
    /// they were.
    pub(crate) fn away(&self) -> Vec<Thing> {
        match &self.carry {
            Some(Carry::Part { moving, .. }) => moving.map(Thing::Part).into_iter().collect(),
            Some(Carry::Several(load)) => {
                let wires = self.sim.opened.project.wires_among(&load.parts);
                let parts = load.parts.iter().copied().map(Thing::Part);
                parts.chain(wires.into_iter().map(Thing::Wire)).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Takes in hand all the parts that are selected, when `thing` is one of
    /// them. Those that are locked stay. Answers whether it took them.
    pub(crate) fn grab_together(&mut self, thing: Thing, ray: Option<Ray>) -> bool {
        let Thing::Part(part) = thing else {
            return false;
        };
        if !self.several().contains(&part) {
            return false;
        }
        let several = self.several().iter().copied();
        let (locked, parts): (Vec<usize>, Vec<usize>) = several.partition(|n| self.is_locked(*n));
        let height = match self.sim.opened.project.parts.get(part) {
            Some(part) if part.is_loose() || part.kind.stands_apart() => 0.0,
            Some(part) if part.legs.iter().any(|leg| leg.is_on_board()) => PINS,
            _ => TOP,
        };
        let from = ray.and_then(|ray| at_height(&ray, height));
        let Some(from) = from.filter(|_| !parts.is_empty()) else {
            return false;
        };
        self.said = None;
        if !locked.is_empty() {
            self.tell(locked_stay());
        }
        self.carry = Some(Carry::Several(Box::new(Load {
            parts,
            from,
            by: None,
            placed: None,
        })));
        true
    }

    /// Follows the pointer with several parts, and puts them down.
    pub(crate) fn carrying_several(
        &mut self,
        ui: &Ui,
        mut load: Box<Load>,
        ray: impl Fn(Pos2) -> Ray,
    ) {
        let (pointer, done, gives_up) = ui.input(|i| {
            let pointer = &i.pointer;
            (
                // A finger that lifts is nowhere any more: where it was.
                pointer.latest_pos().or(pointer.interact_pos()),
                pointer.any_released() || !pointer.any_down(),
                pointer.secondary_pressed() || i.key_pressed(Key::Escape),
            )
        });
        if gives_up {
            self.renderer.set_ghost(&self.gpu.device, None);
            return;
        }
        let over = pointer.filter(|at| !self.is_covered(*at));
        let there = over.and_then(|at| at_height(&ray(at), load.from.y));
        let by = there.map(|at| (at - load.from).with_y(0.0));
        if by != load.by || load.placed.is_none() {
            load.by = by;
            let placed = by.map(|by| self.pushed(&load.parts, Push::Hand(by)));
            if placed != load.placed {
                let ghost = placed.as_ref();
                let ghost = ghost.map(|placed| self.several_ghost(&load.parts, placed));
                self.renderer.set_ghost(&self.gpu.device, ghost.as_ref());
                load.placed = placed;
            }
        }
        if !done {
            self.carry = Some(Carry::Several(load));
            return;
        }
        self.renderer.set_ghost(&self.gpu.device, None);
        self.put = true;
        if let Some(placed) = load.placed {
            self.settle_pushed(placed);
        }
    }

    /// Leaves the parts where they were pushed to, in one step to take back,
    /// or says why they stay where they were.
    fn settle_pushed(&mut self, placed: Placed) {
        match placed.refused {
            Some(why) => self.tell(why),
            None => self.swap(placed.project),
        }
    }

    /// The bench with these parts pushed: where they go, all by the same.
    fn pushed(&self, parts: &[usize], push: Push) -> Placed {
        let project = &self.sim.opened.project;
        let stay = |refused, off| Placed {
            project: project.clone(),
            refused,
            off,
        };
        let goes_in = |part: &Part| !part.is_loose() && !part.kind.stands_apart();
        let part = |n: &usize| project.parts.get(*n);
        if !parts.iter().filter_map(part).any(goes_in) {
            return self.pushed_on_desk(parts, push);
        }
        // What is on a cable goes with the others, at both ends of it.
        let plugged = |n: &usize| part(n).is_some_and(|part| !part.is_loose());
        let plugged: Vec<usize> = parts.iter().copied().filter(plugged).collect();
        let legs = plugged.iter().filter_map(part);
        let legs: Vec<Vec<Terminal>> = legs.map(|part| part.legs.clone()).collect();
        let has_breadboard = project.breadboard;
        let shift = match push {
            Push::Hand(want) => {
                let held = middle(&legs.concat()) + want;
                let is_over = has_breadboard && is_over_breadboard(held);
                shift_to(&legs, want, has_breadboard)
                    .filter(|shift| is_over || shift.by.distance(want) < PULL)
                    .ok_or((only_one_at_a_time(), want))
            }
            Push::Key(way, holes) => shift_along(&legs, way, holes * PITCH, has_breadboard)
                .ok_or((no_holes_left(), Vec3::ZERO)),
        };
        let Shift { by, legs } = match shift {
            Ok(shift) => shift,
            Err((why, off)) => return stay(Some(why), off),
        };
        if by.length() < PITCH / 2.0 {
            return stay(None, Vec3::ZERO);
        }
        let moves: Vec<_> = plugged.iter().copied().zip(legs).collect();
        let moved = project.move_together(&moves);
        let refused = moved.refused.map(reason).or_else(|| {
            let stands = moves.iter().filter(|(n, _)| part(n).is_some_and(goes_in));
            let mut kinds = stands.filter_map(|(n, legs)| Some((part(n)?.kind, legs)));
            kinds.find_map(|(kind, legs)| self.in_the_way(kind, legs, parts))
        });
        let mut project = moved.project;
        let mut beside = self.sim.scene.standing_without(parts);
        for n in parts {
            let (Some(part), Some(stood)) = (project.parts.get_mut(*n), self.sim.scene.stand(*n))
            else {
                continue;
            };
            let want = point(stood) + by;
            let found = stand_near(part.kind, part.is_loose(), part.turn, want, &beside);
            if let Some((at, body)) = found {
                part.stand = Some(stand_of(at));
                beside.push(body);
            }
        }
        Placed {
            project,
            refused,
            off: Vec3::ZERO,
        }
    }

    /// The same when all of them stand on the desk. A cable stays plugged
    /// where it is, and only what is at the end of it goes.
    fn pushed_on_desk(&self, parts: &[usize], push: Push) -> Placed {
        let scene = &self.sim.scene;
        let mut project = self.sim.opened.project.clone();
        let feet = parts.iter().filter_map(|n| {
            Some(Foot {
                body: scene.foot(*n)?,
                is_loose: project.parts.get(*n)?.is_loose(),
            })
        });
        let feet: Vec<Foot> = feet.collect();
        let beside = scene.standing_without(parts);
        let (by, off) = match push {
            Push::Hand(want) => (slide(&feet, want, &beside), want),
            Push::Key(way, holes) => {
                let by = way * holes * PITCH;
                (Some(by).filter(|by| have_room(&feet, *by, &beside)), by)
            }
        };
        let Some(by) = by else {
            return Placed {
                project,
                refused: Some(no_room_there()),
                off,
            };
        };
        for n in parts {
            if let (Some(part), Some(stood)) = (project.parts.get_mut(*n), scene.stand(*n)) {
                part.stand = Some(stand_of(point(stood) + by));
            }
        }
        Placed {
            project,
            refused: None,
            off: Vec3::ZERO,
        }
    }

    /// What is in hand, as it shows over the bench.
    fn several_ghost(&self, parts: &[usize], placed: &Placed) -> Ghost {
        let was = &self.sim.opened.project;
        let held = parts.iter().filter_map(|n| {
            let mut part = placed.project.parts.get(*n)?.clone();
            if was.parts.get(*n) == Some(&part) {
                // One that found a place by itself is shown in it.
                part.stand = self.sim.scene.stand(*n);
            }
            Some(part)
        });
        let held: Vec<Part> = held.collect();
        let among = was.wires_among(parts);
        let wires = among.iter().filter_map(|n| {
            let wire = placed.project.wires.get(*n)?;
            // The color it has where it was, until it is put down.
            let color = shown_color(was.wires.get(*n)?, &self.sim.paths);
            Some(([wire.from, wire.to], color))
        });
        let wires: Vec<_> = wires.collect();
        let fits = placed.refused.is_none();
        Ghost::together(&held, &wires, placed.off, fits, was.breadboard)
    }

    /// The arrows move what is selected by one hole, and by five with Shift,
    /// to where they point on the screen.
    pub(crate) fn nudge_keys(&mut self, ui: &Ui) {
        // With a menu open the arrows are the menu's.
        if !matches!(self.asked, Some(Thing::Part(_))) || Popup::is_any_open(ui.ctx()) {
            return;
        }
        for key in [
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::ArrowUp,
            Key::ArrowDown,
        ] {
            // The longer one first: with nothing held is also with Shift.
            let hit = |modifiers| ui.input_mut(|i| i.consume_key(modifiers, key));
            if hit(Modifiers::SHIFT) {
                self.nudge(self.way_of(key), LEAP);
            } else if hit(Modifiers::NONE) {
                self.nudge_once(key);
            }
        }
    }

    /// Where one of the arrows points on the bench, as it is seen now.
    fn way_of(&self, arrow: Key) -> Vec3 {
        let (sin, cos) = self.camera.map_or(0.0, |camera| camera.yaw).sin_cos();
        let right = straight(Vec3::new(cos, 0.0, -sin));
        let front = straight(Vec3::new(sin, 0.0, cos));
        match arrow {
            Key::ArrowLeft => -right,
            Key::ArrowRight => right,
            Key::ArrowUp => -front,
            _ => front,
        }
    }

    /// Moves what is selected one hole to where an arrow points.
    pub(crate) fn nudge_once(&mut self, arrow: Key) {
        self.nudge(self.way_of(arrow), 1.0);
    }

    /// Moves what is selected so many holes to a side.
    fn nudge(&mut self, way: Vec3, holes: f32) {
        let (locked, parts): (Vec<usize>, Vec<usize>) = self
            .selection()
            .into_iter()
            .partition(|n| self.is_locked(*n));
        if parts.is_empty() {
            self.tell(if locked.len() > 1 {
                locked_stay()
            } else {
                stays_there()
            });
            return;
        }
        let placed = self.pushed(&parts, Push::Key(way, holes));
        let is_refused = placed.refused.is_some();
        self.settle_pushed(placed);
        // Nothing fades around what is on its way.
        self.fresh = true;
        if !is_refused && !locked.is_empty() {
            self.tell(locked_stay());
        }
    }

    /// Several parts under a pointer that is over a panel: how many they are.
    pub(crate) fn several_in_hand(&self, ui: &Ui, painter: &Painter, at: Pos2, load: &Load) {
        ui.set_cursor_icon(CursorIcon::Grabbing);
        if load.placed.is_some() {
            return;
        }
        let first = load.parts.first();
        if let Some(part) = first.and_then(|n| self.sim.opened.project.parts.get(*n)) {
            self.held_badge(ui, painter, at, part.kind, load.parts.len());
        }
    }

    /// The first of what is in hand, under the pointer, and how many they are
    /// when it is not alone.
    pub(crate) fn held_badge(
        &self,
        ui: &Ui,
        painter: &Painter,
        at: Pos2,
        first: Kind,
        count: usize,
    ) {
        let picture = self.portraits[library::picture_of(first)];
        let place = Rect::from_center_size(at - vec2(0.0, 6.0), Vec2::splat(76.0));
        panels::portrait(painter, picture, place, Color32::from_white_alpha(225));
        if count < 2 {
            return;
        }
        let t = theme::of(ui);
        let middle = at + vec2(24.0, -30.0);
        painter.circle_filled(middle, 11.0, t.accent);
        let count = count.to_string();
        let center = Align2::CENTER_CENTER;
        painter.text(middle, center, count, theme::bold(12.0), t.surface);
    }
}

#[cfg(test)]
pub(crate) mod tests;
