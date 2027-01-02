//! How each part is wired to an Arduino Uno, as a small drawing: the pins on
//! the left, the legs on the right, and between them the wires, with what has
//! to be in line with them or across them.
//!
//! What goes where is said in the folder of each part, and one routine draws
//! them all, so that they are read the same way.

use eframe::egui::{
    self, Align2, Color32, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureId, Ui,
    Vec2, pos2, vec2,
};
use protobench_project::{
    Kind,
    guide::{Bit, Pin, Row, Way, Wiring},
};

use crate::{
    guide::{Words, say, words_of},
    panels::portrait,
    text::tr,
    theme::{self, Tokens},
};

/// Between two wires.
const PITCH: f32 = 24.0;
/// The same where something goes across them.
const ACROSS: f32 = 46.0;
/// How wide the board and the part are drawn.
const BLOCK: f32 = 72.0;
/// Around the drawing.
const EDGE: f32 = 8.0;
/// What is over the first wire, in the board and in the part.
const HEAD: f32 = 52.0;
/// How far the coil of a motor needs over its wire, for the diode.
const OVER: f32 = 14.0;

/// What is written beside a pin on the board.
fn label(pin: Pin) -> String {
    match pin {
        Pin::Five => "5V".to_owned(),
        Pin::Three => "3V3".to_owned(),
        Pin::Ground => "GND".to_owned(),
        Pin::Digital(n) => n.to_string(),
        Pin::Pwm(n) => format!("~{n}"),
        Pin::Analog(n) => format!("A{n}"),
        Pin::Sda => "A4".to_owned(),
        Pin::Scl => "A5".to_owned(),
    }
}

/// Which sort of pin it is, when that matters.
fn sort(pin: Pin) -> &'static str {
    match pin {
        Pin::Five | Pin::Three | Pin::Ground => "",
        Pin::Digital(_) => "digital",
        Pin::Pwm(_) => "PWM",
        Pin::Analog(_) => tr("analog", "analógico"),
        Pin::Sda => "SDA",
        Pin::Scl => "SCL",
    }
}

fn ink(pin: Option<Pin>, t: Tokens) -> Color32 {
    match pin {
        Some(Pin::Five | Pin::Three) => t.danger,
        None | Some(Pin::Ground) => t.ink_dim,
        Some(_) => t.accent,
    }
}

/// The room it takes along the wire.
fn long(bit: &Bit) -> f32 {
    match bit {
        Bit::Resistor(_) => 26.0,
        Bit::Led | Bit::Diode => 12.0,
        Bit::Load | Bit::Motor => 20.0,
        Bit::Wire => 0.0,
    }
}

fn bit_told(bit: &Bit) -> String {
    match bit {
        Bit::Resistor(value) => format!("{} {value}", tr("resistor of", "resistor de")),
        Bit::Led => "LED".to_owned(),
        Bit::Load => tr("motor with a diode across it", "motor com um diodo junto").to_owned(),
        Bit::Motor => "motor".to_owned(),
        Bit::Diode => tr("diode", "diodo").to_owned(),
        Bit::Wire => tr("wire", "fio").to_owned(),
    }
}

/// How each part is wired, for the sketch that `guide` has of it.
fn scheme(kind: Kind) -> &'static Wiring {
    &kind.package().guide.wiring
}

/// A leg as it is written: a hyphen is a minus there.
fn leg(name: &str) -> &str {
    if name == "-" { "−" } else { name }
}

/// The legs one wire goes to, in the room there is for them.
fn legs(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => leg(one).to_owned(),
        [one, other] => format!("{} {}", leg(one), leg(other)),
        [first, .., last] => format!("{}–{}", leg(first), leg(last)),
    }
}

/// The legs that nothing goes to.
pub(crate) fn free(kind: Kind) -> Vec<&'static str> {
    let rows = &scheme(kind).rows;
    let used = |name: &str| rows.iter().flat_map(|row| &row.legs).any(|leg| leg == name);
    let mut free = Vec::new();
    for &name in kind.legs() {
        if !name.is_empty() && !used(name) && !free.contains(&name) {
            free.push(name);
        }
    }
    free
}

/// What there is to say of the drawing.
pub(crate) fn note(kind: Kind) -> Option<Words> {
    scheme(kind).note.as_ref().map(words_of)
}

