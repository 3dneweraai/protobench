//! Where what is held over the bench lands when it is let go.
//!
//! A part lands in the holes under it when it fits there, and in the nearest
//! ones it fits in when it does not: beside what is in the way, and not with
//! two of its legs on columns a wire already joins. The end of a wire lands on
//! the pin, the leg or the hole nearest to it, and where that hole is taken, in
//! a free one of the same column, which is the same point. Held free, a thing
//! lands only right where it is.

use glam::Vec3;
use protobench_project::{Board, COLUMNS, Kind, Project, Refusal, Terminal};

use crate::{
    Ghost, Ray, Scene, Thing, legs, pins,
    place::{BREADBOARD_TOP, HEADER_TOP, PITCH, place_on, terminal},
    standing,
};

/// How far from where a part is held it may land, in holes.
const REACH: f32 = 2.3;
/// How many holes farther a part goes not to have two legs on one point.
const APART: f32 = 1.2;
/// How far around a part is looked for, in holes each way.
const AROUND: i8 = 2;

/// Why something cannot stay where it would land.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// Something is in the hole, or the hole is the same point.
    Refused(Refusal),
    /// Another part takes the room.
    InTheWay,
}

/// Where a part would land.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Landing {
    /// The holes, or the pins of the board, its legs would take.
    pub legs: Vec<Terminal>,
    /// Why they cannot, if they cannot: nothing near is free either.
    pub blocked: Option<Blocked>,
}

/// Where the end of a wire would land.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct End {
    /// The hole, the pin or the loose leg.
    pub at: Terminal,
    /// Why it cannot stay there, if it cannot.
    pub blocked: Option<Refusal>,
}

/// The bench something is held over.
#[derive(Debug, Clone, Copy)]
pub struct Snap<'a> {
    /// What is on it.
    pub project: &'a Project,
    /// The same, laid out.
    pub scene: &'a Scene,
    /// Whether the person asked for no help: things land right where they are
    /// held.
    pub is_free: bool,
}

/// Where a ray meets a height over the desk.
fn at_height(ray: &Ray, height: f32) -> Option<Vec3> {
    let along = (height - ray.origin.y) / ray.direction.y;
    (along > 0.0 && along.is_finite()).then(|| ray.origin + ray.direction * along)
}

/// The middle of the room some legs take, on the bench of this board.
fn middle(on: Board, legs: &[Terminal]) -> Vec3 {
    let places = legs.iter().map(|leg| place_on(on, *leg));
    let wide = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    let (low, high) = places.fold(wide, |(low, high), at| (low.min(at), high.max(at)));
    (low + high) / 2.0
}

/// Every hole of the breadboard.
fn holes() -> impl Iterator<Item = Terminal> {
    let rails = [(true, true), (true, false), (false, true), (false, false)];
    (1..=COLUMNS).flat_map(move |column| {
        let rows = (0..10).map(move |row| Terminal::Hole { row, column });
        let rails = rails.map(|(top, plus)| Terminal::Rail { top, plus, column });
        rows.chain(rails)
    })
}

