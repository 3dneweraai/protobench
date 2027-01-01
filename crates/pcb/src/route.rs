//! The copper between the pads: a way for each net over a fine grid, on two
//! sides, with nobody drawing.
//!
//! Every net first takes the shortest way there is, over the others if it has
//! to. Then the ones that are over another are taken up and laid again, each
//! time paying more for a place that others want, until none is over any. What
//! is left over then, on a board with no room for it, is told, and not laid.

use std::{
    cmp::Reverse,
    collections::{BTreeSet, BinaryHeap},
};

use crate::shape::{Area, At, Blob, Length};

/// The grid tracks go on: a tenth of the distance between two pins.
pub(crate) const GRID: Length = 2_540;
/// How far copper is kept from other copper. The rule of the board is 0.2 mm,
/// and the rest is for what a way over a grid does not see.
const CLEAR: Length = 2_500;
/// How thick a track of a signal is.
pub(crate) const THIN: Length = 3_000;
/// And one that feeds something: 2 A, at 10 °C over the air around.
pub(crate) const WIDE: Length = 8_000;
/// A hole that joins both sides, and the copper around it.
pub(crate) const VIA: Length = 8_000;
pub(crate) const VIA_HOLE: Length = 4_000;
/// How far copper is from the edge of the board.
const EDGE: Length = 5_000;
/// How far a hole is from any other.
const HOLES: Length = 5_000;

/// What a step costs, along the grid and across it, and what a hole does.
const ALONG: u32 = 10;
const ACROSS: u32 = 14;
const HOLE: u32 = 160;
/// What is paid for a turn, and for going up or down on the side where the
/// others go across, or the other way around.
const TURN: u32 = 4;
const AGAINST: u32 = 3;
/// Rounds of taking up and laying again, at most.
const ROUNDS: u32 = 60;

/// A side of the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// The one the parts are on.
    Front,
    /// The one that looks at the Arduino.
    Back,
}

/// A pad or a hole, as the tracks see it.
#[derive(Debug, Clone)]
pub(crate) struct Post {
    pub(crate) at: At,
    pub(crate) shape: Blob,
    pub(crate) hole: Blob,
    /// The net it is on. `None` for a hole with no copper.
    pub(crate) net: Option<usize>,
}

/// What there is to route.
#[derive(Debug, Clone)]
pub(crate) struct Job {
    pub(crate) board: Area,
    pub(crate) posts: Vec<Post>,
    /// Where there is no copper on the back, nor any hole.
    pub(crate) shut: Vec<Area>,
    /// How thick the tracks of each net are.
    pub(crate) widths: Vec<Length>,
}

/// A track, from one place to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Track {
    /// The net it is of.
    pub net: usize,
    /// The side it is on.
    pub side: Side,
    /// Where it starts.
    pub from: At,
    /// Where it ends.
    pub to: At,
    /// How thick it is.
    pub width: Length,
}

/// A hole that joins both sides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Via {
    /// The net it is of.
    pub net: usize,
    /// Where it is.
    pub at: At,
}

/// What was laid.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Laid {
    pub(crate) tracks: Vec<Track>,
    pub(crate) vias: Vec<Via>,
    /// Pads that are not joined to the first of their net, by their index.
    pub(crate) missing: Vec<usize>,
}

/// A place of the grid, on one of the sides: both are in one list, the back
/// after the front.
type Node = usize;

/// The places a line goes through, one after another.
type Line = Vec<Node>;
/// The lines of a net.
type Way = Vec<Line>;

