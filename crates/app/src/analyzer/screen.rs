//! The traces, one over the other on one axis of time, what was said under
//! the lines it was said on, and the hand that moves it all.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Painter, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use protobench_instruments::{Item, Level, Line, Names, hertz, rows, time};

use super::tape::{Analyzer, signed, unsigned};
use crate::{
    scope::color,
    text::tr,
    theme::{self, Tokens},
};

/// How tall the axis is, a line at the least and at the most, and what was
/// said on a bus, for each way it goes.
const AXIS: f32 = 22.0;
const LINE: [f32; 2] = [26.0, 54.0];
const SAID: f32 = 20.0;
/// How near a cursor a hand takes it, and an edge takes a cursor, in points.
const NEAR: f32 = 12.0;
const SNAPS: f32 = 8.0;
/// How far a turn of the wheel makes the time twice as long.
const DOUBLES: f32 = 240.0;
/// How far apart what is written on the axis is, at the least.
const APART: f64 = 104.0;

/// Where an instant is on the screen.
#[derive(Debug, Clone, Copy)]
struct Axis {
    left: f32,
    wide: f32,
    start: i64,
    span: u64,
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
impl Axis {
    fn x(self, at: u64) -> f32 {
        let part = (signed(at) - self.start) as f64 / self.span as f64;
        self.left + (part * f64::from(self.wide)) as f32
    }

    fn at(self, x: f32) -> i64 {
        let part = f64::from((x - self.left) / self.wide);
        self.start + (part * self.span as f64) as i64
    }

    fn end(self) -> i64 {
        self.start.saturating_add(signed(self.span))
    }

    /// How long a part of the screen that wide is.
    #[allow(clippy::cast_sign_loss)]
    fn long(self, wide: f32) -> u64 {
        (f64::from(wide / self.wide) * self.span as f64) as u64
    }

    /// The first instant past the point something is on: nothing nearer to it
    /// is seen apart.
    fn past(self, x: f32) -> u64 {
        unsigned(self.at(x.floor() + 1.0)).max(1)
    }
}

/// What is on the screen, from its top: a line, or one way of a bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Strip {
    Line(usize),
    Said { bus: usize, lane: usize },
}

impl Analyzer {
    /// What there is to draw, each bus under the last of its lines.
    fn strips(&self) -> Vec<Strip> {
        let mut strips = Vec::new();
        let last = |bus: usize| {
            let lines = self.buses[bus].lines.iter().flatten();
            let places = lines.filter_map(|at| self.lines.iter().position(|line| line == at));
            places.max()
        };
        for line in 0..self.lines.len() {
            strips.push(Strip::Line(line));
            for bus in (0..self.buses.len()).filter(|bus| last(*bus) == Some(line)) {
                strips.push(Strip::Said { bus, lane: 0 });
                // The other way of SPI.
                if self.buses[bus].kind == super::tape::Kind::Spi
                    && self.buses[bus].lines.get(2).copied().flatten().is_some()
                {
                    strips.push(Strip::Said { bus, lane: 1 });
                }
            }
        }
        strips
    }

