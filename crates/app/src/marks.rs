//! What is different between a version that is looked at and the bench as it
//! is now: marked on the bench, and line by line in the program.

use eframe::egui::{
    self, Align, Align2, Color32, Id, Layout, Pos2, Rect, RichText, ScrollArea, Sense, Shape,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};
use protobench_project::{Change, Edit, Side, Story, diff};
use protobench_view::{Body, Thing};

use crate::{
    Opened,
    app::{App, BAR, EDGE},
    projects::lines,
    sim::Sim,
    text::tr,
    theme::{self, Glass, Tokens, icon},
};

/// How many lines that did not change are told around one that did.
const AROUND: usize = 3;
/// How tall a line of a program is.
const TALL: f32 = 18.0;

/// What became of something since the version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sign {
    /// It came after.
    Added,
    /// It is there no more.
    Removed,
    /// It is there, and is not as it was.
    Changed,
}

/// Where a mark goes, over the desk.
#[derive(Debug, Clone, PartialEq)]
enum Spot {
    /// Around something.
    Around(Body),
    /// Along a wire.
    Along(Vec<glam::Vec3>),
}

/// A line of the program, or some that did not change and are not told.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Told {
    /// Its number in the version and now, what became of it, and its text.
    Line([Option<usize>; 2], Option<Sign>, String),
    /// So many that are the same.
    Alike(usize),
}

/// All that is different now.
#[derive(Debug)]
pub(crate) struct Marks {
    /// The bench as it was when this was worked out.
    of: Opened,
    all: Vec<(Sign, Spot)>,
    program: Vec<Told>,
    /// In words, for whoever cannot see the marks.
    story: Story,
}

/// The lines of two programs, without those that are far from any change.
fn told(was: &str, now: &str) -> Vec<Told> {
    let all_lines = diff(was, now);
    let is_same = |line: &Edit<'_>| matches!(line, Edit::Same(_));
    let changed = all_lines.iter().enumerate();
    let changed: Vec<usize> = changed
        .filter(|(_, line)| !is_same(line))
        .map(|(n, _)| n)
        .collect();
    let is_near = |n: usize| {
        // The first change that is not far behind is the nearest that counts.
        let next = changed.partition_point(|at| at + AROUND < n);
        changed.get(next).is_some_and(|at| *at <= n + AROUND)
    };
    let mut all = Vec::new();
    let (mut then, mut today) = (0, 0);
    for (n, line) in all_lines.iter().enumerate() {
        let (sign, text) = match line {
            Edit::Same(text) => (None, text),
            Edit::Added(text) => (Some(Sign::Added), text),
            Edit::Removed(text) => (Some(Sign::Removed), text),
        };
        then += usize::from(sign != Some(Sign::Added));
        today += usize::from(sign != Some(Sign::Removed));
        if is_near(n) {
            let numbers = [
                (sign != Some(Sign::Added)).then_some(then),
                (sign != Some(Sign::Removed)).then_some(today),
            ];
            // A tab would be drawn as nothing.
            all.push(Told::Line(numbers, sign, text.replace('\t', "    ")));
        } else if let Some(Told::Alike(count)) = all.last_mut() {
            *count += 1;
        } else {
            all.push(Told::Alike(1));
        }
    }
    if changed.is_empty() {
        all.clear();
    }
    all
}

impl Marks {
    /// What is different on the bench `now`, for whoever looks at `then`.
    pub(crate) fn new(then: (&Sim, Side<'_>), now: (&Sim, Side<'_>)) -> Self {
        let story = Story::between(then.1, now.1);
        let part = |sim: &Sim, id: &str| {
            let parts = &sim.opened.project.parts;
            let at = parts.iter().position(|part| part.id == id)?;
            sim.scene.body(Thing::Part(at)).map(Spot::Around)
        };
        let wire = |sim: &Sim, ends| {
            let wires = &sim.opened.project.wires;
            let at = wires.iter().position(|wire| wire.is_along(ends))?;
            let path = sim.scene.wire_path(at)?;
            let lift = glam::Vec3::Y * 0.3;
            Some(Spot::Along(path.iter().map(|at| *at + lift).collect()))
        };
        let (then, now) = (then.0, now.0);
        let mut all: Vec<(Sign, Spot)> = Vec::new();
        for change in &story.changes {
            let mark = match change {
                Change::Added(new) => (Sign::Added, part(now, &new.id)),
                Change::Removed(gone) => (Sign::Removed, part(then, &gone.id)),
                Change::Wired(new, _) => (Sign::Added, wire(now, [new.from, new.to])),
                Change::Unwired(gone, _) => (Sign::Removed, wire(then, [gone.from, gone.to])),
                Change::Recolored(new, _) => (Sign::Changed, wire(now, [new.from, new.to])),
                Change::Breadboard(is_there) => {
                    let (sign, sim) = if *is_there {
                        (Sign::Added, now)
                    } else {
                        (Sign::Removed, then)
                    };
                    let body = sim.scene.body(Thing::Breadboard);
                    (sign, body.map(Spot::Around))
                }
                other => {
                    let at = other.part().and_then(|same| part(then, &same.id));
                    (Sign::Changed, at)
                }
            };
            // One thing is marked once, however much of it changed.
            if let (sign, Some(spot)) = mark
                && !all.contains(&(sign, spot.clone()))
            {
                all.push((sign, spot));
            }
        }
        Self {
            of: now.opened.clone(),
            all,
            program: Vec::new(),
            story,
        }
    }

