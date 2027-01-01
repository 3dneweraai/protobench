//! What KiCad gets for a part nobody drew for it: a symbol and a footprint
//! made of what the folder of the part says already. The symbol is the one of
//! our own schematic, and the pads are where its legs go in a breadboard.

use std::fmt::Write as _;

use protobench_library::{Holes, RealLegs, symbol::Faces};
use protobench_project::Kind;

use super::{
    library::{self, Drawing},
    write::{millimeters, quoted},
};
use crate::{
    Fill, PEN, Point, Shape, Stroke,
    cluster::Reach,
    look,
    size::{Spot, up},
    symbols::{self, Pen, Written},
};

/// From hole to hole of a breadboard, and over the gap in its middle.
const PITCH: f64 = 2.54;
const GAP: f64 = 7.62;
/// The most of its body a part shows on a board, to each side: no more than
/// this is believed.
const MOST: f64 = 150.0;

/// A pin of a symbol that is being made.
#[derive(Debug, Clone, Copy)]
struct Pin {
    leg: usize,
    /// Where a wire comes to.
    at: Spot,
    face: Spot,
    /// How long it is, on the grid.
    long: f64,
}

/// A symbol with this name, its legs with these numbers.
pub(super) fn symbol(kind: Kind, name: &str, what: &str, pins: &[Vec<String>]) -> Option<Drawing> {
    let (mut places, strokes, written, is_named) = drawn(kind);
    let mut shapes = String::new();
    for stroke in &strokes {
        if !is_pin(stroke, &mut places) {
            shape(&mut shapes, stroke);
        }
    }
    for one in &written {
        let (text, at) = match one {
            Written::Letter(text, at) => (&text[..], *at),
            Written::Name(leg, at) => (kind.legs().get(*leg).copied().unwrap_or(""), *at),
        };
        let _ = writeln!(
            shapes,
            "\t\t\t(text {} (at {} 0) {FONT})",
            quoted(text),
            xy(at)
        );
    }
    let (numbers, hide) = if is_named {
        ("", "")
    } else {
        ("\t\t(pin_numbers hide)\n", " hide")
    };
    let mut text = format!(
        "\t(symbol {own}\n{numbers}\t\t(pin_names (offset 0.508){hide})\n\t\t\
         (exclude_from_sim no)\n\t\t(in_bom yes)\n\t\t(on_board yes)\n",
        own = quoted(name),
    );
    for (property, value, is_hidden) in [
        ("Reference", kind.letter(), false),
        ("Value", name, false),
        ("Footprint", "", true),
        ("Datasheet", "~", true),
        ("Description", what, true),
    ] {
        let hide = if is_hidden { " (hide yes)" } else { "" };
        let _ = writeln!(
            text,
            "\t\t(property \"{property}\" {} (at 0 0 0) (effects (font (size 1.27 1.27)){hide}))",
            quoted(value)
        );
    }
    let _ = write!(
        text,
        "\t\t(symbol {}\n{shapes}\t\t)\n\t\t(symbol {}\n",
        quoted(&format!("{name}_0_1")),
        quoted(&format!("{name}_1_1")),
    );
    places.sort_by_key(|pin| pin.leg);
    for pin in &places {
        let called = match kind.legs().get(pin.leg) {
            Some(leg) if !leg.is_empty() => leg,
            _ => "~",
        };
        // The way it goes to the body.
        let angle = match pin.face {
            (-1, _) => 0,
            (1, _) => 180,
            (_, 1) => 90,
            _ => 270,
        };
        let at = Point::new(f64::from(pin.at.0), f64::from(pin.at.1));
        for number in pins.get(pin.leg)? {
            let _ = writeln!(
                text,
                "\t\t\t(pin passive line (at {} {angle}) (length {}) (name {} {FONT}) (number {} \
                 {FONT}))",
                xy(at),
                millimeters(pin.long),
                quoted(called),
                quoted(number),
            );
        }
    }
    text.push_str("\t\t)\n\t)");
    // What is known of it is what is read of it, as of any other.
    library::read(text.leak())
}

const FONT: &str = "(effects (font (size 1.27 1.27)))";

/// A point, with `y` up as a library has it.
fn xy(at: Point) -> String {
    format!("{} {}", millimeters(at.x), millimeters(-at.y))
}

