//! The plotter of the serial monitor: lines of numbers the board says, drawn
//! as curves.

use std::collections::VecDeque;

use eframe::egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2,
};

use crate::{
    app::App,
    scope::color,
    text::tr,
    theme::{self, Tokens},
};

/// How many lines are kept, and how many of the last show at first.
const LINES: usize = 2_000;
const SHOWN: usize = 200;
/// The fewest that can be brought close.
const CLOSEST: usize = 20;
/// How many curves there are at most: the four colors, solid and then dashed.
const CURVES: usize = 8;
/// A line longer than this is no line of numbers.
const LONGEST: usize = 200;
/// What follows a number and is no longer than this is its unit: `23 C`.
const UNIT: usize = 3;

/// The curves, a line of numbers at a time.
#[derive(Debug, Default)]
pub(crate) struct Plot {
    /// What each is called: by the board, or `None` for one it gives no name.
    names: Vec<Option<String>>,
    /// The values of each line. One that was not said is no number.
    pub(crate) lines: VecDeque<[f32; CURVES]>,
    /// How many lines there were in all.
    count: u64,
    /// The line being said, until it is too long.
    line: String,
    /// Whether the line being said got too long.
    is_long: bool,
}

/// How the plot is looked at.
#[derive(Debug)]
pub(crate) struct Look {
    /// How many lines are across it.
    shown: usize,
    scrolled: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            shown: SHOWN,
            scrolled: 0.0,
        }
    }
}

/// The numbers of a line, each with its name when it has one: separated by
/// spaces, commas or tabs, as the Arduino IDE takes them. `None` for a line
/// that says something else.
fn numbers(line: &str) -> Option<Vec<(Option<&str>, f32)>> {
    let mut found = Vec::new();
    let mut name = None;
    for word in line.split([' ', ',', '\t']).filter(|w| !w.is_empty()) {
        let (label, value) = match word.rsplit_once(':') {
            Some((label, "")) => {
                // Its number is the next word.
                name = Some(label);
                continue;
            }
            Some((label, value)) => (Some(label), value),
            None => (name, word),
        };
        match value.parse::<f32>() {
            Ok(value) => found.push((label.filter(|l| !l.is_empty()), value)),
            // The unit of the number before it.
            Err(_) if name.is_none() && !found.is_empty() && word.chars().count() <= UNIT => {}
            Err(_) => return None,
        }
        name = None;
    }
    (!found.is_empty() && name.is_none()).then_some(found)
}

impl Plot {
    /// Takes in what the board said, a character at a time.
    pub(crate) fn put(&mut self, c: char) {
        if c == '\n' {
            let line = std::mem::take(&mut self.line);
            if !std::mem::take(&mut self.is_long) {
                self.take(&line);
            }
        } else if c != '\r' && !self.is_long {
            self.line.push(c);
            self.is_long = self.line.len() > LONGEST;
        }
    }

    fn take(&mut self, line: &str) {
        let Some(numbers) = numbers(line) else {
            return;
        };
        let mut values = [f32::NAN; CURVES];
        let mut unnamed = 0;
        for (name, value) in numbers {
            // One with no name goes by its place among those.
            let known = if name.is_some() {
                self.names.iter().position(|n| n.as_deref() == name)
            } else {
                let mut places = self.names.iter().enumerate().filter(|(_, n)| n.is_none());
                let place = places.nth(unnamed).map(|(n, _)| n);
                unnamed += 1;
                place
            };
            let curve = known.unwrap_or_else(|| {
                if self.names.len() < CURVES {
                    self.names.push(name.map(str::to_owned));
                    self.names.len() - 1
                } else {
                    CURVES
                }
            });
            if let Some(place) = values.get_mut(curve) {
                *place = if value.is_finite() { value } else { f32::NAN };
            }
        }
        self.count += 1;
        self.lines.push_back(values);
        if self.lines.len() > LINES {
            self.lines.pop_front();
        }
    }

    /// What each of the curves is called.
    pub(crate) fn curves(&self) -> impl Iterator<Item = String> {
        (0..self.names.len()).map(|curve| self.name(curve))
    }

    /// What a curve is called: those with no name are numbered.
    fn name(&self, curve: usize) -> String {
        let before = self.names[..=curve].iter().filter(|n| n.is_none());
        self.names[curve]
            .clone()
            .unwrap_or_else(|| before.count().to_string())
    }