    /// With what became of the program, from what each was made from.
    pub(crate) fn with_code(mut self, was: Option<&str>, now: Option<&str>) -> Self {
        if let (Some(was), Some(now)) = (was, now) {
            self.program = told(was, now);
        }
        self
    }

    /// Whether this is what is different from that bench.
    pub(crate) fn is_of(&self, bench: &Opened) -> bool {
        self.of == *bench
    }

    pub(crate) fn has_code(&self) -> bool {
        !self.program.is_empty()
    }

    /// How many things have that mark.
    pub(crate) fn count(&self, sign: Sign) -> usize {
        self.all.iter().filter(|(other, _)| *other == sign).count()
    }

    /// All of it in words, one thing on each line.
    pub(crate) fn words(&self) -> String {
        self.story.told(tr).join("\n")
    }
}

impl Sign {
    pub(crate) const ALL: [Self; 3] = [Self::Added, Self::Removed, Self::Changed];

    fn ink(self, t: Tokens) -> Color32 {
        match self {
            Self::Added => t.ok,
            Self::Removed => t.danger,
            Self::Changed => t.warn,
        }
    }

    /// So many of them, for the legend.
    pub(crate) fn told(self, count: usize) -> String {
        let text = match (self, count) {
            (Self::Added, _) => tr("added since", "a mais agora"),
            (Self::Removed, _) => tr("gone since", "a menos agora"),
            (Self::Changed, 1) => tr("changed since", "mudou desde então"),
            (Self::Changed, _) => tr("changed since", "mudaram desde então"),
        };
        format!("{count} {text}")
    }

    /// The sign in its circle: a plus, a minus, or a wave.
    pub(crate) fn draw(self, painter: &egui::Painter, middle: Pos2, t: Tokens) {
        painter.circle_filled(middle, 8.5, t.surface);
        painter.circle_filled(middle, 7.5, self.ink(t));
        let ink = if t.dark { t.deep } else { Color32::WHITE };
        let stroke = Stroke::new(1.8, ink);
        let line = |from: Vec2, to: Vec2| {
            painter.line_segment([middle + from, middle + to], stroke);
        };
        match self {
            Self::Added => {
                line(vec2(-3.6, 0.0), vec2(3.6, 0.0));
                line(vec2(0.0, -3.6), vec2(0.0, 3.6));
            }
            Self::Removed => line(vec2(-3.6, 0.0), vec2(3.6, 0.0)),
            Self::Changed => {
                let wave = [
                    (-3.8, 0.9),
                    (-2.0, -1.1),
                    (0.0, 0.0),
                    (2.0, 1.1),
                    (3.8, -0.9),
                ];
                let wave = wave.map(|(x, y)| middle + vec2(x, y)).to_vec();
                painter.add(Shape::line(wave, stroke));
            }
        }
    }
}