impl Snap<'_> {
    /// Where a part lands, held where a ray meets the bench and turned by so
    /// many quarters. `moving` is the one it is, when it is on the bench
    /// already. `None` over nothing it goes in.
    pub fn part(&self, kind: Kind, ray: &Ray, turn: u8, moving: Option<usize>) -> Option<Landing> {
        let top = at_height(ray, BREADBOARD_TOP).filter(|_| self.scene.has_breadboard());
        let on_top = top.and_then(|over| {
            let find = |by: Vec3| legs(kind, over + by, turn);
            self.land(kind, over, find, moving)
        });
        on_top.or_else(|| {
            if self.project.board.is_on_breadboard() {
                return None;
            }
            let over = at_height(ray, HEADER_TOP)?;
            let find = |by: Vec3| pins(self.project.board, kind, over + by, turn);
            self.land(kind, over, find, moving)
        })
    }

    /// The nearest of the places `find` has around a point where a part fits.
    fn land(
        &self,
        kind: Kind,
        over: Vec3,
        find: impl Fn(Vec3) -> Option<Vec<Terminal>>,
        moving: Option<usize>,
    ) -> Option<Landing> {
        let held = find(Vec3::ZERO)?;
        if !self.is_free {
            let from = middle(self.project.board, &held);
            let steps = (-AROUND..=AROUND).flat_map(|x| (-AROUND..=AROUND).map(move |z| (x, z)));
            let steps = steps.map(|(x, z)| Vec3::new(f32::from(x), 0.0, f32::from(z)) * PITCH);
            let mut near: Vec<(f32, Vec<Terminal>)> = Vec::new();
            for legs in steps.filter_map(find) {
                let at = middle(self.project.board, &legs);
                let far = at.distance(from) / PITCH;
                if far > REACH || near.iter().any(|(_, other)| *other == legs) {
                    continue;
                }
                // Of two as far, the one the pointer is nearer to.
                let aside = (at - over).with_y(0.0).length() / PITCH;
                let joined = if self.is_joined(kind, &legs) {
                    APART
                } else {
                    0.0
                };
                near.push((far + joined + aside * 0.01, legs));
            }
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut near = near.into_iter().map(|(_, legs)| legs);
            let fits = near.find(|legs| self.blocked(kind, legs, moving).is_none());
            if let Some(legs) = fits {
                return Some(Landing {
                    legs,
                    blocked: None,
                });
            }
        }
        let blocked = self.blocked(kind, &held, moving);
        Some(Landing {
            legs: held,
            blocked,
        })
    }

    /// Whether a wire joins two of these legs.
    fn is_joined(&self, kind: Kind, legs: &[Terminal]) -> bool {
        let holes = kind.holes(legs);
        // One with no name is as good as the one of the same metal.
        let on = |end: Terminal| {
            let foot = holes.iter().position(|hole| hole.is_joined_to(end));
            foot.map(|foot| foot % legs.len())
        };
        let mut wires = self.project.wires.iter();
        wires.any(|wire| on(wire.from).zip(on(wire.to)).is_some_and(|(a, b)| a != b))
    }

    /// Why a part cannot have its legs there.
    fn blocked(&self, kind: Kind, legs: &[Terminal], moving: Option<usize>) -> Option<Blocked> {
        if let Err(refusal) = self.project.takes(kind, legs, moving) {
            return Some(Blocked::Refused(refusal));
        }
        if kind.stands_apart() {
            // It finds a place of its own on the desk.
            return None;
        }
        let parts = self.project.parts.iter().enumerate();
        let others = parts.filter(|(n, part)| {
            Some(*n) != moving && !part.kind.stands_apart() && !part.is_loose()
        });
        let board = standing(self.project.board);
        let others = others.filter_map(|(n, _)| self.scene.bodies.get(n));
        let others = others.chain(&board);
        let ghost = Ghost::on(self.project.board, kind, legs, true, &[]);
        ghost.is_inside(others).then_some(Blocked::InTheWay)
    }

    /// Where the end of a wire lands, held along a ray: on what is right under
    /// it, or on the nearest within `reach` millimeters. `from` is its other
    /// end.
    pub fn end(&self, ray: &Ray, from: Terminal, reach: f32) -> Option<End> {
        let under = self.under(ray);
        let reach = if self.is_free { 0.0 } else { reach };
        let at = under.or_else(|| self.nearest(ray, reach))?;
        // The hole it comes from is no place to go to, and nor is the one of
        // the leg it was pulled out of.
        let room = self.room(at);
        if at == from || room == from {
            return None;
        }
        let at = room;
        let blocked = self.project.allows(&[from, at], None).err();
        Some(End { at, blocked })
    }

    /// Where a wire that is pulled out of there starts: in a free hole beside
    /// it when a leg, or another wire, is in that one.
    #[must_use]
    pub fn room(&self, at: Terminal) -> Terminal {
        if self.project.board.seat(at).is_some() {
            // It stands in a hole: what goes to it goes in one beside that.
            return self.project.plug(at).unwrap_or(at);
        }
        let is_taken = self.project.allows(&[at], None).is_err();
        if self.is_free || !is_taken {
            return at;
        }
        let is_same = |other: &Terminal| *other != at && other.is_joined_to(at);
        let is_open = |other: &Terminal| self.project.allows(&[*other], None).is_ok();
        let on = self.project.board;
        let pins = on.takes().iter().copied();
        let same = holes().chain(pins).filter(is_same).filter(is_open);
        // In tenths of a millimeter: two as far are as far.
        let here = place_on(on, at);
        let far = |other: &Terminal| (place_on(on, *other).distance(here) * 10.0).round();
        let near = same.min_by(|a, b| far(a).total_cmp(&far(b)));
        near.unwrap_or(at)
    }

    /// What a wire can go in that is right under a ray.
    fn under(&self, ray: &Ray) -> Option<Terminal> {
        let picked = self.scene.pick(ray).and_then(|(thing, _)| match thing {
            Thing::Pin(end) | Thing::Hole(end) => Some(end),
            Thing::Leg { part, leg } => self.project.parts.get(part)?.legs.get(leg).copied(),
            _ => None,
        });
        // A part in front does not hide the hole.
        picked
            .or_else(|| self.scene.hole(at_height(ray, BREADBOARD_TOP)?))
            .or_else(|| self.scene.leg_near(at_height(ray, 0.75)?))
    }

    /// What a wire can go in that is nearest to a ray, no farther than
    /// `reach`.
    fn nearest(&self, ray: &Ray, reach: f32) -> Option<Terminal> {
        let pins = self
            .scene
            .board_pins()
            .filter_map(|(thing, at)| match thing {
                Thing::Pin(pin) => Some((pin, at)),
                _ => None,
            });
        let tips = self.scene.loose_legs().filter_map(|(thing, at)| {
            let Thing::Leg { part, leg } = thing else {
                return None;
            };
            Some((*self.project.parts.get(part)?.legs.get(leg)?, at))
        });
        let holes = holes().filter(|_| self.scene.has_breadboard());
        let holes = holes.map(|hole| (hole, terminal(hole)));
        let near = pins.chain(tips).chain(holes).filter_map(|(end, at)| {
            let along = (at - ray.origin).dot(ray.direction);
            let aside = (ray.origin + ray.direction * along).distance(at);
            (along > 0.0 && aside <= reach).then_some((end, aside))
        });
        let near = near.min_by(|a, b| a.1.total_cmp(&b.1));
        near.map(|(end, _)| end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static LED: std::sync::LazyLock<Kind> =
        std::sync::LazyLock::new(|| Kind::ours("led").with_chosen("color", "red"));
    static RESISTOR: std::sync::LazyLock<Kind> =
        std::sync::LazyLock::new(|| Kind::ours("resistor").with("ohms", 220.0));

    fn at(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    fn all(names: &[&str]) -> Vec<Terminal> {
        names.iter().map(|name| at(name)).collect()
    }

    /// A ray straight down on a point.
    fn on(point: Vec3) -> Ray {
        Ray {
            origin: point.with_y(200.0),
            direction: Vec3::NEG_Y,
        }
    }

    fn over(names: &[&str]) -> Ray {
        on(middle(Board::default(), &all(names)))
    }

    /// Where a part lands on a project, and why it cannot.
    fn landing(
        project: &Project,
        is_free: bool,
        kind: Kind,
        ray: &Ray,
        moving: Option<usize>,
    ) -> (Vec<String>, Option<Blocked>) {
        let scene = Scene::new(project);
        let snap = Snap {
            project,
            scene: &scene,
            is_free,
        };
        let landing = snap.part(kind, ray, 0, moving).unwrap();
        let legs = landing.legs.iter().map(ToString::to_string);
        (legs.collect(), landing.blocked)
    }

    fn end(project: &Project, is_free: bool, ray: &Ray, from: &str) -> Option<End> {
        let scene = Scene::new(project);
        let snap = Snap {
            project,
            scene: &scene,
            is_free,
        };
        snap.end(ray, at(from), 2.0 * PITCH)
    }

    fn lands(name: &str) -> End {
        End {
            at: at(name),
            blocked: None,
        }
    }

    #[test]
    fn a_button_lands_where_its_four_legs_fit() {
        let mut project = Project::empty("Button", "blink.hex");
        let held = over(&["e10", "f12"]);
        let land = |project: &Project| landing(project, false, Kind::ours("button"), &held, None);
        let (landed, blocked) = land(&project);
        assert_eq!(landed, ["e10", "f12"]);
        assert_eq!(blocked, None);
        // Something in the hole of a leg with no name is in the way too.
        project.add_wire(at("D3"), at("f10"));
        let (landed, blocked) = land(&project);
        assert_eq!(landed, ["e9", "f11"]);
        assert_eq!(blocked, None);
        // And a wire from one contact to the other leaves it doing nothing.
        (project.wires[0].from, project.wires[0].to) = (at("j10"), at("a12"));
        assert_ne!(land(&project).0, ["e10", "f12"]);
    }

    #[test]
    fn what_fits_lands_right_where_it_is_held() {
        let project = Project::empty("Bare", "blink.hex");
        for legs in [["c8", "c9"], ["a1", "a2"], ["j29", "j30"]] {
            let (landed, blocked) = landing(&project, false, *LED, &over(&legs), None);
            assert_eq!(landed, legs);
            assert_eq!(blocked, None);
        }
        // A rail is one point: there it says why not.
        let (_, blocked) = landing(&project, false, *LED, &over(&["T+4", "T+5"]), None);
        assert_eq!(blocked, Some(Blocked::Refused(Refusal::AlreadyJoined)));
        // Away from everything it goes nowhere.
        let scene = Scene::new(&project);
        let snap = Snap {
            project: &project,
            scene: &scene,
            is_free: false,
        };
        let far = on(Vec3::new(40.0, 0.0, 150.0));
        assert_eq!(snap.part(*LED, &far, 0, None), None);
        assert_eq!(snap.end(&far, at("D8"), 5.0), None);
    }

    #[test]
    fn a_chip_goes_across_the_gap_and_beside_the_one_that_is_there() {
        let mut project = Project::empty("Chips", "blink.hex");
        let kind = Kind::ours("shift_register");
        let held = over(&["b4", "b11"]);
        let (landed, blocked) = landing(&project, false, kind, &held, None);
        assert_eq!((landed[0].as_str(), landed[15].as_str()), ("e4", "f4"));
        assert_eq!(blocked, None);
        let legs = legs(kind, middle(Board::default(), &all(&["e4", "f11"])), 0).unwrap();
        project.add_part(kind, legs);
        // Held over its last two legs: right after it.
        let held = over(&["e10", "f17"]);
        let (landed, blocked) = landing(&project, false, kind, &held, None);
        assert_eq!((landed[0].as_str(), landed[15].as_str()), ("e12", "f12"));
        assert_eq!(blocked, None);
        // Right over it there is no room near.
        let held = over(&["e4", "f11"]);
        let (landed, blocked) = landing(&project, false, kind, &held, None);
        assert_eq!(landed[0], "e4");
        assert!(matches!(blocked, Some(Blocked::Refused(Refusal::Taken(_)))));
        // But for the one that is moved.
        let (_, blocked) = landing(&project, false, kind, &held, Some(0));
        assert_eq!(blocked, None);
    }

    #[test]
    fn a_part_held_over_another_lands_beside_it_and_free_it_does_not() {
        let mut project = Project::empty("Two", "blink.hex");
        project.add_part(*RESISTOR, all(&["c8", "c12"]));
        let held = over(&["c12", "c13"]);
        let (landed, blocked) = landing(&project, false, *LED, &held, None);
        assert_eq!(blocked, None);
        let landed: Vec<Terminal> = landed.iter().map(|name| at(name)).collect();
        let over = |legs: &[Terminal]| middle(Board::default(), legs);
        let far = over(&landed).distance(over(&all(&["c12", "c13"])));
        assert!(far > 0.0 && far <= REACH * PITCH, "{far}");
        assert_eq!(project.allows(&landed, None), Ok(()));
        let (landed, blocked) = landing(&project, true, *LED, &held, None);
        assert_eq!(landed, ["c12", "c13"]);
        assert_eq!(blocked, Some(Blocked::Refused(Refusal::Taken(at("c12")))));
    }

    #[test]
    fn two_legs_do_not_land_on_columns_a_wire_joins() {
        let mut project = Project::empty("Joined", "blink.hex");
        project.add_wire(at("a8"), at("a9"));
        let held = over(&["d8", "d9"]);
        let (landed, blocked) = landing(&project, false, *LED, &held, None);
        assert_eq!(blocked, None);
        assert!(
            landed == ["d7", "d8"] || landed == ["d9", "d10"],
            "{landed:?}"
        );
        // Asked for, it does.
        let (landed, blocked) = landing(&project, true, *LED, &held, None);
        assert_eq!(landed, ["d8", "d9"]);
        assert_eq!(blocked, None);
    }

    #[test]
    fn a_part_goes_in_the_pins_that_are_free() {
        let mut project = Project::empty("Pins", "blink.hex");
        let (landed, blocked) = landing(&project, false, *LED, &over(&["D12", "D13"]), None);
        assert_eq!((landed.len(), blocked), (2, None));
        project.add_wire(at("D13"), at("a1"));
        let (landed, blocked) = landing(&project, false, *LED, &over(&["D12", "D13"]), None);
        assert_eq!(blocked, None);
        assert!(!landed.contains(&"D13".to_owned()), "{landed:?}");
    }

    #[test]
    fn the_end_of_a_wire_lands_on_what_is_near() {
        let project = Project::empty("Bare", "blink.hex");
        for name in ["D13", "D2", "A0", "5V", "GND3", "e5", "T-9", "j30"] {
            let there = terminal(at(name));
            assert_eq!(end(&project, false, &on(there), "a20"), Some(lands(name)));
        }
        // Off the pins by a little more than a hole.
        let beside = terminal(at("D5")) + Vec3::new(0.0, 0.0, -1.4 * PITCH);
        assert_eq!(end(&project, false, &on(beside), "a20"), Some(lands("D5")));
        // In the gap of the breadboard, a little to the front.
        let gap = middle(Board::default(), &all(&["e7", "f7"])) + Vec3::new(0.0, 0.0, 0.3);
        assert_eq!(end(&project, false, &on(gap), "a20"), Some(lands("e7")));
        assert_eq!(end(&project, true, &on(gap), "a20"), None);
        // Back where it came from, it goes nowhere.
        assert_eq!(end(&project, false, &on(terminal(at("a20"))), "a20"), None);
    }

    #[test]
    fn a_wire_goes_in_a_free_hole_of_the_leg_it_is_held_at() {
        let mut project = Project::empty("Legs", "blink.hex");
        project.add_part(*RESISTOR, all(&["c8", "c12"]));
        project.add_wire(at("D8"), at("b8"));
        project.add_wire(at("GND"), at("B-1"));
        project.add_wire(at("D13"), at("a30"));
        let held = |name: &str| on(terminal(at(name)));
        // The hole of the leg and the one in front of it are taken.
        assert_eq!(end(&project, false, &held("c8"), "D7"), Some(lands("d8")));
        assert_eq!(
            end(&project, false, &held("B-1"), "a20"),
            Some(lands("B-2"))
        );
        // Any ground of the board is the same.
        assert_eq!(
            end(&project, false, &held("GND"), "a20"),
            Some(lands("GND2"))
        );
        // There is one D13.
        let taken = |name| {
            Some(End {
                at: at(name),
                blocked: Some(Refusal::Taken(at(name))),
            })
        };
        assert_eq!(end(&project, false, &held("D13"), "a20"), taken("D13"));
        assert_eq!(end(&project, true, &held("c8"), "D7"), taken("c8"));
        // And a column is one point already.
        let joined = end(&project, false, &held("e12"), "a12").unwrap();
        assert_eq!(joined.blocked, Some(Refusal::AlreadyJoined));
        // Pulled out of a leg, it starts beside it.
        let scene = Scene::new(&project);
        let snap = Snap {
            project: &project,
            scene: &scene,
            is_free: false,
        };
        assert_eq!(snap.room(at("c12")), at("b12"));
        assert_eq!(snap.room(at("a20")), at("a20"));
        assert_eq!(end(&project, false, &held("c12"), "b12"), None);
    }

    #[test]
    fn what_goes_to_a_pin_of_a_nano_goes_in_a_free_hole_of_its_column() {
        let nano = protobench_project::Board::named("nano").unwrap();
        let project = Project::empty("Nano", "main.c").on(nano);
        let pin = |name: &str| on(terminal(nano.seat(at(name)).unwrap()));
        // The nearest one that is not under the board.
        assert_eq!(end(&project, false, &pin("D5"), "a20"), Some(lands("h8")));
        assert_eq!(end(&project, false, &pin("A0"), "a20"), Some(lands("b4")));
        // A part held over the board lands beside it, or not at all.
        let (legs, blocked) = landing(&project, false, *RESISTOR, &over(&["b5", "b9"]), None);
        assert_eq!((legs[0].as_str(), blocked), ("b5", None));
        // Not where RST is, which does nothing here and still is in its hole.
        let (legs, _) = landing(&project, false, *LED, &over(&["b12", "b13"]), None);
        assert_eq!(legs, ["b11", "b12"]);
        let (_, blocked) = landing(&project, true, *RESISTOR, &over(&["d6", "d10"]), None);
        assert!(matches!(
            blocked,
            Some(Blocked::Refused(Refusal::UnderBoard(_)))
        ));
        // And there are no headers to go in where an Uno would be.
        let scene = Scene::new(&project);
        let snap = Snap {
            project: &project,
            scene: &scene,
            is_free: false,
        };
        assert_eq!(snap.part(*LED, &over(&["D9", "D8"]), 0, None), None);
    }
}