/// What a kind of track finds where it wants to go: a thin one, or a wide one,
/// which is as wide as a hole.
#[derive(Debug, Clone)]
struct Lane {
    half: Length,
    /// What is too near to a place: nothing, the pads of one net, or more.
    near: Vec<Near>,
    /// How many of the nets that are laid are too near.
    busy: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Near {
    Nothing,
    Net(u16),
    Shut,
}

/// The work of routing, which is done a little at a time: a window goes on
/// being drawn meanwhile.
#[derive(Debug, Clone)]
pub(crate) struct Router {
    job: Job,
    /// Places in a row of the grid, and in a side.
    across: usize,
    count: usize,
    from: At,
    lanes: [Lane; 2],
    /// Where no hole goes, for the holes of the pads.
    holes: Vec<bool>,
    /// What was paid for each place so far.
    history: Vec<u32>,
    ways: Vec<Way>,
    /// The pads of each net.
    pads: Vec<Vec<usize>>,
    /// What waits to be laid in this round.
    waiting: Vec<usize>,
    round: u32,
    /// Whether what is left is laid only where there is nothing.
    is_strict: bool,
    search: Search,
    laid: Option<Laid>,
}

/// What a search leaves, kept from one to the next so as not to be asked for
/// again.
#[derive(Debug, Clone, Default)]
struct Search {
    cost: Vec<u32>,
    back: Vec<u32>,
    /// The search each place was last seen by.
    seen: Vec<u32>,
    now: u32,
}

impl Router {
    pub(crate) fn new(job: Job) -> Self {
        let board = job.board;
        // The grid goes through the pins of the board of the bench.
        let first = |x: Length| x.div_euclid(GRID) * GRID;
        let from = At::new(first(board.from.x), first(board.from.y));
        let cells = |long: Length| usize::try_from(long / GRID + 2).unwrap_or(2);
        let across = cells(board.to.x - from.x);
        let count = across * cells(board.to.y - from.y);
        let lane = |width: Length| Lane {
            half: width / 2,
            near: vec![Near::Nothing; 2 * count],
            busy: vec![0; 2 * count],
        };
        let mut pads = vec![Vec::new(); job.widths.len()];
        for (n, post) in job.posts.iter().enumerate() {
            if let Some(all) = post.net.and_then(|net| pads.get_mut(net)) {
                all.push(n);
            }
        }
        let mut router = Self {
            across,
            count,
            from,
            lanes: [lane(THIN), lane(WIDE)],
            holes: vec![false; count],
            history: vec![0; 2 * count],
            ways: vec![Vec::new(); pads.len()],
            waiting: Vec::new(),
            round: 0,
            is_strict: false,
            search: Search {
                cost: vec![0; 2 * count],
                back: vec![0; 2 * count],
                seen: vec![0; 2 * count],
                now: 0,
            },
            laid: None,
            pads,
            job,
        };
        router.look_around();
        // The shortest go first, as they have the least to choose from.
        let mut nets: Vec<usize> = (0..router.pads.len()).collect();
        nets.retain(|net| router.pads.get(*net).is_some_and(|pads| pads.len() > 1));
        nets.sort_by_key(|net| Reverse((router.span(*net), *net)));
        router.waiting = nets;
        router
    }

    fn span(&self, net: usize) -> Length {
        let pads = self.pads[net].iter().map(|n| self.job.posts[*n].at);
        let area = pads.map(|at| Area::between(at, at)).reduce(Area::with);
        area.map_or(0, |area| area.width() + area.height())
    }

    fn at(&self, node: Node) -> At {
        let own = node % self.count;
        let step = |n: usize| Length::try_from(n).unwrap_or(0) * GRID;
        At::new(
            self.from.x + step(own % self.across),
            self.from.y + step(own / self.across),
        )
    }

    /// The place of the grid nearest to one, on the front.
    fn node(&self, at: At) -> Node {
        let near = |x: Length| usize::try_from((x + GRID / 2) / GRID).unwrap_or(0);
        near(at.y - self.from.y) * self.across + near(at.x - self.from.x)
    }

    /// The places of the grid, on the front, no farther than so much from an
    /// area.
    fn around(&self, limits: [f64; 4], by: Length) -> Vec<Node> {
        let [left, top, right, bottom] = limits.map(crate::shape::length);
        let rows = self.count / self.across;
        let cells = |from: Length, to: Length, start: Length, most: usize| {
            let first = usize::try_from((from - by - start).div_euclid(GRID)).unwrap_or(0);
            let last = usize::try_from((to + by - start).div_euclid(GRID) + 1).unwrap_or(0);
            first..=last.min(most - 1)
        };
        let across = cells(left, right, self.from.x, self.across);
        let down = cells(top, bottom, self.from.y, rows);
        down.flat_map(|y| across.clone().map(move |x| y * self.across + x))
            .collect()
    }