/// The whole drawing in words, for who does not see it.
pub(crate) fn told(kind: Kind) -> String {
    let scheme = scheme(kind);
    let mut told = Vec::new();
    for row in &scheme.rows {
        let from = match (row.way, row.pin, &row.other) {
            (Way::Collector, ..) => {
                tr("collector of a transistor", "coletor de um transistor").to_owned()
            }
            (_, Some(pin), _) => label(pin),
            (_, None, Some(other)) => say(words_of(other)).to_owned(),
            (_, None, None) => continue,
        };
        let mut line = vec![from];
        line.extend(row.through.iter().map(bit_told));
        match row.way {
            Way::Base => line.push(tr("base of the transistor", "base do transistor").to_owned()),
            Way::Emitter => {
                line.push(tr("emitter of the transistor", "emissor do transistor").to_owned());
            }
            Way::Straight | Way::Collector if !row.legs.is_empty() => line.push(legs(&row.legs)),
            Way::Straight | Way::Collector => {}
        }
        let mut line = line.join(" → ");
        if let Some(bit) = &row.to_next {
            let across = tr("and to the next one", "e ao próximo");
            line = format!("{line}, {across}: {}", bit_told(bit));
        }
        told.push(line);
    }
    format!("{} {}", tr("Wiring:", "Ligação:"), told.join("; "))
}

/// A resistor along a wire, or across two of them.
fn draw_resistor(painter: &egui::Painter, middle: Pos2, along: Vec2, stroke: Stroke) {
    let side = along.rot90();
    let mut points = vec![middle - along * 13.0];
    let steps = [-10.0, -6.0, -2.0, 2.0, 6.0, 10.0];
    for (n, at) in steps.into_iter().enumerate() {
        let out = if n % 2 == 0 { 4.5 } else { -4.5 };
        points.push(middle + along * at + side * out);
    }
    points.push(middle + along * 13.0);
    painter.add(Shape::line(points, stroke));
}

/// A diode, the current going `along`.
fn draw_diode(painter: &egui::Painter, middle: Pos2, along: Vec2, stroke: Stroke) {
    let side = along.rot90() * 5.5;
    let (back, front) = (middle - along * 6.0, middle + along * 6.0);
    let points = vec![back + side, back - side, front];
    painter.add(Shape::convex_polygon(points, stroke.color, Stroke::NONE));
    painter.line_segment([front + side, front - side], stroke);
}

/// The same with two rays that leave it: a light.
fn draw_led(painter: &egui::Painter, t: Tokens, middle: Pos2, along: Vec2) {
    let stroke = Stroke::new(1.5, t.warn);
    draw_diode(painter, middle, along, stroke);
    for by in [-1.0, 4.0] {
        let from = middle + vec2(by, -7.0);
        painter.line_segment([from, from + vec2(3.0, -4.0)], Stroke::new(1.2, t.warn));
    }
}

fn draw_motor(painter: &egui::Painter, t: Tokens, middle: Pos2) {
    let stroke = Stroke::new(1.5, t.ink);
    painter.circle(middle, 10.0, t.surface, stroke);
    let center = Align2::CENTER_CENTER;
    painter.text(middle, center, "M", theme::bold(10.5), t.ink);
}

/// What is written by a resistor.
fn value(painter: &egui::Painter, t: Tokens, at: Pos2, align: Align2, text: &str) {
    painter.text(at, align, text, theme::medium(9.5), t.ink);
}

/// Something in line with a wire.
fn draw_in_line(painter: &egui::Painter, t: Tokens, middle: Pos2, bit: &Bit, wire: Stroke) {
    let right = vec2(1.0, 0.0);
    match bit {
        Bit::Resistor(ohms) => {
            draw_resistor(painter, middle, right, Stroke::new(1.5, t.ink));
            let at = middle - vec2(0.0, 6.0);
            value(painter, t, at, Align2::CENTER_BOTTOM, ohms);
        }
        Bit::Led => draw_led(painter, t, middle, -right),
        Bit::Diode => draw_diode(painter, middle, right, Stroke::new(1.5, t.ink)),
        Bit::Motor => draw_motor(painter, t, middle),
        Bit::Load => {
            let over = middle - vec2(0.0, OVER + 4.0);
            let points = [
                middle + vec2(-16.0, 0.0),
                over + vec2(-16.0, 0.0),
                over + vec2(16.0, 0.0),
                middle + vec2(16.0, 0.0),
            ];
            painter.add(Shape::line(points.to_vec(), wire));
            draw_diode(painter, over, -right, Stroke::new(1.5, t.ink));
            draw_motor(painter, t, middle);
        }
        Bit::Wire => {}
    }
}

