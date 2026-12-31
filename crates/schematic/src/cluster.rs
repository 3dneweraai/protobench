//! The parts that wires hold together, in columns and rows.
//!
//! All here is told from the board outwards: the first column is the nearest
//! to it, whichever side of the board it ends up on.

use std::collections::{BTreeMap, BTreeSet};

use protobench_project::{Kind, Terminal};

use crate::{
    PinOf, Point, Sign,
    draft::{Draft, End},
    look::{Look, Outline, Tip, Turn, moved},
    rows::{Row, Rows},
    size::{LABEL, LINE, PIN, Spot, count, down, up, width},
};

/// A pin of the board something is joined to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BoardPin {
    pub(crate) terminal: Terminal,
    pub(crate) net: usize,
}

/// The side of something a net comes to it by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// The one towards the board.
    In,
    /// The other one.
    Out,
}

/// Where a net is joined to something.
#[derive(Debug, Clone, Copy)]
struct Port {
    net: usize,
    side: Side,
    /// The leg it is, on a block: each has a row of its own.
    leg: usize,
    /// How far under its row a wire comes to it.
    off: i32,
    row: Row,
    /// Where that is, once the rows are known.
    y: i32,
}

/// A leg of a part whose legs are always at the same place.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reach {
    pub(crate) leg: usize,
    /// Where its end is, from where the row of the part comes in.
    pub(crate) at: Spot,
    /// Which way it faces: outwards, and down.
    pub(crate) face: Spot,
}

/// A part that stands over or under a line, and which leg is on that line.
pub(crate) type Hung = (usize, usize);

/// A part as a box, with a row for each of its pins.
#[derive(Debug, Clone, Default)]
pub(crate) struct Block {
    pub(crate) part: usize,
    /// Its legs on the side towards the board, from the top.
    pub(crate) ins: Vec<usize>,
    /// Those on the other side.
    pub(crate) outs: Vec<usize>,
    /// Those on the supply, over it, and those on ground, under it.
    pub(crate) tops: Vec<usize>,
    pub(crate) bottoms: Vec<usize>,
    /// How far apart the ones over and under it are.
    pub(crate) step: i32,
    /// How wide the box is.
    pub(crate) wide: i32,
    /// From its top to its first row, and from its last row to its bottom.
    head: i32,
    foot: i32,
    /// How high it is at least.
    least: i32,
    /// Its top, its bottom, and the row of each leg: which they are, and then
    /// where.
    edges: [Row; 2],
    rows: Vec<(usize, Row)>,
    pub(crate) top: i32,
    pub(crate) bottom: i32,
    pub(crate) at: BTreeMap<usize, i32>,
}

/// What a node is.
#[derive(Debug, Clone)]
pub(crate) enum Form {
    /// A part of two legs, along a line.
    Lying {
        part: usize,
        /// Which leg comes first.
        first: usize,
        /// The room before it.
        before: i32,
        /// How far over the line its name begins.
        lift: f64,
    },
    /// A part of two legs between the supply and ground, by itself.
    Standing {
        part: usize,
        /// The leg on ground.
        low: usize,
    },
    /// What hangs between a line and the supply, or the ground: where each
    /// column is, and what stands over and under the line there.
    Hanging(Vec<(i32, [Option<Hung>; 2])>),
    /// Only the line of a net, on its way further.
    Passing,
    /// A symbol of its own, with its legs always at the same place.
    Rigid {
        part: usize,
        legs: Vec<Reach>,
        /// The room before it.
        before: i32,
        /// How far over its row its name ends, when it goes over it.
        lift: f64,
    },
    /// A box with named pins.
    Block(Block),
    /// A symbol of KiCad.
    Drawn {
        part: usize,
        /// With what goes to the board on its left.
        outline: Outline,
        /// The room before it.
        before: i32,
        /// Where what is written on it starts, and the middle of its lines.
        label: Point,
    },
}

/// Something in a column.
#[derive(Debug, Clone)]
pub(crate) struct Node {
    /// Its column, from 1. The board is 0.
    column: usize,
    /// What it comes after when nothing else tells: the parts in the order of
    /// the project.
    key: (u8, usize),
    pub(crate) form: Form,
    ports: Vec<Port>,
    /// How much it takes over and under its row, or its box.
    over: i32,
    under: i32,
    pub(crate) wide: i32,
    row: Row,
    /// Where its row is, once the rows are known.
    pub(crate) y: i32,
}

/// Parts that wires hold together, laid out.
#[derive(Debug)]
pub(crate) struct Cluster<'a> {
    draft: &'a Draft<'a>,
    pub(crate) pins: Vec<BoardPin>,
    nodes: Vec<Node>,
    /// The nodes of each column, from the top.
    columns: Vec<Vec<usize>>,
    /// Where the row of each pin of the board is.
    pub(crate) rows: Vec<i32>,
    /// How far from the board each column starts.
    starts: Vec<i32>,
    pub(crate) wide: i32,
    pub(crate) top: i32,
    pub(crate) bottom: i32,
}

/// How long a part of two legs is, from one end to the other.
pub(crate) const LONG: i32 = 6;

