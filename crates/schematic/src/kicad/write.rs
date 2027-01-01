//! The files of KiCad, written.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

use protobench_project::{Good, NetKind, Netlist, Project, Terminal};

use super::{
    File, Kit,
    library::{self, Drawing, GRID, PROTOBENCH, nearest},
    parts::{self, Entry, OWN},
};
use crate::{
    Area, PinOf, Point, Schematic, Sign, Symbol, What,
    look::{self, Outline, Turn},
    size::{Spot, point},
};

/// The version of the format, which KiCad 8 and all after it open.
const VERSION: u32 = 20_231_120;

/// The library of the signs of ground and of the supply.
const POWER: &str = "power";
const GROUND: &str = "GND";
/// The sign of a supply, by the name of its net.
fn supply(net: &str) -> &'static str {
    if net == "3V3" { "+3V3" } else { "+5V" }
}

/// What tells KiCad that ground comes from the board, whose pins of it are
/// drawn as if they took power and gave none.
const FED: &str = "PWR_FLAG";

/// The sheets there are, from the smallest: what each is called, and how large
/// it is lying, in millimeters.
const PAPERS: [(&str, f64, f64); 5] = [
    ("A4", 297.0, 210.0),
    ("A3", 420.0, 297.0),
    ("A2", 594.0, 420.0),
    ("A1", 841.0, 594.0),
    ("A0", 1189.0, 841.0),
];
/// The frame of a sheet, at each side of it, and the words at its foot.
const FRAME: f64 = 16.0;
const FOOT: f64 = 36.0;

/// A pin of a net.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Joined {
    pub(super) reference: String,
    pub(super) number: String,
    /// What the symbol calls it, or nothing.
    name: String,
    role: String,
    /// Whether that name is of no other pin of the symbol.
    is_named: bool,
}

impl Joined {
    pub(super) fn of(reference: &str, drawing: &Drawing, number: &str) -> Option<Self> {
        let pin = drawing.pins.iter().find(|pin| pin.number == number)?;
        let named = drawing.pins.iter().filter(|other| other.name == pin.name);
        Some(Self {
            reference: reference.to_owned(),
            number: number.to_owned(),
            name: pin.name.clone(),
            role: pin.role.clone(),
            is_named: !pin.name.is_empty() && pin.name != pin.number && named.count() == 1,
        })
    }

    /// What KiCad calls a net by this pin: `Net` for one it joins to others,
    /// `unconnected` for one with nothing on it.
    pub(super) fn net_name(&self, kind: &str) -> String {
        let own = &self.reference;
        let number = &self.number;
        let name = self.name.replace('/', "{slash}");
        if name.is_empty() || self.name == self.number {
            format!("{kind}-({own}-Pad{number})")
        } else if self.is_named && kind == "Net" {
            format!("{kind}-({own}-{name})")
        } else {
            format!("{kind}-({own}-{name}-Pad{number})")
        }
    }
}

/// A project about to be written.
pub(crate) struct Sheet<'a> {
    /// The project, each part called what it is in KiCad.
    pub(crate) project: &'a Project,
    /// What a person calls each part.
    pub(crate) names: Vec<Option<&'a str>>,
    pub(crate) netlist: &'a Netlist,
    pub(crate) kit: &'a Kit,
    pub(crate) drawing: &'a Schematic,
    /// What its files are called.
    pub(crate) file: String,
}

/// A symbol where it goes.
struct Put<'a> {
    library: &'a str,
    name: &'a str,
    drawing: &'a Drawing,
    at: Spot,
    turn: Turn,
    reference: String,
    /// Where the middle of its reference is, if it is seen.
    reference_at: Option<Point>,
    value: String,
    value_at: Option<Point>,
    footprint: &'a str,
    /// What a person calls it.
    called: Option<&'a str>,
}

/// What is written of a schematic, before the sheet it is on is known.
#[derive(Default)]
struct Body {
    symbols: BTreeMap<(String, String), &'static str>,
    text: String,
    /// The lines of wires, and where they are joined.
    lines: BTreeSet<(Spot, Spot)>,
    dots: BTreeSet<Spot>,
    /// How many signs there are of the supply, and what tells of it.
    signs: usize,
}

impl Body {
    fn line(&mut self, one: Spot, other: Spot) {
        if one != other {
            self.lines.insert((one.min(other), one.max(other)));
        }
    }
}

