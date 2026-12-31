//! A breadboard with parts on it, wired the best way that is known for where
//! they are, and what all of it costs. A part can be tried somewhere else and
//! put back, and only what that touches is looked at again.

use protobench_project::{NetKind, Terminal};
use protobench_view::standing;

use crate::{
    nets::{Joint, Port},
    place::{
        Area, Course, HOLES, PITCH, Point, STRIPS, WIDE, hole, holes_of, is_far, points, rail,
        rail_strip, strip, terminal,
    },
    shapes::{Choice, NOWHERE},
};

/// Each wire. Nothing else is worth one more.
const WIRE: i64 = 100_000;
/// Two wires that cross.
const CROSSING: i64 = 6_000;
/// A wire over a part.
const OVER: i64 = 3_000;
/// A wire that starts under a part.
const COVERED: i64 = 2_500;
/// A wire that is not straight.
const BENT: i64 = 300;
/// How little aside a wire is still straight.
const STRAIGHT: u32 = 30;
/// What cannot be joined, or has no place.
pub(crate) const MISSING: i64 = 100_000_000;
/// Two of the same kind on different rows.
const ALIKE: i64 = 400;
const UNDER_CABLE: i64 = 8_000;
const CABLES: i64 = 3_000;
/// Closer than this two parts are hard to tell apart, and labels do not fit.
const CLOSE: i32 = 200;
/// How deep two bodies can be in each other: legs and skirts may touch.
const TOUCH: i32 = 150;

/// What it costs that one of two parts covers the other, seen from where a bench
/// is first seen. Any of it costs half a crossing, and all of it three of them. Less
/// than a corner is only that they are near.
pub(crate) fn covering(one: &Area, other: &Area) -> i64 {
    const ANY: i64 = 3_000;
    const ALL: i64 = 15_000;
    const CORNER: i64 = 150;
    let hidden = one.hidden_by(other).max(other.hidden_by(one));
    if hidden > CORNER {
        ANY + hidden * ALL / 1_000
    } else {
        0
    }
}

/// A part, as the search sees it.
#[derive(Debug)]
pub(crate) struct Piece {
    pub(crate) choices: Vec<Choice>,
    /// The joint of each leg, for those that have one.
    pub(crate) joints: Vec<Option<usize>>,
    /// Parts of one kind have the same.
    pub(crate) sort: usize,
}

/// A wire, before it is one.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Strand {
    pub(crate) from: Port,
    pub(crate) to: Port,
    pub(crate) cost: i64,
}

impl Strand {
    /// One that costs as much as it is long.
    pub(crate) fn new(from: Port, to: Port) -> Self {
        let cost = from.1.far(to.1);
        Self { from, to, cost }
    }

    /// About the way it takes.
    pub(crate) fn course(&self) -> Course {
        let is_pin = [self.from.0, self.to.0].map(Terminal::is_on_board);
        Course::new(self.from.1, self.to.1, is_pin)
    }
}

/// Something a wire can end on.
#[derive(Debug, Clone, Copy)]
enum Node<'a> {
    /// Any of these pins, one wire on each.
    Pins(&'a [Port]),
    /// A loose leg, that takes any number.
    Loose(Port),
    /// The free holes of a strip.
    Strip(usize),
}

/// Where the legs of a net are.
#[derive(Debug)]
struct Spots {
    strips: Vec<usize>,
    rails: Vec<usize>,
    /// Whether it is power for more than one, which goes by the rails.
    is_by_rail: bool,
}

/// What a change took away, to put it back.
#[derive(Debug, Default)]
struct Undo {
    at: Vec<(usize, Option<usize>)>,
    nets: Vec<(usize, Laid, Vec<i64>, Vec<i64>)>,
    over: Vec<(usize, usize, i64)>,
    total: i64,
}

/// The wires of one net.
#[derive(Debug, Clone, Default)]
struct Laid {
    strands: Vec<Strand>,
    courses: Vec<Course>,
    cost: i64,
    /// It is on more than one rail, and how they are joined depends on every
    /// part between them.
    is_wide: bool,
}