    /// Draws all of it. The names stand at the left, `names` wide. Answers
    /// which line is under the hand, and when.
    pub(super) fn screen(&mut self, ui: &mut Ui, size: Vec2, names: f32) -> Option<(usize, u64)> {
        let t = theme::of(ui);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let plot = Rect::from_min_max(pos2(rect.left() + names, rect.top()), rect.max);
        let response = ui.interact(plot, Id::unique("analyzer traces"), Sense::click_and_drag());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Image, true, tr("Traces", "Traços"))
        });
        let strips = self.strips();
        #[allow(clippy::cast_precision_loss)]
        let (lines, said) = (
            self.lines.len().max(1) as f32,
            (strips.len() - self.lines.len()) as f32,
        );
        let room = rect.height() - AXIS;
        let [least, most] = LINE;
        let line = ((room - said * SAID) / lines).clamp(least, most);
        let over = (lines * line + said * SAID - room).max(0.0);
        self.hand(ui, &response, plot, over);
        let axis = Axis {
            left: plot.left(),
            wide: plot.width(),
            start: self.start,
            span: self.span.max(1),
        };

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 10.0, t.inset);
        let within = painter.with_clip_rect(plot);
        ruler(&within, axis, plot, t);
        painter.hline(rect.x_range(), rect.top() + AXIS, Stroke::new(1.0, t.rule));
        let body = Rect::from_min_max(pos2(rect.left(), rect.top() + AXIS), rect.max);
        let all = painter.with_clip_rect(body);
        let traces = within.with_clip_rect(body.intersect(plot));
        let hand = response.hover_pos();
        let mut under = None;
        let mut top = body.top() - self.down;
        for strip in strips {
            let tall = match strip {
                Strip::Line(_) => line,
                Strip::Said { .. } => SAID,
            };
            let lane = Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), tall));
            top += tall;
            if !lane.intersects(body) {
                continue;
            }
            let held = Rect::from_min_size(lane.min, vec2(names, tall));
            let drawn = Rect::from_min_max(pos2(plot.left(), lane.top()), lane.max);
            match strip {
                Strip::Line(n) => {
                    if let Some(at) = hand.filter(|at| drawn.contains(*at)) {
                        under = Some((n, unsigned(axis.at(at.x))));
                    }
                    all.hline(lane.x_range(), lane.bottom(), Stroke::new(1.0, t.rule));
                    self.line_at(&all, &traces, axis, (n, held, drawn), t);
                }
                Strip::Said { bus, lane } => {
                    let heard = self.heard.get(bus);
                    let name = match lane {
                        0 => self.buses[bus].kind.name(),
                        _ => "MISO",
                    };
                    let at = held.left_center() + vec2(10.0, 0.0);
                    all.with_clip_rect(held.intersect(body)).text(
                        at,
                        Align2::LEFT_CENTER,
                        name,
                        theme::medium(10.5),
                        t.ink_dim,
                    );
                    if let Some(heard) = heard
                        && let Some(decoded) = &heard.decoded
                    {
                        boxes(&traces, axis, drawn, decoded.items(), lane, &heard.names, t);
                    }
                }
            }
        }
        painter.vline(plot.left(), rect.y_range(), Stroke::new(1.0, t.rule_strong));
        self.marks(&within, axis, plot, t);
        painter.rect_stroke(rect, 10.0, Stroke::new(1.0, t.rule), StrokeKind::Inside);
        under
    }

    /// One of the lines, its name, and what it did between the cursors.
    fn line_at(
        &self,
        names: &Painter,
        traces: &Painter,
        axis: Axis,
        (n, held, drawn): (usize, Rect, Rect),
        t: Tokens,
    ) {
        let Some(capture) = self.tape.capture() else {
            return;
        };
        let (Some(name), Some(line)) = (capture.names().get(n), capture.lines().get(n)) else {
            return;
        };
        let ink = color(t, n);
        let inside = names.with_clip_rect(held.intersect(names.clip_rect()));
        inside.circle_filled(held.left_center() + vec2(12.0, 0.0), 3.5, ink);
        let at = held.left_center() + vec2(21.0, 0.0);
        inside.text(at, Align2::LEFT_CENTER, name, theme::medium(12.0), t.ink);
        let room = drawn.shrink2(vec2(0.0, (drawn.height() * 0.2).clamp(5.0, 11.0)));
        trace(traces, axis, room, line, ink, t.ink_faint);
        let Some([one, other]) = self.cursors else {
            return;
        };
        let measure = line.measure(one, other);
        let edges = measure.rises + measure.falls;
        if edges == 0 {
            return;
        }
        let pace = measure.hertz().map(hertz);
        let duty = measure.duty().map(|duty| format!("{:.1}%", duty * 100.0));
        let told = [Some(format!("{edges}×")), pace, duty];
        let told = told.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let text = traces.layout_no_wrap(told, FontId::monospace(10.5), t.ink);
        let size = text.size() + vec2(10.0, 4.0);
        let place = Rect::from_min_size(drawn.right_top() + vec2(-size.x - 5.0, 3.0), size);
        traces.rect_filled(place, 5.0, t.surface.gamma_multiply(0.9));
        traces.galley(place.min + vec2(5.0, 2.0), text, t.ink);
    }

    /// A drag slides the picture or moves a cursor; the wheel and two fingers
    /// change how much time is on the screen.
    fn hand(&mut self, ui: &Ui, response: &egui::Response, plot: Rect, over: f32) {
        let axis = Axis {
            left: plot.left(),
            wide: plot.width(),
            start: self.start,
            span: self.span.max(1),
        };
        let near = |at: Pos2, cursors: [u64; 2]| {
            let far = cursors.map(|cursor| (axis.x(cursor) - at.x).abs());
            let nearest = usize::from(far[1] < far[0]);
            (far[nearest] < NEAR).then_some(nearest)
        };
        let is_over = response.hover_pos().zip(self.cursors);
        let is_over = is_over.is_some_and(|(at, cursors)| near(at, cursors).is_some());
        if is_over || self.grabbed.is_some() {
            ui.set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if response.drag_started() {
            let from = ui.input(|i| i.pointer.press_origin());
            let taken = from.zip(self.cursors);
            self.grabbed = taken.and_then(|(at, cursors)| near(at, cursors));
        }
        let moved = response.drag_delta();
        if !response.dragged() {
            self.grabbed = None;
        } else if let Some(grabbed) = self.grabbed {
            if let Some(at) = response.interact_pointer_pos() {
                let x = at.x.clamp(plot.left(), plot.right());
                let to = self.snapped(unsigned(axis.at(x)), axis.long(SNAPS));
                if let Some(cursors) = &mut self.cursors {
                    cursors[grabbed] = to;
                }
            }
        } else {
            if moved.x != 0.0 {
                self.follows = false;
                self.start = axis.at(plot.left() - moved.x);
            }
            self.down -= moved.y;
        }
        if let Some(at) = response.hover_pos() {
            let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
            if wheel.x != 0.0 {
                self.follows = false;
                self.start = axis.at(plot.left() - wheel.x);
            }
            let times = 2.0_f64.powf(f64::from(-wheel.y / DOUBLES)) / f64::from(pinch);
            if (times - 1.0).abs() > 1e-6 {
                self.zoom(times, Some(axis.at(at.x)));
            }
        }
        self.down = self.down.clamp(0.0, over);
    }

    /// Where what was waited for came, the cursors, and the time between them.
    fn marks(&self, painter: &Painter, axis: Axis, plot: Rect, t: Tokens) {
        if let Some(found) = self.found {
            let x = axis.x(found);
            let soft = Stroke::new(1.0, t.accent.gamma_multiply(0.7));
            painter.vline(x, plot.y_range(), soft);
            let top = pos2(x, plot.top());
            let mark = [(-5.0, 0.0), (5.0, 0.0), (0.0, 7.0)];
            let mark = mark.map(|(x, y)| top + vec2(x, y)).to_vec();
            painter.add(Shape::convex_polygon(mark, t.accent, Stroke::NONE));
        }
        let Some(cursors) = self.cursors else { return };
        let ink = if t.dark {
            Color32::BLACK
        } else {
            Color32::WHITE
        };
        for (at, name) in cursors.into_iter().zip(["A", "B"]) {
            let x = axis.x(at);
            let ends = [pos2(x, plot.top()), pos2(x, plot.bottom())];
            painter.add(Shape::dashed_line(&ends, Stroke::new(1.2, t.ink), 4.0, 3.0));
            let tab = Rect::from_center_size(pos2(x, plot.bottom() - 9.0), vec2(15.0, 15.0));
            painter.rect_filled(tab, 4.0, t.ink);
            let center = Align2::CENTER_CENTER;
            painter.text(tab.center(), center, name, theme::bold(10.0), ink);
        }
    }

    /// What is under the hand: which line, and the pulse that is there.
    pub(super) fn pulse_at(&self, line: usize, at: u64) -> Option<(Level, u64)> {
        let line = self.tape.capture()?.lines().get(line)?;
        if at < line.from() || at > line.until() {
            return None;
        }
        let edges = line.edges();
        let next = edges.partition_point(|edge| edge.at <= at);
        let from = next.checked_sub(1).map_or(line.from(), |n| edges[n].at);
        let to = edges.get(next).map_or(line.until(), |edge| edge.at);
        Some((line.level(at), to - from))
    }
}