    /// Marks what the pads, the edge and what is shut leave no room for.
    fn look_around(&mut self) {
        let inside = self.job.board.grown(-EDGE);
        for lane in 0..2 {
            let half = self.lanes[lane].half;
            for node in 0..self.count {
                let own = Area::between(self.at(node), self.at(node)).grown(half);
                let is_shut = self.job.shut.iter().any(|shut| shut.meets(own));
                for (side, is_shut) in [(0, false), (self.count, is_shut)] {
                    if is_shut || !inside.holds(own) {
                        self.lanes[lane].near[node + side] = Near::Shut;
                    }
                }
            }
            for post in &self.job.posts {
                let far = crate::shape::mm(half + CLEAR);
                let own = match post.net.map(u16::try_from) {
                    Some(Ok(net)) => Near::Net(net),
                    _ => Near::Shut,
                };
                for node in self.around(post.shape.limits(), half + CLEAR) {
                    if post.shape.far_from_point(self.at(node).point()) >= far {
                        continue;
                    }
                    for near in [node, node + self.count] {
                        let near = &mut self.lanes[lane].near[near];
                        *near = match *near {
                            Near::Nothing => own,
                            was if was == own => own,
                            _ => Near::Shut,
                        };
                    }
                }
            }
        }
        for post in &self.job.posts {
            let far = VIA_HOLE / 2 + HOLES;
            for node in self.around(post.hole.limits(), far) {
                if post.hole.far_from_point(self.at(node).point()) < crate::shape::mm(far) {
                    self.holes[node] = true;
                }
            }
        }
    }

    fn lane(&self, net: usize) -> usize {
        usize::from(self.job.widths[net] > THIN)
    }

    /// Lays the next net. Answers whether there is nothing else to do.
    pub(crate) fn step(&mut self) -> bool {
        if self.laid.is_some() {
            return true;
        }
        if let Some(net) = self.waiting.pop() {
            self.lay(net);
            return false;
        }
        let crossed = self.crossed();
        if crossed.is_empty() || self.is_strict {
            self.laid = Some(self.told());
            return true;
        }
        self.round += 1;
        if self.round > ROUNDS {
            // There is no room for all: who is over another leaves, the
            // largest first, and is laid again only where there is nothing.
            self.is_strict = true;
            let mut out = Vec::new();
            while let Some(net) = self.crossed().first().copied() {
                self.take_up(net);
                out.push(net);
            }
            self.waiting = out;
            return false;
        }
        for net in &crossed {
            for node in self.over(*net) {
                self.history[node] += 6;
            }
        }
        self.waiting = crossed;
        false
    }

    /// All of it at once.
    #[cfg(test)]
    pub(crate) fn run(mut self) -> Laid {
        while !self.step() {}
        self.laid.unwrap_or_default()
    }

    pub(crate) fn laid(&self) -> Option<&Laid> {
        self.laid.as_ref()
    }

    /// How much of it is done, more or less, from zero to one.
    pub(crate) fn done(&self) -> f32 {
        let far = u16::try_from(self.round.min(ROUNDS)).unwrap_or(0);
        if self.laid.is_some() {
            1.0
        } else {
            // Most boards end in the first rounds.
            1.0 - 1.0 / (1.0 + f32::from(far) / 4.0)
        }
    }

    /// The nets that are over another, the ones that go farthest first.
    fn crossed(&self) -> Vec<usize> {
        let nets = 0..self.ways.len();
        let mut nets: Vec<usize> = nets.filter(|net| !self.over(*net).is_empty()).collect();
        nets.sort_by_key(|net| Reverse((self.span(*net), *net)));
        nets
    }

