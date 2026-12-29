//! The screen of the scope: the traces, what the bus said under them, and
//! the hand that moves it all.

use super::{
    ACROSS, Align2, App, Color32, CursorIcon, FontId, Item, Line, Painter, Pos2, Rect, Sense,
    Shape, State, Stroke, StrokeKind, Tokens, Trace, Ui, Vec2, color, hertz, name_of, pos2,
    seconds, secs, signed, theme, unsigned, vec2,
};
use crate::{decode::What, text::tr};
use eframe::egui::{Align, CornerRadius, Id};

/// How tall what a bus said is, for each way it goes.
const BOX: f32 = 17.0;
/// How near a cursor a hand takes it, and an edge takes a cursor, in points.
const NEAR: f32 = 12.0;
const SNAPS: f32 = 7.0;
/// How much of a turn of the wheel is a step of the time base.
const NOTCH: f32 = 40.0;

/// Where an instant is on the screen.
#[derive(Clone, Copy)]
struct Axis {
    left: f32,
    wide: f32,
    start: i64,
    span: u64,
}

impl Axis {
    #[allow(clippy::cast_possible_truncation)]
    fn x(self, at: i64) -> f32 {
        let part = secs(at - self.start) / secs(signed(self.span));
        self.left + (part * f64::from(self.wide)) as f32
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn at(self, x: f32) -> i64 {
        let part = f64::from((x - self.left) / self.wide);
        self.start + (part * self.span as f64) as i64
    }

    fn end(self) -> i64 {
        self.start + signed(self.span)
    }

    /// The half of a point something falls on: finer is not seen.
    #[allow(clippy::cast_possible_truncation)]
    fn column(self, at: u64) -> i32 {
        ((self.x(signed(at)) - self.left) * 2.0).floor() as i32
    }
}

impl App {
    pub(super) fn screen(&mut self, ui: &mut Ui, size: Vec2) {
        let t = theme::of(ui);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let response = ui.interact(rect, Id::unique("traces"), Sense::click_and_drag());
        let name = tr("Traces", "Traços");
        response.widget_info(|| {
            eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Image, true, name)
        });
        self.hand(ui, &response, rect);
        let axis = self.axis(rect);

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 8.0, t.inset);
        for n in 1..ACROSS {
            #[allow(clippy::cast_precision_loss)]
            let x = rect.left() + rect.width() * n as f32 / ACROSS as f32;
            painter.vline(x, rect.y_range(), Stroke::new(1.0, t.rule));
        }
        let ways = self.ways();
        #[allow(clippy::cast_precision_loss)]
        let said = ways.len() as f32 * (BOX + 3.0);
        let lanes = Rect::from_min_max(rect.min, rect.max - vec2(0.0, said));
        let count = self.sim.channels.len();
        if count == 0 {
            let text = tr("Add a point to look at", "Adicione um ponto pra olhar");
            let center = Align2::CENTER_CENTER;
            painter.text(
                rect.center(),
                center,
                text,
                theme::regular(12.5),
                t.ink_faint,
            );
        }
        if matches!(self.scope.state, State::Triggered | State::Held) {
            let x = axis.x(self.scope.zero);
            if self.scope.fired.is_some() {
                painter.vline(
                    x,
                    rect.y_range(),
                    Stroke::new(1.0, t.accent.gamma_multiply(0.6)),
                );
                let top = pos2(x, rect.top());
                let mark = vec![
                    top - vec2(5.0, 0.0),
                    top + vec2(5.0, 0.0),
                    top + vec2(0.0, 6.0),
                ];
                painter.add(Shape::convex_polygon(mark, t.accent, Stroke::NONE));
            }
        }
        for (n, channel) in self.sim.channels.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let (tall, top) = (lanes.height() / count as f32, n as f32);
            let lane = Rect::from_min_size(
                pos2(lanes.left(), lanes.top() + top * tall),
                vec2(lanes.width(), tall),
            );
            if n > 0 {
                painter.hline(lane.x_range(), lane.top(), Stroke::new(1.0, t.rule));
            }
            let ink = color(t, n);
            let room = lane.shrink2(vec2(0.0, (tall * 0.16).clamp(4.0, 14.0)));
            if let Some(line) = self.scope.read.lines.get(n) {
                if line.is_logic {
                    logic(&painter, axis, room, line, &channel.trace, ink);
                } else {
                    volts(&painter, axis, room, line, &channel.trace, ink, t);
                }
            }
            label(&painter, lane, &name_of(channel.at, &self.sim), t);
            if !channel.is_wired() {
                let text = tr("nothing is plugged in here", "não tem nada ligado aqui");
                let at = lane.center();
                painter.text(
                    at,
                    Align2::CENTER_CENTER,
                    text,
                    theme::regular(11.5),
                    t.ink_faint,
                );
            }
        }
        for (n, (lane, name)) in ways.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let top = lanes.bottom() + n as f32 * (BOX + 3.0);
            let row = Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), BOX));
            let items = self.scope.read.items.iter().filter(|i| i.lane == *lane);
            boxes(&painter, axis, row, items, t);
            if ways.len() > 1 {
                label(&painter, row, name, t);
            }
        }
        self.cursors(&painter, axis, rect, t);
        painter.rect_stroke(rect, 8.0, Stroke::new(1.0, t.rule), StrokeKind::Inside);
    }

    fn axis(&self, rect: Rect) -> Axis {
        Axis {
            left: rect.left(),
            wide: rect.width(),
            start: self.scope.start,
            span: self.scope.span(),
        }
    }

    /// The ways the bus being read goes that have a line, and their names.
    pub(super) fn ways(&self) -> Vec<(usize, &'static str)> {
        let Some(bus) = self.scope.bus else {
            return Vec::new();
        };
        let names = bus.protocol.lines();
        let first = match bus.protocol {
            super::Protocol::I2c => return vec![(0, "")],
            super::Protocol::Uart => 0,
            super::Protocol::Spi => 1,
        };
        let has = |lane: &usize| bus.lines[first + lane].is_some();
        (0..2)
            .filter(has)
            .map(|lane| (lane, names[first + lane].0))
            .collect()
    }

    /// A drag holds the picture and slides it, or moves a cursor; the wheel
    /// and two fingers change the time base.
    fn hand(&mut self, ui: &Ui, response: &eframe::egui::Response, rect: Rect) {
        let axis = self.axis(rect);
        let near = |at: Pos2, cursors: [i64; 2]| {
            let far = cursors.map(|cursor| (axis.x(self.scope.zero + cursor) - at.x).abs());
            let nearest = usize::from(far[1] < far[0]);
            (far[nearest] < NEAR).then_some(nearest)
        };
        let over = response.hover_pos().zip(self.scope.cursors);
        let over = over.and_then(|(at, cursors)| near(at, cursors));
        if over.is_some() || self.scope.grabbed.is_some() {
            ui.set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if response.drag_started() {
            let from = ui.input(|i| i.pointer.press_origin());
            let taken = from.zip(self.scope.cursors);
            self.scope.grabbed = taken.and_then(|(at, cursors)| near(at, cursors));
        }
        if !response.dragged() {
            self.scope.grabbed = None;
        } else if let Some(grabbed) = self.scope.grabbed {
            if let Some(at) = response.interact_pointer_pos() {
                let at = self.snapped(axis, at.x.clamp(rect.left(), rect.right()));
                if let Some(cursors) = &mut self.scope.cursors {
                    cursors[grabbed] = at - self.scope.zero;
                }
            }
        } else if response.drag_delta().x != 0.0 {
            self.scope.held = true;
            self.scope.armed = None;
            self.scope.start = axis.at(rect.left() - response.drag_delta().x);
        }
        if let Some(at) = response.hover_pos() {
            let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            self.scope.scrolled += wheel + pinch.ln() * NOTCH * 3.0;
            #[allow(clippy::cast_possible_truncation)]
            let steps = (self.scope.scrolled / NOTCH) as isize;
            if steps != 0 {
                #[allow(clippy::cast_precision_loss)]
                let taken = steps as f32 * NOTCH;
                self.scope.scrolled -= taken;
                self.scope.zoom(-steps, Some(axis.at(at.x)));
            }
        } else {
            self.scope.scrolled = 0.0;
        }
    }

    /// The instant at a place of the screen, or that of an edge beside it.
    fn snapped(&self, axis: Axis, x: f32) -> i64 {
        let at = axis.at(x);
        let edges = self.scope.read.lines.iter();
        let edges = edges.filter_map(|line| line.wire.nearest(unsigned(at)));
        let edges = edges.map(|edge| (signed(edge), (axis.x(signed(edge)) - x).abs()));
        let nearest = edges.min_by(|a, b| a.1.total_cmp(&b.1));
        nearest
            .filter(|(_, far)| *far < SNAPS)
            .map_or(at, |(edge, _)| edge)
    }

    /// The two cursors, the time between them, and how often a second that
    /// would be.
    fn cursors(&self, painter: &Painter, axis: Axis, rect: Rect, t: Tokens) {
        let Some(cursors) = self.scope.cursors else {
            return;
        };
        let at = cursors.map(|cursor| axis.x(self.scope.zero + cursor));
        let stroke = Stroke::new(1.2, t.ink);
        for (x, name) in at.into_iter().zip(["A", "B"]) {
            painter.add(Shape::dashed_line(
                &[pos2(x, rect.top()), pos2(x, rect.bottom())],
                stroke,
                4.0,
                3.0,
            ));
            let tab = Rect::from_center_size(pos2(x, rect.bottom() - 8.0), vec2(14.0, 14.0));
            painter.rect_filled(tab, 4.0, t.ink);
            let ink = if t.dark {
                Color32::BLACK
            } else {
                Color32::WHITE
            };
            painter.text(
                tab.center(),
                Align2::CENTER_CENTER,
                name,
                theme::bold(10.0),
                ink,
            );
        }
        let apart = secs((cursors[1] - cursors[0]).abs());
        let text = if apart > 0.0 {
            format!("{} · {}", seconds(apart), hertz(1.0 / apart))
        } else {
            seconds(0.0)
        };
        let text = painter.layout_no_wrap(text, FontId::monospace(11.5), t.ink);
        let size = text.size() + vec2(14.0, 6.0);
        let middle = f32::midpoint(at[0], at[1]);
        let left = (middle - size.x / 2.0).clamp(rect.left() + 4.0, rect.right() - size.x - 4.0);
        let tag = Rect::from_min_size(pos2(left, rect.top() + 5.0), size);
        let edge = Stroke::new(1.0, t.rule_strong);
        painter.rect(tag, 6.0, t.surface, edge, StrokeKind::Inside);
        painter.galley(tag.min + vec2(7.0, 3.0), text, t.ink);
    }
}