/// The time, along the top.
fn ruler(painter: &Painter, axis: Axis, plot: Rect, t: Tokens) {
    let step = step(axis);
    let font = FontId::monospace(10.0);
    for (at, text, is_whole) in instants(axis, step) {
        let x = axis.x(at);
        let is_round = at.is_multiple_of(step * 10);
        let ink = if is_round { t.rule_strong } else { t.rule };
        painter.vline(x, plot.y_range(), Stroke::new(1.0, ink));
        let ink = if is_whole { t.ink_dim } else { t.ink_faint };
        let place = pos2(x + 4.0, plot.top() + AXIS / 2.0);
        painter.text(place, Align2::LEFT_CENTER, text, font.clone(), ink);
    }
}

/// What the axis says, and where: the whole instant at the first line and
/// where it is round, and in between how long after the last one that is
/// whole, which is there to be read.
fn instants(axis: Axis, step: u64) -> Vec<(u64, String, bool)> {
    let first = unsigned(axis.start).div_ceil(step) * step;
    let mut last = first;
    let mut told = Vec::new();
    let mut at = first;
    while signed(at) < axis.end() {
        let is_whole = at == first || at.is_multiple_of(step * 10);
        let text = if is_whole {
            last = at;
            whole(at)
        } else {
            format!("+{}", time(at - last))
        };
        told.push((at, text, is_whole));
        at += step;
    }
    told
}

