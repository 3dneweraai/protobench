//! A circuit as an assistant tells it: the parts, and what is joined to what.
//! This finds holes for the parts and lays the wires.

use std::collections::HashMap;
use std::fmt::Write as _;

use glam::Vec3;
use protobench_project::{
    Board, COLUMNS, Kind, License, Net, NetKind, Netlist, Note, Part, Project, Refusal, Terminal,
    WIRE_COLORS, Wire,
};
use protobench_view::{Body, Camera, Ghost, Scene, fit, fit_across, legs, place};
use serde_json::{Map, Value, json};

use crate::{
    carry::middle,
    facing::{Bench, Over, Way, best},
    library,
};

const RED: &str = "#d83a34";
const BLACK: &str = "#2b2d31";
/// Millimeters left between two parts that are not joined, so that each can be
/// seen and held: as much as there is room for. Less than nothing lets them
/// overlap by that much, which is what the window lets a hand do.
const AIR: [f32; 4] = [7.0, 3.5, 1.0, -2.0];
/// The rows parts go in, the best first. The outer ones are left for wires.
const ROWS: [u8; 6] = [2, 3, 1, 7, 6, 8];

/// The name of a kind in a project file.
pub(crate) fn tag(kind: Kind) -> String {
    let told = serde_json::to_value(kind).unwrap_or_default();
    told["kind"].as_str().unwrap_or_default().to_owned()
}

/// What a kind is set to, as a project file tells it.
pub(crate) fn settings(kind: Kind) -> Map<String, Value> {
    let mut told = match serde_json::to_value(kind) {
        Ok(Value::Object(told)) => told,
        _ => Map::new(),
    };
    told.remove("kind");
    told
}

/// What a part is told that is no setting of its kind.
const PLACED: [&str; 8] = [
    "id", "kind", "legs", "stand", "quarters", "name", "locked", "notes",
];

/// A kind from what was told of the part called `id`: what is left out is as
/// it comes out of the box, and what its kind does not have is refused.
pub(crate) fn kind_of(id: &str, told: &Map<String, Value>) -> Result<Kind, String> {
    let name = told.get("kind").and_then(Value::as_str).unwrap_or_default();
    let kinds = library::kinds();
    let Some(usual) = kinds.iter().find(|kind| tag(**kind) == name) else {
        let mut all: Vec<String> = kinds.iter().map(|kind| tag(*kind)).collect();
        all.dedup();
        return Err(format!(
            "{id}: no kind called {name:?}: there is {}",
            all.join(", ")
        ));
    };
    let mut whole = settings(*usual);
    let given = told
        .iter()
        .filter(|(key, _)| !PLACED.contains(&key.as_str()));
    for (key, value) in given {
        let Some(usual) = whole.get(key) else {
            return Err(no_setting(id, key, &whole));
        };
        // What comes in a few sorts, such as the color of an LED.
        let alike = kinds.iter().filter(|other| tag(**other) == name);
        let mut sorts: Vec<String> = alike
            .filter_map(|other| settings(*other).get(key)?.as_str().map(str::to_owned))
            .collect();
        sorts.dedup();
        let takes = match usual {
            Value::Bool(_) if !value.is_boolean() => Some("true or false".to_owned()),
            Value::Number(_) if !value.is_number() => Some(format!("a number, such as {usual}")),
            Value::String(_) if !value.as_str().is_some_and(|v| sorts.iter().any(|s| s == v)) => {
                Some(format!("one of {}", sorts.join(", ")))
            }
            _ => None,
        };
        if let Some(takes) = takes {
            return Err(format!("{id}: `{key}` is {takes}, not {value}"));
        }
        // A whole number may come written with a point.
        let whole_number = whole_of(value).filter(|_| usual.is_i64());
        let value = whole_number.map_or_else(|| value.clone(), |number| json!(number));
        whole.insert(key.clone(), value);
    }
    whole.insert("kind".to_owned(), json!(name));
    let kind: Kind =
        serde_json::from_value(Value::Object(whole)).map_err(|e| format!("{id}: a {name}: {e}"))?;
    within(kind)
        .and_then(|()| kind.check())
        .map_err(|e| format!("{id}: {e}"))?;
    Ok(kind)
}

/// A whole number, also when it is written with a point, as 500.0.
pub(crate) fn whole_of(value: &Value) -> Option<i64> {
    /// Past this a number with a point does not tell one whole from the next.
    const EXACT: f64 = 9_007_199_254_740_992.0;
    value.as_i64().or_else(|| {
        let number = value.as_f64()?;
        let is_whole = number.fract() == 0.0 && number.abs() < EXACT;
        #[allow(clippy::cast_possible_truncation)]
        is_whole.then_some(number as i64)
    })
}

/// What is said of a setting a part does not have.
pub(crate) fn no_setting(id: &str, key: &str, has: &Map<String, Value>) -> String {
    let has = settings_of(has);
    format!("{id} has no setting called {key}: it has {has}")
}

