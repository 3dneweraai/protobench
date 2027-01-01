//! Puts a circuit in order by itself: the same parts, joined the same, with as
//! few wires as it takes, short and apart from each other.
//!
//! There are two ways, on a breadboard and without one. Both start from the
//! nets of the project, forget every wire, look for the best place for each
//! part, and join the nets again. How the best place is chosen is written down
//! in `docs/arrange.md`.
//!
//! What comes out is compared with what went in, net by net, and is not given
//! to anybody when it is not the same circuit. Nothing here looks at a clock or
//! at real chance: the same project gets the same arrangement on any computer.

mod board;
mod clips;
mod desk;
mod measure;
mod nets;
mod place;
mod search;
mod shapes;
#[cfg(test)]
mod tests;

use std::cell::Cell;

use protobench_project::{
    Kind, NetKind, Netlist, Part, Project, Severity, Terminal, WIRE_COLORS, findings,
};
use protobench_view::Scene;

use measure::hidden;
pub use measure::{Measure, measure};

use board::{Board, Piece, Strand};
use clips::Held;
use desk::Table;
use nets::{Joint, Stuck, is_plugged, joints};
use place::{Area, HOLES, Point, rail, terminal};
use search::{Effort, search};
use shapes::{Choice, choices, is_alike};

/// The two ways to put a circuit in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Way {
    /// Every part in the breadboard, those joined to each other on the same
    /// rows, and power through the rails.
    Breadboard,
    /// No breadboard: parts lie on the desk in rows, and wires go from leg to
    /// leg.
    Direct,
}

/// A circuit put in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Arranged {
    /// The project, with its parts and its wires somewhere else.
    pub project: Project,
    /// How many places and plans were looked at to find it. It is what the
    /// time it takes goes by, and the same on every computer.
    pub steps: usize,
}

/// Why a circuit is left as it was. Parts are by index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// There is no part to arrange.
    Empty,
    /// The project says something no bench can have, and what that is.
    Broken(String),
    /// No room was found for all of it, and a part that was left out.
    NoRoom {
        /// The part, when it is known.
        part: Option<usize>,
    },
    /// A locked part is in the way: with it free there is room.
    Held {
        /// The part.
        part: usize,
    },
    /// Pins of the board are joined to each other with no part among them,
    /// more than wires alone can join: a pin takes one wire.
    Pins {
        /// The pins.
        pins: Vec<Terminal>,
    },
    /// Without a breadboard there is nowhere for the board to stand.
    Stands,
    /// Something is joined to a pin that the board it goes to has not.
    NoPin {
        /// The pin.
        pin: Terminal,
    },
    /// What came out was not the same circuit. It is a fault of this crate,
    /// and nobody gets the result.
    NotTheSame,
    /// What came out had more wrong with it than what went in.
    Worse,
}

/// Red is for the supply and black for ground, as everywhere.
const RED: &str = "#d83a34";
const BLACK: &str = "#2b2d31";
/// How many locked parts are tried one by one, to tell which is in the way.
const SUSPECTS: usize = 6;

/// How many times it is looked for again, for wires to cross no more than they
/// did.
const LOOKS: u32 = 3;
/// Of what is found, only what costs up to so much more than the best is drawn:
/// less than a wire does.
const SLACK: i64 = 40_000;
/// More than this of a part behind another, in thousandths, and it is looked for
/// again.
const COVERED: i64 = 250;
/// As hard to follow as so many crossings.
const COVERS: usize = 4;

/// Puts a circuit in order, or tells why not. The project is as good as it was
/// in either case: what is new is a copy.
pub fn arrange(project: &Project, way: Way) -> Result<Arranged, Why> {
    Arranging::new(project.clone(), way).finished()
}

/// The same circuit on another board, each net at the pin of that one with the
/// same name, but for the I²C, which goes where that one has it.
pub fn change_board(project: &Project, board: protobench_project::Board) -> Result<Arranged, Why> {
    Arranging::onto(project.clone(), board).finished()
}

/// Which way a circuit is laid when it goes on this board: on the breadboard if
/// it is on it, or if that is where the board stands.
pub fn way_onto(project: &Project, board: protobench_project::Board) -> Way {
    if board.is_on_breadboard() || project.uses_breadboard() {
        Way::Breadboard
    } else {
        Way::Direct
    }
}