/// The symbol of our own schematic: its pins, its strokes, what is written in
/// it, and whether KiCad writes the names of the pins.
fn drawn(kind: Kind) -> (Vec<Pin>, Vec<Stroke>, Vec<Written>, bool) {
    if symbols::lies(kind).is_some() {
        let ends = [(0, 0), (6, 0)];
        let mut pen = Pen::plain();
        let written = symbols::plain(kind, ends, [0, 1], &mut pen);
        let pins = [(0, (-1, 0)), (1, (1, 0))].map(|(leg, face)| Pin {
            leg,
            at: ends[leg],
            face,
            long: 0.0,
        });
        return (pins.to_vec(), pen.strokes, written, false);
    }
    let Some(fixed) = symbols::fixed(kind) else {
        return boxed(kind);
    };
    let reach = fixed.legs.iter().map(|slot| Reach {
        leg: slot.leg,
        at: (slot.at[0], slot.at[1]),
        face: match slot.faces {
            Faces::Board => (-1, 0),
            Faces::Away => (1, 0),
            Faces::Up => (0, -1),
            Faces::Down => (0, 1),
        },
    });
    let reach: Vec<Reach> = reach.collect();
    let places: Vec<usize> = (0..reach.len()).collect();
    let (strokes, written) = symbols::placed(kind, fixed, (0, 0), 1.0, &reach, &places);
    let pins = reach.iter().map(|own| Pin {
        leg: own.leg,
        at: own.at,
        face: own.face,
        long: 0.0,
    });
    (pins.collect(), strokes, written, false)
}

/// Whether a stroke is the metal of a leg that goes straight in, which is then
/// how long its pin is. `places` are in the order the strokes know them by.
fn is_pin(stroke: &Stroke, places: &mut [Pin]) -> bool {
    let (Some(place), Shape::Line { points, .. }) = (stroke.net, &stroke.shape) else {
        return false;
    };
    let (Some(pin), [one, other]) = (places.get_mut(place), &points[..]) else {
        return false;
    };
    let start = Point::new(f64::from(pin.at.0), f64::from(pin.at.1));
    let end = if near(*one, start) {
        *other
    } else if near(*other, start) {
        *one
    } else {
        return false;
    };
    let long = (end.x - start.x).hypot(end.y - start.y);
    let straight = Point::new(
        start.x - f64::from(pin.face.0) * long,
        start.y - f64::from(pin.face.1) * long,
    );
    let is_it = pin.long < long && near(end, straight);
    if is_it {
        pin.long = long;
    }
    is_it
}

fn near(one: Point, other: Point) -> bool {
    (one.x - other.x).abs() < 1e-6 && (one.y - other.y).abs() < 1e-6
}

fn shape(out: &mut String, stroke: &Stroke) {
    let fill = match stroke.fill {
        Fill::Empty => "none",
        Fill::Ink => "outline",
        Fill::Page | Fill::Body | Fill::Board | Fill::Name | Fill::Light(_) => "background",
    };
    let wide = if stroke.width > PEN {
        stroke.width
    } else {
        0.0
    };
    let pen = format!(
        "(stroke (width {}) (type default)) (fill (type {fill}))",
        millimeters(wide)
    );
    let _ = match &stroke.shape {
        Shape::Line { points, closed } => {
            let back = points.first().filter(|_| *closed);
            let points = points.iter().chain(back);
            let points: Vec<String> = points.map(|at| format!("(xy {})", xy(*at))).collect();
            writeln!(out, "\t\t\t(polyline (pts {}) {pen})", points.join(" "))
        }
        Shape::Circle { center, radius } => writeln!(
            out,
            "\t\t\t(circle (center {}) (radius {}) {pen})",
            xy(*center),
            millimeters(*radius)
        ),
    };
}