    /// Where a net is too near to another.
    fn over(&self, net: usize) -> Vec<Node> {
        let lane = self.lane(net);
        let is_over = |node: Node, lane: usize| self.lanes[lane].busy[node] > 1;
        let mut all = Vec::new();
        for way in &self.ways[net] {
            all.extend(way.iter().copied().filter(|node| is_over(*node, lane)));
            // A hole is as wide as a wide track, on both sides.
            let holes = way
                .array_windows()
                .filter(|[one, other]| self.is_through(*one, *other));
            all.extend(holes.flatten().copied().filter(|node| is_over(*node, 1)));
        }
        all
    }

    /// Where a line goes through the board, on the front.
    fn dug(&self, way: &[Node]) -> impl Iterator<Item = Node> {
        let steps = way.array_windows();
        steps.filter_map(|[one, other]| self.is_through(*one, *other).then_some(one % self.count))
    }

    /// Whether a step goes to the other side.
    fn is_through(&self, one: Node, other: Node) -> bool {
        one != other && one % self.count == other % self.count
    }

    /// Where a net that is laid is too near for others, for each kind.
    fn stamp(&self, net: usize, lane: usize) -> BTreeSet<Node> {
        let mut all = BTreeSet::new();
        let own = self.lanes[self.lane(net)].half;
        let kind = self.lanes[lane].half;
        let line = Self::disk(own + kind + CLEAR);
        let hole = Self::disk(VIA / 2 + kind + CLEAR);
        for way in &self.ways[net] {
            for (n, node) in way.iter().enumerate() {
                let side = node / self.count * self.count;
                let own = node % self.count;
                all.extend(
                    line.iter()
                        .filter_map(|by| self.beside(own, *by))
                        .map(|to| to + side),
                );
                if way
                    .get(n + 1)
                    .is_some_and(|next| self.is_through(*node, *next))
                {
                    for to in hole.iter().filter_map(|by| self.beside(own, *by)) {
                        all.extend([to, to + self.count]);
                    }
                }
            }
        }
        all
    }

    /// The steps to every place nearer than so much.
    fn disk(far: Length) -> Vec<(i32, i32)> {
        let most = far / GRID + 1;
        let square = i64::from(far) * i64::from(far);
        let is_near = |(x, y): &(i32, i32)| {
            let [x, y] = [x, y].map(|n| i64::from(*n) * i64::from(GRID));
            x * x + y * y < square
        };
        let all = (-most..=most).flat_map(|x| (-most..=most).map(move |y| (x, y)));
        all.filter(is_near).collect()
    }

    /// A place of the front so many steps from another, if it is on the grid.
    fn beside(&self, node: Node, (x, y): (i32, i32)) -> Option<Node> {
        let across = (node % self.across).checked_add_signed(isize::try_from(x).ok()?)?;
        let down = (node / self.across).checked_add_signed(isize::try_from(y).ok()?)?;
        let to = down * self.across + across;
        (across < self.across && to < self.count).then_some(to)
    }

    fn mark(&mut self, net: usize, is_there: bool) {
        for lane in 0..2 {
            for node in self.stamp(net, lane) {
                let busy = &mut self.lanes[lane].busy[node];
                *busy = if is_there {
                    busy.saturating_add(1)
                } else {
                    busy.saturating_sub(1)
                };
            }
        }
    }

    fn take_up(&mut self, net: usize) {
        self.mark(net, false);
        self.ways[net].clear();
    }

    /// Lays a net, from the first of its pads to the nearest of the others,
    /// and from all of that to the next.
    fn lay(&mut self, net: usize) {
        self.take_up(net);
        let ends: Vec<Node> = self.pads[net]
            .iter()
            .map(|n| self.node(self.job.posts[*n].at))
            .collect();
        let Some((first, others)) = ends.split_first() else {
            return;
        };
        let mut on = vec![*first, first + self.count];
        let mut left: BTreeSet<Node> = others.iter().copied().collect();
        left.remove(first);
        while !left.is_empty() {
            let Some(way) = self.find(net, &on, &left) else {
                break;
            };
            let end = way.last().map_or(0, |node| node % self.count);
            left.remove(&end);
            on.extend(&way);
            on.extend([end, end + self.count]);
            self.ways[net].push(way);
        }
        self.mark(net, true);
    }