/// The name of a lane, at its left, over whatever is there.
fn label(painter: &Painter, lane: Rect, name: &str, t: Tokens) {
    let text = painter.layout_no_wrap(name.to_owned(), theme::medium(10.5), t.ink);
    let size = text.size() + vec2(8.0, 2.0);
    let at = Rect::from_min_size(lane.min + vec2(4.0, 2.0), size);
    painter.rect_filled(at, 4.0, t.surface.gamma_multiply(0.85));
    painter.galley(at.min + vec2(4.0, 1.0), text, t.ink);
}

/// A line of high and low.
fn logic(painter: &Painter, axis: Axis, room: Rect, line: &Line, trace: &Trace, ink: Color32) {
    let wire = &line.wire;
    let y = |up: bool| if up { room.top() } else { room.bottom() };
    let stroke = Stroke::new(1.5, ink);
    coarse(
        painter,
        axis,
        wire.from,
        trace,
        ink,
        |volts| y(volts > 2.25),
    );
    let from = signed(wire.from).max(axis.start);
    let to = signed(wire.until).min(axis.end());
    if from >= to || wire.until == 0 {
        return;
    }
    let mut up = wire.is_high(unsigned(from));
    let mut points = vec![pos2(axis.x(from), y(up))];
    let mut column = i32::MIN;
    let edges = wire.between(unsigned(from) + 1, unsigned(to));
    for edge in edges {
        let next = axis.column(edge.at);
        let x = axis.x(signed(edge.at));
        // Those on the same half of a point are one upright line.
        if next == column && points.len() > 2 {
            points.pop();
        } else {
            points.push(pos2(x, y(up)));
        }
        if next == column {
            points.push(pos2(x, y(!edge.up)));
        }
        points.push(pos2(x, y(edge.up)));
        up = edge.up;
        column = next;
    }
    points.push(pos2(axis.x(to), y(up)));
    // A veil under what is high, where it is wide enough to be seen.
    let veil = ink.gamma_multiply(0.13);
    for pair in points.windows(2) {
        let is_high = pair[0].y <= room.top() && pair[1].y <= room.top();
        if is_high && pair[1].x - pair[0].x > 1.0 {
            let under = Rect::from_min_max(pair[0], pos2(pair[1].x, room.bottom()));
            painter.rect_filled(under, 0.0, veil);
        }
    }
    painter.add(Shape::line(points, stroke));
}