/// Something that joins a wire to the one under it.
fn draw_across(painter: &egui::Painter, t: Tokens, (top, bottom): (Pos2, Pos2), bit: &Bit) {
    let middle = top + (bottom - top) / 2.0;
    let down = vec2(0.0, 1.0);
    let half = down * long(bit) / 2.0;
    let wire = Stroke::new(1.5, t.ink_dim);
    painter.line_segment([top, middle - half], wire);
    painter.line_segment([middle + half, bottom], wire);
    match bit {
        Bit::Resistor(ohms) => {
            draw_resistor(painter, middle, down, Stroke::new(1.5, t.ink));
            let at = middle + vec2(8.0, 0.0);
            value(painter, t, at, Align2::LEFT_CENTER, ohms);
        }
        Bit::Motor | Bit::Load => draw_motor(painter, t, middle),
        Bit::Diode => draw_diode(painter, middle, -down, Stroke::new(1.5, t.ink)),
        Bit::Led => draw_led(painter, t, middle, down),
        Bit::Wire => {}
    }
}

/// The transistor that three rows go to: up to the first of them, at the
/// second, and down to the third. Answers where its legs go up and down.
fn draw_transistor(painter: &egui::Painter, t: Tokens, middle: Pos2) -> f32 {
    let stroke = Stroke::new(1.5, t.ink);
    painter.circle(middle, 11.0, t.surface, stroke);
    let bar = middle.x - 4.0;
    let legs = middle.x + 4.0;
    let y = middle.y;
    painter.line_segment([pos2(bar, y - 6.0), pos2(bar, y + 6.0)], stroke);
    painter.line_segment([pos2(middle.x - 11.0, y), pos2(bar, y)], stroke);
    painter.line_segment([pos2(bar, y - 2.0), pos2(legs, y - 10.0)], stroke);
    let (from, to) = (pos2(bar, y + 2.0), pos2(legs, y + 10.0));
    painter.line_segment([from, to], stroke);
    // The arrow of the emitter, which points where the current goes.
    let along = (to - from).normalized();
    let side = along.rot90() * 2.6;
    let back = to - along * 5.5;
    let arrow = vec![to, back + side, back - side];
    painter.add(Shape::convex_polygon(arrow, t.ink, Stroke::NONE));
    legs
}

/// How far down each wire is, and how tall it all is.
fn heights(scheme: &Wiring) -> (Vec<f32>, f32) {
    let mut at = HEAD;
    let mut all = Vec::new();
    for row in &scheme.rows {
        if row.through.contains(&Bit::Load) {
            at += OVER;
        }
        all.push(at);
        let is_apart = row.to_next.as_ref().is_some_and(|bit| *bit != Bit::Wire);
        at += if is_apart { ACROSS } else { PITCH };
    }
    (all, at - PITCH + 20.0)
}

/// The pin a wire leaves from, and the leg it goes to.
fn draw_ends(painter: &egui::Painter, t: Tokens, (from, to): (Pos2, Pos2), row: &Row) {
    let ink = ink(row.pin, t);
    let font = egui::FontId::monospace(11.0);
    if let Some(pin) = row.pin {
        let at = from - vec2(9.0, 0.0);
        let written = painter.text(at, Align2::RIGHT_CENTER, label(pin), font.clone(), t.ink);
        let at = pos2(written.left() - 4.0, from.y);
        let small = theme::regular(8.5);
        painter.text(at, Align2::RIGHT_CENTER, sort(pin), small, t.ink_faint);
        painter.circle_filled(from, 3.0, ink);
    }
    if !row.legs.is_empty() {
        let at = to + vec2(9.0, 0.0);
        painter.text(at, Align2::LEFT_CENTER, legs(&row.legs), font, t.ink);
        painter.circle_filled(to, 3.0, ink);
    }
}