#[derive(Debug)]
pub(crate) struct Board {
    pub(crate) pieces: Vec<Piece>,
    pub(crate) joints: Vec<Joint>,
    /// Which of its choices each piece is in.
    pub(crate) at: Vec<Option<usize>>,
    is_taken: Vec<bool>,
    /// How many things are over each hole.
    cover: Vec<u16>,
    /// The joint a strip is of, while it has legs.
    strip_of: Vec<Option<usize>>,
    legs_on: Vec<u16>,
    points: Vec<Point>,
    laid: Vec<Laid>,
    crossings: Vec<Vec<i64>>,
    over: Vec<Vec<i64>>,
    pub(crate) total: i64,
    /// The room of a board that stands on the breadboard.
    standing: Option<Area>,
    undo: Undo,
}

impl Board {
    /// With nothing on it but that board, where it stands there: its pins are
    /// in holes, and what is under it or beside a pin is not free.
    pub(crate) fn new(
        pieces: Vec<Piece>,
        joints: Vec<Joint>,
        on: protobench_project::Board,
    ) -> Self {
        let (parts, nets) = (pieces.len(), joints.len());
        let mut board = Self {
            pieces,
            joints,
            at: vec![None; parts],
            is_taken: vec![false; HOLES],
            cover: vec![0; HOLES],
            strip_of: vec![None; STRIPS],
            legs_on: vec![0; STRIPS],
            points: points(),
            laid: vec![Laid::default(); nets],
            crossings: vec![vec![0; nets]; nets],
            over: vec![vec![0; parts]; nets],
            total: 0,
            standing: standing(on).map(|body| Area::of(&body, 0.0)),
            undo: Undo::default(),
        };
        for (hole, is_taken) in board.is_taken.iter_mut().enumerate() {
            *is_taken = on.is_over(terminal(hole));
        }
        for seat in on.seats().iter().filter_map(|(_, seat)| hole(*seat)) {
            // One more than any leg: it is never free.
            board.legs_on[strip(seat)] += 1;
        }
        for (n, joint) in board.joints.iter().enumerate() {
            for strip in &joint.own {
                board.strip_of[*strip] = Some(n);
            }
        }
        board.all();
        board
    }

    pub(crate) fn choice(&self, piece: usize) -> Option<&Choice> {
        self.pieces[piece].choices.get(self.at[piece]?)
    }

    pub(crate) fn strands(&self, joint: usize) -> &[Strand] {
        &self.laid[joint].strands
    }

    /// Whether everything has a place and is joined.
    pub(crate) fn is_whole(&self) -> bool {
        self.at.iter().all(Option::is_some) && self.laid.iter().all(|laid| laid.cost < MISSING)
    }

    /// A piece without a place, or else one that something does not reach.
    pub(crate) fn left_out(&self) -> Option<usize> {
        let homeless = self.at.iter().position(Option::is_none);
        homeless.or_else(|| {
            let net = self.laid.iter().position(|laid| laid.cost >= MISSING)?;
            self.joints[net].legs.first().map(|(part, _)| *part)
        })
    }

    /// Whether a piece fits there with all that is on the breadboard.
    fn fits(&self, piece: usize, choice: usize) -> bool {
        let own = &self.pieces[piece];
        let choice = &own.choices[choice];
        for (leg, (hole, strip)) in choice.holes.iter().zip(&choice.strips).enumerate() {
            if *hole == NOWHERE {
                continue;
            }
            // A leg that is joined to nothing has a strip to itself.
            let is_other = self.strip_of[*strip] != own.joints[leg] || own.joints[leg].is_none();
            if self.is_taken[*hole] || self.legs_on[*strip] > 0 && is_other {
                return false;
            }
        }
        let is_held =
            |(hole, strip): &(usize, usize)| self.is_taken[*hole] || self.legs_on[*strip] > 0;
        if choice.twins.iter().any(is_held) {
            return false;
        }
        let is_deep = |(x, z): (i32, i32)| x > TOUCH && z > TOUCH;
        if let Some(board) = &self.standing
            && !choice.is_cable
            && is_deep(choice.area.overlap(board))
        {
            return false;
        }
        choice.is_cable
            || !(0..self.at.len()).any(|other| {
                other != piece
                    && self.choice(other).is_some_and(|other| {
                        !other.is_cable && is_deep(choice.area.overlap(&other.area))
                    })
            })
    }