/// The names of the settings there are, for who asked for another.
pub(crate) fn settings_of(has: &Map<String, Value>) -> String {
    if has.is_empty() {
        return "none".to_owned();
    }
    has.keys()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

/// What each setting that is a number is held to, by its kind and its name:
/// the least and the most. What has no most is anything above the least.
const RANGES: [(&str, &str, f64, f64); 13] = [
    ("resistor", "ohms", 0.0, f64::INFINITY),
    ("potentiometer", "ohms", 0.0, f64::INFINITY),
    ("potentiometer", "turn", 0.0, 1.0),
    ("capacitor", "farads", 0.0, f64::INFINITY),
    ("electrolytic", "farads", 0.0, f64::INFINITY),
    ("light_sensor", "light", 0.0, 1.0),
    ("temperature_sensor", "celsius", -55.0, 150.0),
    ("distance_sensor", "cm", 2.0, 400.0),
    // Fifty turns either way: more than a hand does, and a run is short.
    ("encoder", "position", -1_000.0, 1_000.0),
    ("dht11", "celsius", 0.0, 50.0),
    ("dht11", "humidity", 20.0, 90.0),
    ("dht22", "celsius", -40.0, 80.0),
    ("dht22", "humidity", 0.0, 100.0),
];

/// What a setting takes, in words: `from 0 to 1`, `above 0`.
pub(crate) fn range(kind: &str, key: &str) -> Option<String> {
    let range = RANGES.iter().find(|row| (row.0, row.1) == (kind, key));
    range.map(|(.., low, high)| {
        if high.is_finite() {
            format!("from {low} to {high}")
        } else {
            format!("above {low}")
        }
    })
}

/// Whether each setting is within what the bench takes, and what it takes
/// when one is not.
fn within(kind: Kind) -> Result<(), String> {
    let (name, set) = (tag(kind), settings(kind));
    for (_, key, low, high) in RANGES.iter().filter(|row| row.0 == name) {
        let Some(value) = set.get(*key).and_then(Value::as_f64) else {
            continue;
        };
        let is_within = if high.is_finite() {
            (*low..=*high).contains(&value)
        } else {
            value.is_finite() && value > *low
        };
        if !is_within {
            let takes = range(&name, key).unwrap_or_default();
            return Err(format!("`{key}` is {takes}, not {value}"));
        }
    }
    Ok(())
}

/// The leg of a kind that goes by a name, or by its place counted from 1. A
/// kind with numbers for names, as a potentiometer has, goes by them alone:
/// its `2` is not its second leg.
fn leg_called(kind: Kind, name: &str) -> Option<usize> {
    let legs = kind.legs();
    let named = legs
        .iter()
        .position(|leg| !leg.is_empty() && leg.eq_ignore_ascii_case(name));
    let numbered = legs.iter().any(|leg| leg.parse::<usize>().is_ok());
    let counted = || {
        let place = name.parse().ok().filter(|_| !numbered);
        place.filter(|n| (1..=legs.len()).contains(n))
    };
    named.or_else(|| counted().map(|n: usize| n - 1))
}

/// What a leg is called: `R1.2`, `D1.+`. The second of two with one name goes
/// by its place.
pub(super) fn leg_name(part: &Part, leg: usize) -> String {
    let legs = part.kind.legs();
    match legs.get(leg) {
        Some(name) if !name.is_empty() && !legs[..leg].contains(name) => {
            format!("{}.{name}", part.id)
        }
        _ => format!("{}.{}", part.id, leg + 1),
    }
}

/// The netlist of a project, as data: each net by its name, what it is for,
/// and the pins and the legs on it.
pub(crate) fn netlist(project: &Project) -> Value {
    let netlist = Netlist::new(project);
    let net = |net: &Net| {
        let kind = match net.kind {
            NetKind::Ground => "ground",
            NetKind::Supply => "supply",
            NetKind::Signal => "signal",
            NetKind::Open => "open",
        };
        let pins: Vec<String> = net.pins.iter().map(ToString::to_string).collect();
        let leg = |(part, leg): &(usize, usize)| Some(leg_name(project.parts.get(*part)?, *leg));
        let legs: Vec<String> = net.legs.iter().filter_map(leg).collect();
        json!({"name": net.name, "kind": kind, "pins": pins, "legs": legs})
    };
    let part = |part: &Part| {
        json!({
            "id": part.id,
            "kind": tag(part.kind),
            "value": protobench_schematic::value(part.kind),
        })
    };
    let nets: Vec<Value> = netlist.nets().iter().map(net).collect();
    let parts: Vec<Value> = project.parts.iter().map(part).collect();
    json!({"nets": nets, "parts": parts})
}

/// One end of something joined.
#[derive(Clone, Copy, PartialEq)]
enum End {
    At(Terminal),
    Leg(usize, usize),
}

/// A circuit being laid.
struct Laying {
    project: Project,
    /// Which strips wires join, each to the next of its group.
    joined: HashMap<Terminal, Terminal>,
    /// What was asked to be joined, and no more.
    nets: Vec<Vec<End>>,
    /// The room each part takes on the breadboard, and after them the board's,
    /// where it stands on it.
    bodies: Vec<Option<Body>>,
}

impl Laying {
    /// With the parts of a project where they are, and nothing joined but what
    /// the board joins.
    fn new(project: Project) -> Self {
        let mut bodies = vec![None; project.parts.len()];
        bodies.push(under(project.board));
        let mut laying = Self {
            project,
            joined: HashMap::new(),
            nets: Vec::new(),
            bodies,
        };
        for (pin, hole) in laying.project.board.seats() {
            laying.join(*pin, *hole);
        }
        laying
    }

    /// Where a terminal is from left to right: the board is on the left of the
    /// breadboard, or on it, and what lies on the desk is in front.
    fn column_of(&self, end: Terminal) -> u8 {
        column_of(self.project.board.seat(end).unwrap_or(end))
    }

    fn root(&self, terminal: Terminal) -> Terminal {
        let mut at = terminal.strip();
        while let Some(next) = self.joined.get(&at).filter(|next| **next != at) {
            at = *next;
        }
        at
    }

    fn join(&mut self, a: Terminal, b: Terminal) {
        let (a, b) = (self.root(a), self.root(b));
        if a != b {
            self.joined.insert(a, b);
        }
    }

    /// Joins the legs of a part that are always joined, once it has a place.
    fn settle(&mut self, part: usize) {
        let joints: Vec<_> = self.project.parts[part].joints().collect();
        for (leg, twin) in joints {
            self.join(leg, twin);
        }
    }

    fn at(&self, end: End) -> Option<Terminal> {
        match end {
            End::At(terminal) => Some(terminal),
            End::Leg(part, leg) => self.project.parts[part].legs.get(leg).copied(),
        }
    }

    fn net_of(&self, wanted: End) -> Option<usize> {
        self.nets.iter().position(|net| net.contains(&wanted))
    }

    /// The nets with something already at the point a terminal is. `None`
    /// among them is something that belongs to no net, as is a pin of the board
    /// that was not told.
    fn tenants(&self, terminal: Terminal, moving: usize) -> Vec<Option<usize>> {
        let root = self.root(terminal);
        let parts = self.project.parts.iter().enumerate();
        let legs = parts
            .filter(|(part, _)| *part != moving)
            .flat_map(|(part, made)| (0..made.legs.len()).map(move |leg| End::Leg(part, leg)));
        let fixed = self.nets.iter().flatten().copied();
        let ends = legs.chain(fixed.filter(|end| matches!(end, End::At(_))));
        let here = ends.filter(|end| self.at(*end).is_some_and(|at| self.root(at) == root));
        let mut nets: Vec<_> = here.map(|end| self.net_of(end)).collect();
        if nets.is_empty() && self.project.board.pin_by(terminal).is_some() {
            nets.push(None);
        }
        nets.dedup();
        nets
    }

    /// Finds holes for a part: beside what it is joined to where it can be, so
    /// that no wire is needed, then where it takes the least room, as far left
    /// as it fits with some air around it. It is turned by as many quarters as
    /// was asked, or else to the side it reads best from.
    fn place(&mut self, part: usize, asked: Option<u8>) -> Result<(), String> {
        let kind = self.project.parts[part].kind;
        let id = self.project.parts[part].id.clone();
        let across = (1..=COLUMNS).filter_map(|column| fit_across(kind, column));
        let turned = across.clone().map(|mut legs| {
            legs.reverse();
            legs
        });
        let along = ROWS
            .into_iter()
            .flat_map(|row| (1..=COLUMNS).filter_map(move |column| fit(kind, row, column)));
        // What is on a cable turns on the desk, and not in its holes.
        let is_apart = kind.stands_apart();
        let ways: Vec<Vec<Terminal>> = match asked.filter(|_| !is_apart) {
            None => across.chain(turned).chain(along).collect(),
            Some(turn) => {
                let across = if turn % 2 == 1 {
                    over_the_gap(kind, turn)
                } else {
                    Vec::new()
                };
                if across.is_empty() {
                    // Those in a row only have two ways.
                    let half = turn % 4 / 2 * 2;
                    along
                        .filter_map(|straight| legs(kind, middle(&straight), half))
                        .collect()
                } else {
                    across
                }
            }
        };
        let mut found: Vec<(usize, u8, Vec<Terminal>)> = Vec::new();
        for legs in ways {
            if found.iter().any(|(.., seen)| *seen == legs) {
                continue;
            }
            let Some(shared) = self.shares(part, &legs) else {
                continue;
            };
            let columns = legs.iter().map(|leg| column_of(*leg));
            let (first, last) = (columns.clone().min(), columns.max());
            let wide = usize::from(last.unwrap_or(0) - first.unwrap_or(0));
            // Past the gap only when the near half is full.
            let far = |leg: &Terminal| matches!(leg, Terminal::Hole { row, .. } if *row > 4);
            let half = usize::from(legs.iter().all(far));
            let cost = (legs.len() - shared) * 1_000 + half * 100 + wide;
            found.push((cost, first.unwrap_or(0), legs));
        }
        // In the order they were found among equals: the best rows first.
        found.sort_by_key(|(cost, column, _)| (*cost, *column));
        let others: Vec<Body> = self.bodies.iter().flatten().copied().collect();
        // With air around it; then, as the breadboard fills, with less and none.
        for air in AIR {
            for (cost, first, legs) in &found {
                let last = legs.iter().map(|leg| column_of(*leg)).max();
                if air > 0.0 && (*first == 1 || last == Some(COLUMNS)) {
                    continue;
                }
                let body = (!kind.stands_apart()).then(|| Ghost::new(kind, legs, true, &[]).body);
                // Beside what it is joined to it may touch.
                let air = if *cost < legs.len() * 1_000 {
                    -2.0
                } else {
                    air
                };
                if body.is_some_and(|body| others.iter().any(|other| crowds(&body, other, air))) {
                    continue;
                }
                let mut chosen = (body, legs.clone());
                let mut facing = asked.unwrap_or(0);
                if asked.is_none()
                    && let Some(way) = self.side(part, Over::Holes(legs))
                {
                    if is_apart {
                        facing = way.turn;
                    } else if self.shares(part, &way.legs) >= self.shares(part, legs) {
                        let body = Ghost::new(kind, &way.legs, true, &[]).body;
                        if !others.iter().any(|other| crowds(&body, other, air)) {
                            chosen = (Some(body), way.legs);
                        }
                    }
                }
                (self.bodies[part], self.project.parts[part].legs) = chosen;
                // What goes in the holes is turned by its legs alone.
                self.project.parts[part].turn = if is_apart { facing } else { 0 };
                self.settle(part);
                return Ok(());
            }
        }
        Err(format!(
            "no room left on the breadboard for {id}: use fewer parts, give it `legs`, or lay \
             it all with \"layout\": \"loose\""
        ))
    }

    /// The side a part reads best from, there, for who sees the bench as it
    /// opens.
    fn side(&self, part: usize, over: Over<'_>) -> Option<Way> {
        let bench = Bench {
            project: &self.project,
            bodies: &self.bodies,
            yaw: Camera::whole(1.0).yaw,
            moving: Some(part),
        };
        best(&bench, self.project.parts[part].kind, over, None)
    }

    /// How many legs would land beside something of their own net. `None` when
    /// one would land on something else, or on a hole that is taken.
    fn shares(&self, part: usize, legs: &[Terminal]) -> Option<usize> {
        let kind = self.project.parts[part].kind;
        self.project.takes(kind, legs, Some(part)).ok()?;
        let twins = kind.twins(legs).into_iter().flatten().enumerate();
        for (leg, hole) in twins {
            let own = self.net_of(End::Leg(part, leg));
            let there = self.tenants(hole, part);
            if there.iter().any(|net| net.is_none() || *net != own) {
                return None;
            }
        }
        let mut shared = 0;
        for (leg, hole) in legs.iter().enumerate() {
            let own = self.net_of(End::Leg(part, leg));
            let there = self.tenants(*hole, part);
            if there.iter().any(|net| net.is_none() || *net != own) {
                return None;
            }
            shared += usize::from(!there.is_empty());
        }
        Some(shared)
    }

    /// A free place to put the end of a wire that joins a terminal, near a
    /// column when there is a choice.
    fn port(&self, of: Terminal, toward: u8) -> Option<Terminal> {
        let free = |end: &Terminal| self.project.allows(&[*end], None).is_ok();
        // A pin that stands in a hole is any other one of its column.
        let mut seats = self.project.board.seats().iter();
        if self.project.board.seat(of).is_some() {
            return seats
                .filter(|(pin, _)| pin.is_joined_to(of))
                .find_map(|(_, hole)| self.port(*hole, toward));
        }
        match of {
            Terminal::Hole { row, column } => {
                // From the edge inward: a wire is not in the way of a part.
                let rows = if row < 5 {
                    [0, 4, 1, 3, 2]
                } else {
                    [9, 5, 8, 6, 7]
                };
                rows.into_iter().map(|row| leg_at(row, column)).find(free)
            }
            Terminal::Rail { top, plus, .. } => {
                let mut columns: Vec<u8> = (1..=COLUMNS).collect();
                columns.sort_by_key(|column| column.abs_diff(toward));
                let at = |column| Terminal::Rail { top, plus, column };
                columns.into_iter().map(at).find(free)
            }
            Terminal::Ground | Terminal::GroundAlso(_) => {
                let all = [
                    Terminal::Ground,
                    Terminal::GroundAlso(2),
                    Terminal::GroundAlso(3),
                ];
                all.into_iter().find(free)
            }
            Terminal::Loose(_) => Some(of),
            pin => Some(pin).filter(free),
        }
    }

    /// A free place on any of the terminals of a group.
    fn port_of(&self, group: &[Terminal], toward: u8) -> Option<Terminal> {
        let mut near = group.to_vec();
        near.sort_by_key(|end| self.column_of(*end).abs_diff(toward));
        near.into_iter().find_map(|end| self.port(end, toward))
    }

    /// Lays a wire between two groups of terminals.
    fn wire(&mut self, a: &[Terminal], b: &[Terminal], color: &str) -> Result<(), String> {
        let name = |group: &[Terminal]| group.first().map(ToString::to_string).unwrap_or_default();
        let full = |group: &[Terminal]| format!("nothing free to put a wire in at {}", name(group));
        let middle = |group: &[Terminal]| group.first().map_or(0, |end| self.column_of(*end));
        let from = self.port_of(a, middle(b)).ok_or_else(|| full(a))?;
        let to = self
            .port_of(b, self.column_of(from))
            .ok_or_else(|| full(b))?;
        self.project.wires.push(Wire {
            from,
            to,
            color: color.to_owned(),
        });
        self.join(from, to);
        Ok(())
    }

    /// Lays the wires a net still needs.
    fn connect(&mut self, net: usize) -> Result<(), String> {
        let ends: Vec<Terminal> = self.nets[net]
            .iter()
            .filter_map(|end| self.at(*end))
            .collect();
        let power = |end: &Terminal| matches!(end.strip(), Terminal::Ground | Terminal::Five);
        let supply = ends.iter().copied().find(power);
        let color = match supply.map(Terminal::strip) {
            Some(Terminal::Five) => RED,
            Some(_) => BLACK,
            None => WIRE_COLORS[net % WIRE_COLORS.len()],
        };
        let mut groups = self.groups(&ends);
        let holes = |group: &Vec<Terminal>| group.iter().any(|end| is_hole(*end));
        if let Some(supply) = supply
            && self.project.breadboard
            && groups.iter().filter(|group| holes(group)).count() > 1
        {
            // Power goes along the rails, as on any breadboard.
            let plus = supply.strip() == Terminal::Five;
            let mut hub: Option<Terminal> = None;
            for top in [false, true] {
                let side =
                    |end: &Terminal| matches!(end, Terminal::Hole { row, .. } if (*row > 4) == top);
                if !ends.iter().any(side) {
                    continue;
                }
                let column = if hub.is_some() { COLUMNS } else { 1 };
                let rail = Terminal::Rail { top, plus, column };
                let feed = hub.unwrap_or(supply);
                if self.root(rail) != self.root(feed) {
                    // From whatever is already on the supply, when its pin is taken.
                    let fed = groups.iter().find(|group| group.contains(&feed));
                    let fed = fed.cloned().unwrap_or_else(|| vec![feed]);
                    self.wire(&fed, &[rail], color)?;
                }
                hub = Some(rail);
                for group in &groups {
                    let Some(first) = group.iter().copied().find(side) else {
                        continue;
                    };
                    if self.root(first) != self.root(rail) {
                        self.wire(group, &[rail], color)?;
                    }
                }
            }
            groups = self.groups(&ends);
        }
        // What is left goes from one to the next. A pin of a board beside the
        // breadboard takes one wire, so pins are at the ends.
        let board = self.project.board;
        let one_wire = |group: &Vec<Terminal>| {
            let mut ends = group.iter();
            ends.all(|end| is_pin(*end) && board.seat(*end).is_none())
        };
        groups.sort_by_key(|group| group.iter().map(|end| self.column_of(*end)).min());
        let last = groups.iter().rposition(one_wire).filter(|last| *last > 0);
        if let Some(last) = last {
            let pin = groups.remove(last);
            groups.push(pin);
        }
        for pair in groups.windows(2) {
            if self.root(pair[0][0]) != self.root(pair[1][0]) {
                self.wire(&pair[0], &pair[1], color)?;
            }
        }
        Ok(())
    }

    /// Terminals by what already joins them.
    fn groups(&self, ends: &[Terminal]) -> Vec<Vec<Terminal>> {
        let mut groups: Vec<Vec<Terminal>> = Vec::new();
        for end in ends {
            let same = |group: &&mut Vec<Terminal>| self.root(group[0]) == self.root(*end);
            match groups.iter_mut().find(same) {
                Some(group) => group.push(*end),
                None => groups.push(vec![*end]),
            }
        }
        groups
    }

    fn end(&self, name: &str) -> Result<End, String> {
        end(&self.project, name)
    }
}

/// The pin, the hole or the leg a name is of.
fn end(project: &Project, name: &str) -> Result<End, String> {
    if let Some(at) = Terminal::parse(name) {
        if is_pin(at) && !project.board.has(at) {
            return Err(no_end(project.board, name));
        }
        return Ok(End::At(at));
    }
    let parts = &project.parts;
    // A name with a dot that starts as no part does, such as `3.3V`, was
    // meant as a pin.
    let leg = name.rsplit_once('.');
    let leg = leg.filter(|(id, _)| !id.is_empty() && id.parse::<f64>().is_err());
    let Some((id, leg)) = leg else {
        return Err(no_end(project.board, name));
    };
    let Some(part) = parts.iter().position(|part| part.id == id) else {
        return Err(format!("{name:?}: {}", no_part(project, id)));
    };
    let kind = parts[part].kind;
    leg_called(kind, leg)
        .map(|leg| End::Leg(part, leg))
        .ok_or_else(|| {
            format!(
                "{name:?}: the legs of a {} are {}",
                tag(kind),
                legs_of(kind)
            )
        })
}

/// Where a pin, a hole or a leg of a project is, by its name.
pub(crate) fn terminal(project: &Project, name: &str) -> Result<Terminal, String> {
    Ok(match end(project, name)? {
        End::At(at) => at,
        End::Leg(part, leg) => project.parts[part].legs[leg],
    })
}

/// What is said of a part nobody made, with the ones there are.
pub(crate) fn no_part(project: &Project, id: &str) -> String {
    let all: Vec<&str> = project.parts.iter().map(|part| &*part.id).collect();
    if all.is_empty() {
        format!("there is no part called {id}: there are no parts")
    } else {
        format!("there is no part called {id}: there is {}", all.join(", "))
    }
}

/// What is said of an end that is nothing on the bench, with what there is
/// and, where it can be told, what was meant.
fn no_end(board: Board, name: &str) -> String {
    let meant = meant(board, name).map(|meant| format!(" ({meant})"));
    format!(
        "{name:?} is no pin, hole or leg: the pins are {}{}; a hole is a row a to j and a column \
         1 to 30, as c10; a leg is a part and its leg, as R1.1",
        pins_of(board),
        meant.unwrap_or_default()
    )
}

/// The pins of a board that something can be joined to, in words: `D0 to D13,
/// A0 to A5, 5V and GND`.
pub(crate) fn pins_of(board: Board) -> String {
    let row = |of: fn(u8) -> Terminal| {
        let has = |n: &u8| board.has(of(*n));
        let last = (0..u8::MAX).take_while(has).last()?;
        Some(format!("{} to {}", of(0), of(last)))
    };
    let rows = [row(Terminal::Digital), row(Terminal::Analog)];
    let low = board.has(Terminal::Three).then(|| "3V3".to_owned());
    let mut told: Vec<String> = rows.into_iter().flatten().chain(low).collect();
    told.push("5V and GND".to_owned());
    told.join(", ")
}

/// What a name that is no pin here is called on this board, for the names
/// other boards, the chip and its buses give the same pins.
fn meant(board: Board, name: &str) -> Option<String> {
    let upper = name.trim().to_ascii_uppercase();
    if board.has(Terminal::Three) && matches!(&*upper, "3V3" | "3.3V" | "3V") {
        return Some(format!("{name} is 3V3 here"));
    }
    let is = |pin: String| Some(format!("{name} is {pin} here"));
    let number = |digits: &str| digits.parse::<u8>().ok();
    let plain = upper
        .trim_start_matches("PIN")
        .trim_start_matches(['_', ' ', '~']);
    if matches!(
        &*upper,
        "3V3" | "3.3V" | "3V" | "VIN" | "AREF" | "IOREF" | "RESET" | "RST"
    ) {
        return Some(format!("there is no {name} on this bench"));
    }
    let bus = match &*upper {
        "SDA" => Some("A4"),
        "SCL" => Some("A5"),
        "SS" => Some("D10"),
        "MOSI" => Some("D11"),
        "MISO" => Some("D12"),
        "SCK" | "LED" | "LED_BUILTIN" => Some("D13"),
        "RX" | "RXD" => Some("D0"),
        "TX" | "TXD" => Some("D1"),
        "VCC" | "VDD" | "+5V" | "5V0" | "+5" => Some("5V"),
        "GROUND" | "VSS" | "0V" | "-" => Some("GND"),
        _ => None,
    };
    if let Some(pin) = bus {
        return is(pin.to_owned());
    }
    // The ports of the chip: D is D0 to D7, B is D8 to D13, C is A0 to A5.
    let port = upper.strip_prefix('P').and_then(|rest| {
        let bit = number(rest.get(1..)?)?;
        match rest.as_bytes().first()? {
            b'D' if bit < 8 => Some(format!("D{bit}")),
            b'B' if bit < 6 => Some(format!("D{}", bit + 8)),
            b'C' if bit < 6 => Some(format!("A{bit}")),
            _ => None,
        }
    });
    if let Some(pin) = port {
        return is(pin);
    }
    if let Some(pin) = number(plain).filter(|pin| *pin < 14) {
        return is(format!("D{pin}"));
    }
    // Upper case is a pin: lower case is a row of the breadboard.
    let is_pin = |text: &str| Terminal::parse(text).is_some_and(|at| board.has(at));
    [plain, &*upper]
        .into_iter()
        .find(|text| *text != name && is_pin(text))
        .and_then(|pin| is(pin.to_owned()))
}

/// The legs of a kind, as they are called.
pub(crate) fn legs_of(kind: Kind) -> String {
    let names = kind.legs().iter().enumerate().map(|(n, name)| match *name {
        "" => (n + 1).to_string(),
        name => name.to_owned(),
    });
    names.collect::<Vec<_>>().join(" ")
}

/// Whether two parts are nearer than so many millimeters. Less than nothing
/// lets them overlap by that much, as the window does: legs and skirts may
/// touch.
fn crowds(a: &Body, b: &Body, air: f32) -> bool {
    let apart = a.min.max(b.min) - a.max.min(b.max);
    apart.x < air && apart.z < air.min(0.0)
}

/// The holes for a part of two legs across the gap in each column, turned by a
/// quarter or by three. None for what does not stand so.
fn over_the_gap(kind: Kind, turn: u8) -> Vec<Vec<Terminal>> {
    let there = |column: u8| {
        let [front, back] = [4, 5].map(|row| place(leg_at(row, column)));
        legs(kind, (front + back) / 2.0, turn)
    };
    let is_across = |legs: &Vec<Terminal>| {
        let first = column_of(legs[0]);
        legs.iter().all(|leg| column_of(*leg) == first)
    };
    let all = (1..=COLUMNS).filter_map(there);
    all.filter(is_across).collect()
}

fn leg_at(row: u8, column: u8) -> Terminal {
    Terminal::Hole { row, column }
}

fn why(refusal: Refusal) -> String {
    match refusal {
        Refusal::Taken(hole) => format!("{hole} is taken, and a hole takes one thing"),
        Refusal::AlreadyJoined => "both ends are on holes that are already joined".to_owned(),
        Refusal::NoHole(leg) => format!("no hole beside {leg} is free for its wire"),
        Refusal::UnderBoard(at) => {
            format!("the board is over {at}, or stands on it: use a free hole of the same column")
        }
    }
}

fn is_hole(end: Terminal) -> bool {
    matches!(end, Terminal::Hole { .. } | Terminal::Rail { .. })
}

fn is_pin(end: Terminal) -> bool {
    !is_hole(end) && !matches!(end, Terminal::Loose(_))
}

/// The room over the breadboard that a board takes, when it stands on it.
fn under(board: Board) -> Option<Body> {
    let holes = (0..10).flat_map(|row| (1..=COLUMNS).map(move |column| leg_at(row, column)));
    let is_seat = |hole: &Terminal| board.seats().iter().any(|(_, seat)| seat == hole);
    let mut at = holes.filter(is_seat).map(place);
    let first = at.next()?;
    let body = Body {
        min: first,
        max: first,
    };
    let pins = at.fold(body, |body, hole| Body {
        min: body.min.min(hole),
        max: body.max.max(hole),
    });
    // How far a small board goes past its pins, and how high, in millimeters.
    let past = Vec3::new(3.81, 0.0, 1.27);
    Some(Body {
        min: pins.min - past,
        max: pins.max + past.with_y(10.0),
    })
}

/// Where a terminal is from left to right, by itself.
fn column_of(end: Terminal) -> u8 {
    match end {
        Terminal::Hole { column, .. } | Terminal::Rail { column, .. } => column,
        Terminal::Loose(_) => COLUMNS / 2,
        _ => 0,
    }
}

fn text<'a>(told: &'a Value, key: &str) -> Option<&'a str> {
    told.get(key).and_then(Value::as_str)
}