    /// The last of it, for a page that draws it: what each curve is called,
    /// its values, line by line, and the round numbers to draw it between,
    /// each with how it is said.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn told(&self) -> serde_json::Value {
        let names: Vec<_> = (0..self.names.len())
            .map(|curve| self.name(curve))
            .collect();
        let first = self.lines.len().saturating_sub(SHOWN);
        let lines = self.lines.range(first..).map(|line| &line[..names.len()]);
        let lines: Vec<_> = lines.collect();
        let said = lines.iter().copied().flatten().filter(|v| !v.is_nan());
        let ends = said.fold(None, |ends: Option<(f32, f32)>, v| {
            let (low, high) = ends.unwrap_or((*v, *v));
            Some((low.min(*v), high.max(*v)))
        });
        let marks = ends.map_or_else(Vec::new, |(low, high)| ticks(low, high));
        let step = marks.get(1).zip(marks.first()).map_or(1.0, |(b, a)| b - a);
        let marks: Vec<_> = marks.iter().map(|m| (*m, number(*m, step))).collect();
        serde_json::json!({ "names": names, "lines": lines, "marks": marks, "shown": SHOWN })
    }
}

/// Round numbers from below the least to above the most, at most six.
fn ticks(low: f32, high: f32) -> Vec<f32> {
    let (low, high) = if high - low > f32::EPSILON * high.abs().max(low.abs()).max(1.0) {
        (low, high)
    } else {
        // It does not move: it goes through the middle.
        let room = (high.abs() * 0.1).max(1.0);
        (low - room, high + room)
    };
    let rough = (high - low) / 4.0;
    let ten = 10_f32.powf(rough.log10().floor());
    let steps = [1.0, 2.0, 5.0, 10.0].map(|step| step * ten);
    let step = steps.into_iter().find(|step| *step >= rough * 0.999);
    let step = step.unwrap_or(rough);
    let first = (low / step).floor();
    let mut all = vec![first * step];
    let mut n = 1_u8;
    while all.last().is_some_and(|last| *last < high) && n < 12 {
        all.push((first + f32::from(n)) * step);
        n += 1;
    }
    all
}

/// A number in as few digits as say it, given how far apart two of them are.
fn number(value: f32, step: f32) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let digits = (-step.abs().log10().floor()).clamp(0.0, 6.0) as usize;
    let text = format!("{value:.digits$}");
    // Not a zero below zero.
    if text.trim_start_matches(['-', '0', '.']).is_empty() {
        text.trim_start_matches('-').to_owned()
    } else {
        text
    }
}

impl App {
    /// What was said in lines of numbers: by the real board while the monitor
    /// is on it, and by the bench.
    pub(crate) fn plot(&self) -> &Plot {
        if self.talk.real {
            &self.states.get::<crate::board::Board>().heard.plot
        } else {
            &self.sim.heard.plot
        }
    }