/// How far to each side of its line a part that lies takes, over and under
/// it.
pub(crate) fn girth(kind: Kind) -> (f64, f64) {
    match kind {
        Kind::Led { .. } => (2.2, 1.0),
        Kind::Motor | Kind::Buzzer | Kind::PassiveBuzzer => (1.6, 1.5),
        Kind::Button | Kind::Switch { .. } => (1.6, 0.9),
        Kind::LightSensor { .. } => (2.0, 0.9),
        Kind::TemperatureSensor { .. } => (1.3, 1.3),
        Kind::Capacitor { .. } | Kind::Electrolytic { .. } => (1.2, 1.0),
        _ => (1.0, 0.9),
    }
}

impl<'a> Cluster<'a> {
    pub(crate) fn new(draft: &'a Draft<'a>, parts: &[usize], pins: Vec<BoardPin>) -> Self {
        let mut cluster = Self {
            draft,
            pins,
            nodes: Vec::new(),
            columns: Vec::new(),
            rows: Vec::new(),
            starts: Vec::new(),
            wide: 0,
            top: 0,
            bottom: 0,
        };
        cluster.place(parts);
        cluster.order();
        cluster.align();
        cluster.measure();
        cluster
    }

    /// Each node with where its column starts, from the board outwards.
    pub(crate) fn nodes(&self) -> impl Iterator<Item = (&Node, i32)> {
        let nodes = self.nodes.iter();
        nodes.map(|node| (node, self.starts[node.column]))
    }

    /// Says which column each part goes in, and makes the nodes.
    fn place(&mut self, parts: &[usize]) {
        let found = Search::new(self.draft, parts, &self.pins).run(parts, &self.pins);
        for &part in parts {
            if let Some(column) = found.columns.get(&part) {
                let node = Maker {
                    draft: self.draft,
                    found: &found,
                    part,
                    column: *column,
                };
                self.nodes.push(node.make());
            }
        }
        for (net, hung) in &found.hung {
            let column = found.depth[net] + 1;
            self.nodes.push(hanging(self.draft, *net, hung, column));
        }
        // A net on its way over a column has a lane there.
        let mut at: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for pin in &self.pins {
            at.entry(pin.net).or_default().insert(0);
        }
        for node in &self.nodes {
            for port in &node.ports {
                at.entry(port.net).or_default().insert(node.column);
            }
        }
        for (net, columns) in at {
            let (Some(first), Some(last)) = (columns.first(), columns.last()) else {
                continue;
            };
            for column in (first + 1..*last).filter(|column| !columns.contains(column)) {
                self.nodes.push(Node {
                    column,
                    key: (2, net),
                    form: Form::Passing,
                    ports: through(net),
                    over: 0,
                    under: 0,
                    wide: 1,
                    row: 0,
                    y: 0,
                });
            }
        }
        let last = self.nodes.iter().map(|node| node.column).max();
        self.columns = vec![Vec::new(); last.unwrap_or(0) + 1];
        for (n, node) in self.nodes.iter().enumerate() {
            self.columns[node.column].push(n);
        }
        for column in &mut self.columns {
            column.sort_by_key(|n| self.nodes[*n].key);
        }
    }

    /// Orders each column so that few wires cross.
    fn order(&mut self) {
        self.sweep(true);
        let mut fewest = self.crossings();
        let times = match self.draft.look {
            Look::Own => 4,
            // Its symbols keep their pins where they are, so all of the names
            // may have to turn around: each time one of them gets there.
            Look::Kicad { .. } => self.pins.len().max(4),
        };
        for _ in 0..times {
            let before = fewest;
            for column in 1..self.columns.len() {
                for n in 1..self.columns[column].len() {
                    if fewest == 0 {
                        return;
                    }
                    self.columns[column].swap(n - 1, n);
                    fewest = self.keep(fewest, |all| all.columns[column].swap(n - 1, n));
                }
            }
            for n in 1..self.pins.len() {
                self.pins.swap(n - 1, n);
                fewest = self.keep(fewest, |all| all.pins.swap(n - 1, n));
            }
            if fewest == before {
                return;
            }
        }
    }

    /// Keeps a change that made fewer wires cross, and undoes any other.
    fn keep(&mut self, fewest: usize, undo: impl Fn(&mut Self)) -> usize {
        self.sweep(false);
        let now = self.crossings();
        if now < fewest {
            return now;
        }
        undo(self);
        self.sweep(false);
        fewest
    }

    /// Puts the pins of each block in the order of what they are joined to in
    /// the column before, and with `sort` the nodes too.
    fn sweep(&mut self, sort: bool) {
        for column in 1..self.columns.len() {
            // Where each net comes from: the middle of it all.
            let mut from: BTreeMap<usize, Vec<i32>> = BTreeMap::new();
            for (n, net) in self.nets(column - 1, Side::Out).into_iter().enumerate() {
                from.entry(net).or_default().push(count(n));
            }
            let middle = |net: usize| {
                let all = from.get(&net)?;
                Some(f64::from(all.iter().sum::<i32>()) / f64::from(count(all.len())))
            };
            for &n in &self.columns[column] {
                let node = &mut self.nodes[n];
                if let Form::Block(block) = &mut node.form {
                    let ends = self.draft.ends(block.part);
                    let place = |leg: &usize| middle(ends[*leg].net).unwrap_or(f64::INFINITY);
                    block
                        .ins
                        .sort_by(|one, other| place(one).total_cmp(&place(other)));
                }
            }
            if sort {
                let place = |n: usize| {
                    let ins = self.nodes[n].ports.iter().filter(|p| p.side == Side::In);
                    let all: Vec<f64> = ins.filter_map(|port| middle(port.net)).collect();
                    if all.is_empty() {
                        return f64::INFINITY;
                    }
                    all.iter().sum::<f64>() / f64::from(count(all.len()))
                };
                let mut order: Vec<(f64, usize)> = self.columns[column]
                    .iter()
                    .map(|n| (place(*n), *n))
                    .collect();
                order.sort_by(|one, other| one.0.total_cmp(&other.0));
                self.columns[column] = order.into_iter().map(|(_, n)| n).collect();
            }
        }
    }