fn list<'a>(told: &'a Value, key: &str) -> Result<&'a [Value], String> {
    match told.get(key) {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(all)) => Ok(all),
        Some(_) => Err(format!("`{key}` is a list")),
    }
}

/// Gives a project the name, the author and the license that were told, and
/// leaves what was not told as it is.
fn sign(project: &mut Project, told: &Value) -> Result<(), String> {
    if let Some(name) = text(told, "name") {
        name.clone_into(&mut project.name);
    }
    if let Some(author) = text(told, "author") {
        project.author = Some(author.to_owned());
    }
    if let Some(license) = told.get("license").filter(|license| !license.is_null()) {
        let read: Result<License, _> = serde_json::from_value(license.clone());
        project.license = read.map_err(|e| format!("license: {e}"))?;
    }
    if let Some(notes) = told.get("notes").filter(|notes| !notes.is_null()) {
        let read: Result<Vec<Note>, _> = serde_json::from_value(notes.clone());
        project.notes = read.map_err(|e| {
            format!("`notes` is a list of {{\"text\": \"...\", \"to\": \"D9\"}}: {e}")
        })?;
    }
    Ok(())
}

/// The project that is in the file, for who tells no parts: its circuit as it
/// is, parts and wires where they are, with what was told of the rest.
pub(crate) fn kept(told: &Value, mut project: Project) -> Result<Project, String> {
    for key in ["nets", "wires", "layout"] {
        if told.get(key).is_some_and(|given| !given.is_null()) {
            return Err(format!(
                "`{key}` goes with `parts`: with no `parts`, the circuit in the file is kept as \
                 it is"
            ));
        }
    }
    if !told["board"].is_null() && board_of(told)? != project.board {
        return Err(format!(
            "the circuit in the file is on the {}, and its wires go to the pins of that board: \
             tell `board` with `parts` and `nets`, to have it laid again on another",
            project.board.package().name[0]
        ));
    }
    sign(&mut project, told)?;
    Ok(project)
}