    /// Puts the legs of a piece in their holes.
    fn plug(&mut self, piece: usize, choice: usize) {
        self.at[piece] = Some(choice);
        let own = &self.pieces[piece];
        let choice = &own.choices[choice];
        for (leg, (hole, strip)) in choice.holes.iter().zip(&choice.strips).enumerate() {
            if *hole != NOWHERE {
                self.is_taken[*hole] = true;
                self.strip_of[*strip] = own.joints[leg];
                self.legs_on[*strip] += 1;
            }
        }
        for (hole, strip) in &choice.twins {
            self.is_taken[*hole] = true;
            self.strip_of[*strip] = None;
            self.legs_on[*strip] += 1;
        }
    }

    fn unplug(&mut self, piece: usize) {
        let Some(choice) = self.at[piece].take() else {
            return;
        };
        let choice = &self.pieces[piece].choices[choice];
        for (hole, strip) in choice.holes.iter().zip(&choice.strips) {
            if *hole != NOWHERE {
                self.is_taken[*hole] = false;
                self.legs_on[*strip] -= 1;
            }
        }
        for (hole, strip) in &choice.twins {
            self.is_taken[*hole] = false;
            self.legs_on[*strip] -= 1;
        }
    }

    /// The same, with what its body covers.
    fn put(&mut self, piece: usize, choice: usize) {
        self.plug(piece, choice);
        for hole in &self.pieces[piece].choices[choice].covers {
            self.cover[*hole] += 1;
        }
    }

    fn lift(&mut self, piece: usize) {
        if let Some(choice) = self.at[piece] {
            for hole in &self.pieces[piece].choices[choice].covers {
                self.cover[*hole] -= 1;
            }
        }
        self.unplug(piece);
    }

    /// Whether pieces fit there, all of them moved at once.
    fn all_fit(&mut self, moves: &[(usize, usize)], at: &[(usize, Option<usize>)]) -> bool {
        for (piece, _) in at {
            self.unplug(*piece);
        }
        let mut fits = true;
        for (piece, choice) in moves {
            fits = self.fits(*piece, *choice);
            if !fits {
                break;
            }
            self.plug(*piece, *choice);
        }
        for (piece, _) in at {
            self.unplug(*piece);
        }
        for (piece, choice) in at {
            if let Some(choice) = choice {
                self.plug(*piece, *choice);
            }
        }
        fits
    }

    /// Puts what never moves, whether it fits or not: it is there already.
    pub(crate) fn hold(&mut self, piece: usize) {
        self.put(piece, 0);
        self.all();
    }

    /// Where a node is from left to right, for all but a rail.
    fn middle(&self, node: Node<'_>) -> Option<i32> {
        match node {
            Node::Pins(pins) => pins.first().map(|(_, at)| at.x),
            Node::Loose((_, at)) => Some(at.x),
            Node::Strip(strip) if rail(strip).is_some() => None,
            Node::Strip(strip) => Some(self.points[strip % WIDE].x),
        }
    }