/// A circuit that is being put in order, a little at a time: for a window that
/// has to be drawn meanwhile.
///
/// Where the best places are is told by a sum that takes wires to go about
/// where they do. Their true way is only known by drawing them, which is slow.
/// So the few best are drawn, and the one that is easiest to follow is taken.
#[derive(Debug)]
pub struct Arranging {
    project: Project,
    /// The board it goes on, which is the one it is on but when that is what
    /// changes.
    board: protobench_project::Board,
    way: Way,
    /// How many times it was looked for.
    looks: u32,
    /// How many places and plans were looked at.
    steps: usize,
    /// The least that one costs.
    least: i64,
    /// Found and not drawn yet, the best one last.
    waiting: Vec<(i64, Project)>,
    /// How many crossings there were, once it matters.
    before: Option<usize>,
    /// The best one drawn, and what makes it so.
    best: Option<(Seen, Project)>,
}

/// What tells which of those drawn is the best, from what matters most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Seen {
    /// Whether wires cross more than they did.
    is_more: bool,
    /// How many times a wire crosses another, or a part is behind another,
    /// which is worth some of those.
    hard: usize,
    measure: Measure,
    /// Whether a part is behind another.
    is_covered: bool,
}

impl Arranging {
    /// Starts, and does nothing yet.
    pub fn new(project: Project, way: Way) -> Self {
        Self {
            board: project.board,
            project,
            way,
            looks: 0,
            steps: 0,
            least: i64::MAX,
            waiting: Vec::new(),
            before: None,
            best: None,
        }
    }

    /// Starts to put a circuit on another board, the way [`way_onto`] says.
    pub fn onto(mut project: Project, board: protobench_project::Board) -> Self {
        project.move_bus(project.board, board);
        let way = way_onto(&project, board);
        Self {
            board,
            ..Self::new(project, way)
        }
    }

    fn finished(mut self) -> Result<Arranged, Why> {
        loop {
            if let Some(done) = self.step() {
                return done;
            }
        }
    }

    /// Does a part of it, which takes about half a second at most. Answers when
    /// it is done.
    pub fn step(&mut self) -> Option<Result<Arranged, Why>> {
        if let Some((cost, project)) = self.waiting.pop() {
            if cost <= self.least.saturating_add(SLACK) {
                self.draw(project);
            }
            return None;
        }
        let is_done = match &self.best {
            None => self.looks > 0,
            Some((seen, _)) => !seen.is_more && !seen.is_covered || self.looks >= LOOKS,
        };
        if is_done {
            let (_, project) = self.best.take()?;
            return Some(self.finish(project));
        }
        if self.project.parts.is_empty() && self.project.wires.is_empty() {
            // Any board goes on a bench with nothing on it.
            if self.board != self.project.board {
                let mut project = self.project.clone().on(self.board);
                project.unclip();
                return Some(Ok(Arranged { project, steps: 0 }));
            }
        }
        match self.look() {
            Ok(found) if found.is_empty() && self.best.is_none() => {
                Some(Err(Why::NoRoom { part: None }))
            }
            Ok(mut found) => {
                self.looks += 1;
                found.reverse();
                let least = found.last().map_or(i64::MAX, |(cost, _)| *cost);
                self.least = self.least.min(least);
                self.waiting = found;
                None
            }
            // What was found once is there however another look goes.
            Err(why) => Some(match self.best.take() {
                Some((_, project)) => self.finish(project),
                None => Err(why),
            }),
        }
    }