/// The board that was told, or the usual one.
fn board_of(told: &Value) -> Result<Board, String> {
    let board = told.get("board").filter(|board| !board.is_null()).cloned();
    let board = board.map(serde_json::from_value).transpose();
    Ok(board
        .map_err(|e| format!("`board`: {e}"))?
        .unwrap_or_default())
}

/// What to say of the holes that were named and that nothing else uses, when a
/// pin is called the same in upper case: `d9` was meant as `D9`.
pub(crate) fn mistaken(told: &Value) -> String {
    let lists = |key: &str| told[key].as_array().into_iter().flatten();
    let parts = lists("parts").filter_map(|part| part["legs"].as_array());
    let ends = lists("nets")
        .chain(lists("wires"))
        .filter_map(Value::as_array);
    let read = |name: &Value| Terminal::parse(name.as_str()?);
    let mut named: Vec<Terminal> = parts.chain(ends).flatten().filter_map(read).collect();
    // The legs of a button that nobody has to name.
    let buttons = lists("parts").filter(|part| part["kind"] == "button");
    let legs = buttons.filter_map(|part| part["legs"].as_array());
    named.extend(legs.flat_map(|legs| {
        let legs: Vec<Terminal> = legs.iter().filter_map(read).collect();
        Kind::Button.twins(&legs).into_iter().flatten()
    }));
    named.sort_unstable();
    named.dedup();
    let mut said = String::new();
    for hole in named.iter().filter(|end| is_hole(**end)) {
        let name = hole.to_string();
        let pin = name.to_ascii_uppercase();
        let is_shared = named
            .iter()
            .any(|other| other != hole && other.strip() == hole.strip());
        if pin != name && !is_shared && Terminal::parse(&pin).is_some_and(is_pin) {
            let _ = writeln!(
                said,
                "{name} is a hole of the breadboard, and nothing else that was told is joined to \
                 it. Pin {pin} is written in upper case: was that meant?"
            );
        }
    }
    said
}