/// A voltage, between its two marks.
fn volts(
    painter: &Painter,
    axis: Axis,
    room: Rect,
    line: &Line,
    trace: &Trace,
    ink: Color32,
    t: Tokens,
) {
    let range = (line.top - line.bottom).max(0.1);
    let y = |volts: f32| room.bottom() - (volts - line.bottom) / range * room.height();
    for (volts, side) in [(line.top, Align::Min), (0.0, Align::Max)] {
        painter.hline(room.x_range(), y(volts), Stroke::new(1.0, t.rule));
        let at = pos2(room.right() - 5.0, y(volts));
        let align = Align2([Align::Max, side]);
        let text = format!("{volts} V");
        // In a low lane one says enough.
        if volts > 0.0 || room.height() > 26.0 {
            painter.text(at, align, text, FontId::monospace(9.5), t.ink_faint);
        }
    }
    let Some((first, until)) = trace.range() else {
        return;
    };
    coarse(painter, axis, first, trace, ink, y);
    let from = signed(first).max(axis.start);
    let to = signed(until).min(axis.end());
    if from >= to {
        return;
    }
    let stroke = Stroke::new(1.5, ink);
    let mut points: Vec<Pos2> = Vec::new();
    let mut put = |points: &mut Vec<Pos2>, at: i64, volts: f32| {
        if volts.is_nan() {
            // It floats: there is nothing to draw until it does not.
            let gone = std::mem::take(points);
            if gone.len() > 1 {
                painter.add(Shape::line(gone, stroke));
            }
        } else {
            points.push(pos2(axis.x(at), y(volts)));
        }
    };
    put(&mut points, from, trace.at(unsigned(from)));
    // What falls on the same half of a point is as low and as high as it went.
    let mut column = (i32::MIN, 0, f32::NAN, f32::NAN, f32::NAN);
    let mut moves = 0;
    let flush = |points: &mut Vec<Pos2>,
                 put: &mut dyn FnMut(&mut Vec<Pos2>, i64, f32),
                 (_, at, low, high, last): (i32, i64, f32, f32, f32),
                 moves: usize| {
        if moves > 1 && low < high {
            put(points, at, low);
            put(points, at, high);
        }
        put(points, at, last);
    };
    for point in trace.around(unsigned(from), unsigned(to)) {
        let at = signed(point.at);
        if at <= from || at > to {
            continue;
        }
        let next = axis.column(point.at);
        if next == column.0 {
            for volts in [point.before, point.after] {
                (column.2, column.3) = (column.2.min(volts), column.3.max(volts));
            }
            column.4 = point.after;
            moves += 1;
            continue;
        }
        if column.0 != i32::MIN {
            flush(&mut points, &mut put, column, moves);
        }
        moves = 1;
        put(&mut points, at, point.before);
        let (low, high) = (point.before.min(point.after), point.before.max(point.after));
        column = (next, at, low, high, point.after);
    }
    if column.0 != i32::MIN {
        flush(&mut points, &mut put, column, moves);
    }
    put(&mut points, to, trace.at(unsigned(to)));
    if points.len() > 1 {
        painter.add(Shape::line(points, stroke));
    }
}