/// A box with its legs on its sides: what feeds it over it, its ground under
/// it, and the others on the left, or on both sides when they are many.
fn boxed(kind: Kind) -> (Vec<Pin>, Vec<Stroke>, Vec<Written>, bool) {
    /// The most legs there are on the left alone.
    const LEFT: usize = 8;
    let long = |leg: usize| look::width(kind.legs().get(leg).copied().unwrap_or(""));
    let widest = |legs: &[usize]| legs.iter().map(|leg| long(*leg)).fold(0.0, f64::max);
    let even = |far: f64| up(far / 2.0) * 2;
    let count = |legs: &[usize]| i32::try_from(legs.len()).unwrap_or(0);

    let all = || 0..kind.legs().len();
    let is = |leg: usize, names: &[&str]| names.contains(&kind.legs()[leg]);
    let over = |leg: usize| is(leg, &["VCC", "VDD", "VIN", "5V", "3V3", "+5V", "+", "V+"]);
    let under = |leg: usize| is(leg, &["GND", "VSS", "-", "V-"]);
    let top: Vec<usize> = all().filter(|leg| over(*leg)).collect();
    let foot: Vec<usize> = all().filter(|leg| under(*leg)).collect();
    let mut left: Vec<usize> = all().filter(|leg| !over(*leg) && !under(*leg)).collect();
    let right = if left.len() > LEFT {
        left.split_off(left.len().div_ceil(2))
    } else {
        Vec::new()
    };

    // The names over and under go along the pins, past which the others start.
    let names = widest(&left) + widest(&right) + 2.0;
    let half = even(names / 2.0)
        .max(count(&top).max(count(&foot)) * 2)
        .max(4);
    let half = half + half % 2;
    let head = if top.is_empty() {
        2
    } else {
        even(widest(&top) + 1.5)
    };
    let tail = if foot.is_empty() {
        2
    } else {
        even(widest(&foot) + 1.5)
    };
    let rows = (count(&left).max(1) - 1) * 2;
    let high = head + rows + tail;

    let mut pins = Vec::new();
    for (legs, x, face) in [(&left, -half - 2, (-1, 0)), (&right, half + 2, (1, 0))] {
        for (n, leg) in (0..).zip(legs) {
            pins.push((*leg, (x, head + 2 * n), face));
        }
    }
    for (legs, y, face) in [(&top, -2, (0, -1)), (&foot, high + 2, (0, 1))] {
        // With room for the sign of what each is joined to.
        let first = 2 - 2 * count(legs);
        for (n, leg) in (0..).zip(legs) {
            pins.push((*leg, (first + 4 * n, y), face));
        }
    }
    let pins = pins.into_iter().map(|(leg, at, face)| Pin {
        leg,
        at,
        face,
        long: 2.0,
    });
    let mut pen = Pen::plain();
    let wide = f64::from(half);
    pen.rectangle((-wide, 0.0), (wide, f64::from(high)), Fill::Body);
    (pins.collect(), pen.strokes, Vec::new(), true)
}

/// Where the legs of a part go through a board, in millimeters with `y` down,
/// each with the leg it is: none for one that is joined to nothing.
fn holes(kind: Kind) -> Vec<(Option<usize>, f64, f64)> {
    let stands = &kind.package().stands;
    let legs = kind.legs().len();
    let at = |column: usize| f64::from(u32::try_from(column).unwrap_or(0)) * PITCH;
    let rows = stands.rows.map_or(GAP, |rows| f64::from(rows) * PITCH);
    // What stands apart is plugged into a row of pins.
    if stands.apart {
        return (0..legs).map(|leg| (Some(leg), at(leg), 0.0)).collect();
    }
    match &stands.holes {
        Holes::Pair(far) => {
            let far = f64::from(*far) * PITCH;
            let mut all = vec![(Some(0), 0.0, 0.0), (Some(1), far, 0.0)];
            if stands.real_legs == Some(RealLegs::ThreeInLine) {
                // The one in the middle is both, and so is not at its end.
                all = vec![
                    (Some(0), 0.0, 0.0),
                    (Some(1), PITCH, 0.0),
                    (None, 2.0 * PITCH, 0.0),
                ];
            }
            all
        }
        Holes::Gap => {
            let far = 2.0 * PITCH;
            if stands.real_legs == Some(RealLegs::FourAcross) {
                // The two in a column are one contact.
                vec![
                    (Some(0), 0.0, 0.0),
                    (Some(0), 0.0, GAP),
                    (Some(1), far, 0.0),
                    (Some(1), far, GAP),
                ]
            } else {
                vec![(Some(0), 0.0, GAP), (Some(1), far, 0.0)]
            }
        }
        Holes::Row => (0..legs).map(|leg| (Some(leg), at(leg), 0.0)).collect(),
        Holes::Across(front, back) => {
            let front = front.iter().map(|column| (*column, rows));
            let all = front.chain(back.iter().map(|column| (*column, 0.0)));
            let all = all.enumerate();
            all.map(|(leg, (column, y))| (Some(leg), at(usize::from(column)), y))
                .collect()
        }
        Holes::Chip => {
            let side = legs / 2;
            let place = |leg| {
                if leg < side {
                    (Some(leg), at(leg), rows)
                } else {
                    (Some(leg), at(legs - 1 - leg), 0.0)
                }
            };
            (0..legs).map(place).collect()
        }
    }
}