/// Puts a circuit that was laid again in the project it `was`: all that is no
/// part of the circuit stays as it is there, but for what was told.
pub(crate) fn keep(told: &Value, was: &Project, laid: &mut Project) -> Result<(), String> {
    let circuit = std::mem::replace(laid, was.clone());
    laid.format = circuit.format;
    laid.board = circuit.board;
    laid.firmware = circuit.firmware;
    laid.breadboard = circuit.breadboard;
    laid.parts = circuit.parts;
    laid.wires = circuit.wires;
    laid.refit_generators(was);
    if laid.board != was.board {
        laid.unclip();
    }
    sign(laid, told)
}

/// The project of what was told: parts in their holes and every wire.
pub(crate) fn lay(told: &Value, name: &str, firmware: &str) -> Result<Project, String> {
    let mut project = Project::empty(name, firmware).on(board_of(told)?);
    sign(&mut project, told)?;
    let is_loose = match text(told, "layout") {
        None | Some("breadboard") => false,
        Some("loose") => true,
        Some(other) => return Err(format!("no layout called {other:?}: breadboard or loose")),
    };
    let mut placed = Vec::new();
    let mut asked = Vec::new();
    for part in list(told, "parts")? {
        let Value::Object(part) = part else {
            return Err(
                "a part is {\"id\": \"R1\", \"kind\": \"resistor\", \"ohms\": 220}".to_owned(),
            );
        };
        let id = match part.get("id") {
            Some(Value::String(id)) if !id.is_empty() && !id.contains('.') => id.as_str(),
            given => {
                let given = given.map_or("none".to_owned(), ToString::to_string);
                return Err(format!(
                    "every part needs an `id` of its own, a text with no dot such as \"R1\": \
                     one has {given}"
                ));
            }
        };
        if project.parts.iter().any(|p| p.id == id) {
            return Err(format!(
                "every part needs an `id` of its own: two are called {id:?}"
            ));
        }
        let kind = kind_of(id, part)?;
        let wrong = |e: serde_json::Error| format!("{id}: {e}");
        let field = |key: &str| part.get(key).filter(|value| !value.is_null()).cloned();
        let legs = field("legs").map(serde_json::from_value::<Vec<Terminal>>);
        let legs = legs.transpose().map_err(wrong)?;
        let stand = field("stand").map(serde_json::from_value::<[f64; 2]>);
        let turn = field("quarters").map(serde_json::from_value::<u8>);
        let own = match field("name") {
            None => None,
            Some(Value::String(typed)) => Part::name_from(&typed).filter(|name| name != id),
            Some(other) => return Err(format!("{id}: `name` is a text, not {other}")),
        };
        let notes = field("notes").map(serde_json::from_value::<Vec<Note>>);
        let notes = notes.transpose().map_err(wrong)?;
        let locked = match field("locked") {
            None => false,
            Some(Value::Bool(locked)) => locked,
            Some(other) => return Err(format!("{id}: `locked` is true or false, not {other}")),
        };
        if legs
            .as_ref()
            .is_some_and(|legs| legs.len() != kind.legs().len())
        {
            return Err(format!(
                "{id}: the legs of a {} are {}",
                tag(kind),
                legs_of(kind)
            ));
        }
        placed.push(legs.is_some());
        let turn = turn.transpose().map_err(wrong)?;
        asked.push(turn);
        project.parts.push(Part {
            id: id.to_owned(),
            kind,
            legs: legs.unwrap_or_default(),
            stand: stand.transpose().map_err(wrong)?,
            turn: turn.unwrap_or(0),
            name: own,
            locked,
            notes: notes.unwrap_or_default(),
        });
    }
    let mut laying = Laying::new(project);
    for (part, placed) in placed.iter().enumerate() {
        let made = &laying.project.parts[part];
        if !placed {
            continue;
        }
        if let Err(refusal) = laying.project.takes(made.kind, &made.legs, Some(part)) {
            return Err(format!("{} cannot go there: {}", made.id, why(refusal)));
        }
        let on_board = made
            .legs
            .iter()
            .all(|leg| matches!(leg, Terminal::Hole { .. }));
        if on_board && !made.kind.stands_apart() {
            laying.bodies[part] = Some(Ghost::new(made.kind, &made.legs, true, &[]).body);
        }
        laying.settle(part);
    }
    for wire in list(told, "wires")? {
        // With its color, as `read` tells it, or with none.
        let told: Result<Vec<String>, _> = serde_json::from_value(wire.clone());
        let ends = told.ok().and_then(|told| match &told[..] {
            [from, to, ..] if told.len() < 4 => Some((
                Terminal::parse(from)?,
                Terminal::parse(to)?,
                told.get(2).cloned(),
            )),
            _ => None,
        });
        let (from, to, color) = ends.ok_or("a wire is [\"D9\", \"a10\"], two pins or holes")?;
        // To a pin that stands in a hole it goes in another one of its column.
        let hole = |end: Terminal| {
            laying.project.plug(end).ok_or_else(|| {
                format!(
                    "the wire from {from} to {to} cannot go there: no hole joined to {end} is free"
                )
            })
        };
        let (from, to) = (hole(from)?, hole(to)?);
        if let Err(refusal) = laying.project.allows(&[from, to], None) {
            let why = why(refusal);
            return Err(format!(
                "the wire from {from} to {to} cannot go there: {why}"
            ));
        }
        let wire = laying.project.add_wire(from, to);
        if let Some(color) = color {
            let digits = color.strip_prefix('#').unwrap_or_default();
            if digits.len() != 6 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
                return Err(format!(
                    "the wire from {from} to {to}: a color is # and six hex digits, such as {RED}, \
                     a red, or {BLACK}, a black, not {color:?}. Left out, one is chosen"
                ));
            }
            laying.project.wires[wire].color = color;
        }
        laying.join(from, to);
    }
    for net in list(told, "nets")? {
        let names: Result<Vec<String>, _> = serde_json::from_value(net.clone());
        let names = names.map_err(|e| format!("a net is [\"D9\", \"R1.1\"]: {e}"))?;
        let mut ends = Vec::new();
        for name in &names {
            ends.push(laying.end(name)?);
        }
        // Two nets with an end in common are one.
        let (mut apart, same): (Vec<_>, Vec<_>) = std::mem::take(&mut laying.nets)
            .into_iter()
            .partition(|net: &Vec<End>| !net.iter().any(|end| ends.contains(end)));
        let mut whole: Vec<End> = Vec::new();
        for end in ends.into_iter().chain(same.into_iter().flatten()) {
            if !whole.contains(&end) {
                whole.push(end);
            }
        }
        if whole.len() < 2 {
            return Err(format!(
                "a net joins two ends or more, as [\"D9\", \"R1.1\"], and {net} does not: leave \
                 it out if nothing is joined there"
            ));
        }
        apart.push(whole);
        laying.nets = apart;
    }
    for part in (0..placed.len()).filter(|part| !placed[*part]) {
        let count = laying.project.parts[part].kind.legs().len();
        if is_loose {
            let legs = laying.project.loose(count);
            if asked[part].is_none()
                && let Some(way) = laying.side(part, Over::Desk)
            {
                laying.project.parts[part].turn = way.turn;
            }
            laying.project.parts[part].legs = legs;
        } else {
            laying.place(part, asked[part])?;
        }
    }
    for net in 0..laying.nets.len() {
        laying.connect(net)?;
    }
    for (n, net) in laying.nets.iter().enumerate() {
        let root = |net: &Vec<End>| {
            net.first()
                .and_then(|end| laying.at(*end))
                .map(|at| laying.root(at))
        };
        if let Some(other) = laying.nets[..n]
            .iter()
            .find(|other| root(other) == root(net))
        {
            let name = |net: &Vec<End>| {
                net.first()
                    .and_then(|end| laying.at(*end))
                    .map(|at| at.to_string())
            };
            let (a, b) = (
                name(other).unwrap_or_default(),
                name(net).unwrap_or_default(),
            );
            return Err(format!(
                "the legs and wires given join two nets that were told apart: the one at {a} \
                 and the one at {b}"
            ));
        }
    }
    let mut project = laying.project;
    project.breadboard = project.uses_breadboard();
    pin(&mut project);
    // What is asked of a file that is opened.
    project.check()?;
    Ok(project)
}

