//! The wires: from pin to pin at right angles, around every symbol, with few
//! corners and few crossings.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, BinaryHeap},
};

use crate::{
    Dot, Wire,
    draft::Draft,
    sheet::{Sheet, Wired},
    size::{Spot, count, down, point, up},
};

/// What the wires came out as.
#[derive(Debug, Default)]
pub(crate) struct Routed {
    pub(crate) wires: Vec<Wire>,
    pub(crate) dots: Vec<Dot>,
    /// The nets there was no good way for.
    pub(crate) failed: Vec<usize>,
}

/// What a wire costs: each step, each corner, each wire it crosses, and each
/// step with something right beside it.
const STEP: u32 = 10;
const CORNER: u32 = 40;
const CROSSING: u32 = 120;
const BESIDE: u32 = 6;
/// One that costs more is harder to follow than a name at each end.
const MOST: u32 = 1_300;
/// How far around everything a wire may go.
const MARGIN: i32 = 3;

/// The four ways a wire goes: right, down, left and up.
const WAYS: [Spot; 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// Draws every wire.
pub(crate) fn route(sheet: &Sheet, draft: &Draft) -> Routed {
    let mut pins: BTreeMap<usize, Vec<Wired>> = BTreeMap::new();
    for pin in &sheet.wired {
        pins.entry(pin.net).or_default().push(*pin);
    }
    let mut router = Router::new(sheet, &pins);
    router.straight();
    // Those that are nearest to being done first: the long ones go around.
    let size = |pins: &[Wired]| {
        let across = |of: fn(&Wired) -> i32| {
            let all = || pins.iter().map(of);
            all().max().unwrap_or(0) - all().min().unwrap_or(0)
        };
        across(|pin| pin.at.0) + across(|pin| pin.at.1)
    };
    let mut order: Vec<(i32, usize)> = pins.iter().map(|(net, all)| (size(all), *net)).collect();
    order.sort_unstable();
    let mut failed = Vec::new();
    for (_, net) in order {
        while router.pieces[&net].len() > 1 {
            let Some(path) = router.find(net) else {
                failed.push(net);
                break;
            };
            router.lay(net, &path);
        }
    }
    debug_assert!(failed.iter().all(|net| draft.sign(*net).is_none()));
    Routed {
        dots: router.dots(&pins),
        wires: router.wires,
        failed,
    }
}

/// What is at a point of the grid.
#[derive(Debug, Clone, Copy, Default)]
struct Cell {
    /// Whether a symbol is there.
    is_taken: bool,
    /// The net of the wire that goes by there sideways, and up or down.
    lines: [Option<usize>; 2],
    /// What has a pin, a corner or an end there: nobody else's wire goes by.
    held: Held,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Held {
    #[default]
    Free,
    /// By a net.
    By(usize),
    /// By a pin no wire goes to.
    Closed,
}

struct Router {
    /// The point of the first cell, and how many there are across and down.
    from: Spot,
    size: Spot,
    cells: Vec<Cell>,
    /// Which way the pins at a point face.
    faces: BTreeMap<Spot, Spot>,
    /// The points of each net that are joined already.
    pieces: BTreeMap<usize, Vec<BTreeSet<Spot>>>,
    wires: Vec<Wire>,
}

impl Router {
    fn new(sheet: &Sheet, pins: &BTreeMap<usize, Vec<Wired>>) -> Self {
        let symbols = sheet.symbols.iter();
        let rooms = symbols.flat_map(|symbol| symbol.room.iter().copied());
        let flags = sheet.flags.iter().map(|flag| flag.area);
        let rooms: Vec<[i32; 4]> = rooms
            .chain(flags)
            .map(|area| {
                [
                    up(area.from.x),
                    up(area.from.y),
                    down(area.to.x),
                    down(area.to.y),
                ]
            })
            .collect();
        let spots = || sheet.wired.iter().map(|pin| pin.at);
        let least = |of: usize, spot: fn(Spot) -> i32| {
            let rooms = rooms.iter().map(|room| room[of]);
            rooms.chain(spots().map(spot)).min().unwrap_or(0) - MARGIN
        };
        let most = |of: usize, spot: fn(Spot) -> i32| {
            let rooms = rooms.iter().map(|room| room[of]);
            rooms.chain(spots().map(spot)).max().unwrap_or(0) + MARGIN
        };
        let from = (least(0, |at| at.0), least(1, |at| at.1));
        let to = (most(2, |at| at.0), most(3, |at| at.1));
        let size = (to.0 - from.0 + 1, to.1 - from.1 + 1);
        let cells = usize::try_from(size.0 * size.1).unwrap_or(0);
        let mut router = Self {
            from,
            size,
            cells: vec![Cell::default(); cells],
            faces: BTreeMap::new(),
            pieces: BTreeMap::new(),
            wires: Vec::new(),
        };
        for [left, top, right, bottom] in rooms {
            for spot in (top..=bottom).flat_map(|y| (left..=right).map(move |x| (x, y))) {
                if let Some(cell) = router.cell(spot) {
                    cell.is_taken = true;
                }
            }
        }
        for symbol in &sheet.symbols {
            for pin in &symbol.pins {
                let spot = (down(pin.at.x), down(pin.at.y));
                if let Some(cell) = router.cell(spot) {
                    cell.held = Held::Closed;
                }
            }
        }
        for (net, pins) in pins {
            for pin in pins {
                if let Some(cell) = router.cell(pin.at) {
                    cell.held = Held::By(*net);
                    cell.is_taken = false;
                }
                router.faces.insert(pin.at, pin.face);
            }
            let spots: BTreeSet<Spot> = pins.iter().map(|pin| pin.at).collect();
            let pieces = spots.into_iter().map(|spot| BTreeSet::from([spot]));
            router.pieces.insert(*net, pieces.collect());
        }
        router
    }

    /// Where a point is in the list of cells.
    fn index(&self, (x, y): Spot) -> Option<usize> {
        let (x, y) = (x - self.from.0, y - self.from.1);
        let is_in = (0..self.size.0).contains(&x) && (0..self.size.1).contains(&y);
        is_in.then(|| usize::try_from(y * self.size.0 + x).ok())?
    }

    fn spot(&self, index: usize) -> Spot {
        let index = count(index);
        (
            self.from.0 + index % self.size.0,
            self.from.1 + index / self.size.0,
        )
    }

    fn cell(&mut self, spot: Spot) -> Option<&mut Cell> {
        let index = self.index(spot)?;
        self.cells.get_mut(index)
    }

    /// Whether a wire of `net` can go by a point `way`, or `stop` there: end,
    /// or turn.
    fn is_open(&self, index: usize, net: usize, way: usize, stop: bool) -> bool {
        let cell = &self.cells[index];
        let is_own = |line: Option<usize>| line.is_none_or(|other| other == net);
        !cell.is_taken
            && (cell.held == Held::Free || cell.held == Held::By(net))
            && is_own(cell.lines[way % 2])
            && (!stop || is_own(cell.lines[1 - way % 2]))
    }

    /// Draws the wires that go straight from a pin to another on their right,
    /// with nothing in between.
    fn straight(&mut self) {
        let mut pairs: Vec<(i32, usize, Spot, Spot)> = Vec::new();
        for (net, pieces) in &self.pieces {
            let spots: Vec<Spot> = pieces.iter().flatten().copied().collect();
            for one in &spots {
                let right = spots.iter().filter(|at| at.1 == one.1 && at.0 > one.0);
                pairs.extend(right.map(|other| (other.0 - one.0, *net, *one, *other)));
            }
        }
        pairs.sort_unstable();
        for (_, net, one, other) in pairs {
            let is_joined = |piece: &BTreeSet<Spot>| piece.contains(&one) && piece.contains(&other);
            let is_behind =
                self.faces.get(&one) == Some(&(-1, 0)) || self.faces.get(&other) == Some(&(1, 0));
            if is_behind || self.pieces[&net].iter().any(is_joined) {
                continue;
            }
            let path: Vec<Spot> = (one.0..=other.0).map(|x| (x, one.1)).collect();
            // It crosses nothing, so it could stop anywhere.
            let is_open = |spot: &Spot| {
                let index = self.index(*spot);
                index.is_some_and(|index| self.is_open(index, net, 0, true))
            };
            if path.iter().all(is_open) {
                self.lay(net, &path);
            }
        }
    }

    /// Lays a wire along a path, a step at a time.
    fn lay(&mut self, net: usize, path: &[Spot]) {
        let mut corners: Vec<Spot> = Vec::new();
        for (n, spot) in path.iter().enumerate() {
            let before = n.checked_sub(1).map(|n| path[n]);
            let after = path.get(n + 1).copied();
            // 0 for a step sideways, and 1 for one up or down.
            let line = |other: Spot| usize::from(other.0 == spot.0);
            let lines = [before.map(line), after.map(line)];
            let stops = lines[0] != lines[1];
            if stops {
                corners.push(*spot);
            }
            if let Some(cell) = self.cell(*spot) {
                for line in lines.into_iter().flatten() {
                    cell.lines[line] = Some(net);
                }
                if stops {
                    cell.held = Held::By(net);
                }
            }
        }
        self.wires.push(Wire {
            net,
            points: corners.into_iter().map(point).collect(),
        });
        let mut whole: BTreeSet<Spot> = path.iter().copied().collect();
        if let Some(pieces) = self.pieces.get_mut(&net) {
            let own = whole.clone();
            pieces.retain(|piece| {
                let is_apart = piece.is_disjoint(&own);
                if !is_apart {
                    whole.extend(piece);
                }
                is_apart
            });
            pieces.push(whole);
        }
    }

    /// Finds the cheapest way from the largest piece of a net to any other.
    /// `None` when there is none, or none that is any good.
    fn find(&self, net: usize) -> Option<Vec<Spot>> {
        let pieces = &self.pieces[&net];
        let start = (0..pieces.len()).min_by_key(|n| (Reverse(pieces[*n].len()), *n))?;
        let others = (0..pieces.len()).filter(|n| *n != start);
        let goals: BTreeSet<Spot> = others.flat_map(|n| pieces[n].iter().copied()).collect();
        let start = &pieces[start];
        let edge = |of: fn(&Spot) -> i32| {
            let all = || goals.iter().map(of);
            Some((all().min()?, all().max()?))
        };
        let (across, along) = (edge(|at| at.0)?, edge(|at| at.1)?);
        // No way to a goal is shorter than this.
        let left = |(x, y): Spot| {
            let far = |at: i32, (low, high): (i32, i32)| (low - at).max(at - high).max(0);
            (far(x, across) + far(y, along)).unsigned_abs() * STEP
        };

        // A state is a cell and the way it was come to.
        let states = self.cells.len() * WAYS.len();
        let mut best = vec![u32::MAX; states];
        let mut came: Vec<Option<usize>> = vec![None; states];
        let mut queue = BinaryHeap::new();
        for spot in start {
            let Some(index) = self.index(*spot) else {
                continue;
            };
            for (way, step) in WAYS.iter().enumerate() {
                let is_behind = self.faces.get(spot) == Some(&(-step.0, -step.1));
                if !is_behind && self.is_open(index, net, way, true) {
                    best[index * WAYS.len() + way] = 0;
                    queue.push(Reverse((left(*spot), 0, *spot, way)));
                }
            }
        }
        while let Some(Reverse((_, cost, spot, way))) = queue.pop() {
            if cost > MOST {
                return None;
            }
            let state = self.index(spot)? * WAYS.len() + way;
            if best[state] < cost {
                continue;
            }
            if came[state].is_some() && goals.contains(&spot) {
                let mut path = vec![spot];
                let mut at = state;
                while let Some(before) = came[at] {
                    path.push(self.spot(before / WAYS.len()));
                    at = before;
                }
                path.reverse();
                return Some(path);
            }
            for (next_way, step) in WAYS.iter().enumerate() {
                let turns = next_way != way;
                if turns {
                    // From a pin it leaves the way it was put in the queue.
                    let is_back = next_way == (way + 2) % WAYS.len();
                    let index = state / WAYS.len();
                    if is_back || came[state].is_none() || !self.is_open(index, net, next_way, true)
                    {
                        continue;
                    }
                }
                let next = (spot.0 + step.0, spot.1 + step.1);
                let Some(index) = self.index(next) else {
                    continue;
                };
                let ends = goals.contains(&next);
                let is_behind = ends && self.faces.get(&next) == Some(step);
                if is_behind
                    || (!ends && start.contains(&next))
                    || !self.is_open(index, net, next_way, ends)
                {
                    continue;
                }
                let cost = cost + self.price(next, net, next_way) + if turns { CORNER } else { 0 };
                let next_state = index * WAYS.len() + next_way;
                if cost < best[next_state] {
                    best[next_state] = cost;
                    came[next_state] = Some(state);
                    queue.push(Reverse((cost + left(next), cost, next, next_way)));
                }
            }
        }
        None
    }

    /// What a step onto a point costs.
    fn price(&self, spot: Spot, net: usize, way: usize) -> u32 {
        let line = way % 2;
        let cell = |spot: Spot| self.index(spot).map(|index| self.cells[index]);
        let is_other = |on: Option<usize>| on.is_some_and(|other| other != net);
        let mut price = STEP;
        if cell(spot).is_some_and(|cell| is_other(cell.lines[1 - line])) {
            price += CROSSING;
        }
        let (x, y) = WAYS[way];
        for beside in [(spot.0 + y, spot.1 + x), (spot.0 - y, spot.1 - x)] {
            if cell(beside).is_some_and(|cell| cell.is_taken || is_other(cell.lines[line])) {
                price += BESIDE;
            }
        }
        price
    }

    /// Where three ends or more meet: of wires, and of the pins themselves.
    fn dots(&self, pins: &BTreeMap<usize, Vec<Wired>>) -> Vec<Dot> {
        let mut ends: BTreeMap<(usize, Spot), BTreeSet<usize>> = BTreeMap::new();
        for wire in &self.wires {
            for [one, other] in wire.points.array_windows() {
                let [one, other] = [one, other].map(|at| (down(at.x), down(at.y)));
                let step = ((other.0 - one.0).signum(), (other.1 - one.1).signum());
                let way = WAYS.iter().position(|way| *way == step).unwrap_or(0);
                let mut at = one;
                while at != other {
                    let next = (at.0 + step.0, at.1 + step.1);
                    ends.entry((wire.net, at)).or_default().insert(way);
                    let back = (way + 2) % WAYS.len();
                    ends.entry((wire.net, next)).or_default().insert(back);
                    at = next;
                }
            }
        }
        let own = |net: usize, spot: Spot| {
            let pins = pins.get(&net).into_iter().flatten();
            pins.filter(|pin| pin.at == spot).count()
        };
        let meet = ends
            .iter()
            .filter(|((net, spot), ways)| ways.len() + own(*net, *spot) > 2);
        let dot = |(net, spot): &(usize, Spot)| Dot {
            net: *net,
            at: point(*spot),
        };
        meet.map(|(at, _)| dot(at)).collect()
    }
}