    /// The best places for a wire to end on a node, on its way to a column.
    fn ends(&self, node: Node<'_>, toward: i32, used: &[Terminal], ends: &mut Vec<(Port, i64)>) {
        ends.clear();
        match node {
            Node::Pins(pins) => {
                for port in pins.iter().filter(|(pin, _)| !used.contains(pin)) {
                    // One of a board that stands there is any hole beside it.
                    let covered = match hole(port.0) {
                        Some(hole) if self.is_taken[hole] => continue,
                        Some(hole) if self.cover[hole] > 0 => COVERED,
                        _ => 0,
                    };
                    ends.push((*port, covered));
                }
            }
            Node::Loose(port) => ends.push((port, 0)),
            Node::Strip(strip) if rail(strip).is_none() => {
                for hole in holes_of(strip) {
                    let end = terminal(hole);
                    if !self.is_taken[hole] && !used.contains(&end) {
                        let covered = if self.cover[hole] > 0 { COVERED } else { 0 };
                        ends.push(((end, self.points[hole]), covered));
                    }
                }
            }
            Node::Strip(strip) => {
                // From the nearest hole of the rail outwards.
                let near = column_at(toward - self.points[0].x);
                let first = holes_of(strip).next().unwrap_or(0);
                let sides = |far: usize| [near.checked_sub(far), Some(near + far)];
                let columns = (1..WIDE).flat_map(sides).flatten();
                let columns = std::iter::once(near).chain(columns);
                let holes = columns.filter(|column| *column < WIDE);
                let holes = holes.map(|column| first + column);
                let is_free = |hole: &usize| {
                    !self.is_taken[*hole]
                        && self.cover[*hole] == 0
                        && !used.contains(&terminal(*hole))
                };
                let free = holes.filter(is_free).take(3);
                ends.extend(free.map(|hole| ((terminal(hole), self.points[hole]), 0)));
            }
        }
    }

    /// The best wire between two nodes, if there is any.
    fn edge(&self, a: Node<'_>, b: Node<'_>, used: &[Terminal]) -> Option<Strand> {
        let (from, to) = (self.middle(a), self.middle(b));
        let (Some(from), Some(to)) = (from.or(to), to.or(from)) else {
            return self.bridge(a, b, used);
        };
        let (mut starts, mut stops) = (Vec::new(), Vec::new());
        self.ends(a, to, used, &mut starts);
        self.ends(b, from, used, &mut stops);
        let mut best: Option<Strand> = None;
        for (from, start) in &starts {
            for (to, stop) in &stops {
                let (x, z) = (from.1.x.abs_diff(to.1.x), from.1.z.abs_diff(to.1.z));
                let bent = if x > STRAIGHT && z > STRAIGHT {
                    BENT
                } else {
                    0
                };
                let cost = i64::from(x) + i64::from(z) + bent + start + stop;
                if best.is_none_or(|best| cost < best.cost) {
                    let (from, to) = (*from, *to);
                    best = Some(Strand { from, to, cost });
                }
            }
        }
        best
    }

    /// The best wire from a rail to another: at the ends of the breadboard, or
    /// wherever there is no part between them.
    fn bridge(&self, a: Node<'_>, b: Node<'_>, used: &[Terminal]) -> Option<Strand> {
        const FIRST: [usize; 8] = [29, 28, 0, 1, 27, 2, 26, 3];
        let (Node::Strip(a), Node::Strip(b)) = (a, b) else {
            return None;
        };
        let (a, b): (Vec<usize>, Vec<usize>) = (holes_of(a).collect(), holes_of(b).collect());
        let mut best: Option<Strand> = None;
        for column in FIRST.into_iter().chain(4..26) {
            let ends = [a[column], b[column]];
            let is_free = |hole: &usize| {
                !self.is_taken[*hole] && self.cover[*hole] == 0 && !used.contains(&terminal(*hole))
            };
            if !ends.iter().all(is_free) {
                continue;
            }
            let [from, to] = ends.map(|hole| (terminal(hole), self.points[hole]));
            let over = (0..self.at.len()).filter_map(|piece| self.choice(piece));
            let over = over.filter(|other| !other.is_cable && other.area.is_under(from.1, to.1));
            let over: i64 = over.map(|_| 2 * OVER).sum();
            let cost = from.1.far(to.1) + over;
            if best.is_none_or(|best| cost < best.cost) {
                best = Some(Strand { from, to, cost });
            }
        }
        best
    }

