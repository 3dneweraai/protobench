//! The names of all the pins of what is selected, at once: around it, each
//! tied to its point by a line, where none of them covers another.
//!
//! The points go in one row, or in two on both sides of what they are of, and
//! each name goes out of it on the side of its point. In a row the names keep
//! the order of the points, so that no two lines cross, and each is as near
//! to its point as the others let it be.

use std::sync::Arc;

use eframe::egui::{
    Color32, Galley, Key, Modifiers, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use protobench_project::Terminal;
use protobench_view::{Body, Thing};

use crate::{
    app::{App, NARROW},
    explain::pin_name,
    feature::{Action, Feature, Section, Sign},
    select::select_a_part,
    text::tr,
    theme,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("callouts")
    .actions(ACTIONS)
    .shows(&[("the names of the pins", |app| app.names_pins)]);

const ACTIONS: &[Action] = &[Action::new(
    "pin names",
    Section::Selected,
    ["Names of its pins", "Nomes dos pinos"],
    "legs terminals pinout labels which leg show hide pernas terminais pinagem mostrar esconder \
     qual perna",
    Sign::Drawn(named_legs),
    |app, _| app.names_pins ^= true,
)
.key(Modifiers::NONE, Key::N)
.on(|app| app.names_pins)
.unless(|app| {
    let has_pins = app
        .asked
        .is_some_and(|thing| !app.pins_of(thing).is_empty());
    (!has_pins && !app.names_pins).then(select_a_part)
})
.at(15)];

/// The two rows of a part are farther apart than this, in millimeters.
const ROWS: f32 = 4.0;

/// The room between two names, and between them and what they are around.
const GAP: f32 = 3.0;
const AWAY: f32 = 12.0;

/// A point to be named: where it is, how large its name is, and in which of
/// the two rows it is.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Point {
    at: Pos2,
    size: Vec2,
    is_far: bool,
}

/// Where each name goes, in the order of the points, around `body` and inside
/// `room`.
fn around(points: &[Point], body: Rect, room: Rect) -> Vec<Rect> {
    let all = Rect::from_points(&points.iter().map(|point| point.at).collect::<Vec<_>>());
    let center = |is_far: bool| {
        let row = points.iter().filter(|point| point.is_far == is_far);
        let (sum, count) = row.fold((Vec2::ZERO, 0.0_f32), |(sum, count), point| {
            (sum + point.at.to_vec2(), count + 1.0)
        });
        (count > 0.0).then(|| sum / count)
    };
    // Two rows lie across the way from one to the other.
    let is_level = match (center(false), center(true)) {
        (Some(near), Some(far)) => (near - far).y.abs() >= (near - far).x.abs(),
        _ => all.width() >= all.height(),
    };
    let along = |at: Pos2| if is_level { at.x } else { at.y };
    let across = |at: Pos2| if is_level { at.y } else { at.x };
    let middle = |is_far: bool| center(is_far).map(|at| across(at.to_pos2()));
    // Of two rows, the one that is higher, or more to the left, goes that
    // way. One alone goes to the side it is on.
    let rows = (middle(false), middle(true));
    let goes_back = |is_far: bool| match rows {
        (Some(near), Some(far)) => (near < far) != is_far,
        (near, far) => near.or(far).unwrap_or_default() < across(body.center()),
    };
    let whole = body.union(all);
    let mut names = vec![Rect::NOTHING; points.len()];
    for back in [true, false] {
        let on_side = points.iter().enumerate();
        let mut row: Vec<(usize, &Point)> = on_side
            .filter(|(_, point)| goes_back(point.is_far) == back)
            .collect();
        row.sort_by(|a, b| along(a.1.at).total_cmp(&along(b.1.at)));
        let long = |size: Vec2| if is_level { size.x } else { size.y };
        let deep = |size: Vec2| if is_level { size.y } else { size.x };
        let (first, last) = (along(room.min), along(room.max));
        let total: f32 = row.iter().map(|(_, point)| long(point.size) + GAP).sum();
        let lines = lines(total, last - first);
        let step = row.iter().map(|(_, p)| deep(p.size)).fold(0.0, f32::max) + GAP;
        let mut out = AWAY;
        for line in 0..lines {
            let these: Vec<_> = row.iter().skip(line).step_by(lines).collect();
            let wanted = these.iter().map(|(_, p)| (along(p.at), long(p.size)));
            let places = apart(&wanted.collect::<Vec<_>>(), first, last);
            for ((n, point), place) in these.into_iter().zip(places) {
                let deep = deep(point.size);
                let across = if back {
                    (across(whole.min) - out - deep).max(across(room.min))
                } else {
                    (across(whole.max) + out).min(across(room.max) - deep)
                };
                let corner = if is_level {
                    pos2(place, across)
                } else {
                    pos2(across, place)
                };
                names[*n] = Rect::from_min_size(corner, point.size);
            }
            out += step;
        }
    }
    names
}

/// In how many lines names go that are so long together.
fn lines(total: f32, room: f32) -> usize {
    let mut lines = 1_u8;
    while f32::from(lines) * room < total && lines < 4 {
        lines += 1;
    }
    usize::from(lines)
}

/// Where names start on a line, each with the middle it would have and how
/// long it is: in their order, with room between them, moved as little as can
/// be, and from `first` to `last` when they all fit there.
pub(crate) fn apart(wanted: &[(f32, f32)], first: f32, last: f32) -> Vec<f32> {
    // With what goes before each one taken off, they only have not to go
    // back: those that would are joined in one group, at its mean.
    let mut before = 0.0;
    let mut offsets = Vec::with_capacity(wanted.len());
    let mut groups: Vec<(f32, f32)> = Vec::new();
    for (middle, long) in wanted {
        offsets.push(before);
        let mut group = (middle - long / 2.0 - before, 1.0);
        while let Some((sum, count)) = groups.last().copied() {
            if sum / count <= group.0 / group.1 {
                break;
            }
            groups.pop();
            group = (group.0 + sum, group.1 + count);
        }
        groups.push(group);
        before += long + GAP;
    }
    let most = (last - (before - GAP).max(0.0)).max(first);
    let mut starts = Vec::with_capacity(wanted.len());
    for (sum, count) in groups {
        let start = (sum / count).clamp(first, most);
        let mut left = count;
        while left > 0.5 {
            starts.push(start);
            left -= 1.0;
        }
    }
    starts.iter().zip(offsets).map(|(at, by)| at + by).collect()
}

/// Where the line from a point ends, at the name it is of.
fn end(name: Rect, at: Pos2) -> Pos2 {
    let near = at.clamp(name.min, name.max);
    let level = pos2(name.center().x, near.y);
    let upright = pos2(near.x, name.center().y);
    // At the middle of the side that looks at the point.
    let is_over = name.x_range().contains(at.x) && name.width() >= name.height();
    if is_over || (near.y - at.y).abs() >= (near.x - at.x).abs() {
        level
    } else {
        upright
    }
}

/// A part with a leg on each side, and a line from each to what it is called.
fn named_legs(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.4, ink);
    painter.rect_filled(Rect::from_min_max(at(-7.0, -3.0), at(-1.0, 3.0)), 1.0, ink);
    for (side, long) in [(-5.5, 7.0), (0.0, 5.0), (5.5, 7.0)] {
        painter.line_segment([at(-1.0, side * 0.4), at(1.5, side)], stroke);
        painter.line_segment([at(1.5, side), at(long, side)], stroke);
    }
}

