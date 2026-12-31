//! The board as KiCad has it, in the project its schematic is in: every part
//! with its footprint, every net, the copper, and the rules it is held to. A
//! board that is not done is ended there.

use std::fmt::Write as _;

use protobench_schematic::kicad::{File, Sx, exactly, quoted};

use crate::{
    board::{Board, Placed},
    check::RULES,
    font,
    footprint::Mark,
    ink::{CUT, SHEET, edge},
    route::{Side, THIN, VIA, VIA_HOLE, WIDE},
    shape::{At, Length, mm, told},
};

/// The version of the format, which KiCad 8 and all after it open.
const VERSION: u32 = 20_240_108;

const LAYERS: &str = "\t(layers
\t\t(0 \"F.Cu\" signal)
\t\t(31 \"B.Cu\" signal)
\t\t(32 \"B.Adhes\" user \"B.Adhesive\")
\t\t(33 \"F.Adhes\" user \"F.Adhesive\")
\t\t(34 \"B.Paste\" user)
\t\t(35 \"F.Paste\" user)
\t\t(36 \"B.SilkS\" user \"B.Silkscreen\")
\t\t(37 \"F.SilkS\" user \"F.Silkscreen\")
\t\t(38 \"B.Mask\" user)
\t\t(39 \"F.Mask\" user)
\t\t(40 \"Dwgs.User\" user \"User.Drawings\")
\t\t(41 \"Cmts.User\" user \"User.Comments\")
\t\t(42 \"Eco1.User\" user \"User.Eco1\")
\t\t(43 \"Eco2.User\" user \"User.Eco2\")
\t\t(44 \"Edge.Cuts\" user)
\t\t(45 \"Margin\" user)
\t\t(46 \"B.CrtYd\" user \"B.Courtyard\")
\t\t(47 \"F.CrtYd\" user \"F.Courtyard\")
\t\t(48 \"B.Fab\" user)
\t\t(49 \"F.Fab\" user)
\t)
";

/// Every file of the project: those of its schematic, and the board.
pub(crate) fn files(board: &Board) -> Vec<File> {
    let export = &board.circuit.export;
    let name = &export.name;
    let mut files = export.files.clone();
    for file in &mut files {
        if file.name.ends_with(".kicad_pro") {
            file.text = project(board);
        }
    }
    let own = [
        (format!("{name}.kicad_pcb"), text(board)),
        (format!("{name}.kicad_dru"), rules()),
    ];
    // After the one a person opens.
    for (n, (name, text)) in own.into_iter().enumerate() {
        files.insert((n + 1).min(files.len()), File { name, text });
    }
    files
}

/// A place on the sheet.
fn place(at: At) -> String {
    let at = at.plus(SHEET);
    format!("{} {}", told(at.x), told(at.y))
}

fn layer(side: Side) -> &'static str {
    match side {
        Side::Front => "F.Cu",
        Side::Back => "B.Cu",
    }
}

/// The board.
fn text(board: &Board) -> String {
    let id = |of: &str| board.circuit.id(&format!("board {of}"));
    let mut out = format!(
        "(kicad_pcb\n\t(version {VERSION})\n\t(generator \"protobench\")\n\t\
         (generator_version \"8.0\")\n\t(general\n\t\t(thickness 1.6)\n\t\t\
         (legacy_teardrops no)\n\t)\n\t(paper \"A4\")\n\t(title_block\n\t\t(title {})\n\t\t\
         (comment 1 \"Made with Protobench\")\n\t)\n{LAYERS}\t(setup\n\t\t\
         (pad_to_mask_clearance 0)\n\t\t(allow_soldermask_bridges_in_footprints no)\n\t)\n\t\
         (net 0 \"\")\n",
        quoted(&board.name)
    );
    for (n, net) in (1..).zip(&board.nets) {
        let _ = writeln!(out, "\t(net {n} {})", exactly(net));
    }
    for placed in &board.placed {
        footprint(&mut out, board, placed);
    }
    for (n, mark) in edge(board.area).into_iter().enumerate() {
        let (shape, middle) = match mark {
            Mark::Arc(_, mid, _) => ("gr_arc", format!(" (mid {})", place(mid))),
            _ => ("gr_line", String::new()),
        };
        let (Mark::Line(one, other) | Mark::Arc(one, _, other)) = mark else {
            continue;
        };
        let _ = writeln!(
            out,
            "\t({shape} (start {}){middle} (end {}) (stroke (width {}) (type default)) \
             (layer \"Edge.Cuts\") (uuid \"{}\"))",
            place(one),
            place(other),
            told(CUT),
            id(&format!("edge {n}")),
        );
    }
    let mut groups = String::new();
    for (n, word) in board.words.iter().enumerate() {
        let mut members = Vec::new();
        for (m, (one, other)) in word.lines.iter().enumerate() {
            let own = id(&format!("word {n} {m}"));
            let _ = writeln!(
                out,
                "\t(gr_line (start {}) (end {}) (stroke (width {}) (type solid)) (layer \"{}\") \
                 (uuid \"{own}\"))",
                place(*one),
                place(*other),
                told(font::THICK),
                match word.side {
                    Side::Front => "F.SilkS",
                    Side::Back => "B.SilkS",
                },
            );
            members.push(own);
        }
        // They go with the part they are of when it is moved.
        let part = word.of.and_then(|n| board.placed.get(n));
        if part.is_none() && !members.is_empty() {
            group(&mut groups, "", &id(&format!("group word {n}")), &members);
        }
    }
    for (n, placed) in board.placed.iter().enumerate() {
        let mut members = vec![id(&format!("part {}", placed.piece.reference))];
        for (m, word) in board
            .words
            .iter()
            .enumerate()
            .filter(|(_, word)| word.of == Some(n))
        {
            members.extend((0..word.lines.len()).map(|line| id(&format!("word {m} {line}"))));
        }
        if members.len() > 1 {
            let own = &placed.piece.reference;
            group(&mut groups, own, &id(&format!("group {own}")), &members);
        }
    }
    for (n, track) in board.tracks.iter().enumerate() {
        let _ = writeln!(
            out,
            "\t(segment (start {}) (end {}) (width {}) (layer \"{}\") (net {}) (uuid \"{}\"))",
            place(track.from),
            place(track.to),
            told(track.width),
            layer(track.side),
            track.net + 1,
            id(&format!("track {n}")),
        );
    }
    for (n, via) in board.vias.iter().enumerate() {
        let _ = writeln!(
            out,
            "\t(via (at {}) (size {}) (drill {}) (layers \"F.Cu\" \"B.Cu\") (net {}) \
             (uuid \"{}\"))",
            place(via.at),
            told(VIA),
            told(VIA_HOLE),
            via.net + 1,
            id(&format!("via {n}")),
        );
    }
    for (shut, name) in board
        .shut
        .iter()
        .zip(["USB plug of the Uno", "Supply plug of the Uno"])
    {
        let (one, other) = (shut.from, shut.to);
        let corners = [one, At::new(other.x, one.y), other, At::new(one.x, other.y)];
        let corners: Vec<String> = corners.map(|at| format!("(xy {})", place(at))).into();
        let _ = writeln!(
            out,
            "\t(zone (net 0) (net_name \"\") (layer \"B.Cu\") (uuid \"{}\") (name \"{name}\") \
             (hatch edge 0.5) (connect_pads (clearance 0)) (min_thickness 0.25) \
             (filled_areas_thickness no) (keepout (tracks not_allowed) (vias not_allowed) \
             (pads not_allowed) (copperpour not_allowed) (footprints allowed)) \
             (fill (thermal_gap 0.5) (thermal_bridge_width 0.5)) (polygon (pts {})))",
            id(name),
            corners.join(" "),
        );
    }
    out.push_str(&groups);
    out.push_str(")\n");
    out
}

fn group(out: &mut String, name: &str, id: &str, members: &[String]) {
    let members: Vec<String> = members.iter().map(|id| format!("\"{id}\"")).collect();
    let _ = writeln!(
        out,
        "\t(group {} (uuid \"{id}\") (members {}))",
        quoted(name),
        members.join(" ")
    );
}

/// A list of its file, written as it was read.
fn written(out: &mut String, one: &Sx) {
    match one {
        Sx::Word(word) => out.push_str(word),
        Sx::Text(text) => {
            // It came from a file of KiCad, so what is in it means there what
            // it meant here.
            out.push_str(&exactly(text));
        }
        Sx::List(all) => {
            out.push('(');
            for (n, item) in all.iter().enumerate() {
                if n > 0 {
                    out.push(' ');
                }
                written(out, item);
            }
            out.push(')');
        }
    }
}

fn word(text: &str) -> Sx {
    Sx::Word(text.to_owned())
}

fn list(head: &str, rest: impl IntoIterator<Item = Sx>) -> Sx {
    Sx::List(std::iter::once(word(head)).chain(rest).collect())
}

/// Something of a footprint, turned as KiCad has it on a board: only what is
/// written and the pads tell the way they are turned, and they tell all of it.
fn turned(one: &Sx, quarters: u8) -> Sx {
    let Sx::List(all) = one else {
        return one.clone();
    };
    let by = f64::from(quarters) * 90.0;
    let item = |item: &Sx| {
        if by == 0.0 || item.head() != Some("at") {
            return item.clone();
        }
        let angle = (item.number(3).unwrap_or(0.0) + by).rem_euclid(360.0);
        let place = [1, 2].map(|n| word(item.text(n).unwrap_or("0")));
        list("at", place.into_iter().chain([word(&angle.to_string())]))
    };
    Sx::List(all.iter().map(item).collect())
}

fn footprint(out: &mut String, board: &Board, placed: &Placed) {
    let own = &placed.piece;
    let id = |of: &str| board.circuit.id(&format!("board {of}"));
    let angle = u32::from(placed.spot.quarters) * 90;
    let _ = writeln!(
        out,
        "\t(footprint \"{}\"\n\t\t(layer \"F.Cu\")\n\t\t(uuid \"{}\")\n\t\t(at {} {angle})",
        own.footprint,
        id(&format!("part {}", own.reference)),
        place(placed.spot.at),
    );
    for item in placed.footprint.file.items().iter().skip(2) {
        let mut item = match item.head() {
            Some("version" | "generator" | "layer") => continue,
            _ => turned(item, placed.spot.quarters),
        };
        match item.head() {
            Some("property") => {
                let text = match item.text(1) {
                    // It is printed by lines of ours: see `font.rs`.
                    Some("Reference") => &own.reference,
                    Some("Value") => &own.symbol_value,
                    _ => continue,
                };
                let is_reference = item.text(1) == Some("Reference");
                if let Sx::List(all) = &mut item {
                    if let Some(place) = all.get_mut(2) {
                        *place = Sx::Text(text.clone());
                    }
                    all.retain(|one| one.head() != Some("hide"));
                    if is_reference {
                        all.insert(5.min(all.len()), list("hide", [word("yes")]));
                    }
                }
            }
            Some("attr") => {
                for (name, text) in [
                    ("Footprint", own.footprint),
                    ("Datasheet", &own.datasheet[..]),
                    ("Description", &own.description[..]),
                ] {
                    let _ = writeln!(
                        out,
                        "\t\t(property \"{name}\" {} (at 0 0 {angle}) (layer \"F.Fab\") (hide yes) \
                         (effects (font (size 1.27 1.27) (thickness 0.15))))",
                        quoted(text)
                    );
                }
                let _ = writeln!(
                    out,
                    "\t\t(path \"/{}\")\n\t\t(sheetname \"/\")\n\t\t(sheetfile \"{}.kicad_sch\")",
                    own.id, board.circuit.export.name
                );
            }
            Some("pad") => {
                let number = item.text(1).unwrap_or("").to_owned();
                let net = own.pads.iter().find(|pad| pad.number == number);
                let net = net.and_then(|pad| {
                    let n = board.nets.iter().position(|net| *net == pad.net)?;
                    Some((n + 1, pad.net.clone()))
                });
                if let (Sx::List(all), Some((n, net))) = (&mut item, net) {
                    all.push(list("net", [word(&n.to_string()), Sx::Text(net)]));
                }
            }
            _ => {}
        }
        out.push_str("\t\t");
        written(out, &item);
        out.push('\n');
    }
    out.push_str("\t)\n");
}

/// The rule that has no place among those of a project: how thick what feeds a
/// motor has to be.
fn rules() -> String {
    format!(
        "(version 1)\n(rule \"Tracks that feed something\"\n  \
         (condition \"A.NetClass == 'Power'\")\n  (constraint track_width (min {}mm)))\n",
        told(WIDE)
    )
}

fn number(length: Length) -> f64 {
    mm(length)
}

/// The project, with the rules of the board: what the cheapest service of the
/// common factories takes, and some more.
fn project(board: &Board) -> String {
    let name = &board.circuit.export.name;
    let root = board.circuit.id("sheet");
    let class = |name: &str, width: Length, priority: i64| {
        format!(
            "{{\"name\": \"{name}\", \"priority\": {priority}, \"clearance\": {}, \
             \"track_width\": {}, \"via_diameter\": {}, \"via_drill\": {}, \
             \"microvia_diameter\": 0.3, \"microvia_drill\": 0.1, \"diff_pair_gap\": 0.25, \
             \"diff_pair_via_gap\": 0.25, \"diff_pair_width\": 0.2, \"bus_width\": 12, \
             \"wire_width\": 6, \"line_style\": 0, \"pcb_color\": \"rgba(0, 0, 0, 0.000)\", \
             \"schematic_color\": \"rgba(0, 0, 0, 0.000)\"}}",
            number(RULES.clear),
            number(width),
            number(VIA),
            number(VIA_HOLE),
        )
    };
    let wide = board.wide().map(|net| {
        // It goes in a text of JSON.
        let net = net.replace('\\', "\\\\").replace('"', "\\\"");
        format!("{{\"netclass\": \"Power\", \"pattern\": \"{net}\"}}")
    });
    let wide: Vec<String> = wide.collect();
    format!(
        "{{\n  \"board\": {{\n    \"design_settings\": {{\n      \"defaults\": {{}},\n      \
         \"rules\": {{\n        \"min_clearance\": {},\n        \"min_track_width\": {},\n        \
         \"min_via_annular_width\": {},\n        \"min_via_diameter\": {},\n        \
         \"min_through_hole_diameter\": {},\n        \"min_hole_to_hole\": {},\n        \
         \"min_hole_clearance\": {},\n        \"min_copper_edge_clearance\": {}\n      }}\n    \
         }}\n  }},\n  \"meta\": {{\n    \"filename\": \"{name}.kicad_pro\",\n    \"version\": 1\n  \
         }},\n  \"net_settings\": {{\n    \"classes\": [\n      {},\n      {}\n    ],\n    \
         \"meta\": {{\"version\": 3}},\n    \"netclass_patterns\": [\n      {}\n    ]\n  }},\n  \
         \"schematic\": {{}},\n  \"sheets\": [\n    [\n      \"{root}\",\n      \"Root\"\n    ]\n  \
         ],\n  \"text_variables\": {{}}\n}}\n",
        number(RULES.clear),
        number(RULES.track),
        number(RULES.ring),
        number(VIA),
        number(RULES.hole),
        number(RULES.holes),
        number(RULES.clear),
        number(RULES.edge),
        class("Default", THIN, 2_147_483_647),
        class("Power", WIDE, 0),
        wide.join(",\n      "),
    )
}