impl Sheet<'_> {
    pub(crate) fn files(&self) -> Option<Vec<File>> {
        let file = |name: String, text: String| File { name, text };
        let own = &self.file;
        let mut files = vec![
            file(format!("{own}.kicad_pro"), self.project_file()),
            file(format!("{own}.kicad_sch"), self.schematic()?),
            file(format!("{own}.net"), self.nets()),
            file(format!("{own}-bom.csv"), self.bill()),
        ];
        if self.kit.parts.iter().any(|(entry, _)| entry.library == OWN) {
            files.push(file(
                "sym-lib-table".to_owned(),
                table("sym", "protobench.kicad_sym", "Symbols of Protobench"),
            ));
            files.push(file("protobench.kicad_sym".to_owned(), self.symbols()));
        }
        let used = self.kit.parts.iter().map(|(entry, _)| entry);
        let used = used.chain([&self.kit.board.0]);
        let used: BTreeMap<&str, Option<&str>> =
            used.map(|entry| (entry.footprint, entry.pads)).collect();
        // KiCad looks for the folder of a library that is told.
        if used.keys().any(|name| name.starts_with(OWN)) {
            files.push(file(
                "fp-lib-table".to_owned(),
                table("fp", "protobench.pretty", "Footprints of Protobench"),
            ));
        }
        for (footprint, pads) in used {
            let own = footprint
                .strip_prefix(OWN)
                .and_then(|name| name.strip_prefix(':'));
            if let Some(name) = own {
                files.push(file(
                    format!("protobench.pretty/{name}.kicad_mod"),
                    pads?.to_owned(),
                ));
            }
        }
        Some(files)
    }

    /// The symbols KiCad has none of: those there always are, and the ones that
    /// were made for the parts of this project.
    fn symbols(&self) -> String {
        let made = self.kit.parts.iter();
        let made = made.filter_map(|(entry, _)| Some((entry.name, entry.made()?)));
        let made: BTreeMap<&str, &str> = made.collect();
        let mut out = PROTOBENCH.to_owned();
        if let Some(end) = out.rfind(')').filter(|_| !made.is_empty()) {
            out.truncate(end);
            for text in made.values() {
                out.push_str(text);
                out.push('\n');
            }
            out.push_str(")\n");
        }
        out
    }

    /// A number of its own for something of this project, the same every time:
    /// a board made from one export still knows its parts after the next.
    fn id(&self, of: &str) -> String {
        id(&self.file, of)
    }

    fn root(&self) -> String {
        self.id("sheet")
    }

    fn project_file(&self) -> String {
        let (name, root) = (&self.file, self.root());
        format!(
            "{{\n  \"board\": {{}},\n  \"meta\": {{\n    \"filename\": \"{name}.kicad_pro\",\n    \
             \"version\": 1\n  }},\n  \"schematic\": {{}},\n  \"sheets\": [\n    [\n      \
             \"{root}\",\n      \"Root\"\n    ]\n  ],\n  \"text_variables\": {{}}\n}}\n"
        )
    }

    fn schematic(&self) -> Option<String> {
        let area = self.drawing.area;
        let (paper, page) = page(area);
        // It goes in the middle of what the frame leaves, on the grid.
        let middle = |page: f64, taken: f64, from: f64| nearest(page / GRID / 2.0 - taken - from);
        let from = (
            middle(page.0, area.width() / 2.0, area.from.x),
            middle(page.1 - FOOT + FRAME, area.height() / 2.0, area.from.y),
        );

        let mut body = Body::default();
        for symbol in &self.drawing.symbols {
            self.symbol(&mut body, symbol, from)?;
        }
        for flag in &self.drawing.flags {
            let at = spot(flag.at, from);
            let face = look::face(flag);
            match flag.sign {
                Sign::Open => self.unjoined(&mut body, at),
                Sign::Name => self.label(&mut body, self.net_name(flag.net), at, face),
                Sign::Ground => self.sign(&mut body, GROUND, at, face)?,
                Sign::Supply => {
                    self.sign(&mut body, supply(self.net_name(flag.net)), at, face)?;
                }
            }
        }
        for wire in &self.drawing.wires {
            for [one, other] in wire.points.array_windows() {
                body.line(spot(*one, from), spot(*other, from));
            }
        }
        for dot in &self.drawing.dots {
            body.dots.insert(spot(dot.at, from));
        }
        self.wires(&mut body);

        let mut out = format!(
            "(kicad_sch\n\t(version {VERSION})\n\t(generator \"protobench\")\n\t\
             (generator_version \"8.0\")\n\t(uuid \"{}\")\n\t(paper {paper})\n",
            self.root()
        );
        let _ = writeln!(
            out,
            "\t(title_block\n\t\t(title {})\n\t\t(comment 1 \"Made with Protobench\")\n\t\t\
             (comment 2 {})\n\t)\n\t(lib_symbols",
            quoted(&self.project.name),
            quoted(&format!("License: {}", self.project.license.spdx())),
        );
        for ((library, name), text) in &body.symbols {
            let own = format!("(symbol \"{name}\"");
            let full = format!("(symbol \"{library}:{name}\"");
            out.push_str(&text.replacen(&own, &full, 1));
            out.push('\n');
        }
        out.push_str("\t)\n");
        out.push_str(&body.text);
        out.push_str("\t(sheet_instances\n\t\t(path \"/\"\n\t\t\t(page \"1\")\n\t\t)\n\t)\n)\n");
        Some(out)
    }

    fn net_name(&self, net: usize) -> &str {
        self.netlist.nets().get(net).map_or("", |net| &net.name)
    }

    /// The board or a part, turned so that its pins are where the drawing has
    /// them.
    fn symbol(&self, body: &mut Body, symbol: &Symbol, from: Spot) -> Option<()> {
        let (entry, drawing, outline) = match symbol.what {
            What::Board => {
                let (entry, drawing, outline) = &self.kit.board;
                (entry, drawing, outline)
            }
            What::Part(part) => {
                let (entry, drawing) = self.kit.parts.get(part)?;
                (entry, drawing, self.kit.outlines.get(part)?)
            }
        };
        let (turn, at) = fit(outline, symbol)?;
        let on = |(x, y): Spot| (x + from.0, y + from.1);
        let words = |n: usize| {
            let text = symbol.texts.get(n)?;
            let x = text.at.x + look::width(&text.text) / 2.0;
            Some(moved(Point::new(x, text.at.y), from))
        };
        let (reference, value, called) = match symbol.what {
            What::Board => (look::BOARD.to_owned(), entry.name.to_owned(), None),
            What::Part(part) => {
                let own = self.project.parts.get(part)?;
                let called = self.names.get(part).copied().flatten();
                (own.id.clone(), parts::value(own.kind), called)
            }
        };
        let is_told = !value.is_empty();
        self.put(
            body,
            &Put {
                library: entry.library,
                name: entry.name,
                drawing,
                at: on(at),
                turn,
                reference,
                reference_at: words(0),
                value: if is_told {
                    value
                } else {
                    entry.name.to_owned()
                },
                value_at: words(1).filter(|_| is_told),
                footprint: entry.footprint,
                called,
            },
        );
        let tip = |pin: Spot| {
            let pin = turn.spot(pin);
            on((pin.0 + at.0, pin.1 + at.1))
        };
        for own in outline.tips.iter().filter(|own| own.at != own.pin) {
            body.line(tip(own.at), tip(own.pin));
        }
        if symbol.what == What::Board {
            self.grounds(body, outline, symbol, &tip)?;
        }
        Some(())
    }

    /// Joins every `GND` of the board, and says that power comes from there.
    fn grounds(
        &self,
        body: &mut Body,
        outline: &Outline,
        symbol: &Symbol,
        on: &dyn Fn(Spot) -> Spot,
    ) -> Option<()> {
        let ground = PinOf::Board(Terminal::Ground);
        if !symbol.pins.iter().any(|pin| pin.of == ground) {
            return Some(());
        }
        let first = outline.tips.iter().find(|tip| tip.of == Some(ground))?;
        let first = on(first.at);
        let more = outline.tips.iter().filter_map(|tip| match tip.of {
            Some(PinOf::Board(Terminal::GroundAlso(_))) => Some(on(tip.at)),
            _ => None,
        });
        let more: Vec<Spot> = more.collect();
        let last = more.iter().copied().fold(first, Spot::max);
        for at in &more {
            // Each to the next one on the way to the first: a wire that went by
            // over a pin would not be joined to it.
            let between = more.iter().filter(|next| {
                let [low, high] = [*at.min(&first), *at.max(&first)];
                low < **next && **next < high
            });
            let next = if *at < first {
                between.min().copied()
            } else {
                between.max().copied()
            };
            if next.is_some_and(|next| next != last) {
                body.dots.extend(next);
            }
            body.line(*at, next.unwrap_or(first));
        }
        let end = (last.0 + 5, last.1);
        body.line(last, end);
        body.dots.extend([first, last]);
        self.sign(body, FED, end, (0, 1))
    }

    /// A sign of ground or of the supply, turned the way its pin faces.
    fn sign(&self, body: &mut Body, name: &'static str, at: Spot, face: Spot) -> Option<()> {
        let drawing = library::find(POWER, name)?;
        let own = drawing.pins.first()?.face;
        // Its pin is where it starts, so it goes the other way.
        let out = (-own.0, -own.1);
        let turn = Turn::all().find(|turn| turn.spot(out) == face)?;
        body.signs += 1;
        let (far, letter) = match name {
            FED => (3.0, "FLG"),
            _ => (look::supply_name(face), "PWR"),
        };
        let words = Point::new(
            f64::from(at.0) + far * f64::from(face.0),
            f64::from(at.1) + far * f64::from(face.1),
        );
        self.put(
            body,
            &Put {
                library: POWER,
                name,
                drawing: &drawing,
                at,
                turn,
                reference: format!("#{letter}{:02}", body.signs),
                reference_at: None,
                value: name.to_owned(),
                value_at: (name != GROUND).then_some(words),
                footprint: "",
                called: None,
            },
        );
        Some(())
    }

    fn put(&self, body: &mut Body, put: &Put) {
        let key = (put.library.to_owned(), put.name.to_owned());
        body.symbols.entry(key).or_insert(put.drawing.text);
        let out = &mut body.text;
        let own = &put.reference;
        let _ = write!(
            out,
            "\t(symbol\n\t\t(lib_id \"{}:{}\")\n\t\t(at {} {})\n",
            put.library,
            put.name,
            place(put.at),
            u32::from(put.turn.quarters) * 90
        );
        if put.turn.is_mirrored {
            out.push_str("\t\t(mirror y)\n");
        }
        let _ = writeln!(
            out,
            "\t\t(unit 1)\n\t\t(exclude_from_sim no)\n\t\t(in_bom yes)\n\t\t(on_board yes)\n\t\t\
             (dnp no)\n\t\t(uuid \"{}\")",
            self.id(&format!("symbol {own}"))
        );
        // What is written is turned with the symbol, and turned back here.
        let angle = u32::from(put.turn.quarters % 2) * 90;
        let mut property = |name: &str, value: &str, at: Option<Point>| {
            let hide = if at.is_none() {
                "\n\t\t\t\t(hide yes)"
            } else {
                ""
            };
            let at = at.unwrap_or_else(|| point(put.at));
            let _ = writeln!(
                out,
                "\t\t(property \"{name}\" {}\n\t\t\t(at {} {} {angle})\n\t\t\t(effects\n\t\t\t\t\
                 (font\n\t\t\t\t\t(size 1.27 1.27)\n\t\t\t\t){hide}\n\t\t\t)\n\t\t)",
                quoted(value),
                millimeters(at.x),
                millimeters(at.y),
            );
        };
        property("Reference", own, put.reference_at);
        property("Value", &put.value, put.value_at);
        property("Footprint", put.footprint, None);
        property("Datasheet", &put.drawing.datasheet, None);
        property("Description", &put.drawing.description, None);
        if let Some(called) = put.called {
            property("Name", called, None);
        }
        for pin in &put.drawing.pins {
            let number = &pin.number;
            let id = self.id(&format!("pin {own} {number}"));
            let _ = writeln!(out, "\t\t(pin \"{number}\"\n\t\t\t(uuid \"{id}\")\n\t\t)");
        }
        let _ = writeln!(
            out,
            "\t\t(instances\n\t\t\t(project \"{}\"\n\t\t\t\t(path \"/{}\"\n\t\t\t\t\t\
             (reference \"{own}\")\n\t\t\t\t\t(unit 1)\n\t\t\t\t)\n\t\t\t)\n\t\t)\n\t)",
            self.file,
            self.root(),
        );
    }

    /// Writes the wires and the dots on them. KiCad 8 and 9 only join what is
    /// at the end of a wire, so each one ends wherever there is a dot.
    fn wires(&self, body: &mut Body) {
        let mut lines = BTreeSet::new();
        for (from, to) in &body.lines {
            // It goes right or down.
            let is_on =
                |dot: &&Spot| (from.0..=to.0).contains(&dot.0) && (from.1..=to.1).contains(&dot.1);
            let mut start = *from;
            for at in body.dots.iter().filter(is_on).chain([to]) {
                if start != *at {
                    lines.insert((start, *at));
                }
                start = *at;
            }
        }
        for (one, other) in lines {
            let id = self.id(&format!("wire {one:?} {other:?}"));
            let _ = writeln!(
                body.text,
                "\t(wire\n\t\t(pts\n\t\t\t(xy {}) (xy {})\n\t\t)\n\t\t(stroke\n\t\t\t(width 0)\n\t\t\t\
                 (type default)\n\t\t)\n\t\t(uuid \"{id}\")\n\t)",
                place(one),
                place(other),
            );
        }
        for at in &body.dots {
            let _ = writeln!(
                body.text,
                "\t(junction\n\t\t(at {})\n\t\t(diameter 0)\n\t\t(color 0 0 0 0)\n\t\t\
                 (uuid \"{}\")\n\t)",
                place(*at),
                self.id(&format!("junction {at:?}")),
            );
        }
    }

    fn unjoined(&self, body: &mut Body, at: Spot) {
        let _ = writeln!(
            body.text,
            "\t(no_connect\n\t\t(at {})\n\t\t(uuid \"{}\")\n\t)",
            place(at),
            self.id(&format!("open {at:?}")),
        );
    }

    /// The name of a net, going out of the pin it is at.
    fn label(&self, body: &mut Body, name: &str, at: Spot, face: Spot) {
        let (angle, side) = match face {
            (1, _) => (0, "left"),
            (-1, _) => (180, "right"),
            (_, -1) => (90, "left"),
            _ => (270, "right"),
        };
        let _ = writeln!(
            body.text,
            "\t(label {}\n\t\t(at {} {angle})\n\t\t(effects\n\t\t\t(font\n\t\t\t\t\
             (size 1.27 1.27)\n\t\t\t)\n\t\t\t(justify {side} bottom)\n\t\t)\n\t\t\
             (uuid \"{}\")\n\t)",
            quoted(name),
            place(at),
            self.id(&format!("label {at:?}")),
        );
    }

    /// What KiCad calls a net: by its sign or its label, and one that is only
    /// drawn by a pin on it, one with a name of its own before the others, and
    /// then by the alphabet.
    fn name_of(&self, net: usize, kind: NetKind, pins: &[Joined]) -> String {
        let is_told = |flag: &crate::Flag| flag.net == net && flag.sign == Sign::Name;
        match kind {
            NetKind::Ground => GROUND.to_owned(),
            NetKind::Supply => supply(self.net_name(net)).to_owned(),
            _ if self.drawing.flags.iter().any(is_told) => {
                format!("/{}", plain(self.net_name(net)).replace('/', "{slash}"))
            }
            _ => {
                let names = pins.iter().map(|pin| (!pin.is_named, pin.net_name("Net")));
                names.min().map(|(_, name)| name).unwrap_or_default()
            }
        }
    }

    /// Every net with more than one pin on it, as KiCad lists them: what each
    /// is called there, and its pins.
    pub(super) fn joined(&self) -> Vec<(String, Vec<Joined>)> {
        let mut nets = Vec::new();
        for (n, net) in self.netlist.nets().iter().enumerate() {
            let mut pins = Vec::new();
            let board = self.project.board;
            for number in net.pins.iter().flat_map(|t| parts::board_pins(board, *t)) {
                pins.extend(Joined::of(look::BOARD, &self.kit.board.1, number));
            }
            for (part, leg) in &net.legs {
                let own = self.kit.parts.get(*part).zip(self.project.parts.get(*part));
                let Some(((entry, drawing), own)) = own else {
                    continue;
                };
                for number in entry.pins.get(*leg).into_iter().flatten() {
                    pins.extend(Joined::of(&own.id, drawing, number));
                }
            }
            // One with nothing inside the part joins nothing, whatever is at it.
            pins.retain(|pin| pin.role != "no_connect");
            if pins.len() > 1 {
                nets.push((self.name_of(n, net.kind, &pins), pins));
            }
        }
        // A board with its 5 V at more than one pin has them joined inside, and
        // they are a net with nothing else on it too.
        let five = parts::board_pins(self.project.board, Terminal::Five);
        let is_used = self.netlist.of_terminal(Terminal::Five).is_some();
        if !is_used && five.len() > 1 {
            let pins = five.into_iter();
            let pins = pins.filter_map(|pin| Joined::of(look::BOARD, &self.kit.board.1, pin));
            let pins: Vec<Joined> = pins.collect();
            let name = pins.first().map(|pin| pin.net_name("unconnected"));
            nets.push((name.unwrap_or_default(), pins));
        }
        nets
    }

    /// The netlist, in the format KiCad writes its own in.
    fn nets(&self) -> String {
        let mut out = format!(
            "(export (version \"E\")\n  (design\n    (source \"{}.kicad_sch\")\n    \
             (tool \"Protobench\"))\n  (components",
            self.file
        );
        let mut part = |reference: &str, value: &str, entry: &Entry, drawing: &Drawing| {
            let value = if value.is_empty() { entry.name } else { value };
            let _ = write!(
                out,
                "\n    (comp (ref {})\n      (value {})\n      (footprint {})\n      \
                 (libsource (lib {}) (part {}) (description {}))\n      \
                 (sheetpath (names \"/\") (tstamps \"/\"))\n      (tstamps \"{}\"))",
                quoted(reference),
                quoted(value),
                quoted(entry.footprint),
                quoted(entry.library),
                quoted(entry.name),
                quoted(&drawing.description),
                self.id(&format!("symbol {reference}")),
            );
        };
        let (entry, drawing, _) = &self.kit.board;
        part(look::BOARD, entry.name, entry, drawing);
        for (own, (entry, drawing)) in self.project.parts.iter().zip(&self.kit.parts) {
            part(&own.id, &parts::value(own.kind), entry, drawing);
        }
        out.push_str(")\n  (nets");
        for (n, (name, pins)) in self.joined().into_iter().enumerate() {
            let _ = write!(
                out,
                "\n    (net (code \"{}\") (name {})",
                n + 1,
                exactly(&name)
            );
            for pin in &pins {
                let _ = write!(
                    out,
                    "\n      (node (ref {}) (pin {}) (pintype {}))",
                    quoted(&pin.reference),
                    quoted(&pin.number),
                    quoted(&pin.role),
                );
            }
            out.push(')');
        }
        out.push_str("))\n");
        out
    }

    /// What to buy for the board: the shopping list of the project without
    /// what only a bench needs, each line with where it goes.
    fn bill(&self) -> String {
        let mut out = "Reference,Quantity,Value,Description,Symbol,Footprint\n".to_owned();
        let mut line = |references: &str, count: usize, value: &str, what: &str, entry: &Entry| {
            let symbol = format!("{}:{}", entry.library, entry.name);
            let count = count.to_string();
            let cells = [references, &count, value, what, &symbol, entry.footprint];
            let cells = cells.map(|cell: &str| format!("\"{}\"", cell.replace('"', "\"\"")));
            out.push_str(&cells.join(","));
            out.push('\n');
        };
        // What only a board has is told after what the project has.
        let mut own = self.project.clone();
        own.parts.truncate(self.kit.own);
        for buy in own.shopping() {
            let (references, value, entry) = match buy.good {
                Good::Board(_) => {
                    let entry = &self.kit.board.0;
                    (look::BOARD.to_owned(), entry.name.to_owned(), entry)
                }
                Good::Part(kind) => {
                    let own = buy.parts.iter().filter_map(|n| self.project.parts.get(*n));
                    let own: Vec<&str> = own.map(|part| &part.id[..]).collect();
                    let first = buy.parts.first().and_then(|n| self.kit.parts.get(*n));
                    let Some((entry, _)) = first else {
                        continue;
                    };
                    (own.join(" "), parts::value(kind), entry)
                }
                Good::Breadboard | Good::Jumpers(_) => continue,
            };
            let [description, _] = buy.good.name();
            line(&references, buy.count, &value, &description, entry);
        }
        let all = self.project.parts.iter().zip(&self.kit.parts);
        for (part, (entry, drawing)) in all.skip(self.kit.own) {
            line(&part.id, 1, entry.name, &drawing.description, entry);
        }
        out
    }
}