/// Gives each locked part that stands on the desk the place it found there,
/// for it to be there still when others come near.
fn pin(project: &mut Project) {
    let is_lost = |part: &Part| part.locked && part.stand.is_none();
    if !project.parts.iter().any(is_lost) {
        return;
    }
    let scene = Scene::new(project);
    for (n, part) in project.parts.iter_mut().enumerate() {
        if is_lost(part) {
            part.stand = scene.stand(n);
        }
    }
}

/// What was told, with what goes without saying of the parts that are in the
/// file, `was`: the name each one has, what is written on it, whether it is
/// locked, and where a locked one is. `known` is the project as the assistant
/// knew it: what is told as it was there is no change of it.
pub(super) fn held(told: &Value, was: &Project, known: Option<&Project>) -> Value {
    let mut told = told.clone();
    if told["board"].is_null() {
        told["board"] = json!(was.board);
    }
    // The notes of the bench as they were known: what was written since stays.
    if known.is_some_and(|known| told["notes"] == json!(known.notes)) {
        told["notes"] = json!(was.notes);
    }
    for part in told["parts"].as_array_mut().into_iter().flatten() {
        let Some(there) = part["id"].as_str().and_then(|id| was.part(id)) else {
            continue;
        };
        if part["kind"] != tag(there.kind).as_str() {
            // Another part that is called the same.
            continue;
        }
        let known = known.and_then(|known| known.part(&there.id));
        let as_known = known.is_some_and(|known| {
            known.name.is_some() && part["name"].as_str() == known.name.as_deref()
        });
        if part["name"].is_null() || as_known {
            part["name"] = json!(there.name);
        }
        // What the person wrote on it stays, as what they called it does.
        let as_known = known.is_some_and(|known| part["notes"] == json!(known.notes));
        if part["notes"].is_null() || as_known {
            part["notes"] = json!(there.notes);
        }
        // That it is not locked is never told but to unlock it.
        let as_known = known.is_some_and(|known| known.locked && part["locked"] == true);
        if part["locked"].is_null() || as_known {
            part["locked"] = json!(there.locked);
        }
        if !there.locked || part["locked"] == false {
            continue;
        }
        // Where it is: told as it is there or as it was known, or not told.
        let legs = serde_json::from_value::<Vec<Terminal>>(part["legs"].clone());
        let is_there = legs
            .is_ok_and(|legs| legs == there.legs || known.is_some_and(|known| legs == known.legs));
        if part["legs"].is_null() || is_there {
            part["legs"] = json!(there.legs);
        }
        let known = json!(known);
        let there = json!(there);
        for key in ["stand", "quarters"] {
            if part[key].is_null() || part[key] == known[key] {
                part[key] = there[key].clone();
            }
        }
    }
    told
}