    /// The nets on one side of a column, from the top.
    fn nets(&self, column: usize, side: Side) -> Vec<usize> {
        if column == 0 {
            return self.pins.iter().map(|pin| pin.net).collect();
        }
        let mut nets = Vec::new();
        for n in &self.columns[column] {
            let node = &self.nodes[*n];
            if let Form::Block(block) = &node.form {
                let legs = match side {
                    Side::In => &block.ins,
                    Side::Out => &block.outs,
                };
                let ends = self.draft.ends(block.part);
                nets.extend(legs.iter().filter_map(|leg| ends[*leg].wired()));
            } else {
                let mut ports: Vec<&Port> = node.ports.iter().collect();
                ports.retain(|port| port.side == side);
                ports.sort_by_key(|port| port.off);
                nets.extend(ports.into_iter().map(|port| port.net));
            }
        }
        nets
    }

    /// How many wires cross between columns, if each went straight.
    fn crossings(&self) -> usize {
        let mut crossings = 0;
        for column in 1..self.columns.len() {
            let from = self.nets(column - 1, Side::Out);
            let to = self.nets(column, Side::In);
            let mut wires: Vec<(usize, usize, usize)> = Vec::new();
            for (start, net) in from.iter().enumerate() {
                let ends = to.iter().enumerate().filter(|(_, other)| *other == net);
                wires.extend(ends.map(|(end, _)| (start, end, *net)));
            }
            for (n, one) in wires.iter().enumerate() {
                // They are in the order of their starts.
                let cross = |other: &&(usize, usize, usize)| {
                    other.2 != one.2 && other.0 < one.0 && other.1 > one.1
                };
                crossings += wires[..n].iter().filter(cross).count();
            }
        }
        crossings
    }

    /// Gives everything a row: far enough from what is over it, and as many
    /// wires straight as there can be.
    fn align(&mut self) {
        let mut rows = Rows::default();
        let pins: Vec<Row> = self.pins.iter().map(|_| rows.add()).collect();
        for pair in pins.array_windows::<2>() {
            rows.after(pair[0], pair[1], 2);
        }
        for column in &self.columns {
            // The last row of the one before, and how much it takes under it.
            let mut last: Option<(Row, i32)> = None;
            for &n in column {
                let node = &mut self.nodes[n];
                let (first, end) = node.ask(&mut rows);
                if let Some((row, under)) = last {
                    rows.after(row, first, under + node.over + 1);
                }
                last = Some((end, node.under));
            }
        }

        // From each net of a column to the next, those with fewest ends first:
        // they are what a chain of parts is made of.
        let mut wires = Vec::new();
        for column in 1..self.columns.len() {
            let outs: Vec<Port> = if column == 1 {
                let port = |(pin, row): (&BoardPin, &Row)| Port {
                    net: pin.net,
                    side: Side::Out,
                    leg: 0,
                    off: 0,
                    row: *row,
                    y: 0,
                };
                self.pins.iter().zip(&pins).map(port).collect()
            } else {
                self.ports(column - 1, Side::Out)
            };
            let ins = self.ports(column, Side::In);
            let nets: BTreeSet<usize> = outs.iter().map(|port| port.net).collect();
            for net in nets {
                let of = |ports: &[Port]| -> Vec<Port> {
                    let all = ports.iter().filter(|port| port.net == net);
                    all.copied().collect()
                };
                let (from, to) = (of(&outs), of(&ins));
                for (n, end) in to.iter().enumerate() {
                    for (m, start) in from.iter().enumerate() {
                        let rank = (from.len() + to.len(), n + m, column, net);
                        wires.push((rank, *start, *end));
                    }
                }
            }
        }
        wires.sort_by_key(|(rank, ..)| *rank);
        for (_, start, end) in wires {
            // One that cannot be straight goes around a corner.
            rows.exactly(start.row, end.row, start.off - end.off);
        }

        self.rows = pins.iter().map(|row| rows.at(*row)).collect();
        // A pin that is on the supply has its sign at its side.
        let mut edges: Vec<(i32, i32)> = Vec::new();
        for (pin, row) in self.pins.iter().zip(&self.rows) {
            let sign = self.draft.sign(pin.net);
            let (over, under) = (self.draft.over(sign), self.draft.under(sign));
            edges.push((row - over.max(1), row + under.max(1)));
        }
        edges.extend(self.nodes.iter_mut().map(|node| node.settle(&rows)));
        self.top = edges.iter().map(|(top, _)| *top).min().unwrap_or(0);
        self.bottom = edges.iter().map(|(_, bottom)| *bottom).max().unwrap_or(0);
    }