/// Something to be named on the bench: its name, what is told of it after
/// that in smaller letters, and its point.
pub(crate) type Named = (String, Option<String>, glam::Vec3);

/// The text of a name, and of where that pin goes.
type Texts = (Arc<Galley>, Option<Arc<Galley>>);

/// Draws the names where they go, and the line from each to its point.
fn paint(ui: &Ui, points: &[Point], names: &[Rect], texts: Vec<Texts>) {
    let t = theme::of(ui);
    let painter = ui.painter();
    for (point, name) in points.iter().zip(names) {
        let line = [point.at, end(*name, point.at)];
        painter.line_segment(line, Stroke::new(3.0, t.surface));
        painter.line_segment(line, Stroke::new(1.3, t.accent));
        painter.circle_filled(point.at, 3.6, t.surface);
        painter.circle_filled(point.at, 2.4, t.accent);
    }
    for (name, (text, goes)) in names.iter().zip(texts) {
        let edge = Stroke::new(1.0, t.rule_strong);
        painter.rect(*name, 5.0, t.surface, edge, StrokeKind::Inside);
        let left = name.min + vec2(5.0, 2.0);
        let (after, down) = (text.size().x + 4.0, text.size().y);
        painter.galley(left, text, t.ink);
        if let Some(goes) = goes {
            let lower = down - goes.size().y - 0.5;
            painter.galley(left + vec2(after, lower), goes, t.ink_dim);
        }
    }
}