/// Whether the locked parts of `was` are where they were in what was `laid`.
/// The ones that `told` unlocks may go anywhere.
pub(super) fn stays(told: &Value, was: &Project, laid: &Project) -> Result<(), String> {
    let is_freed = |id: &str| {
        let mut parts = told["parts"].as_array().into_iter().flatten();
        parts.any(|part| part["id"] == id && part["locked"] == false)
    };
    let locked = was.parts.iter().filter(|part| part.locked);
    for part in locked.filter(|part| !is_freed(&part.id)) {
        // By where it is: one the person added may have got another `id`.
        let is_it = |laid: &Part| {
            tag(laid.kind) == tag(part.kind)
                && laid.legs == part.legs
                && laid.turn == part.turn
                && (part.stand.is_none() || laid.stand == part.stand)
        };
        if laid.parts.iter().any(is_it) {
            continue;
        }
        let id = &part.id;
        let moved = laid.part(id);
        if moved.is_some_and(|moved| tag(moved.kind) == tag(part.kind)) {
            return Err(format!(
                "{id} is locked where it is, and is not moved. Leave out its `legs` to keep it \
                 there. To move it, unlock it, if whoever asked wants that: tell it with \
                 \"locked\": false"
            ));
        }
        return Err(format!(
            "{id} is locked, and what was told takes it away or takes its holes. To take it \
             away, unlock it first, if whoever asked wants that: tell it with \
             \"locked\": false in one `build`, and leave it out of the next"
        ));
    }
    Ok(())
}