    fn ports(&self, column: usize, side: Side) -> Vec<Port> {
        let nodes = self.columns[column].iter().map(|n| &self.nodes[*n]);
        let ports = nodes.flat_map(|node| node.ports.iter().copied());
        ports.filter(|port| port.side == side).collect()
    }

    /// Says how far from the board each column starts, with room between
    /// them for the wires that go up and down.
    fn measure(&mut self) {
        // Parts that lie one over another start at the same place.
        for column in &self.columns {
            let before = column.iter().filter_map(|n| match self.nodes[*n].form {
                Form::Lying { before, .. } => Some(before),
                _ => None,
            });
            let most = before.max().unwrap_or(0);
            for n in column {
                let node = &mut self.nodes[*n];
                if let Form::Lying { before, .. } = &mut node.form {
                    node.wide += most - *before;
                    *before = most;
                }
            }
        }
        let mut x = 0;
        for column in 0..self.columns.len() {
            self.starts.push(x);
            let wide = self.columns[column].iter().map(|n| self.nodes[*n].wide);
            x += wide.max().unwrap_or(0);
            // The heights each net is at between this column and the next.
            let mut heights: BTreeMap<usize, BTreeSet<i32>> = BTreeMap::new();
            if column == 0 {
                for (pin, row) in self.pins.iter().zip(&self.rows) {
                    heights.entry(pin.net).or_default().insert(*row);
                }
            }
            let mut ports = self.ports(column, Side::Out);
            let has_next = column + 1 < self.columns.len();
            if has_next {
                ports.extend(self.ports(column + 1, Side::In));
            }
            for port in ports {
                heights.entry(port.net).or_default().insert(port.y);
            }
            let turns = heights.values().filter(|heights| heights.len() > 1).count();
            if has_next || turns > 0 {
                x += 1 + count(turns) + i32::from(turns > 0);
            }
        }
        self.wide = x;
    }
}

impl Node {
    /// Asks for the rows of one node, and answers its first and its last.
    fn ask(&mut self, rows: &mut Rows) -> (Row, Row) {
        let Form::Block(block) = &mut self.form else {
            self.row = rows.add();
            for port in &mut self.ports {
                port.row = self.row;
            }
            return (self.row, self.row);
        };
        let [top, bottom] = [rows.add(), rows.add()];
        block.edges = [top, bottom];
        for legs in [&block.ins, &block.outs] {
            let mut last = (top, block.head);
            for leg in legs {
                let row = rows.add();
                block.rows.push((*leg, row));
                rows.after(last.0, row, last.1);
                last = (row, 2);
            }
            if last.0 != top {
                rows.after(last.0, bottom, block.foot);
            }
        }
        rows.after(top, bottom, block.least);
        for port in &mut self.ports {
            let own = block.rows.iter().find(|(leg, _)| *leg == port.leg);
            port.row = own.map_or(top, |(_, row)| *row);
        }
        (top, bottom)
    }

    /// Takes the rows as they came out, and answers its top and its bottom.
    fn settle(&mut self, rows: &Rows) -> (i32, i32) {
        for port in &mut self.ports {
            port.y = rows.at(port.row) + port.off;
        }
        let Form::Block(block) = &mut self.form else {
            self.y = rows.at(self.row);
            return (self.y - self.over, self.y + self.under);
        };
        block.at = block.rows.iter().map(|(l, r)| (*l, rows.at(*r))).collect();
        // No higher than what is in it asks for.
        let at = |leg: Option<&usize>| leg.and_then(|leg| block.at.get(leg)).copied();
        let firsts = [at(block.ins.first()), at(block.outs.first())];
        let lasts = [at(block.ins.last()), at(block.outs.last())];
        let low = rows.at(block.edges[1]) - block.least;
        let top = firsts.into_iter().flatten().map(|row| row - block.head);
        let top = top.fold(low, i32::min);
        let bottom = lasts.into_iter().flatten().map(|row| row + block.foot);
        let bottom = bottom.fold(top + block.least, i32::max);
        (block.top, block.bottom) = (top, bottom);
        (top - self.over, bottom + self.under)
    }
}

/// A net that comes in by one side of something and goes on by the other.
fn through(net: usize) -> Vec<Port> {
    [Side::In, Side::Out]
        .map(|side| port(net, side, 0, 0))
        .to_vec()
}

fn port(net: usize, side: Side, leg: usize, off: i32) -> Port {
    Port {
        net,
        side,
        leg,
        off,
        row: 0,
        y: 0,
    }
}

/// How far from the board each net and each part is.
#[derive(Debug)]
struct Search<'a> {
    draft: &'a Draft<'a>,
    /// The legs on each net.
    on: BTreeMap<usize, Vec<Hung>>,
    /// How many pins of the board are on each net.
    pins: BTreeMap<usize, usize>,
    /// How many columns away each net starts, and where what goes on from it
    /// starts: one further when parts hang from it.
    depth: BTreeMap<usize, usize>,
    ends: BTreeMap<usize, usize>,
    /// The column of each part that does not hang.
    columns: BTreeMap<usize, usize>,
    /// What hangs from each net.
    hung: BTreeMap<usize, Vec<Hung>>,
    hanging: BTreeSet<usize>,
}