    /// What is found by looking once more, from what costs the least.
    fn look(&mut self) -> Result<Vec<(i64, Project)>, Why> {
        let project = &self.project;
        if self.looks == 0 {
            // A bench with nothing on it can be on any board.
            if project.parts.is_empty() && self.board == project.board {
                return Err(Why::Empty);
            }
            // What is joined to what is only known of a sound one.
            project.check().map_err(Why::Broken)?;
        }
        let netlist = Netlist::new(project);
        if self.looks == 0 {
            if self.way == Way::Direct && self.board.is_on_breadboard() {
                return Err(Why::Stands);
            }
            let pins = netlist.nets().iter().flat_map(|net| &net.pins);
            let has = |pin: &&Terminal| self.board.has(pin.strip());
            if let Some(pin) = pins.copied().find(|pin| !has(&pin)) {
                return Err(Why::NoPin { pin });
            }
            if let Some(part) = one_too_many(project, self.way) {
                return Err(Why::NoRoom { part: Some(part) });
            }
        }
        let scene = without_wires(project);
        let job = Job {
            project,
            board: self.board,
            scene: &scene,
            netlist,
            way: self.way,
            look: self.looks,
            steps: Cell::new(0),
        };
        let mut found = job.run()?;
        for (_, after) in &mut found {
            clips::follow(project, &job.netlist, after);
            if self.board != project.board {
                after.unclip();
            }
        }
        self.steps += job.steps.get();
        Ok(found)
    }

    /// Finds the way of the wires of one, and keeps it if it is the best.
    fn draw(&mut self, project: Project) {
        let scene = Scene::new(&project);
        let measure = measure(&project, &scene);
        let is_more = measure.crossings > 0 && {
            let count = || crate::measure(&self.project, &Scene::new(&self.project)).crossings;
            measure.crossings > *self.before.get_or_insert_with(count)
        };
        let hidden = hidden(&project, &scene).into_iter();
        let covered = hidden.filter(|part| *part > COVERED).count();
        let seen = Seen {
            is_more,
            hard: measure.crossings + COVERS * covered,
            measure,
            is_covered: covered > 0,
        };
        if self.best.as_ref().is_some_and(|(best, _)| *best <= seen) {
            return;
        }
        if seen.hard == 0 {
            // The rest costs more, and cannot be easier to follow.
            self.waiting.clear();
        }
        self.best = Some((seen, project));
    }

    /// Nobody gets one that is another circuit.
    fn finish(&self, mut after: Project) -> Result<Arranged, Why> {
        let project = &self.project;
        let is_same = if self.board == project.board {
            is_same_circuit(project, &after)
        } else {
            let on_it = project.clone().on(self.board);
            is_same_but_nets(&on_it, &after) && nets(project) == nets(&after)
        };
        if !is_same {
            return Err(Why::NotTheSame);
        }
        let (scene, seen) = (without_wires(project), without_wires(&after));
        if let Some(part) = moved(project, &after, &scene, &seen) {
            return Err(Why::Held { part });
        }
        after.move_bus(project.board, self.board);
        if is_worse(project, &after) {
            return Err(Why::Worse);
        }
        Ok(Arranged {
            project: after,
            steps: self.steps,
        })
    }
}

/// The bench with its parts and no wires, which are what takes long to draw.
fn without_wires(project: &Project) -> Scene {
    let mut bare = project.clone();
    bare.wires.clear();
    Scene::new(&bare)
}

/// The first part there is no room for whatever is done with the others: with
/// it there are more legs than holes, or more parts than the smallest ones that
/// cover the desk. So a file with thousands of them is answered at once.
fn one_too_many(project: &Project, way: Way) -> Option<usize> {
    const DESKFUL: usize = 150;
    let mut legs = 0;
    match way {
        Way::Breadboard => project.parts.iter().position(|part| {
            legs += part.legs.len();
            legs > HOLES
        }),
        Way::Direct => (project.parts.len() > DESKFUL).then_some(DESKFUL),
    }
}

/// Whether two projects are the same circuit: the same parts with the same
/// names and values, joined the same, and everything that is not on the desk
/// as it was. Wires that joined nothing do not count.
pub fn is_same_circuit(one: &Project, other: &Project) -> bool {
    let clips = |project: &Project| clips::held(project, &Netlist::new(project));
    is_same_but_nets(one, other) && nets(one) == nets(other) && clips(one) == clips(other)
}

/// What each net joins, in an order that goes by nothing else.
fn nets(project: &Project) -> Vec<Held> {
    let netlist = Netlist::new(project);
    let nets = netlist.nets().iter();
    let joined = nets.filter(|net| !net.legs.is_empty() || net.pins.len() > 1);
    let mut nets: Vec<_> = joined
        .map(|net| (net.pins.clone(), net.legs.clone()))
        .collect();
    for (pins, legs) in &mut nets {
        // Two that are one inside the board are told as that one.
        for pin in pins.iter_mut() {
            *pin = pin.strip();
        }
        pins.sort_unstable();
        pins.dedup();
        legs.sort_unstable();
    }
    nets.sort_unstable();
    nets
}

