//! Without a breadboard: parts lie on the desk in rows, and wires go from leg
//! to leg.
//!
//! Any number of wires can be clipped to a loose leg, and one goes in a pin.
//! So a net of so many legs always takes the same number of wires, one less
//! than there are things to join. What is left to choose is where each part
//! lies, which way it faces, and which leg each wire goes to next.

use protobench_project::{Kind, Project, Terminal};
use protobench_view::{Body, Scene};

use crate::{
    board::{Strand, covering},
    nets::{Joint, Port},
    place::{Area, Course, Point, flat},
    search::{COOLINGS, Dice, Effort},
    shapes::has_front,
};

/// Between two parts of a row, and between two rows: names and wires go there.
#[derive(Debug, Clone, Copy)]
struct Room {
    gap: i32,
    lane: i32,
}

impl Room {
    /// Wide first, for wires to pass each other. Every other look is closer,
    /// where fewer of them have to go around.
    fn of(look: u32) -> Self {
        let (gap, lane) = if look.is_multiple_of(2) {
            (900, 1_200)
        } else {
            (600, 800)
        };
        Self { gap, lane }
    }
}

/// Where rows start: behind the boards, beside the Arduino, and in front of
/// it, where there is nothing to its left.
const FIRST_ROW: i32 = -2_400;
const BESIDE: i32 = 7_900;
const LEFT: i32 = -1_800;
const IN_FRONT: i32 = 5_700;
/// Farther than this a part is behind the panels.
const SEEN: i32 = 17_200;
/// As far as the desk goes.
const DESK: Point = Point {
    x: 19_400,
    z: 12_600,
};
const CROSSING: i64 = 4_000;
const OVER: i64 = 3_000;
const OUT: i64 = 10_000_000;
/// Facing away, or a display that lies on its side: no wire is worth it, for
/// there is room all around.
const BACK: i64 = 1_000_000;
const SIDE: i64 = 6_000;
/// Anything else that is not along the row.
const ACROSS: i64 = 600;
const WARM: i64 = 40_000;
/// What is left of it each time it cools, in thousandths.
const COOLER: i64 = 944;

/// A part that lies on the desk, around the point where it stands.
#[derive(Debug, Clone)]
struct Lying {
    /// All it takes, with its legs.
    foot: Area,
    body: Area,
    /// The ends of its legs.
    tips: Vec<Point>,
    style: i64,
}

/// How a part of a kind lies, as it is drawn.
fn lying(kind: Kind, turn: u8) -> Lying {
    let mut project = Project::empty("one", "one.hex");
    project.breadboard = false;
    let legs = project.loose(kind.legs().len());
    project.add_part(kind, legs.clone());
    for part in &mut project.parts {
        part.turn = turn;
        part.stand = Some([120.0, 60.0]);
    }
    let scene = Scene::new(&project);
    let at = scene.stand(0).map_or(Point::default(), point_of);
    let area = |body: &Body| Area::of(body, 0.0).moved(-at.x, -at.z);
    let foot = scene.standing(None).last().map(area).unwrap_or_default();
    let is_side = turn % 2 == 1;
    let is_shown = matches!(
        kind,
        Kind::Lcd | Kind::Oled | Kind::Keypad | Kind::SevenSegment
    );
    Lying {
        foot,
        body: scene.bodies.first().map(area).unwrap_or_default(),
        tips: legs
            .iter()
            .map(|leg| flat(scene.place(*leg)).plus(-at.x, -at.z))
            .collect(),
        style: match (has_front(kind), is_side, turn) {
            (true, true, _) if !is_shown => SIDE,
            (true, true, _) | (true, false, 2) => BACK,
            (false, true, _) => ACROSS,
            _ => 0,
        },
    }
}

/// A place on the desk as it is kept in a project.
pub(crate) fn point_of([x, z]: [f64; 2]) -> Point {
    // The desk is a few hundred millimeters.
    #[allow(clippy::cast_possible_truncation)]
    let whole = |at: f64| (at * 100.0).round() as i32;
    Point {
        x: whole(x),
        z: whole(z),
    }
}

/// Where the parts that move could be.
#[derive(Debug, Clone)]
struct Plan {
    /// From the back to the front, each from left to right.
    rows: Vec<Vec<usize>>,
    turns: Vec<u8>,
}