/// How long it is from one line of the axis to the next: 1, 2 or 5 of
/// something round.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn step(axis: Axis) -> u64 {
    let least = axis.span as f64 * APART / f64::from(axis.wide).max(1.0);
    let scale = 10.0_f64.powf(least.max(1.0).log10().floor());
    let times = [1.0, 2.0, 5.0, 10.0];
    let times = times.into_iter().find(|times| times * scale >= least);
    ((times.unwrap_or(10.0) * scale).round() as u64).max(1)
}

/// An instant with every digit that says something, in the largest unit it
/// has one of: `50.1 ms`.
fn whole(at: u64) -> String {
    let scales = [
        (1_000_000_000_000, 12, "s"),
        (1_000_000_000, 9, "ms"),
        (1_000_000, 6, "µs"),
        (1_000, 3, "ns"),
    ];
    let fits = scales.into_iter().find(|(scale, ..)| at >= *scale);
    let Some((scale, digits, unit)) = fits else {
        return if at == 0 {
            "0 s".to_owned()
        } else {
            format!("{at} ps")
        };
    };
    let rest = format!("{:0digits$}", at % scale);
    let rest = rest.trim_end_matches('0');
    let point = if rest.is_empty() { "" } else { "." };
    format!("{}{point}{rest} {unit}", at / scale)
}

/// A line of high, low, and nothing that holds it. What is too near to be
/// seen apart is one upright line.
fn trace(painter: &Painter, axis: Axis, room: Rect, line: &Line, ink: Color32, faint: Color32) {
    let from = line.from().max(unsigned(axis.start));
    let to = line.until().min(unsigned(axis.end()));
    if from >= to {
        return;
    }
    let y = |level: Level| match level {
        Level::High => room.top(),
        Level::Low => room.bottom(),
        Level::Open => room.center().y,
    };
    let mut level = line.level(from);
    let mut x = axis.x(from);
    let mut points = vec![pos2(x, y(level))];
    let mut left = line.between(from + 1, to);
    let flat = |from: f32, to: f32| {
        let ends = [pos2(from, room.center().y), pos2(to, room.center().y)];
        painter.add(Shape::dashed_line(&ends, Stroke::new(1.2, faint), 3.0, 3.0));
    };
    let stroke = Stroke::new(1.5, ink);
    let put = |points: &mut Vec<Pos2>| {
        if points.len() > 1 {
            painter.add(Shape::line(std::mem::take(points), stroke));
        }
        points.clear();
    };
    while let Some(edge) = left.first() {
        let next = axis.x(edge.at);
        if level == Level::Open {
            // Nothing holds it: that is no level to draw a line at.
            put(&mut points);
            flat(x, next);
        } else {
            points.push(pos2(next, y(level)));
        }
        let past = axis.past(next);
        let count = left.partition_point(|edge| edge.at < past).max(1);
        if count > 1 {
            points.push(pos2(next, room.top()));
            points.push(pos2(next, room.bottom()));
        }
        level = left[count - 1].to;
        points.push(pos2(next, y(level)));
        left = &left[count..];
        x = next;
    }
    let end = axis.x(to);
    if level == Level::Open {
        put(&mut points);
        flat(x, end);
    } else {
        points.push(pos2(end, y(level)));
        put(&mut points);
    }
}