/// Whether two projects are the same but for where things are and for what is
/// joined.
fn is_same_but_nets(one: &Project, other: &Project) -> bool {
    let bare = |project: &Project| {
        let mut bare = project.clone();
        bare.breadboard = true;
        bare.wires.clear();
        for part in &mut bare.parts {
            part.legs.clear();
            part.stand = None;
            part.turn = 0;
        }
        // Where they are clipped is looked at apart.
        for generator in &mut bare.generators {
            generator.to.clear();
        }
        // An arrow is no part of the circuit.
        for note in &mut bare.notes {
            note.to = None;
        }
        bare
    };
    bare(one) == bare(other)
}

/// A locked part that is not where it was.
fn moved(before: &Project, after: &Project, was: &Scene, is: &Scene) -> Option<usize> {
    let parts = before.parts.iter().zip(&after.parts).enumerate();
    let is_moved = |n: usize, part: &Part, now: &Part| {
        let is_there = match (was.stand(n), is.stand(n)) {
            (Some(was), Some(is)) => was.iter().zip(is).all(|(a, b)| (a - b).abs() < 0.01),
            (None, None) => true,
            _ => false,
        };
        part.legs != now.legs || part.turn != now.turn || !is_there
    };
    let mut moved = parts.filter(|(n, (part, now))| part.locked && is_moved(*n, part, now));
    moved.next().map(|(n, _)| n)
}

/// Whether the checker finds more, or more that breaks something.
fn is_worse(before: &Project, after: &Project) -> bool {
    let count = |project: &Project| {
        let found = findings(project, None);
        let breaks = |severity| severity == Severity::Breaks;
        let breaking = found.iter().filter(|found| breaks(found.severity)).count();
        (found.len(), breaking)
    };
    let (before, after) = (count(before), count(after));
    after.0 > before.0 || after.1 > before.1
}

/// What stopped one try.
enum Stopped {
    Stuck(Stuck),
    NoRoom(Option<usize>),
}

struct Job<'a> {
    project: &'a Project,
    /// The board it goes on.
    board: protobench_project::Board,
    scene: &'a Scene,
    netlist: Netlist,
    way: Way,
    /// How many times it was looked for before.
    look: u32,
    /// How many it took so far.
    steps: Cell<usize>,
}