    /// The curves, and what each is called and at.
    pub(crate) fn plotter(&mut self, ui: &mut Ui, size: Vec2) {
        let t = theme::of(ui);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        let name = tr("Plot", "Gráfico");
        response.widget_info(|| {
            eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Image, true, name)
        });
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 8.0, t.inset);
        // Not by `App::plot`: how it is looked at changes meanwhile.
        let plot = if self.talk.real {
            &self.states.get::<crate::board::Board>().heard.plot
        } else {
            &self.sim.heard.plot
        };
        if plot.lines.is_empty() {
            let text = tr(
                "Lines of numbers become curves here:\n512   or   1.2, 3.4   or   light:512,warm:23.5",
                "Linhas de números viram curvas aqui:\n512   ou   1.2, 3.4   ou   luz:512,calor:23.5",
            );
            let font = theme::regular(12.0);
            let text = painter.layout(text.to_owned(), font, t.ink_faint, rect.width() - 24.0);
            painter.galley(rect.center() - text.size() / 2.0, text, t.ink_faint);
            return;
        }
        let look = &mut self.talk.look;
        if response.hovered() {
            look.scrolled += ui.input(|i| i.smooth_scroll_delta().y);
            if look.scrolled.abs() > 40.0 {
                let shown = if look.scrolled > 0.0 {
                    look.shown * 2 / 3
                } else {
                    look.shown * 3 / 2
                };
                look.shown = shown.clamp(CLOSEST, LINES);
                look.scrolled = 0.0;
            }
        }
        let shown = look.shown;
        let first = plot.lines.len().saturating_sub(shown);
        let lines = || plot.lines.range(first..);
        let said = lines().flatten().copied().filter(|v| !v.is_nan());
        let (low, high) = said.fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), v| {
            (low.min(v), high.max(v))
        });
        let marks = if low <= high {
            ticks(low, high)
        } else {
            vec![0.0, 1.0]
        };
        let (bottom, top) = (marks[0], marks[marks.len() - 1]);
        let step = marks[1] - marks[0];
        let font = FontId::monospace(9.5);
        let labels: Vec<_> = marks
            .iter()
            .map(|mark| painter.layout_no_wrap(number(*mark, step), font.clone(), t.ink_faint))
            .collect();
        let widest = labels.iter().map(|l| l.size().x).fold(0.0, f32::max);
        let legend = 24.0;
        let room = Rect::from_min_max(
            rect.min + vec2(widest + 14.0, legend + 4.0),
            rect.max - vec2(8.0, 18.0),
        );
        let y = |value: f32| room.bottom() - (value - bottom) / (top - bottom) * room.height();
        #[allow(clippy::cast_precision_loss)]
        let apart = room.width() / (shown - 1) as f32;
        // The last line at the right, however few there are.
        let missing = shown - lines().len();
        #[allow(clippy::cast_precision_loss)]
        let x = |n: usize| room.left() + (missing + n) as f32 * apart;
        for (mark, label) in marks.iter().zip(labels) {
            painter.hline(room.x_range(), y(*mark), Stroke::new(1.0, t.rule));
            let at = pos2(
                room.left() - 6.0 - label.size().x,
                y(*mark) - label.size().y / 2.0,
            );
            painter.galley(at, label, t.ink_faint);
        }
        // Counted from the first that was said, as the Arduino IDE does.
        let last = plot.count.saturating_sub(1);
        let oldest = plot.count - lines().len() as u64;
        let begins = x(0).min(room.right() - 40.0);
        for (at, align, text) in [
            (pos2(begins, room.bottom()), Align2::LEFT_TOP, oldest),
            (room.right_bottom(), Align2::RIGHT_TOP, last),
        ] {
            let at = at + vec2(0.0, 4.0);
            painter.text(at, align, text.to_string(), font.clone(), t.ink_faint);
        }

        for curve in 0..plot.names.len() {
            let mut points: Vec<Pos2> = Vec::new();
            for (n, values) in lines().enumerate() {
                if values[curve].is_nan() {
                    // Not said in this line: it goes on in the next.
                    continue;
                }
                points.push(pos2(x(n), y(values[curve])));
            }
            stretch(&painter, points, curve, color(t, curve));
        }
        // What is under the pointer, or the last.
        let at = response
            .hover_pos()
            .filter(|at| room.expand(4.0).contains(*at));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let chosen = at.map(|at| ((at.x - room.left()) / apart).round().max(0.0) as usize);
        let chosen = chosen.map(|n| n.saturating_sub(missing).min(lines().len() - 1));
        if let Some(n) = chosen {
            painter.vline(x(n), room.y_range(), Stroke::new(1.0, t.ink_dim));
            for (curve, value) in plot.lines[first + n].iter().enumerate() {
                if !value.is_nan() {
                    let at = pos2(x(n), y(*value));
                    painter.circle(at, 4.0, color(t, curve), Stroke::new(1.5, t.surface));
                }
            }
        }
        let read = plot.lines[chosen.map_or(plot.lines.len() - 1, |n| first + n)];
        let place = Rect::from_min_size(rect.min + vec2(8.0, 4.0), vec2(rect.width() - 16.0, 20.0));
        self.legend(&painter, place, &read, step, t);
    }

    /// The name of each curve, with its line and its value.
    fn legend(&self, painter: &Painter, place: Rect, read: &[f32; CURVES], step: f32, t: Tokens) {
        let plot = self.plot();
        let mut left = place.left();
        for (curve, value) in read.iter().enumerate().take(plot.names.len()) {
            let name = painter.layout_no_wrap(plot.name(curve), theme::medium(11.5), t.ink);
            let value = if value.is_nan() {
                "—".to_owned()
            } else {
                number(*value, step / 20.0)
            };
            let value = painter.layout_no_wrap(value, FontId::monospace(11.0), t.ink_dim);
            let wide = 20.0 + name.size().x + 6.0 + value.size().x;
            if left + wide > place.right() {
                // The rest does not fit, and is said to be there.
                let rest = format!("+{}", plot.names.len() - curve);
                let at = pos2(left, place.center().y);
                painter.text(
                    at,
                    Align2::LEFT_CENTER,
                    rest,
                    theme::medium(11.0),
                    t.ink_dim,
                );
                break;
            }
            let y = place.center().y;
            let line = vec![pos2(left, y), pos2(left + 14.0, y)];
            stretch(painter, line, curve, color(t, curve));
            let at = pos2(left + 20.0, y - name.size().y / 2.0);
            let after = at.x + name.size().x + 6.0;
            painter.galley(at, name, t.ink);
            // A value with as much room as it may come to need would jump
            // less, and take what a phone has not.
            painter.galley(pos2(after, y - value.size().y / 2.0), value, t.ink_dim);
            left += wide + 16.0;
        }
    }
}