    /// The cheapest way from any of some places to any of others.
    fn find(&mut self, net: usize, on: &[Node], to: &BTreeSet<Node>) -> Option<Line> {
        let targets: Vec<At> = to.iter().map(|node| self.at(*node)).collect();
        let own = Near::Net(u16::try_from(net).unwrap_or(u16::MAX));
        let lane = self.lane(net);
        let press = 12 + 14 * self.round;
        // Two holes of one net may touch as copper, and not as holes.
        let dug: Vec<Node> = self.ways[net]
            .iter()
            .flat_map(|way| self.dug(way))
            .collect();
        let apart = Self::disk(VIA_HOLE + HOLES);
        let shut: BTreeSet<Node> = dug
            .iter()
            .flat_map(|hole| apart.iter().filter_map(|by| self.beside(*hole, *by)))
            .collect();
        let mut search = std::mem::take(&mut self.search);
        search.now += 1;
        let now = search.now;
        let guess = |node: Node| {
            let at = self.at(node);
            let far = targets.iter().map(|to| {
                let steps = |x: Length| x.unsigned_abs() / GRID.unsigned_abs();
                let (x, y) = (steps(to.x - at.x), steps(to.y - at.y));
                ALONG * x.max(y) + (ACROSS - ALONG) * x.min(y)
            });
            far.min().unwrap_or(0)
        };
        // What a place costs over the step to it. `None` where it cannot go.
        let toll = |node: Node, lane: usize| {
            let lane = &self.lanes[lane];
            let near = lane.near[node];
            if near != Near::Nothing && near != own {
                return None;
            }
            let busy = u32::from(lane.busy[node]);
            if busy > 0 && self.is_strict {
                return None;
            }
            Some(busy * press + self.history[node])
        };
        let mut open = BinaryHeap::new();
        for node in on {
            search.reach(*node, 0, *node);
            open.push(Reverse((guess(*node), *node)));
        }
        let mut found = None;
        while let Some(Reverse((told, node))) = open.pop() {
            let cost = search.cost[node];
            if told > cost + guess(node) {
                continue;
            }
            let own_place = node % self.count;
            if to.contains(&own_place) {
                found = Some(node);
                break;
            }
            let is_back = node >= self.count;
            let from = usize::try_from(search.back[node]).unwrap_or(node);
            for (x, y) in WAYS {
                let Some(next) = self.beside(own_place, (x, y)) else {
                    continue;
                };
                let next = if is_back { next + self.count } else { next };
                let Some(toll) = toll(next, lane) else {
                    continue;
                };
                let mut own = if x != 0 && y != 0 { ACROSS } else { ALONG };
                if (is_back && x == 0) || (!is_back && y == 0) {
                    own += AGAINST;
                }
                let is_on = from != node && from / self.count == node / self.count;
                if is_on && self.beside(from % self.count, (x, y)) != Some(own_place) {
                    own += TURN;
                }
                let cost = cost + own + toll;
                if search.now > search.seen[next] || cost < search.cost[next] {
                    search.reach(next, cost, node);
                    open.push(Reverse((cost + guess(next), next)));
                }
            }
            // To the other side.
            let next = if is_back {
                own_place
            } else {
                own_place + self.count
            };
            // The hole of a pad is one already.
            let is_pad = self.pads[net]
                .iter()
                .any(|n| self.node(self.job.posts[*n].at) == own_place);
            let dig = if is_pad || dug.contains(&own_place) {
                Some(0)
            } else if self.holes[own_place] || shut.contains(&own_place) {
                None
            } else {
                let both = toll(node, 1).zip(toll(next, 1));
                both.map(|(one, other)| HOLE + one + other)
            };
            if let Some(dig) = dig.zip(toll(next, lane)).map(|(dig, toll)| dig + toll) {
                let cost = cost + dig;
                if now > search.seen[next] || cost < search.cost[next] {
                    search.reach(next, cost, node);
                    open.push(Reverse((cost + guess(next), next)));
                }
            }
        }
        let way = found.map(|last| {
            let mut way = vec![last];
            let mut node = last;
            loop {
                let from = usize::try_from(search.back[node]).unwrap_or(node);
                if from == node {
                    break;
                }
                way.push(from);
                node = from;
            }
            way.reverse();
            way
        });
        self.search = search;
        way
    }

