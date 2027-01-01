//! The files a factory makes a board from: a Gerber for each layer, and what
//! its drill follows, both by the formats all of them read: RS-274X with the
//! attributes of X2, and Excellon.

use std::{collections::BTreeMap, fmt::Write as _};

use crate::{
    board::Board,
    footprint::{Form, Mark, Stroke, circle},
    ink::{Ink, Layer, SHEET, Use},
    route::{Side, VIA_HOLE},
    shape::{At, Length, MM, length, mm, told},
};

/// What a layer is in the name of its file and in the file itself. The names
/// are the ones of Protel, which factories tell one layer from another by.
fn names(layer: Layer) -> (&'static str, &'static str, &'static str) {
    match layer {
        Layer::Copper(Side::Front) => ("F_Cu.gtl", "Copper,L1,Top", "Positive"),
        Layer::Copper(Side::Back) => ("B_Cu.gbl", "Copper,L2,Bot", "Positive"),
        Layer::Mask(Side::Front) => ("F_Mask.gts", "Soldermask,Top", "Negative"),
        Layer::Mask(Side::Back) => ("B_Mask.gbs", "Soldermask,Bot", "Negative"),
        Layer::Print(Side::Front) => ("F_Silkscreen.gto", "Legend,Top", "Positive"),
        Layer::Print(Side::Back) => ("B_Silkscreen.gbo", "Legend,Bot", "Positive"),
        Layer::Edge => ("Edge_Cuts.gm1", "Profile,NP", ""),
    }
}

/// What a file is called.
pub(crate) fn file_name(project: &str, layer: Layer) -> String {
    format!("{project}-{}", names(layer).0)
}

/// A length as a Gerber has it: in millionths of a millimeter.
fn whole(length: Length) -> i64 {
    i64::from(length) * 100
}

/// A place on the sheet the board is on, with `y` up.
fn place(at: At) -> String {
    let at = at.plus(SHEET);
    format!("X{}Y{}", whole(at.x), -whole(at.y))
}