    /// Where the legs of a net are now.
    fn spots(&self, net: usize) -> Spots {
        let joint = &self.joints[net];
        let (mut strips, mut rails) = (Vec::new(), Vec::new());
        let mut parts: Vec<usize> = Vec::new();
        for (piece, leg) in &joint.legs {
            let Some(choice) = self.choice(*piece) else {
                continue;
            };
            parts.push(*piece);
            let strip = choice.strips[*leg];
            if rail(strip).is_some() {
                rails.push(strip);
            } else if !joint.own.contains(&strip) {
                strips.push(strip);
            }
        }
        for all in [&mut strips, &mut rails, &mut parts] {
            all.sort_unstable();
            all.dedup();
        }
        let uses = parts.len() + joint.loose.len();
        let mut is_by_rail = joint.is_power() && uses > 1 && strips.len() + rails.len() > 0;
        if is_by_rail && rails.is_empty() {
            rails.extend(self.rail_for(net, &strips));
            is_by_rail = !rails.is_empty();
        }
        Spots {
            strips,
            rails,
            is_by_rail,
        }
    }

    /// What the wires of a net cost at least: there is always one less than
    /// there are things to join.
    fn least(&self, net: usize, spots: &Spots) -> i64 {
        let joint = &self.joints[net];
        let things = spots.strips.len() + spots.rails.len() + joint.loose.len() + joint.pins.len();
        i64::try_from(things.saturating_sub(1)).unwrap_or(0) * WIRE
    }

    /// Joins a net, with its legs where they are.
    fn lay(&self, net: usize, spots: Spots) -> Laid {
        let joint = &self.joints[net];
        let mut laid = Laying::default();
        let Spots {
            mut strips,
            rails,
            is_by_rail,
        } = spots;
        let loose = joint.loose.iter().map(|port| Node::Loose(*port));
        let pins = joint.pins.iter().map(|pins| Node::Pins(pins));
        if is_by_rail {
            self.lay_rails(&mut laid, joint, &strips, &rails);
            for node in loose {
                laid.add(self.to_any(node, &rails, &laid.used));
            }
        } else {
            strips.extend(&rails);
            let mut nodes: Vec<Node<'_>> = strips.iter().map(|strip| Node::Strip(*strip)).collect();
            nodes.extend(loose);
            self.lay_tree(&mut laid, nodes, pins.collect());
        }
        let courses: Vec<Course> = laid.strands.iter().map(Strand::course).collect();
        let over = |board: &Area| courses.iter().filter(|one| one.is_over(board)).count();
        let over = self.standing.as_ref().map_or(0, over);
        Laid {
            courses,
            strands: laid.strands,
            cost: laid.cost + i64::try_from(over).unwrap_or(0) * OVER,
            is_wide: is_by_rail && rails.len() > 1,
        }
    }

    /// The rail for the strips of a net of power: the one on the side of most
    /// of them, if nothing else is on it.
    fn rail_for(&self, joint: usize, strips: &[usize]) -> Option<usize> {
        let plus = self.joints[joint].kind == NetKind::Supply;
        let far = strips.iter().filter(|strip| is_far(**strip)).count();
        let is_top = 2 * far > strips.len();
        let both = [rail_strip(is_top, plus), rail_strip(!is_top, plus)];
        let is_free =
            |rail: &usize| self.legs_on[*rail] == 0 || self.strip_of[*rail] == Some(joint);
        both.into_iter().find(is_free)
    }

    /// The best wire from a node to any of the rails.
    fn to_any(&self, node: Node<'_>, rails: &[usize], used: &[Terminal]) -> Option<Strand> {
        let all = rails
            .iter()
            .filter_map(|rail| self.edge(node, Node::Strip(*rail), used));
        all.min_by_key(|strand| strand.cost)
    }