/// What is too old to be known move by move: how low and how high it went.
fn coarse(
    painter: &Painter,
    axis: Axis,
    known: u64,
    trace: &Trace,
    ink: Color32,
    y: impl Fn(f32) -> f32,
) {
    if signed(known) <= axis.start {
        return;
    }
    let to = signed(known).min(axis.end());
    let mut last = (i32::MIN, f32::INFINITY, f32::NEG_INFINITY);
    let draw = |(column, low, high): (i32, f32, f32)| {
        if column == i32::MIN || low.is_nan() || low > high {
            return;
        }
        #[allow(clippy::cast_precision_loss)]
        let x = axis.left + column as f32 / 2.0;
        let up = pos2(x, y(high) - 0.7);
        let down = pos2(x, y(low) + 0.7);
        painter.line_segment([up, down], Stroke::new(0.7, ink.gamma_multiply(0.8)));
    };
    for (at, low, high) in trace.coarse(unsigned(axis.start), unsigned(to)) {
        let column = axis.column(at);
        if column == last.0 {
            last = (column, last.1.min(low), last.2.max(high));
        } else {
            // Up to where the next begins.
            for between in last.0.max(column - 400)..column {
                draw((between, last.1, last.2));
            }
            last = (column, low, high);
        }
    }
    draw(last);
}