/// What draws, by the number it is chosen with.
#[derive(Default)]
struct Tools {
    text: String,
    /// The tool of each shape and use.
    known: BTreeMap<(String, &'static str), u32>,
}

impl Tools {
    fn of(&mut self, shape: String, what: &'static str) -> u32 {
        let next = 10 + u32::try_from(self.known.len()).unwrap_or(0);
        let text = &mut self.text;
        *self
            .known
            .entry((shape, what))
            .or_insert_with_key(|(shape, what)| {
                if !what.is_empty() {
                    let _ = writeln!(text, "%TA.AperFunction,{what}*%");
                }
                let _ = writeln!(text, "%ADD{next}{shape}*%");
                if !what.is_empty() {
                    text.push_str("%TD*%\n");
                }
                next
            })
    }
}

/// The shape of a pad, as a Gerber tells it.
fn shape(size: At, form: Form, macros: &mut BTreeMap<String, String>) -> String {
    let both = format!("{}X{}", decimal(size.x), decimal(size.y));
    match form {
        Form::Oval if size.x == size.y => format!("C,{}", decimal(size.x)),
        Form::Oval => format!("O,{both}"),
        Form::Rect => format!("R,{both}"),
        Form::RoundRect(ratio) => {
            // Two rectangles that cross, and a circle at each corner.
            let round = length(mm(size.x.min(size.y)) * ratio);
            let name = format!("Round{}x{}r{round}", size.x, size.y);
            let mut own = format!(
                "%AM{name}*\n21,1,{},{},0,0,0*\n21,1,{},{},0,0,0*\n",
                decimal(size.x),
                decimal(size.y - 2 * round),
                decimal(size.x - 2 * round),
                decimal(size.y),
            );
            let (x, y) = (mm(size.x) / 2.0 - mm(round), mm(size.y) / 2.0 - mm(round));
            for (x, y) in [(x, y), (-x, y), (-x, -y), (x, -y)] {
                let _ = writeln!(own, "1,1,{},{x:.6},{y:.6}*", decimal(2 * round));
            }
            own.truncate(own.trim_end().len());
            own.push_str("%\n");
            macros.insert(name.clone(), own);
            name
        }
    }
}

fn decimal(length: Length) -> String {
    format!("{:.6}", mm(length))
}

/// A text as an attribute takes it: with nothing that would end it.
fn plain(text: &str) -> String {
    let is_kept = |letter: &char| !matches!(letter, '*' | '%' | '\\' | ',') && !letter.is_control();
    text.chars().filter(is_kept).collect()
}

/// A layer, as a Gerber.
pub(crate) fn layer(board: &Board, layer: Layer) -> String {
    let (_, function, polarity) = names(layer);
    let is_copper = matches!(layer, Layer::Copper(_));
    let mut tools = Tools::default();
    let mut macros = BTreeMap::new();
    let mut body = String::new();
    let mut now = 0;
    let mut choose = |body: &mut String, tool: u32| {
        if tool != now {
            let _ = writeln!(body, "D{tool}*");
            now = tool;
        }
    };
    for ink in board.ink(layer) {
        let (what, net) = match &ink {
            Ink::Flash { what, net, .. } | Ink::Line(_, what, net) => (what.clone(), *net),
            Ink::Full(_) => (Use::Other, None),
        };
        let function = match (&what, layer) {
            (Use::Pad(..), Layer::Copper(_)) => "ComponentPad",
            (Use::Via, _) => "ViaPad",
            (Use::Track, _) => "Conductor",
            (_, Layer::Edge) => "Profile",
            _ => "",
        };
        // What it is of, for whoever tests the board once it is made.
        let mut has_told = false;
        if is_copper {
            if let Use::Pad(part, number) = &what {
                let _ = writeln!(body, "%TO.P,{},{}*%", plain(part), plain(number));
                has_told = true;
            }
            if let Some(net) = net.and_then(|net| board.nets.get(net)) {
                let _ = writeln!(body, "%TO.N,{}*%", plain(net));
                has_told = true;
            }
        }
        match ink {
            Ink::Flash { at, size, form, .. } => {
                let shape = shape(size, form, &mut macros);
                choose(&mut body, tools.of(shape, function));
                let _ = writeln!(body, "{}D03*", place(at));
            }
            Ink::Line(line, ..) => {
                let tool = tools.of(format!("C,{}", decimal(line.width)), function);
                choose(&mut body, tool);
                draw(&mut body, line);
            }
            Ink::Full(points) => {
                body.push_str("G36*\n");
                for (n, at) in points.iter().chain(points.first()).enumerate() {
                    let how = if n == 0 { 2 } else { 1 };
                    let _ = writeln!(body, "{}D0{how}*", place(*at));
                }
                body.push_str("G37*\n");
            }
        }
        if has_told {
            body.push_str("%TD*%\n");
        }
    }
    let mut out = String::from("%TF.GenerationSoftware,3D New Era AI,Protobench*%\n");
    let _ = writeln!(
        out,
        "%TF.SameCoordinates,Original*%\n%TF.FileFunction,{function}*%"
    );
    if !polarity.is_empty() {
        let _ = writeln!(out, "%TF.FilePolarity,{polarity}*%");
    }
    out.push_str("%FSLAX46Y46*%\n%MOMM*%\n%LPD*%\nG01*\nG75*\n");
    out.extend(macros.into_values());
    out.push_str(&tools.text);
    out.push_str(&body);
    out.push_str("M02*\n");
    out
}

/// Draws a line with the tool that was chosen.
fn draw(body: &mut String, line: Stroke) {
    let mut round = |one: At, middle: (f64, f64), other: At, is_right: bool| {
        // From where it starts to its middle, with `y` up.
        let (x, y) = one.point();
        let (i, j) = (length(middle.0 - x), -length(middle.1 - y));
        let way = if is_right { "G02" } else { "G03" };
        let _ = writeln!(
            body,
            "{}D02*\n{way}*\n{}I{}J{}D01*\nG01*",
            place(one),
            place(other),
            whole(i),
            whole(j)
        );
    };
    match line.mark {
        Mark::Circle(middle, radius) => {
            let start = At::new(middle.x + radius, middle.y);
            round(start, middle.point(), start, false);
        }
        Mark::Arc(one, mid, other) => match circle(one, mid, other) {
            // With `y` down, an angle that grows goes as a clock does.
            Some((middle, _, _, sweep)) => round(one, middle, other, sweep > 0.0),
            None => {
                let _ = writeln!(body, "{}D02*\n{}D01*", place(one), place(other));
            }
        },
        Mark::Line(one, other) => {
            let _ = writeln!(body, "{}D02*\n{}D01*", place(one), place(other));
        }
    }
}

/// What the drill follows: the holes that have copper in them, or the ones
/// that have none. `None` where there are none.
pub(crate) fn drill(board: &Board, is_plated: bool) -> Option<String> {
    // The holes of each tool, by how wide it is.
    let mut tools: BTreeMap<Length, Vec<(At, At)>> = BTreeMap::new();
    for hole in board.drilled() {
        if hole.is_plated == is_plated {
            let wide = hole.size.x.min(hole.size.y);
            let half = At::new((hole.size.x - wide) / 2, (hole.size.y - wide) / 2);
            let one = At::new(hole.at.x - half.x, hole.at.y - half.y);
            tools
                .entry(wide)
                .or_default()
                .push((one, hole.at.plus(half)));
        }
    }
    if is_plated {
        let vias = board.vias.iter().map(|via| (via.at, via.at));
        let mut vias = vias.peekable();
        if vias.peek().is_some() {
            tools.entry(VIA_HOLE).or_default().extend(vias);
        }
    }
    if tools.is_empty() {
        return None;
    }
    let what = if is_plated {
        "Plated,1,2,PTH"
    } else {
        "NonPlated,1,2,NPTH"
    };
    let mut out = format!(
        "M48\n; #@! TF.GenerationSoftware,3D New Era AI,Protobench\n; #@! TF.FileFunction,{what}\n\
         FMAT,2\nMETRIC\n"
    );
    for (n, wide) in (1..).zip(tools.keys()) {
        let _ = writeln!(out, "T{n}C{:.3}", mm(*wide));
    }
    out.push_str("%\nG90\nG05\n");
    for (n, holes) in (1..).zip(tools.values()) {
        let _ = writeln!(out, "T{n}");
        for (one, other) in holes {
            let on = |at: &At| {
                let at = at.plus(SHEET);
                format!("X{}Y{}", point(at.x), point(-at.y))
            };
            if one == other {
                let _ = writeln!(out, "{}", on(one));
            } else {
                let _ = writeln!(out, "{}G85{}", on(one), on(other));
            }
        }
    }
    out.push_str("M30\n");
    Some(out)
}

/// A length with a point in it, always: with none, some would read it by
/// another scale.
fn point(length: Length) -> String {
    let text = told(length);
    if length % MM == 0 {
        format!("{text}.0")
    } else {
        text
    }
}
