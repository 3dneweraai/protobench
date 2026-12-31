//! The two pictures: how much of each frequency there is, and what a filter
//! lets through of each.

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2,
};
use protobench_instruments::{Response, Spectrum, Through, Tones, hertz};

use crate::{
    text::tr,
    theme::{self, Tokens},
};

/// The room for the numbers at the left and under it, and for a name over the
/// highest point.
const LEFT: f32 = 44.0;
const UNDER: f32 = 20.0;
const OVER: f32 = 22.0;
/// How far apart two numbers under the picture are, at least.
const APART: f32 = 76.0;
/// How far down it is looked at, and how much of a decibel is seen.
const DEEP: f64 = 70.0;
/// In degrees.
const SLACK: f64 = 5.0;

/// Decibels against the largest there is.
fn decibels(value: f64, most: f64) -> f64 {
    20.0 * (value / most).max(1e-9).log10()
}

#[allow(clippy::cast_possible_truncation)]
fn between(from: f32, to: f32, part: f64) -> f32 {
    from + (to - from) * part as f32
}

/// The ground both are drawn on: answers where the picture goes.
fn ground(ui: &mut Ui, size: Vec2, name: &str, t: Tokens) -> (Painter, Rect, Option<Pos2>) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, name));
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 10.0, t.inset);
    let min = rect.min + vec2(LEFT, OVER);
    let plot = Rect::from_min_max(min, rect.max - vec2(12.0, UNDER));
    (painter, plot, response.hover_pos())
}

/// A number under the picture, and the line up from it.
fn upright(painter: &Painter, plot: Rect, x: f32, text: &str, t: Tokens) {
    painter.vline(x, plot.y_range(), Stroke::new(1.0, t.rule));
    let text = painter.layout_no_wrap(text.to_owned(), FontId::monospace(10.0), t.ink_faint);
    // Under its line, or as near as the end of the picture lets it be.
    let last = painter.clip_rect().right() - text.size().x - 4.0;
    let left = (x - text.size().x / 2.0).min(last);
    painter.galley(pos2(left, plot.bottom() + 4.0), text, t.ink_faint);
}

/// The step between the numbers under the picture: 1, 2 or 5 of something
/// round, so that no more than so many fit up to `top`.
fn round_step(top: f64, most: f64) -> f64 {
    let least = top / most.max(1.0);
    let scale = 10.0_f64.powf(least.log10().floor());
    let times = [1.0, 2.0, 5.0, 10.0].into_iter();
    let mut fits = times
        .map(|times| times * scale)
        .filter(|step| *step >= least);
    fits.next().unwrap_or(least)
}

/// A number at the left of the picture, and the line from it.
fn level(painter: &Painter, plot: Rect, y: f32, text: &str, t: Tokens) {
    painter.hline(plot.x_range(), y, Stroke::new(1.0, t.rule));
    let at = pos2(plot.left() - 6.0, y);
    let font = FontId::monospace(10.0);
    painter.text(at, Align2::RIGHT_CENTER, text, font, t.ink_faint);
}

/// What is told at the pointer, in a corner of the picture.
fn told(painter: &Painter, plot: Rect, text: String, t: Tokens) {
    let text = painter.layout_no_wrap(text, FontId::monospace(11.0), t.ink);
    let size = text.size() + vec2(12.0, 6.0);
    let place = Rect::from_min_size(plot.right_top() + vec2(-size.x - 4.0, 4.0), size);
    painter.rect_filled(place, 6.0, t.surface);
    painter.galley(place.min + vec2(6.0, 3.0), text, t.ink);
}

/// How much of each frequency there is, in decibels under the largest.
pub(super) fn spectrum(
    ui: &mut Ui,
    size: Vec2,
    spectrum: &Spectrum,
    tones: Option<&Tones>,
    pace: &dyn Fn(f64) -> String,
    volts: &dyn Fn(f64) -> String,
) {
    let t = theme::of(ui);
    let (painter, plot, hand) = ground(ui, size, tr("Spectrum", "Espectro"), t);
    let heights = spectrum.heights();
    #[allow(clippy::cast_precision_loss)]
    let all = heights.len() as f64 * spectrum.step();
    // A dozen harmonics are enough to know a wave by.
    let top = tones.map_or(all, |tones| (tones.fundamental.hertz * 12.5).min(all));
    let most = heights.iter().copied().fold(1e-4, f64::max);
    let x = |pace: f64| between(plot.left(), plot.right(), pace / top);
    let y = |value: f64| {
        let part = (decibels(value, most) / -DEEP).clamp(0.0, 1.0);
        between(plot.top(), plot.bottom(), part)
    };
    for step in 0..=3_u8 {
        let down = f64::from(step) * 20.0;
        let at = between(plot.top(), plot.bottom(), down / DEEP);
        level(
            &painter,
            plot,
            at,
            &format!("−{down} dB").replace("−0 ", "0 "),
            t,
        );
    }
    let step = round_step(top, f64::from(plot.width() / APART));
    let mut at = step;
    while at <= top {
        upright(&painter, plot, x(at), &pace(at), t);
        at += step;
    }

    // The largest there is in each column of the screen.
    let stroke = Stroke::new(1.2, t.accent);
    let mut line: Vec<Pos2> = Vec::new();
    for (n, height) in heights.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let at = pos2(x(n as f64 * spectrum.step()), y(*height));
        if at.x > plot.right() {
            break;
        }
        match line.last_mut() {
            Some(last) if at.x - last.x < 1.0 => last.y = last.y.min(at.y),
            _ => line.push(at),
        }
    }
    painter.add(Shape::line(line, stroke));
    if let Some(tones) = tones {
        let first = (1, tones.fundamental);
        for (times, tone) in [first].iter().chain(&tones.harmonics) {
            let at = pos2(x(tone.hertz), y(tone.volts));
            if at.x > plot.right() || at.y >= plot.bottom() - 1.0 {
                continue;
            }
            let ink = if *times == 1 { t.accent } else { t.ink_dim };
            painter.circle_filled(at, 3.0, ink);
            let (place, side) = (at - vec2(0.0, 5.0), Align2::CENTER_BOTTOM);
            painter.text(place, side, format!("{times}×"), theme::medium(10.5), ink);
        }
    }
    let Some(hand) = hand.filter(|at| plot.contains(*at)) else {
        return;
    };
    let at = f64::from((hand.x - plot.left()) / plot.width()) * top;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let place = (at / spectrum.step()).round() as usize;
    if let Some(height) = heights.get(place) {
        painter.vline(hand.x, plot.y_range(), Stroke::new(1.0, t.rule_strong));
        let text = format!("{} · {}", pace(at), volts(*height));
        told(&painter, plot, text, t);
    }
}