impl<'a> Search<'a> {
    fn new(draft: &'a Draft<'a>, parts: &[usize], pins: &[BoardPin]) -> Self {
        let mut on: BTreeMap<usize, Vec<Hung>> = BTreeMap::new();
        for &part in parts {
            for (leg, end) in draft.ends(part).iter().enumerate() {
                if let Some(net) = end.wired() {
                    on.entry(net).or_default().push((part, leg));
                }
            }
        }
        let mut count: BTreeMap<usize, usize> = BTreeMap::new();
        for pin in pins {
            *count.entry(pin.net).or_default() += 1;
        }
        Self {
            draft,
            on,
            pins: count,
            depth: BTreeMap::new(),
            ends: BTreeMap::new(),
            columns: BTreeMap::new(),
            hung: BTreeMap::new(),
            hanging: BTreeSet::new(),
        }
    }

    fn run(mut self, parts: &[usize], pins: &[BoardPin]) -> Self {
        for pin in pins {
            self.reach(pin.net, 0, None);
        }
        if pins.is_empty() {
            // Nothing of the board to start from: the first that takes power
            // starts it.
            let draft = self.draft;
            let feeds = |part: &&usize| {
                let is_fed = |end: &End| end.is(Sign::Supply);
                draft.is_plain(**part) && draft.ends(**part).iter().any(is_fed)
            };
            let start = parts.iter().find(feeds).or_else(|| parts.first());
            if let Some(&part) = start {
                self.columns.insert(part, 1);
                self.reach_from(part, 1);
            }
        }
        let mut column = 0;
        while self.ends.values().any(|end| *end >= column) {
            let mut found = Vec::new();
            let mut nets: Vec<(usize, usize)> = self.depth.iter().map(|(n, d)| (*d, *n)).collect();
            nets.sort_unstable();
            nets.retain(|(_, net)| self.ends[net] == column);
            for (_, net) in nets {
                for (part, _) in self.on.get(&net).cloned().unwrap_or_default() {
                    if !self.is_placed(part) {
                        self.columns.insert(part, column + 1);
                        found.push(part);
                    }
                }
            }
            for part in found {
                self.reach_from(part, column + 1);
            }
            column += 1;
        }
        self
    }

    fn is_placed(&self, part: usize) -> bool {
        self.columns.contains_key(&part) || self.hanging.contains(&part)
    }

    /// Reaches every net a part is on.
    fn reach_from(&mut self, part: usize, column: usize) {
        let ends: Vec<End> = self.draft.ends(part).to_vec();
        for net in ends.into_iter().filter_map(End::wired) {
            self.reach(net, column, Some(part));
        }
    }

    /// Reaches a net, from the board or from a part, and says what hangs from
    /// it: parts of two legs whose other one is on the supply, when the net
    /// has something else on it.
    fn reach(&mut self, net: usize, depth: usize, by: Option<usize>) {
        if self.depth.contains_key(&net) {
            return;
        }
        self.depth.insert(net, depth);
        let pins = self.pins.get(&net).copied().unwrap_or(0);
        let mut others = pins.saturating_sub(1) + usize::from(by.is_some() && pins > 0);
        let mut hung: Vec<Hung> = Vec::new();
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        for (part, leg) in self.on.get(&net).cloned().unwrap_or_default() {
            if self.is_placed(part) {
                others += usize::from(by != Some(part));
                continue;
            }
            if !seen.insert(part) {
                continue;
            }
            let ends = self.draft.ends(part);
            let far = ends.get(1 - leg.min(1)).and_then(|end| end.sign);
            let is_held = matches!(far, Some(Sign::Ground | Sign::Supply | Sign::Name));
            if self.draft.is_plain(part) && is_held {
                hung.push((part, leg));
            } else {
                others += 1;
            }
        }
        let hangs = hung.len() > 1 || (hung.len() == 1 && others > 0);
        self.ends.insert(net, depth + usize::from(hangs));
        if hangs {
            self.hanging.extend(hung.iter().map(|(part, _)| *part));
            self.hung.insert(net, hung);
        }
    }

    /// The side of something in `column` a net comes to it by.
    fn side(&self, net: usize, column: usize) -> Side {
        if self.depth.get(&net).is_some_and(|depth| *depth < column) {
            Side::In
        } else {
            Side::Out
        }
    }
}

/// What makes the node of a part.
struct Maker<'a> {
    draft: &'a Draft<'a>,
    found: &'a Search<'a>,
    part: usize,
    column: usize,
}