impl Job<'_> {
    fn run(&self) -> Result<Vec<(i64, Project)>, Why> {
        let parts = &self.project.parts;
        let effort = Effort::whole(self.way, parts.len(), self.look);
        let is_in_hole = |end: &Terminal| !end.is_on_board() && !matches!(end, Terminal::Loose(_));
        if self.way == Way::Direct {
            // There will be no breadboard to stay in.
            let stays = |part: &Part| part.locked && part.legs.iter().any(is_in_hole);
            if let Some(part) = parts.iter().position(stays) {
                return Err(Why::Held { part });
            }
        }
        let is_new = self.board != self.project.board;
        if is_new {
            // Where the other board goes, or in a pin of the one that leaves.
            let is_lost = |leg: &Terminal| leg.is_on_board() || self.board.is_over(*leg);
            let is_lost = |part: &Part| part.locked && part.holes().iter().any(is_lost);
            if let Some(part) = parts.iter().position(is_lost) {
                return Err(Why::Held { part });
            }
        }
        let mut stays: Vec<bool> = (0..parts.len())
            .map(|n| parts[n].locked || !is_new && is_plugged(self.project, n))
            .collect();
        loop {
            match self.lay(&stays, effort) {
                Ok(found) => return Ok(found),
                Err(Stopped::Stuck(Stuck::Pins(pins))) => return Err(Why::Pins { pins }),
                Err(Stopped::Stuck(Stuck::Part(part))) if parts[part].locked => {
                    return Err(Why::Held { part });
                }
                // It goes somewhere else, and frees its pin.
                Err(Stopped::Stuck(Stuck::Part(part))) if stays[part] => stays[part] = false,
                Err(Stopped::Stuck(Stuck::Part(part))) => {
                    return Err(Why::NoRoom { part: Some(part) });
                }
                Err(Stopped::NoRoom(part)) => {
                    let held = self.in_the_way(&stays);
                    return Err(held.map_or(Why::NoRoom { part }, |part| Why::Held { part }));
                }
            }
        }
    }

    /// The locked part that takes the room, if there is room without it.
    fn in_the_way(&self, stays: &[bool]) -> Option<usize> {
        let parts = &self.project.parts;
        let locked: Vec<usize> = (0..parts.len()).filter(|n| parts[*n].locked).collect();
        let effort = Effort::short();
        let one = locked.iter().take(SUSPECTS).find(|part| {
            let mut stays = stays.to_vec();
            stays[**part] = false;
            self.lay(&stays, effort).is_ok()
        });
        one.copied().or_else(|| {
            let first = *locked.first()?;
            let stays: Vec<bool> = (0..parts.len())
                .map(|n| stays[n] && !parts[n].locked)
                .collect();
            self.lay(&stays, effort).is_ok().then_some(first)
        })
    }

    /// The project with every part that does not stay somewhere better, a few
    /// times, with what each costs.
    fn lay(&self, stays: &[bool], effort: Effort) -> Result<Vec<(i64, Project)>, Stopped> {
        let joints = joints(self.project, self.board, &self.netlist, self.scene, stays);
        let joints = joints.map_err(Stopped::Stuck)?;
        let mut project = self.project.clone().on(self.board);
        project.wires.clear();
        for (n, part) in project.parts.iter_mut().enumerate() {
            if !stays[n] {
                part.stand = None;
                part.turn = 0;
            } else if part.stand.is_none() {
                // It is where it is because of what is around it, and that is
                // about to change.
                part.stand = self.scene.stand(n);
            }
        }
        match self.way {
            Way::Breadboard => self.on_breadboard(project, joints, stays, effort),
            Way::Direct => self.on_desk(project, joints, stays, effort),
        }
    }

    fn on_breadboard(
        &self,
        mut project: Project,
        joints: Vec<Joint>,
        stays: &[bool],
        effort: Effort,
    ) -> Result<Vec<(i64, Project)>, Stopped> {
        project.breadboard = true;
        let mut board = Board::new(self.pieces(&joints, stays), joints, self.board);
        for piece in (0..stays.len()).filter(|n| stays[*n]) {
            board.hold(piece);
        }
        let moving: Vec<usize> = (0..stays.len()).filter(|n| !stays[*n]).collect();
        let (found, steps) = search(&mut board, &moving, effort);
        self.steps.set(self.steps.get() + steps);
        if !board.is_whole() {
            return Err(Stopped::NoRoom(board.left_out()));
        }
        let mut all = Vec::new();
        for (cost, at) in found {
            board.set(&at, &moving);
            if !board.is_whole() {
                continue;
            }
            let mut project = project.clone();
            for piece in &moving {
                if let (Some(part), Some(choice)) =
                    (project.parts.get_mut(*piece), board.choice(*piece))
                {
                    part.legs = choice.holes.iter().map(|hole| terminal(*hole)).collect();
                }
            }
            let strands = (0..board.joints.len())
                .flat_map(|joint| board.strands(joint).iter().map(move |one| (joint, *one)));
            wire(&mut project, &board.joints, strands);
            all.push((cost, project));
        }
        Ok(all)
    }

    /// Each part with every place it can have.
    fn pieces(&self, joints: &[Joint], stays: &[bool]) -> Vec<Piece> {
        let parts = &self.project.parts;
        let mut known: Vec<(Kind, Vec<Choice>)> = Vec::new();
        let mut pieces = Vec::new();
        for (n, part) in parts.iter().enumerate() {
            let joint_of = |leg: usize| {
                let is_own = |joint: &Joint| joint.legs.contains(&(n, leg));
                joints.iter().position(is_own)
            };
            let own: Vec<Option<usize>> = (0..part.legs.len()).map(joint_of).collect();
            let all = if stays[n] {
                let body = self.scene.bodies.get(n).map(|body| Area::of(body, 0.0));
                let body = body.unwrap_or_default();
                vec![shapes::stays(self.board, part.kind, &part.legs, body)]
            } else {
                // The size of a few goes by their value.
                let is_known = |(kind, _): &&(Kind, Vec<Choice>)| {
                    *kind == part.kind
                        || is_alike(*kind, part.kind) && !part.kind.package().stands.grows
                };
                let all = if let Some((_, all)) = known.iter().find(is_known) {
                    all.clone()
                } else {
                    let all = choices(part.kind);
                    known.push((part.kind, all.clone()));
                    all
                };
                // A leg goes in a rail when it is of the power that is there.
                let is_right = |choice: &Choice| {
                    let mut legs = choice.strips.iter().zip(&own);
                    legs.all(|(strip, joint)| match (rail(*strip), joint) {
                        (None, _) => true,
                        (Some((_, plus)), Some(joint)) => {
                            let kind = joints[*joint].kind;
                            kind == if plus {
                                NetKind::Supply
                            } else {
                                NetKind::Ground
                            }
                        }
                        (Some(_), None) => false,
                    })
                };
                all.into_iter().filter(is_right).collect()
            };
            let sort = parts
                .iter()
                .position(|other| is_alike(other.kind, part.kind));
            pieces.push(Piece {
                choices: all,
                joints: own,
                sort: sort.unwrap_or(n),
            });
        }
        pieces
    }

    fn on_desk(
        &self,
        mut project: Project,
        joints: Vec<Joint>,
        stays: &[bool],
        effort: Effort,
    ) -> Result<Vec<(i64, Project)>, Stopped> {
        project.breadboard = false;
        name_legs(&mut project, stays);
        let table = Table::new(&project, self.scene, stays, joints);
        let (found, steps) = table.search(effort);
        self.steps.set(self.steps.get() + steps);
        let out = found.first().and_then(|laid| laid.out);
        if out.is_some() {
            return Err(Stopped::NoRoom(out));
        }
        let mut all = Vec::new();
        for laid in found.into_iter().filter(|laid| laid.out.is_none()) {
            let mut project = project.clone();
            for (part, Point { x, z }, turn) in &laid.stands {
                if let Some(part) = project.parts.get_mut(*part) {
                    part.stand = Some([f64::from(*x) / 100.0, f64::from(*z) / 100.0]);
                    part.turn = *turn;
                }
            }
            wire(&mut project, table.joints(), laid.strands.into_iter());
            all.push((laid.cost, project));
        }
        Ok(all)
    }
}