    /// Power: from the pin to a rail, from it to the other rails, and from the
    /// nearest rail to each strip.
    fn lay_rails(&self, laid: &mut Laying, joint: &Joint, strips: &[usize], rails: &[usize]) {
        let Some((main, others)) = joint.pins.split_first() else {
            laid.add(None);
            return;
        };
        let main = Node::Pins(main);
        let feed = self.to_any(main, rails, &laid.used);
        laid.add(feed);
        let fed = feed.and_then(|feed| hole(feed.to.0)).map(strip);
        let fed = fed.unwrap_or(rails[0]);
        for rail in rails.iter().filter(|rail| **rail != fed) {
            let rail = Node::Strip(*rail);
            let ways = [
                self.edge(Node::Strip(fed), rail, &laid.used),
                self.edge(main, rail, &laid.used),
            ];
            laid.add(ways.into_iter().flatten().min_by_key(|way| way.cost));
        }
        for strip in strips {
            let is_own = |own: &&usize| is_far(**own) == is_far(*strip);
            let own = rails.iter().find(is_own).unwrap_or(&rails[0]);
            laid.add(self.edge(Node::Strip(*strip), Node::Strip(*own), &laid.used));
        }
        for pins in others {
            laid.add(self.to_any(Node::Pins(pins), rails, &laid.used));
        }
    }