/// A curve: solid for the first four, and dashed for those with their colors
/// again.
fn stretch(painter: &Painter, points: Vec<Pos2>, curve: usize, ink: Color32) {
    let stroke = Stroke::new(1.8, ink);
    if points.len() == 1 {
        painter.circle_filled(points[0], 2.0, ink);
    } else if curve < 4 {
        painter.add(Shape::line(points, stroke));
    } else {
        painter.extend(Shape::dashed_line(&points, stroke, 5.0, 3.0));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn told(lines: &str) -> Plot {
        let mut plot = Plot::default();
        lines.chars().for_each(|c| plot.put(c));
        plot
    }

    #[test]
    fn a_line_of_numbers_is_told_from_any_other() {
        assert_eq!(numbers("512"), Some(vec![(None, 512.0)]));
        let three = Some(vec![(None, 1.5), (None, -2.0), (None, 3.0)]);
        for line in ["1.5 -2 3", "1.5,-2,3", "1.5\t-2\t3", " 1.5, -2,\t3 "] {
            assert_eq!(numbers(line), three, "{line}");
        }
        let named = Some(vec![(Some("light"), 512.0), (Some("warm"), 23.5)]);
        for line in ["light:512,warm:23.5", "light: 512 warm: 23.5"] {
            assert_eq!(numbers(line), named, "{line}");
        }
        // With their units, as a weather station says them.
        assert_eq!(
            numbers("23 C, 45 %"),
            Some(vec![(None, 23.0), (None, 45.0)])
        );
        for line in [
            "",
            "Hello. Type on, off or knob.",
            "The knob is at 307 of 1023.",
            "light:",
        ] {
            assert_eq!(numbers(line), None, "{line}");
        }
    }

    #[test]
    fn a_curve_goes_by_its_name_or_by_its_place() {
        let plot = told("a:1,b:2\r\nReady.\r\nb:4,a:3\r\n5\n6 7\nb:nan\n8");
        let names: Vec<String> = (0..plot.names.len()).map(|n| plot.name(n)).collect();
        assert_eq!(names, ["a", "b", "1", "2"]);
        assert_eq!(plot.count, 5);
        let curve = |n: usize| plot.lines.iter().map(move |v| v[n]);
        let said = |n| curve(n).filter(|v| !v.is_nan()).collect::<Vec<_>>();
        assert_eq!(said(0), [1.0, 3.0]);
        assert_eq!(said(1), [2.0, 4.0]);
        assert_eq!((said(2), said(3)), (vec![5.0, 6.0], vec![7.0]));
    }

    #[test]
    fn a_page_is_told_the_last_of_it_with_numbers_to_draw_it_between() {
        let empty = Plot::default().told();
        assert_eq!((&empty["names"], &empty["marks"]), (&json!([]), &json!([])));
        // What was not said in a line is nothing, and not a zero.
        let two = told("a:1,b:2\nb:4\n").told();
        assert_eq!(two["names"], json!(["a", "b"]));
        assert_eq!(two["lines"], json!([[1.0, 2.0], [null, 4.0]]));
        let marks = two["marks"].as_array().unwrap();
        assert_eq!(marks[0], json!([1.0, "1"]));
        assert_eq!(*marks.last().unwrap(), json!([4.0, "4"]));

        let mut flood = Plot::default();
        for n in 0..1_000 {
            format!("{n}\n").chars().for_each(|c| flood.put(c));
        }
        let flood = flood.told();
        assert_eq!(flood["lines"].as_array().unwrap().len(), SHOWN);
        assert_eq!(flood["lines"][SHOWN - 1], json!([999.0]));
    }

    #[test]
    fn only_the_last_lines_of_a_flood_are_kept() {
        let mut plot = Plot::default();
        for n in 0..5_000 {
            n.to_string().chars().for_each(|c| plot.put(c));
            plot.put('\n');
        }
        assert_eq!((plot.lines.len(), plot.count), (LINES, 5_000));
        // A line that never ends takes no memory, and the next one is read.
        "1 ".repeat(9_000).chars().for_each(|c| plot.put(c));
        assert!(plot.line.len() <= LONGEST + 1);
        "\n7\n".chars().for_each(|c| plot.put(c));
        assert_eq!(plot.count, 5_001);
        let many: Vec<String> = (0..20).map(|n| format!("c{n}:{n}")).collect();
        assert_eq!(told(&(many.join(",") + "\n")).names.len(), CURVES);
    }

    #[test]
    fn the_marks_are_round_numbers_around_what_there_is() {
        assert_eq!(ticks(0.0, 1023.0), [0.0, 500.0, 1000.0, 1500.0]);
        assert_eq!(ticks(-3.0, 7.0), [-5.0, 0.0, 5.0, 10.0]);
        assert_eq!(ticks(20.0, 20.0), [18.0, 19.0, 20.0, 21.0, 22.0]);
        assert_eq!(number(0.25, 0.05), "0.25");
        assert_eq!(number(-0.001, 0.1), "0.0");
        assert_eq!(number(1500.0, 500.0), "1500");
    }
}