    /// What was laid, as lines and holes.
    fn told(&self) -> Laid {
        let mut laid = Laid::default();
        for (net, ways) in self.ways.iter().enumerate() {
            let width = self.job.widths[net];
            let posts = self.pads[net].iter().map(|n| &self.job.posts[*n]);
            let pads: Vec<(Node, At)> = posts.map(|post| (self.node(post.at), post.at)).collect();
            let mut tracks: BTreeSet<Track> = BTreeSet::new();
            let mut vias: BTreeSet<Via> = BTreeSet::new();
            let mut line = |side: Side, one: At, other: At| {
                if one != other {
                    let (from, to) = (one.min(other), one.max(other));
                    tracks.insert(Track {
                        net,
                        side,
                        from,
                        to,
                        width,
                    });
                }
            };
            let mut joined: BTreeSet<Node> = self.pads[net]
                .first()
                .map(|n| self.node(self.job.posts[*n].at))
                .into_iter()
                .collect();
            for way in ways {
                let side = |node: Node| {
                    if node < self.count {
                        Side::Front
                    } else {
                        Side::Back
                    }
                };
                let mut start = way.first().copied().unwrap_or(0);
                for (n, node) in way.iter().copied().enumerate() {
                    let own = node % self.count;
                    // The middle of a pad may be a little off the grid.
                    if let Some((_, at)) = pads.iter().find(|(pad, _)| *pad == own) {
                        line(side(node), self.at(node), *at);
                    }
                    let Some(next) = way.get(n + 1).copied() else {
                        line(side(node), self.at(start), self.at(node));
                        joined.insert(own);
                        continue;
                    };
                    if next % self.count == own {
                        line(side(node), self.at(start), self.at(node));
                        start = next;
                        if !pads.iter().any(|(pad, _)| *pad == own) {
                            vias.insert(Via {
                                net,
                                at: self.at(node),
                            });
                        }
                        continue;
                    }
                    let is_turn = n > 0 && node != start && {
                        let (was, at, to) = (self.at(way[n - 1]), self.at(node), self.at(next));
                        at.x - was.x != to.x - at.x || at.y - was.y != to.y - at.y
                    };
                    if is_turn {
                        line(side(node), self.at(start), self.at(node));
                        start = node;
                    }
                }
            }
            laid.tracks.extend(tracks);
            laid.vias.extend(vias);
            let is_missing = |n: &usize| !joined.contains(&self.node(self.job.posts[*n].at));
            laid.missing
                .extend(self.pads[net].iter().copied().filter(is_missing));
        }
        laid
    }
}

const WAYS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

impl Search {
    fn reach(&mut self, node: Node, cost: u32, from: Node) {
        self.cost[node] = cost;
        self.back[node] = u32::try_from(from).unwrap_or(u32::MAX);
        self.seen[node] = self.now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::MM;

    fn post(x: Length, y: Length, net: Option<usize>) -> Post {
        let at = At::new(x * GRID, y * GRID);
        Post {
            at,
            shape: Blob::round(at, 17_000),
            hole: Blob::round(at, 10_000),
            net,
        }
    }

    fn job(side: Length, posts: Vec<Post>, nets: usize) -> Job {
        Job {
            board: Area {
                from: At::new(-20 * GRID, -20 * GRID),
                to: At::new(side * GRID, side * GRID),
            },
            posts,
            shut: Vec::new(),
            widths: vec![THIN; nets],
        }
    }

    #[test]
    fn two_nets_that_cross_go_on_two_sides() {
        let posts = vec![
            post(0, 40, Some(0)),
            post(80, 40, Some(0)),
            post(40, 0, Some(1)),
            post(40, 80, Some(1)),
        ];
        let laid = Router::new(job(100, posts, 2)).run();
        assert_eq!(laid.missing, Vec::<usize>::new());
        for net in 0..2 {
            assert!(laid.tracks.iter().any(|track| track.net == net));
        }
    }

    /// Pads all over a board, each net of four: what is laid keeps its rules,
    /// however full it is.
    #[test]
    fn any_board_at_all_has_its_holes_apart_and_its_nets_too() {
        let mut dice = 7_u32;
        let mut roll = |most: u32| {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (dice >> 8) % most
        };
        let mut holes = 0;
        for _ in 0..12 {
            let mut places: Vec<(Length, Length)> = (0..11)
                .flat_map(|x| (0..11).map(move |y| (10 * x, 10 * y)))
                .collect();
            let posts: Vec<Post> = (0..56)
                .map(|n| {
                    let left = u32::try_from(places.len()).unwrap();
                    let (x, y) = places.swap_remove(usize::try_from(roll(left)).unwrap());
                    post(x, y, Some(n / 4))
                })
                .collect();
            let laid = Router::new(job(120, posts.clone(), 14)).run();
            holes += laid.vias.len();
            for (n, via) in laid.vias.iter().enumerate() {
                let hole = Blob::round(via.at, VIA_HOLE);
                let others = laid.vias[..n]
                    .iter()
                    .map(|via| Blob::round(via.at, VIA_HOLE));
                for other in others.chain(posts.iter().map(|post| post.hole.clone())) {
                    assert!(hole.far_from(&other) > 0.499, "{via:?}");
                }
            }
            let copper = laid.tracks.iter().map(|track| {
                let shape = Blob::line(track.from, track.to, track.width);
                (track.net, Some(track.side), shape)
            });
            let vias = laid.vias.iter();
            let vias = vias.map(|via| (via.net, None, Blob::round(via.at, VIA)));
            let pads = posts.iter();
            let pads = pads.map(|post| (post.net.unwrap(), None, post.shape.clone()));
            let all: Vec<_> = copper.chain(vias).chain(pads).collect();
            for (n, (net, side, shape)) in all.iter().enumerate() {
                for (other_net, other_side, other) in &all[..n] {
                    let is_apart = side.zip(*other_side).is_some_and(|(one, two)| one != two);
                    if net != other_net && !is_apart {
                        assert!(shape.far_from(other) > 0.199, "{net} {other_net}");
                    }
                }
            }
        }
        assert!(holes > 20, "{holes}");
    }

    #[test]
    fn a_pad_with_no_way_to_it_is_told_and_nothing_is_laid_over_another() {
        // One pad inside of a ring of holes with no room between them.
        let mut posts = vec![post(0, 40, Some(0)), post(60, 40, Some(0))];
        for (x, y) in (-2..=2).flat_map(|x| (-2..=2).map(move |y| (x, y))) {
            if x == -2 || x == 2 || y == -2 || y == 2 {
                posts.push(post(60 + 8 * x, 40 + 8 * y, None));
            }
        }
        let laid = Router::new(job(100, posts, 1)).run();
        assert_eq!(laid.missing, [1]);
        assert!(laid.tracks.is_empty(), "{:?}", laid.tracks);
    }

    #[test]
    fn nothing_goes_where_it_may_not() {
        let mut job = job(100, vec![post(0, 40, Some(0)), post(80, 40, Some(0))], 1);
        // All of the back, and the front has a post in the way.
        job.shut = vec![job.board];
        job.posts.push(post(40, 40, None));
        let laid = Router::new(job).run();
        assert!(laid.missing.is_empty() && laid.vias.is_empty());
        assert!(laid.tracks.iter().all(|track| track.side == Side::Front));
        assert!(laid.tracks.len() > 1, "it goes around");
        assert!(
            laid.tracks
                .iter()
                .all(|track| track.from.x > -20 * GRID + MM / 2)
        );
    }
}