impl App {
    /// The marks over the bench of the version that is in place, whose labels
    /// have `taken` that room.
    pub(crate) fn draw_marks(&self, ui: &Ui, marks: &Marks, taken: &[Rect]) {
        let t = theme::of(ui);
        let painter = ui.painter();
        let project = self.projection(ui.max_rect());
        // The signs go over every line.
        let mut signs = Vec::new();
        for (sign, spot) in &marks.all {
            let ink = sign.ink(t);
            match spot {
                Spot::Around(body) => {
                    let (min, max) = (body.min, body.max);
                    let corner = |n: usize| {
                        let pick = |bit: usize, min: f32, max: f32| {
                            if n & bit == 0 { min } else { max }
                        };
                        glam::Vec3::new(
                            pick(1, min.x, max.x),
                            pick(2, min.y, max.y),
                            pick(4, min.z, max.z),
                        )
                    };
                    let corners: Option<Vec<_>> = (0..8).map(|n| project(corner(n))).collect();
                    let Some(corners) = corners else {
                        // Some of it is behind whoever looks.
                        continue;
                    };
                    let corners: Vec<Pos2> = corners.into_iter().map(|(at, _)| at).collect();
                    let around = Rect::from_points(&corners).expand(4.0);
                    painter.rect_filled(around, 7.0, ink.gamma_multiply(0.12));
                    if *sign == Sign::Added {
                        // It is not on this bench: the line around it is open.
                        let edge = [
                            around.left_top(),
                            around.right_top(),
                            around.right_bottom(),
                            around.left_bottom(),
                            around.left_top(),
                        ];
                        let stroke = Stroke::new(1.8, ink);
                        painter.extend(Shape::dashed_line(&edge, stroke, 6.0, 4.0));
                    } else {
                        let stroke = Stroke::new(1.8, ink);
                        painter.rect_stroke(around, 7.0, stroke, StrokeKind::Middle);
                    }
                    signs.push((*sign, around.left_top()));
                }
                Spot::Along(path) => {
                    let path: Vec<(Pos2, f32)> =
                        path.iter().filter_map(|at| project(*at)).collect();
                    let Some((_, scale)) = path.get(path.len() / 2).copied() else {
                        continue;
                    };
                    let path: Vec<Pos2> = path.into_iter().map(|(at, _)| at).collect();
                    let Some(at) = clear_of(&path, taken) else {
                        continue;
                    };
                    let wide = (scale * 2.6).clamp(4.0, 12.0);
                    let glow = Stroke::new(wide, ink.gamma_multiply(0.35));
                    painter.add(Shape::line(path.clone(), glow));
                    let stroke = Stroke::new(1.8, ink);
                    if *sign == Sign::Added {
                        painter.extend(Shape::dashed_line(&path, stroke, 6.0, 4.0));
                    } else {
                        painter.add(Shape::line(path, stroke));
                    }
                    signs.push((*sign, at));
                }
            }
        }
        for (sign, at) in signs {
            sign.draw(painter, at, t);
        }
    }
}

/// Where on a wire its sign goes: in the middle, or as near to it as it covers
/// none of the labels. With no such place, in the middle.
fn clear_of(path: &[Pos2], taken: &[Rect]) -> Option<Pos2> {
    let clear = |at: &Pos2| {
        let sign = Rect::from_center_size(*at, Vec2::splat(19.0));
        taken.iter().all(|label| !label.intersects(sign))
    };
    let middle = path.len() / 2;
    let around = (0..=middle).flat_map(|far| [middle.checked_sub(far), middle.checked_add(far)]);
    let mut around = around.flatten().filter_map(|n| path.get(n));
    around
        .find(|at| clear(at))
        .or_else(|| path.get(middle))
        .copied()
}

/// Where the program goes, under what is `top` points tall: beside the bench
/// when there is room for that, and over the foot of it when there is not.
/// And whether it is beside it.
pub(crate) fn room_for_code(whole: Rect, top: f32) -> (Rect, bool) {
    // The clock keeps its place under it.
    let bottom = whole.bottom() - EDGE - BAR - 8.0;
    if whole.width() < 900.0 {
        let tall = (whole.height() * 0.42).min(bottom - whole.top() - top - 60.0);
        let min = pos2(whole.left() + EDGE, bottom - tall.max(120.0));
        let max = pos2(whole.right() - EDGE, bottom);
        return (Rect::from_min_max(min, max), false);
    }
    let wide = (whole.width() * 0.38).clamp(360.0, 560.0);
    let min = pos2(whole.right() - EDGE - wide, whole.top() + top);
    let max = pos2(whole.right() - EDGE, bottom);
    (Rect::from_min_max(min, max), true)
}

impl Marks {
    /// What became of the program since the version, line by line. Whether it
    /// was closed.
    pub(crate) fn show_code(&self, ui: &Ui, glass: Glass, room: Rect) -> bool {
        egui::Area::new(Id::unique("the program since the version"))
            .fixed_pos(room.min)
            .show(ui.ctx(), |ui| {
                let (rect, _) = ui.allocate_exact_size(room.size(), Sense::click_and_drag());
                glass.sheet(ui, rect, 14);
                let inside = rect.shrink2(vec2(14.0, 10.0));
                let head = Rect::from_min_size(inside.min, vec2(inside.width(), 34.0));
                let is_closed = Self::heading_of_code(ui, head);
                let body = Rect::from_min_max(pos2(inside.left(), head.bottom() + 6.0), inside.max);
                ui.scope_builder(UiBuilder::new().max_rect(body), |ui| self.code(ui));
                is_closed
            })
            .inner
    }