/// The gain over the phase, against the frequency, ten times and ten times.
pub(super) fn bode(ui: &mut Ui, size: Vec2, response: &Response, [from, to]: [f64; 2]) {
    let t = theme::of(ui);
    let (painter, plot, hand) = ground(ui, size, tr("Bode plot", "Diagrama de Bode"), t);
    let tens = (to / from).log10();
    let x = |pace: f64| between(plot.left(), plot.right(), (pace / from).log10() / tens);
    let middle = plot.top() + plot.height() * 0.58;
    let gains = Rect::from_min_max(plot.min, pos2(plot.right(), middle - 10.0));
    let phases = Rect::from_min_max(pos2(plot.left(), middle + 10.0), plot.max);

    // As deep as what was measured goes, by twenties.
    let points = response.points();
    let all = points.iter().map(Through::decibels);
    let low = all.clone().fold(-20.0, f64::min).max(-100.0);
    let low = (low / 20.0).floor() * 20.0;
    let high = all.fold(0.0, f64::max);
    let high = if high > 0.5 {
        (high / 20.0).ceil() * 20.0
    } else {
        3.0
    };
    let gain = |value: f64| {
        let part = ((high - value) / (high - low)).clamp(0.0, 1.0);
        between(gains.top(), gains.bottom(), part)
    };
    let mut at = 0.0;
    while at >= low {
        level(&painter, gains, gain(at), &format!("{at:.0} dB"), t);
        at -= 20.0;
    }
    let turn = points.iter().map(|point| point.phase);
    let least = turn.clone().fold(-90.0, f64::min);
    // A degree past a quarter of a turn is no reason to show another.
    let least = ((least + SLACK) / 90.0).floor() * 90.0;
    let largest = turn.fold(0.0, f64::max);
    // With no sign when it is none.
    let largest = ((largest - SLACK) / 90.0).ceil() * 90.0 + 0.0;
    let phase = |value: f64| {
        let part = ((largest - value) / (largest - least)).clamp(-0.05, 1.05);
        between(phases.top(), phases.bottom(), part)
    };
    let mut at = largest;
    while at >= least {
        level(&painter, phases, phase(at), &format!("{at:.0}°"), t);
        at -= 45.0;
    }
    let mut at = from;
    while at <= to * 1.001 {
        upright(&painter, plot, x(at), &hertz(at), t);
        at *= 10.0;
    }

    let line = |y: &dyn Fn(&Through) -> f32, ink: Color32| {
        let line = points.iter().map(|point| pos2(x(point.hertz), y(point)));
        painter.add(Shape::line(line.collect(), Stroke::new(1.8, ink)));
    };
    line(&|point| gain(point.decibels()), t.accent);
    line(&|point| phase(point.phase), t.ok);
    for corner in response.corners() {
        let at = corner.at;
        let ends = [
            pos2(x(at.hertz), plot.top()),
            pos2(x(at.hertz), plot.bottom()),
        ];
        let soft = Stroke::new(1.2, t.warn);
        painter.add(Shape::dashed_line(&ends, soft, 4.0, 3.0));
        painter.circle_filled(pos2(x(at.hertz), gain(at.decibels())), 4.0, t.warn);
        painter.circle_filled(pos2(x(at.hertz), phase(at.phase)), 4.0, t.warn);
        // On the side where there is room.
        let is_left = x(at.hertz) < plot.center().x;
        let (side, away) = if is_left {
            (Align2::LEFT_BOTTOM, 6.0)
        } else {
            (Align2::RIGHT_BOTTOM, -6.0)
        };
        let place = pos2(x(at.hertz) + away, gains.bottom() - 4.0);
        painter.text(place, side, hertz(at.hertz), theme::medium(12.0), t.ink);
    }
    let Some(hand) = hand.filter(|at| plot.contains(*at)) else {
        return;
    };
    let far = |point: &&Through| (x(point.hertz) - hand.x).abs();
    let near = points.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
    if let Some(near) = near {
        let place = x(near.hertz);
        painter.vline(place, plot.y_range(), Stroke::new(1.0, t.rule_strong));
        let (pace, gain) = (hertz(near.hertz), near.decibels());
        let text = format!("{pace} · {gain:.1} dB · {:.0}°", near.phase);
        told(&painter, plot, text, t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_under_it_are_round_and_never_too_many() {
        for (top, most, step) in [
            (12_500.0, 13.0, 1_000.0),
            (12_500.0, 4.0, 5_000.0),
            (0.5, 4.0, 0.2),
            (10.0, 0.0, 10.0),
        ] {
            let found = round_step(top, most);
            assert!((found / step - 1.0).abs() < 1e-9, "{top}: {found}");
        }
    }
}