/// What was said, each thing from when to when it was, in words where there
/// is room for them.
fn boxes(
    painter: &Painter,
    axis: Axis,
    row: Rect,
    items: &[Item],
    lane: usize,
    names: &Names,
    t: Tokens,
) {
    let font = FontId::monospace(10.0);
    let row = row.shrink2(vec2(0.0, 2.0));
    let (start, end) = (unsigned(axis.start), unsigned(axis.end()));
    let mut left = &items[items.partition_point(|item| item.to < start)..];
    while let Some(item) = left.first() {
        if item.from > end {
            break;
        }
        left = &left[1..];
        if item.lane != lane {
            continue;
        }
        let ink = if item.fault.is_some() {
            t.danger
        } else {
            t.accent
        };
        let (from, to) = (axis.x(item.from), axis.x(item.to));
        let place = Rect::from_min_max(
            pos2(from.max(row.left() - 6.0), row.top()),
            pos2(to.min(row.right() + 6.0).max(from + 1.5), row.bottom()),
        );
        let round = CornerRadius::same(if place.width() > 8.0 { 4 } else { 0 });
        painter.rect_filled(place, round, ink.gamma_multiply(0.24));
        if place.width() > 4.0 {
            let edge = Stroke::new(1.0, ink);
            painter.rect_stroke(place, round, edge, StrokeKind::Inside);
        } else {
            // All that ends on the same point is this one.
            let past = axis.past(to);
            let same = left.partition_point(|item| item.to < past);
            let wrong = left[..same].iter().any(|item| item.fault.is_some());
            if wrong {
                painter.rect_filled(place, 0.0, t.danger);
            }
            left = &left[same..];
            continue;
        }
        if place.width() < 14.0 {
            continue;
        }
        let text = rows(std::slice::from_ref(item), names).pop();
        let text = text.map(|row| row.text).unwrap_or_default();
        let text = painter.layout_no_wrap(text, font.clone(), t.ink);
        if text.size().x + 6.0 <= place.width() {
            painter.galley(place.center() - text.size() / 2.0, text, t.ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_axis_is_told_in_round_steps_however_near_it_is_looked_at() {
        for span in [1_000, 37_000, 4_000_000, 999_999_999, 600_000_000_000_000] {
            let axis = Axis {
                left: 0.0,
                wide: 1_000.0,
                start: 0,
                span,
            };
            let step = step(axis);
            let digits = step.to_string();
            let first = digits.trim_end_matches('0');
            assert!(["1", "2", "5"].contains(&first), "{span}: {step}");
            let count = span / step;
            assert!((4..=11).contains(&count), "{span}: {count} of {step}");
        }
        // From 51.18 ms, which is not round: what comes after it is told from
        // what is written there.
        let axis = Axis {
            left: 0.0,
            wide: 1_000.0,
            start: 51_180_000_000,
            span: 400_000_000,
        };
        let told = instants(axis, 50_000_000);
        let told: Vec<&str> = told.iter().map(|(_, text, _)| text.as_str()).collect();
        let whole_ones = ["51.2 ms", "51.5 ms"];
        assert_eq!([told[0], told[6]], whole_ones);
        assert_eq!([told[1], told[2], told[7]], ["+50 µs", "+100 µs", "+50 µs"]);
        assert_eq!(whole(50_100_000_000), "50.1 ms");
        assert_eq!(whole(2_000_000_000_000), "2 s");
        assert_eq!(whole(1_000_000_000_007), "1.000000000007 s");
        assert_eq!(whole(0), "0 s");
    }
}