impl Maker<'_> {
    fn make(&self) -> Node {
        if self.draft.is_plain(self.part) {
            return self.plain();
        }
        if let Some(outline) = self.draft.outline(self.part) {
            return self.drawn(outline);
        }
        match self.draft.kinds[self.part] {
            Kind::Potentiometer { .. } => self.potentiometer(),
            Kind::Transistor => self.transistor(),
            Kind::Relay => self.relay(),
            _ => self.block(),
        }
    }

    fn node(&self, form: Form, ports: Vec<Port>, [over, under, wide]: [i32; 3]) -> Node {
        Node {
            column: self.column,
            key: (0, self.part),
            form,
            ports,
            over,
            under,
            wide,
            row: 0,
            y: 0,
        }
    }

    /// A part of two legs, along a line or between the supply and ground.
    fn plain(&self) -> Node {
        let part = self.part;
        let ends = self.draft.ends(part);
        let (long, girth) = (self.draft.long(part), self.draft.girth(part, true));
        for (high, low) in [(0, 1), (1, 0)] {
            if ends[high].is(Sign::Supply) && ends[low].is(Sign::Ground) {
                let label = self.draft.aside(part) + self.draft.label_width(part);
                let wide = self.draft.before(part) + up(label);
                let [over, under] = [high, low].map(|leg| self.draft.beyond(ends[leg]));
                let size = [self.draft.long(part) + over, under, wide];
                return self.node(Form::Standing { part, low }, Vec::new(), size);
            }
        }
        let depth = |leg: usize| ends[leg].wired().map(|net| self.found.depth[&net]);
        let first = match (depth(0), depth(1)) {
            (Some(one), Some(other)) => usize::from(one > other),
            (None, Some(depth)) if depth < self.column => 1,
            (Some(depth), None) if depth < self.column => 0,
            _ if ends[0].is(Sign::Supply) => 0,
            _ if ends[1].is(Sign::Supply) => 1,
            // What goes on from it is on the side away from the board.
            (Some(_), None) => 1,
            _ => 0,
        };
        let lines = self.draft.label_over(part);
        let wide = |line: &&[crate::draft::Line]| {
            let words = line.iter().map(|(text, _)| self.draft.width(text, LABEL));
            words.sum::<f64>() + GAP * f64::from(count(line.len()) - 1)
        };
        let label = lines.iter().map(wide).fold(0.0, f64::max);
        let mut lift = girth.0;
        if let Look::Kicad { .. } = self.draft.look {
            // Over the signs, which are at the ends of its line.
            if ends.iter().any(|end| end.sign.is_some()) {
                lift = lift.max(1.4);
            }
        } else if label > 4.4 && ends.iter().any(|end| end.is(Sign::Supply)) {
            // Over the sign of the supply, which would be in its way.
            lift = 2.7;
        }
        // What is written may be wider than the part.
        let spare = (label - f64::from(long)) / 2.0;
        let [before, after] =
            [first, 1 - first].map(|leg| up(self.draft.beside(ends[leg]).max(spare).max(0.0)));
        let draft = self.draft;
        let signs = ends.iter();
        let signs = signs.map(|end| (draft.over(end.sign), draft.under(end.sign)));
        let sides = signs.fold((0, 0), |most, one| (most.0.max(one.0), most.1.max(one.1)));
        let label_top = lift + 0.2 + LINE * f64::from(count(lines.len()));
        let size = [
            sides.0.max(up(label_top)),
            sides.1.max(up(girth.1)),
            before + long + after,
        ];
        let mut ports = Vec::new();
        for (leg, side) in [(first, Side::In), (1 - first, Side::Out)] {
            ports.extend(ends[leg].wired().map(|net| port(net, side, leg, 0)));
        }
        let form = Form::Lying {
            part,
            first,
            before,
            lift,
        };
        self.node(form, ports, size)
    }

    /// Its slider towards the board, and its two ends up and down.
    fn potentiometer(&self) -> Node {
        let ends = self.draft.ends(self.part);
        // The end on the supply goes up, and the one on ground down.
        let turned = !ends[0].is(Sign::Supply)
            && !ends[2].is(Sign::Ground)
            && (ends[0].is(Sign::Ground) || ends[2].is(Sign::Supply));
        let (high, low) = if turned { (2, 0) } else { (0, 2) };
        let legs = [
            (1, (0, 0), (-1, 0)),
            (high, (3, -3), UP),
            (low, (3, 3), DOWN),
        ];
        self.rigid(&legs, 3.0 + 1.4)
    }

    /// Its base towards the board, its collector up and its emitter down.
    fn transistor(&self) -> Node {
        let legs = [(1, (0, 0), (-1, 0)), (0, (3, -3), UP), (2, (3, 3), DOWN)];
        self.rigid(&legs, 3.0 + 1.6)
    }

    /// Its coil up and down on the side of the board, and its contacts on the
    /// other.
    fn relay(&self) -> Node {
        let ends = self.draft.ends(self.part);
        let is = |leg: usize, sign| ends[leg].is(sign);
        let turned = is(0, Sign::Ground) || is(1, Sign::Supply);
        let (high, low) = if turned { (1, 0) } else { (0, 1) };
        let common = if is(3, Sign::Ground) { DOWN } else { UP };
        // The contact on the supply is the one at the top.
        let swapped = is(2, Sign::Ground) && is(4, Sign::Supply);
        let (first, second) = if swapped { (4, 2) } else { (2, 4) };
        let legs = [
            (high, (2, -4), UP),
            (low, (2, 4), DOWN),
            (3, (5, 4 * common.1), common),
            (first, (9, -2), (1, 0)),
            (second, (9, 2), (1, 0)),
        ];
        self.rigid(&legs, RELAY_LABEL)
    }

    /// A symbol with its legs always at the same place, and what is written on
    /// it that far from its row.
    fn rigid(&self, legs: &[(usize, Spot, Spot)], label: f64) -> Node {
        let ends = self.draft.ends(self.part);
        let legs: Vec<Reach> = legs
            .iter()
            .map(|&(leg, at, face)| Reach { leg, at, face })
            .collect();
        let label = up(label + self.draft.label_width(self.part));
        let [mut before, mut after] = [0.0_f64, 0.0];
        let [mut top, mut bottom] = [2, 2];
        let mut ports = Vec::new();
        for &Reach { leg, at, face } in &legs {
            let end = ends[leg];
            let x = f64::from(at.0);
            let beside = self.draft.beside(end);
            if face.1 == 0 {
                top = top.max(self.draft.over(end.sign) - at.1);
                bottom = bottom.max(self.draft.under(end.sign) + at.1);
                if face.0 < 0 {
                    before = before.max(beside - x);
                } else {
                    after = after.max(x + beside);
                }
            } else {
                let tip = at.1 + face.1 * self.draft.beyond(end);
                top = top.max(-tip);
                bottom = bottom.max(tip);
                if end.is(Sign::Name) {
                    before = before.max(beside / 2.0 - x);
                    after = after.max(x + beside / 2.0);
                }
            }
            if let Some(net) = end.wired() {
                let side = if face.0 < 0 {
                    Side::In
                } else {
                    self.found.side(net, self.column)
                };
                // A wire leaves an end that faces up or down one further on.
                ports.push(port(net, side, leg, at.1 + face.1));
            }
        }
        let mut lift = 0.0;
        if self.draft.kinds[self.part] == Kind::Relay {
            let named = |reach: &Reach| reach.face.1 < 0 && ends[reach.leg].is(Sign::Name);
            let fed = |reach: &Reach| reach.at == (9, -2) && ends[reach.leg].is(Sign::Supply);
            lift = if legs.iter().any(named) {
                6.8
            } else if legs.iter().any(fed) {
                4.8
            } else {
                3.3
            };
            let lines = f64::from(count(self.draft.label(self.part).len()));
            top = top.max(up(lift + LINE * lines));
        }
        let before = up(before);
        let furthest = legs.iter().map(|reach| reach.at.0).max().unwrap_or(0);
        let wide = before + label.max(up(after)).max(furthest);
        let form = Form::Rigid {
            part: self.part,
            legs,
            before,
            lift,
        };
        self.node(form, ports, [top, bottom, wide])
    }

    /// A symbol as KiCad has it, with what goes to the board towards it.
    fn drawn(&self, outline: &Outline) -> Node {
        let ends = self.draft.ends(self.part);
        let is = |leg: usize, sign| ends.get(leg).is_some_and(|end| end.is(sign));
        // The end on the supply goes up, and the one on ground down.
        let is_over = match self.draft.kinds[self.part] {
            Kind::Potentiometer { .. } => {
                !is(0, Sign::Supply)
                    && !is(2, Sign::Ground)
                    && (is(0, Sign::Ground) || is(2, Sign::Supply))
            }
            Kind::Relay => is(0, Sign::Ground) || is(1, Sign::Supply),
            _ => false,
        };
        let mut outline = outline.clone();
        if outline.is_backwards {
            outline = outline.turned(Turn::MIRRORED);
        }
        if is_over {
            outline = outline.turned(Turn::FLIPPED);
        }
        // It starts where the first thing of it is.
        let first = outline.tips.iter().map(|tip| tip.at.0);
        let first = first.fold(down(outline.body.from.x), i32::min);
        for tip in &mut outline.tips {
            tip.at.0 -= first;
            tip.pin.0 -= first;
        }
        outline.body = moved(outline.body, Point::new(-f64::from(first), 0.0));

        let body = outline.body;
        let mut before = 0.0_f64;
        let mut after = body.to.x;
        let [mut top, mut bottom] = [-body.from.y, body.to.y];
        let mut ports = Vec::new();
        for tip in &outline.tips {
            let Tip { of, at, face, .. } = *tip;
            let Some(PinOf::Leg(leg)) = of else {
                continue;
            };
            let end = ends[leg];
            let (x, y) = (f64::from(at.0), f64::from(at.1));
            if face.1 == 0 {
                let stub = self.draft.stub(self.part, &outline, tip);
                let beside = self.draft.beside(end) + f64::from(stub);
                let sign = [self.draft.over(end.sign), self.draft.under(end.sign)];
                top = top.max(f64::from(sign[0]) - y);
                bottom = bottom.max(f64::from(sign[1]) + y);
                if face.0 < 0 {
                    before = before.max(beside - x);
                } else {
                    after = after.max(x + beside);
                }
            } else {
                let tip = y + f64::from(face.1 * self.draft.beyond(end));
                top = top.max(-tip);
                bottom = bottom.max(tip);
                let half = self.draft.half(end);
                before = before.max(half - x);
                after = after.max(x + half);
            }
            if let Some(net) = end.wired() {
                let side = if face.0 < 0 {
                    Side::In
                } else {
                    self.found.side(net, self.column)
                };
                ports.push(port(net, side, leg, at.1 + face.1));
            }
        }

        // It is called something on the side with no pins, or over it all,
        // past the ones that go up.
        let wide = self.draft.label_width(self.part);
        let high = LINE * f64::from(count(self.draft.label(self.part).len()));
        let label = if outline.tips.iter().any(|tip| tip.face.0 > 0) {
            let ups = outline.tips.iter().filter(|tip| tip.face.1 < 0);
            let last = ups.map(|tip| f64::from(tip.at.0) + 2.0);
            let x = last.fold(body.from.x.max(0.0), f64::max);
            Point::new(x, body.from.y - 0.3 - high / 2.0)
        } else {
            let y = f64::midpoint(body.from.y, body.to.y);
            Point::new(body.to.x + 0.8, y)
        };
        after = after.max(label.x + wide);
        top = top.max(high / 2.0 - label.y);
        bottom = bottom.max(high / 2.0 + label.y);
        let before = up(before);
        let size = [up(top), up(bottom), before + up(after)];
        let form = Form::Drawn {
            part: self.part,
            outline,
            before,
            label,
        };
        self.node(form, ports, size)
    }

    /// A box with a name in the middle and its pins around it.
    fn block(&self) -> Node {
        let part = self.part;
        let ends = self.draft.ends(part);
        let names = self.draft.kinds[part].legs();
        let order = reading_order(self.draft.kinds[part]);
        let legs = |keep: &dyn Fn(End) -> bool| -> Vec<usize> {
            let all = order.iter().copied().filter(|leg| keep(ends[*leg]));
            all.collect()
        };
        let side = |end: End| {
            let net = end.wired()?;
            Some(self.found.side(net, self.column))
        };
        let ins = legs(&|end| side(end) == Some(Side::In));
        let mut outs = legs(&|end| side(end) == Some(Side::Out) || end.is(Sign::Name));
        // What is joined to nothing is out of the way.
        outs.extend(legs(&|end| end.is(Sign::Open)));
        let tops = legs(&|end| end.is(Sign::Supply));
        let bottoms = legs(&|end| end.is(Sign::Ground));

        let widest = |legs: &[usize]| {
            let wide = legs.iter().map(|leg| width(names[*leg], PIN));
            wide.fold(0.0, f64::max)
        };
        let step = up(widest(&tops).max(widest(&bottoms)) + 0.8).max(3);
        let inside = widest(&ins) + widest(&outs) + self.draft.label_width(part) + 3.0;
        let around = 1 + step * count(tops.len().max(bottoms.len()));
        let wide = up(inside).max(around).max(8);
        let beside = outs.iter().map(|leg| self.draft.beside(ends[*leg]));
        let after = up(beside.fold(0.0, f64::max));
        let [has_top, has_bottom] = [&tops, &bottoms].map(|legs| !legs.is_empty());
        let lines = f64::from(count(self.draft.label(part).len()));
        let least = up(1.5 * lines + 1.2) + 2 * i32::from(has_top) + 2 * i32::from(has_bottom);
        let mut ports = Vec::new();
        for (side, legs) in [(Side::In, &ins), (Side::Out, &outs)] {
            for leg in legs {
                ports.extend(ends[*leg].wired().map(|net| port(net, side, *leg, 0)));
            }
        }
        let size = [
            if has_top { 4 } else { 0 },
            if has_bottom { 3 } else { 0 },
            1 + wide + 1 + after,
        ];
        let block = Block {
            part,
            ins,
            outs,
            tops,
            bottoms,
            step,
            wide,
            head: 2 + i32::from(has_top),
            foot: 2 + i32::from(has_bottom),
            least,
            ..Block::default()
        };
        self.node(Form::Block(block), ports, size)
    }
}