    /// Anything else: the shortest tree over the strips, and each pin to what
    /// is nearest.
    fn lay_tree<'a>(&self, laid: &mut Laying, mut left: Vec<Node<'a>>, mut pins: Vec<Node<'a>>) {
        let first = if left.is_empty() {
            &mut pins
        } else {
            &mut left
        };
        if first.is_empty() {
            return;
        }
        let mut inside = vec![first.remove(0)];
        while !left.is_empty() {
            let mut best: Option<(Strand, usize)> = None;
            for from in &inside {
                for (n, to) in left.iter().enumerate() {
                    let edge = self.edge(*from, *to, &laid.used);
                    if let Some(edge) = edge
                        && best.is_none_or(|(best, _)| edge.cost < best.cost)
                    {
                        best = Some((edge, n));
                    }
                }
            }
            laid.add(best.map(|(edge, _)| edge));
            let Some((_, n)) = best else {
                return;
            };
            inside.push(left.remove(n));
        }
        for pin in pins {
            let ways = inside
                .iter()
                .filter_map(|node| self.edge(pin, *node, &laid.used));
            let best = ways.min_by_key(|way| way.cost);
            laid.add(best);
        }
    }

    fn crossings_of(&self, a: usize, b: usize) -> i64 {
        let mut count = 0;
        for one in &self.laid[a].courses {
            for other in &self.laid[b].courses {
                count += one.crossings(other);
            }
        }
        count
    }

    fn over_of(&self, net: usize, piece: usize) -> i64 {
        let Some(choice) = self.choice(piece) else {
            return 0;
        };
        let mut count = 0;
        for course in &self.laid[net].courses {
            count += i64::from(course.is_over(&choice.area));
        }
        count
    }

    /// What two parts cost each other.
    fn pair(&self, a: usize, b: usize) -> i64 {
        let (Some(one), Some(other)) = (self.choice(a), self.choice(b)) else {
            return 0;
        };
        let (x, z) = one.area.overlap(&other.area);
        if one.is_cable || other.is_cable {
            return match (x > 0 && z > 0, one.is_cable && other.is_cable) {
                (false, _) => 0,
                (true, true) => CABLES,
                (true, false) => UNDER_CABLE,
            };
        }
        let mut cost = 0;
        let line = |choice: &Choice, leg: usize| choice.holes.get(leg).map(|hole| hole / WIDE);
        let is_in_line = [0, 1]
            .iter()
            .all(|leg| line(one, *leg) == line(other, *leg));
        if self.pieces[a].sort == self.pieces[b].sort && !is_in_line {
            cost += ALIKE;
        }
        let gap = (-x).max(-z);
        if gap < CLOSE {
            cost += i64::from(CLOSE - gap) * 4;
        }
        cost + covering(&one.area, &other.area)
    }

    fn style(&self, piece: usize) -> i64 {
        self.choice(piece)
            .map_or(2 * MISSING, |choice| choice.style)
    }

    /// Joins every net and adds everything up, from nothing.
    pub(crate) fn all(&mut self) {
        let (parts, nets) = (self.at.len(), self.joints.len());
        let mut total = 0;
        for piece in 0..parts {
            total += self.style(piece);
            total += (0..piece).map(|other| self.pair(piece, other)).sum::<i64>();
        }
        for net in 0..nets {
            self.laid[net] = self.lay(net, self.spots(net));
            total += self.laid[net].cost;
        }
        for net in 0..nets {
            for other in 0..net {
                let count = self.crossings_of(net, other);
                self.crossings[net][other] = count;
                self.crossings[other][net] = count;
                total += count * CROSSING;
            }
            for piece in 0..parts {
                self.over[net][piece] = self.over_of(net, piece);
                total += self.over[net][piece] * OVER;
            }
        }
        self.total = total;
    }

    /// The nets that a piece touches where it is: its own, and those with
    /// holes under it.
    fn touched(&self, piece: usize, nets: &mut Vec<usize>) {
        nets.extend(self.pieces[piece].joints.iter().flatten());
        let Some(choice) = self.choice(piece) else {
            return;
        };
        for hole in &choice.covers {
            let strip = strip(*hole);
            match rail(strip) {
                // A rail is used by its net with no leg on it.
                Some(_) => {
                    let power = self.joints.iter().enumerate();
                    nets.extend(power.filter(|(_, net)| net.is_power()).map(|(n, _)| n));
                }
                None if self.legs_on[strip] > 0 => nets.extend(self.strip_of[strip]),
                None => {}
            }
        }
    }

    /// What the pieces that move cost, by themselves and with all others.
    fn cost_of(&self, moved: &[usize]) -> i64 {
        let mut cost = 0;
        for piece in moved {
            cost += self.style(*piece);
            for other in 0..self.at.len() {
                if other < *piece || other > *piece && !moved.contains(&other) {
                    cost += self.pair(*piece, other);
                }
            }
        }
        cost
    }

    /// What these nets cost, by themselves and with all others.
    fn cost_of_nets(&self, nets: &[usize]) -> i64 {
        let mut cost = 0;
        for net in nets {
            cost += self.laid[*net].cost;
            for (other, count) in self.crossings[*net].iter().enumerate() {
                if other < *net || other > *net && !nets.contains(&other) {
                    cost += count * CROSSING;
                }
            }
            cost += self.over[*net].iter().sum::<i64>() * OVER;
        }
        cost
    }

    /// Moves pieces and answers by how much the total changed. `None`, with
    /// everything as it was, when they do not fit, or when it would grow by
    /// more than `limit`, which is asked for once and only if they fit.
    ///
    /// Most moves are far worse than what there is, and it shows long before
    /// all of it is known: from how many wires there would be, and then from
    /// the first of them.
    pub(crate) fn attempt(
        &mut self,
        moves: &[(usize, usize)],
        limit: impl FnOnce() -> i64,
    ) -> Option<i64> {
        let moved: Vec<usize> = moves.iter().map(|(piece, _)| *piece).collect();
        let at: Vec<(usize, Option<usize>)> = moved.iter().map(|n| (*n, self.at[*n])).collect();
        if !self.all_fit(moves, &at) {
            return None;
        }
        let limit = limit();

        let mut nets = Vec::new();
        for piece in &moved {
            self.touched(*piece, &mut nets);
        }
        let mut change = -self.cost_of(&moved);
        for piece in &moved {
            self.lift(*piece);
        }
        for (piece, choice) in moves {
            self.put(*piece, *choice);
        }
        change += self.cost_of(&moved);
        for piece in &moved {
            self.touched(*piece, &mut nets);
        }
        nets.extend((0..self.laid.len()).filter(|net| self.laid[*net].is_wide));
        nets.sort_unstable();
        nets.dedup();

        change -= self.cost_of_nets(&nets);
        // What is added from here on is never less than nothing, but for the
        // wires of other nets that a part is no longer under.
        let others = (0..self.joints.len()).filter(|net| !nets.contains(net));
        let freed = others.flat_map(|net| moved.iter().map(move |piece| (net, *piece)));
        let freed: i64 = freed.map(|(net, piece)| self.over[net][piece]).sum();
        let spots: Vec<Spots> = nets.iter().map(|net| self.spots(*net)).collect();
        let least = nets.iter().zip(&spots);
        let least: Vec<i64> = least.map(|(net, spots)| self.least(*net, spots)).collect();
        let mut sure = change - freed * OVER + least.iter().sum::<i64>();
        let mut all = Vec::new();
        for ((net, spots), least) in nets.iter().zip(spots).zip(least) {
            if sure > limit {
                break;
            }
            let laid = self.lay(*net, spots);
            sure += laid.cost - least;
            all.push(laid);
        }
        if sure > limit {
            self.restore(&at);
            return None;
        }

        let mut undo = Undo {
            at,
            total: self.total,
            ..Undo::default()
        };
        for (net, laid) in nets.iter().zip(all) {
            let laid = std::mem::replace(&mut self.laid[*net], laid);
            let (crossings, over) = (self.crossings[*net].clone(), self.over[*net].clone());
            undo.nets.push((*net, laid, crossings, over));
        }
        for net in &nets {
            for other in 0..self.joints.len() {
                if other != *net {
                    let count = self.crossings_of(*net, other);
                    self.crossings[*net][other] = count;
                    self.crossings[other][*net] = count;
                }
            }
            for piece in 0..self.at.len() {
                self.over[*net][piece] = self.over_of(*net, piece);
            }
        }
        change += self.cost_of_nets(&nets);
        for net in (0..self.joints.len()).filter(|net| !nets.contains(net)) {
            for piece in &moved {
                let (before, now) = (self.over[net][*piece], self.over_of(net, *piece));
                if before != now {
                    undo.over.push((net, *piece, before));
                    self.over[net][*piece] = now;
                    change += (now - before) * OVER;
                }
            }
        }
        self.total += change;
        self.undo = undo;
        if change > limit {
            self.undo();
            return None;
        }
        Some(change)
    }

    /// Puts pieces back where they were.
    fn restore(&mut self, at: &[(usize, Option<usize>)]) {
        for (piece, _) in at {
            self.lift(*piece);
        }
        for (piece, choice) in at {
            if let Some(choice) = choice {
                self.put(*piece, *choice);
            }
        }
    }

    /// Takes back the last attempt that fitted.
    pub(crate) fn undo(&mut self) {
        let undo = std::mem::take(&mut self.undo);
        self.restore(&undo.at);
        for (net, laid, crossings, over) in undo.nets {
            for (other, count) in crossings.iter().enumerate() {
                self.crossings[other][net] = *count;
            }
            self.laid[net] = laid;
            self.crossings[net] = crossings;
            self.over[net] = over;
        }
        for (net, piece, count) in undo.over {
            self.over[net][piece] = count;
        }
        self.total = undo.total;
    }

    /// Puts all that moves somewhere else at once.
    pub(crate) fn set(&mut self, at: &[Option<usize>], moving: &[usize]) {
        let all: Vec<_> = moving.iter().map(|piece| (*piece, at[*piece])).collect();
        self.restore(&all);
        self.all();
    }
}

/// A net while it is joined.
#[derive(Debug, Default)]
struct Laying {
    strands: Vec<Strand>,
    used: Vec<Terminal>,
    cost: i64,
}

impl Laying {
    /// Takes a wire, or that there is none.
    fn add(&mut self, strand: Option<Strand>) {
        let Some(strand) = strand else {
            self.cost += MISSING;
            return;
        };
        let ends = [strand.from.0, strand.to.0];
        let once = ends
            .into_iter()
            .filter(|end| !matches!(end, Terminal::Loose(_)));
        self.used.extend(once);
        self.cost += WIRE + strand.cost;
        self.strands.push(strand);
    }
}

/// The column nearest to what is so far from the first one, counting from 0.
fn column_at(x: i32) -> usize {
    usize::try_from((x + PITCH / 2) / PITCH).map_or(0, |column| column.min(WIDE - 1))
}