impl Plan {
    /// Takes a part away.
    fn lift(&mut self, part: usize) {
        for row in &mut self.rows {
            row.retain(|other| *other != part);
        }
        self.rows.retain(|row| !row.is_empty());
    }

    /// Two parts, each in the place of the other.
    fn swap(&mut self, part: usize, other: usize) {
        for place in self.rows.iter_mut().flatten() {
            if *place == part {
                *place = other;
            } else if *place == other {
                *place = part;
            }
        }
    }
}

/// A plan with everything in its place and joined.
#[derive(Debug, Clone, Default)]
pub(crate) struct Laid {
    /// Where each part that moves stands, and how it is turned.
    pub(crate) stands: Vec<(usize, Point, u8)>,
    pub(crate) strands: Vec<(usize, Strand)>,
    /// A part there is no room for.
    pub(crate) out: Option<usize>,
    pub(crate) cost: i64,
}

#[derive(Debug)]
pub(crate) struct Table {
    /// The four ways each part lies, for those that move.
    ways: Vec<Vec<Lying>>,
    moving: Vec<usize>,
    /// What the legs of each part are called.
    names: Vec<Vec<Terminal>>,
    joints: Vec<Joint>,
    /// The room that is taken, and the bodies wires should not go over.
    taken: Vec<Area>,
    held: Vec<Area>,
}

impl Table {
    /// A desk with the parts of a project, whose legs have their names
    /// already. `scene` is where those that do not move are.
    pub(crate) fn new(
        project: &Project,
        scene: &Scene,
        stays: &[bool],
        joints: Vec<Joint>,
    ) -> Self {
        let mut kinds: Vec<(Kind, Vec<Lying>)> = Vec::new();
        let mut ways_of = |kind: Kind| -> Vec<Lying> {
            if let Some((_, ways)) = kinds.iter().find(|(known, _)| *known == kind) {
                return ways.clone();
            }
            let ways: Vec<Lying> = (0..4).map(|turn| lying(kind, turn)).collect();
            kinds.push((kind, ways.clone()));
            ways
        };
        let mut table = Self {
            ways: Vec::new(),
            moving: Vec::new(),
            names: project.parts.iter().map(|part| part.legs.clone()).collect(),
            joints,
            taken: Vec::new(),
            held: Vec::new(),
        };
        for (n, part) in project.parts.iter().enumerate() {
            let is_held = stays.get(n).copied().unwrap_or_default();
            let ways = ways_of(part.kind);
            if is_held {
                table
                    .held
                    .extend(scene.bodies.get(n).map(|body| Area::of(body, 0.0)));
                let stand = scene.stand(n).filter(|_| part.is_loose()).map(point_of);
                let way = ways.get(usize::from(part.turn % 4));
                table
                    .taken
                    .extend(stand.zip(way).map(|(at, way)| way.foot.moved(at.x, at.z)));
            } else {
                table.moving.push(n);
            }
            table.ways.push(ways);
        }
        table
    }

    pub(crate) fn joints(&self) -> &[Joint] {
        &self.joints
    }

    fn way(&self, plan: &Plan, part: usize) -> &Lying {
        &self.ways[part][usize::from(plan.turns[part])]
    }