    /// What the marks mean, and how many there are of each. `is_plain` when
    /// they are not on the bench.
    pub(crate) fn legend(&self, ui: &mut Ui, is_plain: bool) {
        let t = theme::of(ui);
        let signs = Sign::ALL.map(|sign| (sign, self.count(sign)));
        for (sign, count) in signs.into_iter().filter(|(_, count)| *count > 0) {
            let ink = if is_plain { t.ink_dim } else { t.ink };
            let text = lines(ui, &sign.told(count), theme::regular(12.5), ink, (220.0, 1));
            let size = vec2(text.size().x + 22.0, 28.0);
            let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
            let label = text.text().to_owned();
            sign.draw(ui.painter(), rect.left_center() + vec2(9.0, 0.0), t);
            let at = pos2(rect.left() + 22.0, rect.center().y - text.size().y / 2.0);
            ui.painter().galley(at, text, ink);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &label));
            response.on_hover_text(self.words());
        }
    }

    /// Whether nothing at all is different.
    pub(crate) fn is_empty(&self) -> bool {
        self.story.is_empty() && !self.has_code()
    }

    fn heading_of_code(ui: &mut Ui, head: Rect) -> bool {
        let t = theme::of(ui);
        let layout = Layout::right_to_left(Align::Center);
        let head = UiBuilder::new().max_rect(head).layout(layout);
        let shown = ui.scope_builder(head, |ui| {
            let close = tr("Close the program", "Fechar o programa");
            let is_closed = theme::icon_button(ui, icon::CLOSE, close, false).clicked();
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let title = tr(
                    "The program, from then to now",
                    "O programa, de antes até agora",
                );
                let title = RichText::new(title).font(theme::bold(13.0)).color(t.ink);
                ui.add(egui::Label::new(title).truncate());
                let about = tr(
                    "Green came after, red is gone.",
                    "Em verde o que entrou, em vermelho o que saiu.",
                );
                let about = RichText::new(about).font(theme::regular(11.5));
                ui.add(egui::Label::new(about.color(t.ink_dim)).truncate());
            });
            is_closed
        });
        shown.inner
    }

    fn code(&self, ui: &mut Ui) {
        let t = theme::of(ui);
        let font = egui::FontId::monospace(12.0);
        let letter = ui
            .painter()
            .layout_no_wrap("0".repeat(10), font.clone(), t.ink)
            .size()
            .x
            / 10.0;
        let letters = |text: &str| u16::try_from(text.chars().count()).unwrap_or(u16::MAX);
        let longest = self.program.iter().map(|told| match told {
            Told::Line(_, _, text) => letters(text),
            Told::Alike(_) => 0,
        });
        let longest = f32::from(longest.max().unwrap_or(0)) * letter;
        // Two numbers and a sign go before the text.
        let before = 11.0 * letter;
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ScrollArea::both()
            .id_salt("the lines of the program since")
            .auto_shrink(false)
            .show_rows(ui, TALL, self.program.len(), |ui, rows| {
                let wide = (before + longest + 12.0).max(ui.available_width());
                for told in self.program.get(rows).unwrap_or_default() {
                    let (rect, response) = ui.allocate_exact_size(vec2(wide, TALL), Sense::hover());
                    let painter = ui.painter();
                    let left = Align2::LEFT_CENTER;
                    let at = |x: f32| pos2(rect.left() + x, rect.center().y);
                    match told {
                        Told::Alike(count) => {
                            let alike = if *count == 1 {
                                tr("line that is the same", "linha igual")
                            } else {
                                tr("lines that are the same", "linhas iguais")
                            };
                            let text = format!("{count} {alike}");
                            painter.rect_filled(rect, 0.0, t.inset);
                            let font = theme::regular(11.5);
                            painter.text(at(before), left, &text, font, t.ink_dim);
                            response.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::Label, true, &text)
                            });
                        }
                        Told::Line([then, now], sign, text) => {
                            if let Some(sign) = sign {
                                painter.rect_filled(rect, 0.0, sign.ink(t).gamma_multiply(0.16));
                            }
                            let number =
                                |n: &Option<usize>| n.map_or_else(String::new, |n| n.to_string());
                            let right = Align2::RIGHT_CENTER;
                            for (n, x) in [(then, 4.0), (now, 8.5)] {
                                let x = x * letter;
                                painter.text(at(x), right, number(n), font.clone(), t.ink_faint);
                            }
                            let mark = match sign {
                                Some(Sign::Added) => "+",
                                Some(Sign::Removed) => "-",
                                _ => " ",
                            };
                            let ink = sign.map_or(t.ink_dim, |sign| sign.ink(t));
                            painter.text(at(9.3 * letter), left, mark, font.clone(), ink);
                            let ink = if sign.is_some() { t.ink } else { t.ink_dim };
                            painter.text(at(before), left, text, font.clone(), ink);
                            response.widget_info(|| {
                                let label = format!("{mark} {text}");
                                egui::WidgetInfo::labeled(egui::Role::Label, true, label)
                            });
                        }
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use protobench_project::Kind;

    use super::*;

    fn sim(change: impl FnOnce(&mut protobench_project::Project)) -> Sim {
        let mut opened = Opened::blink().unwrap();
        change(&mut opened.project);
        Sim::new(opened).unwrap()
    }

    fn between(then: &Sim, now: &Sim) -> Marks {
        fn side(sim: &Sim) -> Side<'_> {
            Side {
                project: &sim.opened.project,
                program: &sim.opened.program,
                source: None,
            }
        }
        Marks::new((then, side(then)), (now, side(now)))
    }

    #[test]
    fn the_sign_of_a_wire_covers_no_label() {
        let path: Vec<Pos2> = (0_u8..=20)
            .map(|n| pos2(f32::from(n) * 10.0, 50.0))
            .collect();
        assert_eq!(clear_of(&path, &[]), Some(pos2(100.0, 50.0)));
        let label = Rect::from_center_size(pos2(100.0, 50.0), vec2(40.0, 20.0));
        let at = clear_of(&path, &[label]).unwrap();
        let sign = Rect::from_center_size(at, Vec2::splat(17.0));
        assert!(!label.intersects(sign), "{at:?}");
        assert!((at.x - 100.0).abs() < 50.0, "{at:?}");
        // With no room on all of it, it is still marked.
        let all = Rect::from_min_max(pos2(-50.0, 0.0), pos2(300.0, 100.0));
        assert_eq!(clear_of(&path, &[all]), Some(pos2(100.0, 50.0)));
        assert_eq!(clear_of(&[], &[]), None);
    }

    #[test]
    fn what_came_what_went_and_what_changed_have_each_their_mark() {
        let then = sim(|_| {});
        let now = sim(|project| {
            project.parts[0].kind = Kind::ours("resistor").with("ohms", 1_000.0);
            project.parts[0].name = Some("limits it".to_owned());
            project.wires.pop();
            let legs = project.loose(2);
            project.add_part(Kind::ours("button"), legs);
        });
        let marks = between(&then, &now);
        assert_eq!(Sign::ALL.map(|sign| marks.count(sign)), [1, 1, 1]);
        assert!(marks.is_of(&now.opened) && !marks.is_of(&then.opened));
        // What came is where it is now, and what changed where it was.
        let last = now.opened.project.parts.len() - 1;
        let new = now.scene.body(Thing::Part(last)).unwrap();
        assert!(marks.all.contains(&(Sign::Added, Spot::Around(new))));
        let old = then.scene.body(Thing::Part(0)).unwrap();
        assert!(marks.all.contains(&(Sign::Changed, Spot::Around(old))));
        assert!(marks.words().contains("R1"));
        // The other way around, what came is what went.
        let back = between(&now, &then);
        assert_eq!(Sign::ALL.map(|sign| back.count(sign)), [1, 1, 1]);
        assert_eq!(between(&then, &then).all, []);
    }

    #[test]
    fn the_program_is_told_around_what_changed_in_it() {
        let was: Vec<String> = (1..=30).map(|n| format!("line {n}")).collect();
        let mut now = was.clone();
        now[14] = "\tanother".to_owned();
        now.push("last".to_owned());
        let told = told(&was.join("\n"), &now.join("\n"));
        let line = |then, today, sign, text: &str| Told::Line([then, today], sign, text.to_owned());
        assert_eq!(told[0], Told::Alike(11));
        assert_eq!(told[1], line(Some(12), Some(12), None, "line 12"));
        assert_eq!(
            told[4],
            line(Some(15), None, Some(Sign::Removed), "line 15")
        );
        let another = line(None, Some(15), Some(Sign::Added), "    another");
        assert_eq!(told[5], another);
        assert_eq!(told[8], line(Some(18), Some(18), None, "line 18"));
        assert_eq!(told[9], Told::Alike(9));
        let last = line(None, Some(31), Some(Sign::Added), "last");
        assert_eq!(told.last(), Some(&last));
        assert_eq!(told.len(), 14);
        // With nothing changed there is nothing to tell.
        assert_eq!(super::told("a\nb", "a\nb"), []);
    }
}