const UP: Spot = (0, -1);
const DOWN: Spot = (0, 1);
/// Between what a part is called and what it measures, in one line.
pub(crate) const GAP: f64 = 0.5;
/// From where a relay starts to what is written over it.
pub(crate) const RELAY_LABEL: f64 = 6.2;

/// The legs of a block in the order they are read in: what goes into it, and
/// what comes out in the order it is counted.
fn reading_order(kind: Kind) -> Vec<usize> {
    match kind {
        // DS, SHCP, STCP, OE, MR, Q0 to Q7, Q7S, GND, VCC.
        Kind::ShiftRegister => vec![13, 10, 11, 12, 9, 14, 0, 1, 2, 3, 4, 5, 6, 8, 7, 15],
        // A to G, the point, and the negatives.
        Kind::SevenSegment => vec![8, 9, 3, 1, 0, 6, 5, 4, 2, 7],
        // The negative last.
        Kind::RgbLed => vec![0, 2, 3, 1],
        kind => (0..kind.legs().len()).collect(),
    }
}

/// The node of what hangs from a net.
fn hanging(draft: &Draft, net: usize, hung: &[Hung], column: usize) -> Node {
    let far = |&(part, leg): &Hung| draft.ends(part)[1 - leg];
    let (over, under): (Vec<Hung>, Vec<Hung>) = hung
        .iter()
        .copied()
        .partition(|hung| far(hung).is(Sign::Supply));
    let mut x = 0;
    let mut columns = Vec::new();
    for n in 0..over.len().max(under.len()) {
        let pair = [over.get(n).copied(), under.get(n).copied()];
        let [mut before, mut after] = [1.0_f64, 1.0];
        for hung in pair.iter().flatten() {
            let half = draft.half(far(hung));
            before = before.max(draft.girth(hung.0, false).0).max(half);
            after = after.max(draft.aside(hung.0) + 0.1 + draft.label_width(hung.0));
            after = after.max(half);
        }
        x += up(before);
        columns.push((x, pair));
        x += up(after);
    }
    let room = |hung: &[Hung]| {
        let signs = hung.iter();
        let signs = signs.map(|hung| {
            let end = far(hung);
            draft.long(hung.0) + draft.past(hung.0, end) + draft.beyond(end)
        });
        signs.max().unwrap_or(1)
    };
    Node {
        column,
        key: (1, net),
        over: room(&over),
        under: room(&under),
        form: Form::Hanging(columns),
        ports: through(net),
        wide: x,
        row: 0,
        y: 0,
    }
}