    /// Puts every row in its place and joins everything. `None` as soon as it
    /// shows that it costs more than `most`.
    fn lay(&self, plan: &Plan, room: Room, most: i64) -> Option<Laid> {
        let mut laid = Laid::default();
        let mut at = vec![Point::default(); self.ways.len()];
        let mut z = FIRST_ROW;
        for row in &plan.rows {
            let deep = |part: &usize| {
                let foot = self.way(plan, *part).foot;
                foot.high.z - foot.low.z
            };
            let deepest = row.iter().map(deep).max().unwrap_or(0);
            let mut x = if z >= IN_FRONT { LEFT } else { BESIDE };
            for part in row {
                let way = self.way(plan, *part);
                let foot = way.foot;
                // In the middle of the row, and past what does not move.
                let back = z + (deepest - deep(part)) / 2 - foot.low.z;
                let mut there = foot.moved(x - foot.low.x, back);
                while let Some(other) = self.taken.iter().find(|other| {
                    let (x, z) = there.overlap(other);
                    x > -room.gap && z > -room.gap
                }) {
                    x = other.high.x + room.gap;
                    there = foot.moved(x - foot.low.x, back);
                }
                at[*part] = Point {
                    x: x - foot.low.x,
                    z: back,
                };
                laid.stands.push((*part, at[*part], plan.turns[*part]));
                laid.cost += way.style + 3 * i64::from((there.high.x - SEEN).max(0));
                let is_out = there.high.x > DESK.x || there.high.z > DESK.z;
                if is_out {
                    let far = (there.high.x - DESK.x).max(0) + (there.high.z - DESK.z).max(0);
                    laid.cost += OUT + 10 * i64::from(far);
                    laid.out = laid.out.or(Some(*part));
                }
                x = there.high.x + room.gap;
            }
            z += deepest + room.lane;
        }
        if laid.cost > most {
            return None;
        }
        for (n, joint) in self.joints.iter().enumerate() {
            let legs = joint.legs.iter().map(|(part, leg)| {
                let tip = self.way(plan, *part).tips[*leg];
                (self.names[*part][*leg], tip.plus(at[*part].x, at[*part].z))
            });
            let ends: Vec<Port> = legs.chain(joint.loose.iter().copied()).collect();
            for strand in join(joint, ends) {
                laid.cost += strand.cost;
                laid.strands.push((n, strand));
            }
            if laid.cost > most {
                return None;
            }
        }
        let moving = self.moving.iter().map(|part| {
            let at = at[*part];
            self.way(plan, *part).body.moved(at.x, at.z)
        });
        let bodies: Vec<Area> = moving.chain(self.held.iter().copied()).collect();
        for (n, one) in bodies.iter().enumerate() {
            let others = bodies[..n].iter();
            laid.cost += others.map(|other| covering(one, other)).sum::<i64>();
        }
        let courses: Vec<Course> = laid.strands.iter().map(|(_, one)| one.course()).collect();
        for (n, course) in courses.iter().enumerate() {
            if laid.cost > most {
                return None;
            }
            for other in &courses[..n] {
                laid.cost += course.crossings(other) * CROSSING;
            }
            for body in &bodies {
                laid.cost += i64::from(course.is_over(body)) * OVER;
            }
        }
        (laid.cost <= most).then_some(laid)
    }

    /// The best plan that is found each time it starts again, from the one that
    /// costs the least, and how many were looked at.
    pub(crate) fn search(&self, effort: Effort) -> (Vec<Laid>, usize) {
        let count = self.moving.len();
        let mut wide = 1;
        while wide * wide < count {
            wide += 1;
        }
        let start = Plan {
            rows: self.moving.chunks(wide).map(<[usize]>::to_vec).collect(),
            turns: vec![0; self.ways.len()],
        };
        let room = Room::of(effort.look);
        let first = self.lay(&start, room, i64::MAX).unwrap_or_default();
        let mut steps = 1;
        if count == 0 {
            return (vec![first], steps);
        }
        let mut dice = Dice::new(effort.look);
        let mut all = Vec::new();
        for _ in 0..effort.rounds {
            let mut best = (first.clone(), start.clone());
            let mut now = (first.cost, start.clone());
            let mut warmth = WARM;
            for n in 0..effort.tries {
                if n % (effort.tries / COOLINGS).max(1) == 0 && n > 0 {
                    warmth = warmth * COOLER / 1_000;
                }
                steps += 1;
                let Some(plan) = self.think(&now.1, &mut dice) else {
                    continue;
                };
                let most = now.0 + dice.limit(warmth);
                if let Some(laid) = self.lay(&plan, room, most) {
                    now = (laid.cost, plan);
                    if laid.cost < best.0.cost {
                        best = (laid, now.1.clone());
                    }
                }
            }
            all.push(best);
        }
        all.sort_by_key(|(laid, _)| laid.cost);
        for one in &mut all {
            self.descend(one, &mut steps, effort);
        }
        let mut all: Vec<Laid> = all.into_iter().map(|(laid, _)| laid).collect();
        all.sort_by_key(|laid| laid.cost);
        all.dedup_by(|a, b| a.stands == b.stands);
        (all, steps)
    }