/// The board and the part, each a block with what it is at the top.
fn draw_blocks(painter: &egui::Painter, t: Tokens, [board, part]: [Rect; 2], picture: TextureId) {
    let edge = Stroke::new(1.0, t.rule_strong);
    for block in [board, part] {
        painter.rect_filled(block, 8.0, t.surface);
        painter.rect_stroke(block, 8.0, edge, StrokeKind::Inside);
    }
    let center = Align2::CENTER_CENTER;
    let head = board.center_top() + vec2(0.0, 17.0);
    painter.text(head, center, "Arduino", theme::bold(9.5), t.ink_dim);
    let head = Rect::from_center_size(part.center_top() + vec2(0.0, 18.0), Vec2::splat(30.0));
    portrait(painter, picture, head, Color32::WHITE);
}

/// Draws how a part is wired, as wide as there is room for.
pub(crate) fn draw(ui: &mut Ui, kind: Kind, picture: TextureId) -> Response {
    let t = theme::of(ui);
    let scheme = scheme(kind);
    let (rows, tall) = heights(scheme);
    let size = vec2(ui.available_width().min(420.0), tall);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
    painter.rect_filled(rect, 12.0, t.inset);

    let inside = rect.shrink(EDGE);
    let block = vec2(BLOCK, inside.height());
    let board = Rect::from_min_size(inside.min, block);
    let part = Rect::from_min_size(pos2(inside.right() - BLOCK, inside.top()), block);
    draw_blocks(&painter, t, [board, part], picture);

    let (left, right) = (board.right(), part.left());
    let wide = right - left;
    // Where what goes across is: a resistor has its value beside it.
    let across = |bit: &Bit| match bit {
        Bit::Resistor(_) => left + wide * 0.56,
        Bit::Wire => left + wide * 0.8,
        _ => right - 18.0,
    };
    let line = |n: usize| rect.top() + rows[n];
    let base = scheme.rows.iter().position(|row| row.way == Way::Base);
    let legs_of = base.map(|n| {
        let middle = pos2(left + wide * 0.56, line(n));
        draw_transistor(&painter, t, middle)
    });

    for (n, row) in scheme.rows.iter().enumerate() {
        let y = line(n);
        let ink = ink(row.pin, t);
        let wire = Stroke::new(1.8, ink);
        // What joins it to the one over it, or to the one under it.
        let over = n
            .checked_sub(1)
            .and_then(|n| scheme.rows[n].to_next.as_ref());
        let joined = over.or(row.to_next.as_ref());
        let turn = legs_of.unwrap_or(right);
        let (from, to) = match row.way {
            Way::Straight if row.legs.is_empty() => (left, joined.map_or(right, across)),
            Way::Straight => (left, right),
            Way::Collector => (turn, right),
            Way::Base => (left, turn - 15.0),
            Way::Emitter => (left, turn),
        };
        // The wire, but where something is in line with it.
        let end = if joined == Some(&Bit::Wire) && !row.through.is_empty() {
            across(&Bit::Wire)
        } else {
            to
        };
        let mut x = from;
        if let Some(other) = &row.other {
            // What is beside the board is written beside it.
            let at = pos2(left + 10.0, y);
            let (align, font) = (Align2::LEFT_CENTER, theme::medium(9.5));
            let written = painter.text(at, align, say(words_of(other)), font, t.ink);
            x = written.right() + 6.0;
            painter.circle_filled(pos2(x, y), 3.0, ink);
        }
        let mut place = 0.0;
        for bit in &row.through {
            place += 1.0;
            let many = f32::from(u8::try_from(row.through.len()).unwrap_or(u8::MAX));
            let middle = pos2(from + (end - from) * place / (many + 1.0), y);
            painter.hline(x..=middle.x - long(bit) / 2.0, y, wire);
            draw_in_line(&painter, t, middle, bit, wire);
            x = middle.x + long(bit) / 2.0;
        }
        painter.hline(x..=to, y, wire);
        match (row.way, base) {
            (Way::Collector, Some(base)) => {
                painter.vline(turn, y..=line(base) - 10.0, wire);
            }
            (Way::Emitter, Some(base)) => {
                painter.vline(turn, line(base) + 10.0..=y, wire);
            }
            _ => {}
        }
        draw_ends(&painter, t, (pos2(left, y), pos2(right, y)), row);
    }
    for (n, row) in scheme.rows.iter().enumerate() {
        let Some(bit) = &row.to_next else { continue };
        let x = across(bit);
        let ends = (pos2(x, line(n)), pos2(x, line(n + 1)));
        draw_across(&painter, t, ends, bit);
        painter.circle_filled(ends.0, 2.6, t.ink_dim);
        painter.circle_filled(ends.1, 2.6, t.ink_dim);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, told(kind)));
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{guide, library};

    #[test]
    fn every_wire_goes_to_a_leg_the_part_has() {
        for kind in library::kinds() {
            let has = kind.legs();
            let scheme = scheme(kind);
            assert!(scheme.rows.len() > 1, "{kind:?}");
            for name in scheme.rows.iter().flat_map(|row| &row.legs) {
                // One with no name goes by its place.
                let place = name.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
                let unnamed = place.and_then(|n| has.get(n)) == Some(&"");
                assert!(
                    has.contains(&name.as_str()) || unnamed,
                    "{kind:?} has no {name}"
                );
            }
            let last = scheme.rows.last().unwrap();
            assert_eq!(last.to_next, None, "{kind:?}");
        }
    }

    #[test]
    fn the_only_legs_left_free_are_the_ones_that_may_be() {
        for kind in library::kinds() {
            let free = free(kind);
            let expected: &[&str] = match kind.package().id.as_str() {
                "dht11" | "dht22" | "relay" => &["NC"],
                "seven_segment" => &["DP"],
                "shift_register" => &["Q7S"],
                "ds1307" => &["SQW"],
                "ds3231" => &["SQW", "32K"],
                "a4988" => &["ENABLE", "MS1", "MS2", "MS3"],
                "mpu6050" => &["XDA", "XCL", "AD0", "INT"],
                // Any other says of each that it may be, or wires or tells of
                // one of the same row: `A1` is as `A0` is.
                _ => {
                    let note = note(kind).unwrap_or_default();
                    let needs = crate::library::needs(kind);
                    let told = crate::guide::how(kind).into_iter().chain(note).chain(needs);
                    let is_apart = |c: char| !c.is_alphanumeric() && !"+-".contains(c);
                    let told: Vec<&str> = told.flat_map(|text| text.split(is_apart)).collect();
                    let row = |leg: &str| leg.trim_end_matches(|c: char| c.is_ascii_digit()).len();
                    for leg in &free {
                        let is_like = |other: &&str| {
                            !other.is_empty() && leg[..row(leg)] == other[..row(other)]
                        };
                        let mut wired = kind.legs().iter().filter(|other| !free.contains(other));
                        let is_told = told.contains(leg) || wired.any(is_like);
                        // A number in a text may be of anything.
                        let is_named = row(leg) > 0;
                        assert!(
                            is_told || is_named && told.iter().any(is_like),
                            "{kind:?} says nothing of {leg}"
                        );
                    }
                    continue;
                }
            };
            assert_eq!(free, expected, "{kind:?}");
        }
    }

    #[test]
    fn no_pin_has_two_wires_and_only_some_have_pwm() {
        for kind in library::kinds() {
            let mut seen = Vec::new();
            for pin in scheme(kind).rows.iter().filter_map(|row| row.pin) {
                if let Pin::Pwm(n) = pin {
                    assert!([3, 5, 6, 9, 10, 11].contains(&n), "{kind:?}");
                }
                if !matches!(pin, Pin::Five | Pin::Three | Pin::Ground) {
                    assert!(!seen.contains(&pin), "{kind:?}: {pin:?}");
                    seen.push(pin);
                }
            }
        }
    }

    #[test]
    fn what_gives_3_3_volts_is_written_as_on_the_board_and_is_no_signal() {
        assert_eq!((&*label(Pin::Three), sort(Pin::Three)), ("3V3", ""));
    }

    #[test]
    fn a_sketch_reads_the_analog_pin_that_the_drawing_shows() {
        for kind in library::kinds() {
            let code = guide::practice(kind).code;
            for pin in scheme(kind).rows.iter().filter_map(|row| row.pin) {
                if let Pin::Analog(_) = pin {
                    assert!(code.contains(&label(pin)), "{kind:?}");
                }
            }
            assert!(told(kind).contains(" → "), "{kind:?}");
        }
    }
}