/// A project as [`lay`] takes it.
pub(crate) fn told(project: &Project) -> Value {
    let wire = |wire: &Wire| json!([wire.from, wire.to, wire.color]);
    let wires: Vec<Value> = project.wires.iter().map(wire).collect();
    let mut all = json!({
        "name": project.name,
        "license": project.license,
        "parts": project.parts,
        "wires": wires,
    });
    if let Some(author) = &project.author {
        all["author"] = json!(author);
    }
    if !project.board.is_usual() {
        all["board"] = json!(project.board);
    }
    if !project.notes.is_empty() {
        all["notes"] = json!(project.notes);
    }
    all
}

/// The legs and pins of a project by the points they are, each with every
/// name at it.
pub(crate) fn points(project: &Project) -> Vec<Vec<String>> {
    let mut laying = Laying::new(project.clone());
    for wire in &project.wires {
        laying.join(wire.from, wire.to);
    }
    for part in 0..project.parts.len() {
        laying.settle(part);
    }
    let mut points: Vec<(Terminal, Vec<String>)> = Vec::new();
    let mut put = |at: Terminal, name: String| {
        let root = laying.root(at);
        match points.iter_mut().find(|(point, _)| *point == root) {
            Some((_, names)) if names.contains(&name) => {}
            Some((_, names)) => names.push(name),
            None => points.push((root, vec![name])),
        }
    };
    let ends = project.wires.iter().flat_map(|wire| [wire.from, wire.to]);
    let legs = project
        .parts
        .iter()
        .flat_map(|part| part.legs.iter().copied());
    let seats = project.seats_in_use().map(|(pin, _)| pin);
    for pin in ends.chain(legs).chain(seats).filter(|end| is_pin(*end)) {
        put(pin, pin.strip().to_string());
    }
    for part in &project.parts {
        for (leg, at) in part.legs.iter().enumerate() {
            put(*at, leg_name(part, leg));
        }
    }
    points.into_iter().map(|(_, names)| names).collect()
}

/// Whether two holes face each other across the gap, in one column.
fn is_facing(one: Terminal, other: Terminal) -> bool {
    let (Terminal::Hole { row: a, column }, Terminal::Hole { row: b, column: c }) = (one, other)
    else {
        return false;
    };
    column == c && (a < 5) != (b < 5)
}

/// Where each part is, and what is joined to what, in words.
pub(crate) fn joined(project: &Project) -> String {
    let mut out = String::from("Where the parts are:\n");
    for part in &project.parts {
        let legs: Vec<String> = part.legs.iter().map(ToString::to_string).collect();
        let name = part.name.as_ref().map(|name| format!(", {name:?}"));
        let lock = if part.locked { ", locked" } else { "" };
        let more = match (&part.legs[..], part.kind.twins(&part.legs)) {
            ([one, other], Some([with_one, with_other])) => format!(
                ", and its other two legs in {with_one}, joined to {one}, and {with_other}, \
                 joined to {other}"
            ),
            ([one, other], None) if part.kind == Kind::Button && is_facing(*one, *other) => {
                ", a button with two legs: on one with four these are always joined, so use \
                 opposite corners, two columns apart"
                    .to_owned()
            }
            _ => String::new(),
        };
        let _ = writeln!(
            out,
            "  {} {}{}{more}{lock}",
            part.id,
            legs.join(" "),
            name.unwrap_or_default()
        );
    }
    let _ = writeln!(out, "{} wires. What is joined:", project.wires.len());
    let (joined, alone): (Vec<_>, Vec<_>) = points(project)
        .into_iter()
        .partition(|names| names.len() > 1);
    for names in joined {
        let _ = writeln!(out, "  {}", names.join(" — "));
    }
    let alone: Vec<String> = alone.into_iter().flatten().collect();
    if !alone.is_empty() {
        let _ = writeln!(out, "Joined to nothing: {}", alone.join(", "));
    }
    out
}