    /// Puts each part everywhere else, for as long as it helps and up to so
    /// many steps.
    fn descend(&self, best: &mut (Laid, Plan), steps: &mut usize, effort: Effort) {
        let mut helped = true;
        while helped {
            helped = false;
            for part in &self.moving {
                if *steps > effort.most {
                    return;
                }
                for plan in self.others(&best.1, *part) {
                    *steps += 1;
                    if let Some(laid) = self.lay(&plan, Room::of(effort.look), best.0.cost - 1) {
                        *best = (laid, plan);
                        helped = true;
                    }
                }
            }
        }
    }

    /// Every plan where a part is turned, is somewhere else, or changes places
    /// with one before it.
    fn others(&self, plan: &Plan, part: usize) -> Vec<Plan> {
        let mut all = Vec::new();
        for turn in (0..4).filter(|turn| *turn != plan.turns[part]) {
            let mut other = plan.clone();
            other.turns[part] = turn;
            all.push(other);
        }
        let mut bare = plan.clone();
        bare.lift(part);
        for n in 0..=bare.rows.len() {
            let mut other = bare.clone();
            other.rows.insert(n, vec![part]);
            all.push(other);
        }
        for (n, row) in bare.rows.iter().enumerate() {
            for place in 0..=row.len() {
                let mut other = bare.clone();
                other.rows[n].insert(place, part);
                all.push(other);
            }
        }
        for before in self.moving.iter().take_while(|before| **before != part) {
            let mut other = plan.clone();
            other.swap(part, *before);
            all.push(other);
        }
        all
    }

    /// Something to try.
    fn think(&self, plan: &Plan, dice: &mut Dice) -> Option<Plan> {
        let mut plan = plan.clone();
        let part = *self.moving.get(dice.throw(self.moving.len()))?;
        match dice.throw(10) {
            0..4 => {
                plan.lift(part);
                // A row of its own before any of them, or a place in one.
                let to = dice.throw(2 * plan.rows.len() + 1);
                match plan.rows.get_mut(to / 2) {
                    Some(row) if to % 2 == 1 => row.insert(dice.throw(row.len() + 1), part),
                    _ => plan.rows.insert(to / 2, vec![part]),
                }
            }
            4..7 => {
                let other = *self.moving.get(dice.throw(self.moving.len()))?;
                if other == part {
                    return None;
                }
                plan.swap(part, other);
            }
            7..9 => plan.turns[part] = u8::try_from(dice.throw(4)).unwrap_or(0),
            _ => {
                let (a, b) = (dice.throw(plan.rows.len()), dice.throw(plan.rows.len()));
                if a == b {
                    return None;
                }
                plan.rows.swap(a, b);
            }
        }
        Some(plan)
    }
}

/// The shortest wires that join the ends of a net and its pins.
fn join(joint: &Joint, mut left: Vec<Port>) -> Vec<Strand> {
    let mut pins = joint.pins.iter();
    let mut strands = Vec::new();
    // The pins power comes from take as many wires as there are of them.
    let mut free = pins.next().cloned().unwrap_or_default();
    let mut inside: Vec<Port> = Vec::new();
    if free.is_empty() && !left.is_empty() {
        inside.push(left.remove(0));
    }
    while !left.is_empty() {
        let mut best: Option<(Strand, usize, Option<usize>)> = None;
        for (n, to) in left.iter().enumerate() {
            let from_pins = free.iter().enumerate().map(|(pin, port)| (Some(pin), port));
            for (pin, from) in inside.iter().map(|port| (None, port)).chain(from_pins) {
                let strand = Strand::new(*from, *to);
                if best.is_none_or(|(best, ..)| strand.cost < best.cost) {
                    best = Some((strand, n, pin));
                }
            }
        }
        let Some((strand, n, pin)) = best else { break };
        if let Some(pin) = pin {
            free.remove(pin);
        }
        inside.push(left.remove(n));
        strands.push(strand);
    }
    for port in pins.filter_map(|pins| pins.first()) {
        // With no legs at all, pins go to each other.
        let all = if joint.legs.is_empty() && joint.loose.is_empty() {
            &mut free
        } else {
            &mut inside
        };
        let near = (0..all.len()).min_by_key(|n| port.1.far(all[*n].1));
        let Some(near) = near else { continue };
        strands.push(Strand::new(*port, all[near]));
        if joint.legs.is_empty() && joint.loose.is_empty() {
            all.remove(near);
        }
    }
    strands
}