/// What is left of the bench by the panels over it.
fn free(whole: Rect, panels: &[Rect]) -> Rect {
    let mut room = whole;
    for panel in panels {
        let center = panel.center();
        if panel.height() > whole.height() * 0.5 && panel.width() < whole.width() * 0.5 {
            if center.x < whole.center().x {
                room.min.x = room.min.x.max(panel.max.x);
            } else {
                room.max.x = room.max.x.min(panel.min.x);
            }
        } else if panel.height() < whole.height() * 0.5 {
            if center.y < whole.top() + whole.height() * 0.2 {
                room.min.y = room.min.y.max(panel.max.y);
            } else if center.y > whole.bottom() - whole.height() * 0.4 {
                room.max.y = room.max.y.min(panel.min.y);
            }
        }
    }
    room.shrink(8.0)
}

impl App {
    /// The pins of something: what each is called, where it goes, and its
    /// point on the bench. Of the board, all it has.
    fn pins_of(&self, thing: Thing) -> Vec<(String, Option<Terminal>, glam::Vec3)> {
        let scene = &self.sim.scene;
        match thing {
            Thing::Part(n) => {
                let Some(part) = self.sim.opened.project.parts.get(n) else {
                    return Vec::new();
                };
                let names = part.kind.legs();
                let legs = part.legs.iter().enumerate().map(|(n, leg)| {
                    let name = match names.get(n) {
                        Some(&"-") => "−".to_owned(),
                        Some(&name) if !name.is_empty() => name.to_owned(),
                        _ => (n + 1).to_string(),
                    };
                    let goes = !matches!(leg, Terminal::Loose(_));
                    (name, goes.then_some(*leg), scene.place(*leg))
                });
                legs.collect()
            }
            Thing::Board => {
                let pins = scene.board_pins().filter_map(|(pin, at)| match pin {
                    Thing::Pin(pin) => Some((pin_name(pin), None, at)),
                    Thing::OtherPin(name) => {
                        let name = name.split(' ').next().unwrap_or(name);
                        Some((name.to_owned(), None, at))
                    }
                    _ => None,
                });
                pins.collect()
            }
            _ => Vec::new(),
        }
    }

    /// What has the names of all its pins around it now.
    pub(crate) fn named_around(&self) -> Option<Thing> {
        let is_quiet = self.carry.is_none() && self.several().is_empty();
        self.asked.filter(|_| self.names_pins && is_quiet)
    }

    /// Draws the names around what is selected. Answers the room they take.
    pub(crate) fn names_around(&self, ui: &Ui) -> Vec<Rect> {
        let Some(thing) = self.named_around() else {
            return Vec::new();
        };
        let pins = self.pins_of(thing);
        let Some(body) = self.sim.scene.body(thing).filter(|_| !pins.is_empty()) else {
            return Vec::new();
        };
        // Where it goes, where there is room for it.
        let is_narrow = ui.max_rect().width() < NARROW;
        let pins = pins.into_iter().map(|(name, goes, at)| {
            let goes = goes.filter(|_| !is_narrow).map(pin_name);
            (name, goes, at)
        });
        self.names_beside(ui, pins.collect(), body)
    }

    /// Draws names around `body`, each tied to its point, where none covers
    /// another. Answers the room they take.
    pub(crate) fn names_beside(&self, ui: &Ui, pins: Vec<Named>, body: Body) -> Vec<Rect> {
        if pins.is_empty() {
            return Vec::new();
        }
        let t = theme::of(ui);
        let whole = ui.max_rect();
        let is_narrow = whole.width() < NARROW;
        let project = self.projection(whole);
        // On which of its two rows each is, by where they are on the desk.
        let low = pins
            .iter()
            .fold(glam::Vec3::INFINITY, |low, pin| low.min(pin.2));
        let high = pins
            .iter()
            .fold(-glam::Vec3::INFINITY, |high, pin| high.max(pin.2));
        let (middle, wide) = ((low + high) / 2.0, high - low);
        let is_far = |at: glam::Vec3| {
            wide.x.min(wide.z) > ROWS
                && if wide.x < wide.z {
                    at.x < middle.x
                } else {
                    at.z < middle.z
                }
        };
        let large = if is_narrow { 11.0 } else { 12.0 };
        let mut points = Vec::with_capacity(pins.len());
        let mut texts = Vec::with_capacity(pins.len());
        for (name, goes, place) in pins {
            let Some((at, _)) = project(place) else {
                continue;
            };
            let line = |text, font, ink| ui.painter().layout_no_wrap(text, font, ink);
            let name = line(name, theme::bold(large), t.ink);
            let goes = goes.map(|goes| line(goes, theme::medium(large - 1.5), t.ink_dim));
            let more = goes.as_ref().map_or(0.0, |goes| goes.size().x + 4.0);
            points.push(Point {
                at,
                size: name.size() + vec2(more + 10.0, 4.0),
                is_far: is_far(place),
            });
            texts.push((name, goes));
        }
        let corners = (0..8_u8).filter_map(|n| {
            let pick = |bit: u8, low: f32, high: f32| if n >> bit & 1 == 0 { low } else { high };
            let corner = glam::Vec3::new(
                pick(0, body.min.x, body.max.x),
                pick(1, body.min.y, body.max.y),
                pick(2, body.min.z, body.max.z),
            );
            Some(project(corner)?.0)
        });
        let body = Rect::from_points(&corners.collect::<Vec<_>>());
        let room = free(whole, &self.panels);
        if !room.is_positive() || !room.intersects(body) {
            return Vec::new();
        }
        let names = around(&points, body, room);
        paint(ui, &points, &names, texts);
        names
    }