/// A number of its own for something of a project, the same every time.
pub(crate) fn id(project: &str, of: &str) -> String {
    let mix = |seed: u64| {
        let bytes = project.bytes().chain([0]).chain(of.bytes());
        let hash = bytes.fold(seed, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        let hash = (hash ^ (hash >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let hash = (hash ^ (hash >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        hash ^ (hash >> 31)
    };
    let [high, low] = [0xcbf2_9ce4_8422_2325, 0x9e37_79b9_7f4a_7c15].map(mix);
    // As one that was thrown by dice says it is.
    let high = (high & !0xf000) | 0x4000;
    let low = (low & !0xc000_0000_0000_0000) | 0x8000_0000_0000_0000;
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        high >> 32,
        (high >> 16) & 0xffff,
        high & 0xffff,
        low >> 48,
        low & 0xffff_ffff_ffff,
    )
}

/// Which way a symbol is turned, and where its middle is, for its pins and its
/// body to be where a drawing has them.
fn fit(outline: &Outline, symbol: &Symbol) -> Option<(Turn, Spot)> {
    let room = symbol.room.first()?;
    Turn::all().find_map(|turn| {
        let own = outline.turned(turn);
        let by = Point::new(room.from.x - own.body.from.x, room.from.y - own.body.from.y);
        let at = (nearest(by.x), nearest(by.y));
        let body = look::moved(own.body, point(at));
        let is_near = |one: Point, other: Point| {
            (one.x - other.x).abs() < 1e-6 && (one.y - other.y).abs() < 1e-6
        };
        let is_there = is_near(body.from, room.from) && is_near(body.to, room.to);
        let has_pin = |pin: &crate::Pin| {
            let own = own.tips.iter().filter(|tip| tip.of == Some(pin.of));
            let mut own = own.map(|tip| point((tip.at.0 + at.0, tip.at.1 + at.1)));
            own.any(|own| is_near(own, pin.at))
        };
        (is_there && symbol.pins.iter().all(has_pin)).then_some((turn, at))
    })
}

/// The smallest sheet a drawing fits in, as KiCad writes it, and how large it
/// is.
fn page(area: Area) -> (String, (f64, f64)) {
    let wide = area.width() * GRID + 2.0 * FRAME;
    let high = area.height() * GRID + FRAME + FOOT;
    let fits = PAPERS.iter().find(|(_, w, h)| wide <= *w && high <= *h);
    if let Some((name, wide, high)) = fits {
        return (format!("\"{name}\""), (*wide, *high));
    }
    let (wide, high) = (wide.ceil(), high.ceil());
    (format!("\"User\" {wide} {high}"), (wide, high))
}

fn spot(at: Point, from: Spot) -> Spot {
    (nearest(at.x) + from.0, nearest(at.y) + from.1)
}

fn moved(at: Point, from: Spot) -> Point {
    Point::new(at.x + f64::from(from.0), at.y + f64::from(from.1))
}

/// A length on the grid, in millimeters.
pub(super) fn millimeters(length: f64) -> String {
    let text = format!("{:.4}", length * GRID);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

/// A point of the grid, in millimeters.
fn place((x, y): Spot) -> String {
    let [x, y] = [x, y].map(|at| millimeters(f64::from(at)));
    format!("{x} {y}")
}

/// A text as KiCad reads it, on one line. A `${` would be the start of the
/// name of something else.
pub fn quoted(text: &str) -> String {
    exactly(&plain(text))
}

/// A text of KiCad's own, such as the name of a net, where a `~{` is there to
/// be read as one.
pub fn exactly(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{text}\"")
}

/// What a person wrote, with nothing in it that means something to KiCad.
fn plain(text: &str) -> String {
    let mut last = ' ';
    let plain = |letter: char| {
        let is_start = letter == '{' && matches!(last, '$' | '@' | '~' | '^' | '_');
        last = letter;
        match letter {
            _ if is_start => '(',
            letter if letter.is_control() => ' ',
            letter => letter,
        }
    };
    text.chars().map(plain).collect()
}

/// Where KiCad finds what it has none of: beside the project.
fn table(kind: &str, file: &str, what: &str) -> String {
    format!(
        "({kind}_lib_table\n  (version 7)\n  (lib (name \"{OWN}\")(type \"KiCad\")\
         (uri \"${{KIPRJMOD}}/{file}\")(options \"\")(descr \"{what}\"))\n)\n"
    )
}