/// Gives a name of its own to every leg that is going to be loose. Those that
/// have one keep it.
fn name_legs(project: &mut Project, stays: &[bool]) {
    let mut used: Vec<Terminal> = Vec::new();
    for (part, _) in project.parts.iter().zip(stays).filter(|(_, stays)| **stays) {
        used.extend(&part.legs);
    }
    let mut names = (1..=u16::MAX).map(Terminal::Loose);
    let mut unnamed = Vec::new();
    for (n, part) in project.parts.iter().enumerate() {
        if stays[n] {
            continue;
        }
        let is_free = |leg: &Terminal| matches!(leg, Terminal::Loose(_)) && !used.contains(leg);
        if part.legs.iter().all(is_free) {
            used.extend(&part.legs);
        } else {
            unnamed.push(n);
        }
    }
    for n in unnamed {
        for leg in &mut project.parts[n].legs {
            if let Some(name) = names.find(|name| !used.contains(name)) {
                *leg = name;
            }
        }
    }
}

/// Adds the wires, power in its colors and each other net in one of its own.
fn wire(project: &mut Project, joints: &[Joint], strands: impl Iterator<Item = (usize, Strand)>) {
    let mut colors = WIRE_COLORS.iter().copied().cycle();
    let mut own: Vec<Option<&str>> = vec![None; joints.len()];
    for (joint, strand) in strands {
        let color = *own[joint].get_or_insert_with(|| match joints[joint].kind {
            NetKind::Ground => BLACK,
            NetKind::Supply => RED,
            _ => colors.next().unwrap_or(BLACK),
        });
        let wire = project.add_wire(strand.from.0, strand.to.0);
        color.clone_into(&mut project.wires[wire].color);
    }
}