/// What was said on the bus, in boxes at the time it was.
fn boxes<'a>(
    painter: &Painter,
    axis: Axis,
    row: Rect,
    items: impl Iterator<Item = &'a Item>,
    t: Tokens,
) {
    let mut drawn = f32::NEG_INFINITY;
    let font = FontId::monospace(10.0);
    for item in items {
        let (from, to) = (axis.x(signed(item.from)), axis.x(signed(item.to)));
        if to < row.left() || from > row.right() || to < drawn + 0.5 {
            continue;
        }
        drawn = to;
        let ink = match item.what {
            what if what.is_wrong() => t.danger,
            What::Start { .. } => t.ok,
            What::Stop => t.warn,
            _ => t.accent,
        };
        if item.from == item.to {
            let line = [pos2(from, row.top()), pos2(from, row.bottom())];
            painter.line_segment(line, Stroke::new(2.0, ink));
            continue;
        }
        let place = Rect::from_min_max(
            pos2(from.max(row.left() - 4.0), row.top()),
            pos2(to.min(row.right() + 4.0), row.bottom()),
        );
        let round = CornerRadius::same(if place.width() > 8.0 { 4 } else { 0 });
        painter.rect_filled(place, round, ink.gamma_multiply(0.24));
        if place.width() > 4.0 {
            let edge = Stroke::new(1.0, ink);
            painter.rect_stroke(place, round, edge, StrokeKind::Inside);
        }
        let text = item.what.label();
        let text = painter.layout_no_wrap(text, font.clone(), t.ink);
        if text.size().x + 4.0 <= place.width() {
            let at = place.center() - text.size() / 2.0;
            painter.galley(at, text, t.ink);
        }
    }
}