    /// The button of the inspector that shows them and puts them away.
    pub(crate) fn names_button(&mut self, ui: &mut Ui, side: f32) {
        let name = tr("Pin names (N)", "Nomes dos pinos (N)");
        if theme::drawn_button_of(ui, side, name, self.names_pins, named_legs).clicked() {
            self.names_pins ^= true;
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Theme;
    use egui_kittest::kittest::Queryable;
    use protobench_project::Project;

    use super::*;
    use crate::{
        app::tests::{picture, window},
        choose::tests::PHONE,
        together::tests::Window,
    };

    const ROOM: Rect = Rect {
        min: pos2(8.0, 8.0),
        max: pos2(382.0, 752.0),
    };

    fn point(x: f32, y: f32, long: f32, is_far: bool) -> Point {
        Point {
            at: pos2(x, y),
            size: vec2(long, 16.0),
            is_far,
        }
    }

    fn check(points: &[Point], body: Rect, room: Rect) -> Vec<Rect> {
        let names = around(points, body, room);
        assert_eq!(names.len(), points.len());
        for (n, name) in names.iter().enumerate() {
            assert!(room.expand(0.1).contains_rect(*name), "{name} in {room}");
            assert_eq!(name.size(), points[n].size);
            for other in &names[..n] {
                let common = name.intersect(*other);
                assert!(!common.is_positive(), "{name} over {other}");
            }
            for point in points {
                assert!(!name.contains(point.at), "{name} over a point");
            }
        }
        names
    }

    /// The sixteen legs of a chip, turned a little, that far apart.
    fn chip(from: Pos2, step: f32, tilt: f32) -> (Vec<Point>, Rect) {
        let mut points = Vec::new();
        for is_far in [false, true] {
            for n in 0..8_u8 {
                let x = f32::from(n) * step;
                let y = if is_far { 0.0 } else { step * 3.0 } + x * tilt;
                points.push(point(from.x + x, from.y + y, 34.0, is_far));
            }
        }
        let at: Vec<Pos2> = points.iter().map(|point| point.at).collect();
        (points, Rect::from_points(&at).shrink(2.0))
    }

    #[test]
    fn the_names_of_a_chip_cover_nothing_of_each_other() {
        for (from, step, tilt) in [
            (pos2(120.0, 300.0), 14.0, 0.0),
            (pos2(120.0, 300.0), 14.0, 0.4),
            (pos2(20.0, 200.0), 5.0, -0.3),
            (pos2(300.0, 500.0), 9.0, 0.2),
        ] {
            let (points, body) = chip(from, step, tilt);
            let names = check(&points, body, ROOM);
            // Those of the row behind are over it, and the others under it.
            for (point, name) in points.iter().zip(&names) {
                assert_eq!(name.center().y < body.center().y, point.is_far);
            }
            // In the order of the legs.
            assert!(names[..8].is_sorted_by(|a, b| a.min.x < b.min.x));
        }
    }

    #[test]
    fn one_row_goes_to_its_side_and_an_upright_one_beside() {
        let body = Rect::from_min_max(pos2(90.0, 100.0), pos2(150.0, 180.0));
        let row: Vec<Point> = [100.0, 110.0, 120.0]
            .map(|x| point(x, 190.0, 40.0, false))
            .to_vec();
        let names = check(&row, body, ROOM);
        assert!(names.iter().all(|name| name.min.y > 190.0));
        let upright: Vec<Point> = [100.0, 108.0, 116.0]
            .map(|y| point(160.0, y, 40.0, false))
            .to_vec();
        let names = check(&upright, body, ROOM);
        assert!(names.iter().all(|name| name.min.x > 160.0));
    }

    #[test]
    fn what_is_apart_already_stays_right_at_its_point() {
        let body = Rect::from_min_max(pos2(50.0, 100.0), pos2(350.0, 180.0));
        let row = [60.0, 200.0, 340.0].map(|x| point(x, 190.0, 40.0, false));
        let names = check(&row, body, ROOM);
        for (point, name) in row.iter().zip(names) {
            assert!((name.center().x - point.at.x).abs() < 0.01);
        }
    }

    #[test]
    fn what_does_not_fit_in_a_line_goes_in_two() {
        let body = Rect::from_min_max(pos2(100.0, 100.0), pos2(200.0, 180.0));
        let row: Vec<Point> = (0..10_u8)
            .map(|n| point(100.0 + f32::from(n) * 10.0, 190.0, 60.0, false))
            .collect();
        let names = check(&row, body, ROOM);
        let tops = names.iter().map(|name| name.min.y);
        let (low, high) = tops.fold((f32::MAX, 0.0_f32), |(low, high), y| {
            (low.min(y), high.max(y))
        });
        assert!(high > low);
        assert_eq!(around(&[], body, ROOM), []);
    }

    #[test]
    fn a_panel_leaves_the_rest_to_the_names() {
        let whole = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0));
        let list = Rect::from_min_size(pos2(10.0, 10.0), vec2(280.0, 680.0));
        let bar = Rect::from_min_size(pos2(300.0, 10.0), vec2(300.0, 40.0));
        let below = Rect::from_min_size(pos2(300.0, 500.0), vec2(690.0, 190.0));
        let left = free(whole, &[list, bar, below]);
        assert_eq!(
            left,
            Rect::from_min_max(pos2(298.0, 58.0), pos2(992.0, 492.0))
        );
        assert_eq!(free(whole, &[]), whole.shrink(8.0));
    }