/// Whether what each pad is for is printed by it: where a person plugs
/// something in, which fits in two ways.
pub(super) fn is_told(kind: Kind) -> bool {
    let stands = &kind.package().stands;
    stands.apart || stands.holes == Holes::Row
}

/// A footprint with this name, the pads of its legs with these numbers.
pub(super) fn footprint(kind: Kind, name: &str, what: &str, pins: &[Vec<String>]) -> String {
    let holes = holes(kind);
    let limits = |of: fn(&(Option<usize>, f64, f64)) -> f64| {
        let all = holes.iter().map(of);
        all.fold((f64::MAX, f64::MIN), |(least, most), at| {
            (least.min(at), most.max(at))
        })
    };
    let (left, right) = limits(|hole| hole.1);
    let (top, bottom) = limits(|hole| hole.2);
    // Around its pads, and around its body where that is more.
    let mut room = [left - 1.33, top - 1.33, right + 1.33, bottom + 1.33];
    let stands = &kind.package().stands;
    if !stands.apart {
        let body = &kind.package().drawing.body;
        let settings = kind.settings();
        let [x, _, z] = [0, 1, 2].map(|n| body.at[n].with(&settings));
        let half = body.half.each_ref().map(|half| half.with(&settings));
        let middle = [
            f64::midpoint(left, right) + x,
            f64::midpoint(top, bottom) + z,
        ];
        let is_sound = half.iter().chain(&middle).all(|far| far.abs() <= MOST);
        if is_sound {
            for n in [0, 1] {
                room[n] = room[n].min(middle[n] - half[n]);
                room[n + 2] = room[n + 2].max(middle[n] + half[n]);
            }
        }
    }
    let grown = |by: f64| {
        let [left, top, right, bottom] = room;
        let [a, b, c, d] = [left - by, top - by, right + by, bottom + by].map(mm);
        format!("(fp_rect (start {a} {b}) (end {c} {d})")
    };
    let mut out = format!(
        "(footprint {own}\n\t(version 20241229)\n\t(generator \"protobench\")\n\t(layer \
         \"F.Cu\")\n\t(descr {})\n",
        quoted(what),
        own = quoted(name),
    );
    let middle = mm(f64::midpoint(room[0], room[2]));
    for (property, value, y, layer) in [
        ("Reference", "REF**", room[1] - 1.2, "F.SilkS"),
        ("Value", name, room[3] + 1.2, "F.Fab"),
    ] {
        let _ = writeln!(
            out,
            "\t(property \"{property}\" {} (at {middle} {} 0) (layer \"{layer}\") (effects (font \
             (size 1 1) (thickness 0.15))))",
            quoted(value),
            mm(y),
        );
    }
    out.push_str("\t(attr through_hole)\n");
    for (by, wide, layer) in [
        (0.0, 0.12, "F.SilkS"),
        (0.25, 0.05, "F.CrtYd"),
        (0.0, 0.1, "F.Fab"),
    ] {
        let _ = writeln!(
            out,
            "\t{} (stroke (width {wide}) (type solid)) (fill no) (layer \"{layer}\"))",
            grown(by)
        );
    }
    let (size, drill) = if stands.holes == Holes::Chip && !stands.apart {
        (1.6, 0.8)
    } else {
        (1.7, 1.0)
    };
    for (n, (leg, x, y)) in holes.iter().enumerate() {
        let number = leg.and_then(|leg| pins.get(leg)?.first());
        let form = if n == 0 { "rect" } else { "oval" };
        let _ = writeln!(
            out,
            "\t(pad {} thru_hole {form} (at {} {}) (size {size} {size}) (drill {drill}) (layers \
             \"*.Cu\" \"*.Mask\") (remove_unused_layers no))",
            quoted(number.map_or("", String::as_str)),
            mm(*x),
            mm(*y),
        );
    }
    out.push_str(")\n");
    out
}

/// A length in millimeters as a file has it.
fn mm(length: f64) -> String {
    let text = format!("{length:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}