    /// A window with that part of a project selected, and its names around it.
    fn named(size: Vec2, theme: Theme, project: &str, part: usize) -> Window {
        let mut harness = window(size, theme);
        harness.run_steps(3);
        harness.state_mut().swap(Project::read(project).unwrap());
        harness.run_steps(3);
        harness.state_mut().asked = Some(Thing::Part(part));
        harness.run_steps(2);
        harness.key_press(Key::N);
        harness.run_steps(20);
        harness
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn every_pin_of_a_part_is_named_at_once_in_3d_and_from_above() {
        let chips = include_str!("../../../examples/chaser/chaser.json");
        for (theme, light) in [(Theme::Dark, "night"), (Theme::Light, "day")] {
            for size in [vec2(1360.0, 860.0), vec2(1000.0, 700.0), PHONE] {
                let project = Project::read(chips).unwrap();
                let most = project.parts.iter().enumerate();
                let (part, _) = most.max_by_key(|(_, part)| part.legs.len()).unwrap();
                assert!(project.parts[part].legs.len() >= 14);
                let mut harness = named(size, theme, chips, part);
                assert!(harness.state().names_pins);
                assert_eq!(harness.state().named_around(), Some(Thing::Part(part)));
                picture(&mut harness, &format!("names-3d-{light}-{}.png", size.x));
                harness.key_press(Key::T);
                harness.run_steps(80);
                assert!(harness.state().camera.unwrap().is_from_above());
                picture(&mut harness, &format!("names-above-{light}-{}.png", size.x));
                harness.key_press(Key::N);
                harness.run_steps(2);
                assert_eq!(harness.state().named_around(), None);
            }
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_button_of_the_inspector_names_them_too() {
        let blink = include_str!("../../../examples/blink/blink.json");
        for (size, theme) in [(vec2(1360.0, 860.0), Theme::Light), (PHONE, Theme::Dark)] {
            let mut harness = named(size, theme, blink, 1);
            picture(&mut harness, &format!("names-button-{}.png", size.x));
            for is_named in [false, true] {
                let name = tr("Pin names (N)", "Nomes dos pinos (N)");
                harness.get_by_label(name).click();
                harness.run_steps(2);
                assert_eq!(harness.state().names_pins, is_named, "{size}");
            }
        }
    }

    #[test]
    fn a_line_ends_at_the_side_that_looks_at_the_point() {
        let name = Rect::from_min_size(pos2(100.0, 100.0), vec2(40.0, 16.0));
        assert_eq!(end(name, pos2(110.0, 60.0)), pos2(120.0, 100.0));
        assert_eq!(end(name, pos2(110.0, 160.0)), pos2(120.0, 116.0));
        assert_eq!(end(name, pos2(20.0, 108.0)), pos2(100.0, 108.0));
    }
}
