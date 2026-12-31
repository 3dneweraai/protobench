//! Looks for the best places for all parts at once.
//!
//! First each part goes where it is best with those already there. Then parts
//! are moved at random, many thousands of times, and a move that makes things
//! worse is kept now and then, less and less as it goes: that is what gets out
//! of an arrangement where no single move helps and which is still not the
//! best. The dice always fall the same way, so a circuit always gets the same
//! arrangement.

use protobench_project::NetKind;

use crate::{Way, board::Board, place::WIDE};

/// Numbers that look like chance and are always the same.
#[derive(Debug)]
pub(crate) struct Dice(u32);

impl Dice {
    /// Others for each look.
    pub(crate) fn new(look: u32) -> Self {
        Self(7 + 92 * look)
    }

    /// One of the first so many numbers, from 0.
    pub(crate) fn throw(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        usize::try_from(self.0).unwrap_or(0) % sides.max(1)
    }

    /// How much more something may cost to be kept, when it is this warm.
    pub(crate) fn limit(&mut self, warmth: i64) -> i64 {
        let luck = i64::try_from(self.throw(1_024)).unwrap_or(0);
        warmth * luck / 1_024 * luck / 1_024
    }
}

/// How long to look, in steps and never in time.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Effort {
    /// How many times it was looked for before: the dice fall another way.
    pub(crate) look: u32,
    /// How many times it starts again.
    pub(crate) rounds: usize,
    /// How many moves are tried each time.
    pub(crate) tries: usize,
    /// No part is looked at once more, at the end, after so many steps in all.
    pub(crate) most: usize,
}

impl Effort {
    /// About as long as it takes for the best that was found not to get much
    /// better, for so many parts. A step takes longer the more parts there are,
    /// so past some of them there are fewer.
    pub(crate) fn whole(way: Way, parts: usize, look: u32) -> Self {
        let parts = parts.max(1);
        match way {
            Way::Breadboard => Self {
                look,
                rounds: 3,
                tries: (150 * parts * parts)
                    .clamp(1_000, 20_000)
                    .min(400_000 / parts),
                most: 150_000,
            },
            Way::Direct => Self {
                look,
                rounds: 4,
                tries: (300 * parts).max(1_000).min(100_000 / parts),
                most: 40_000,
            },
        }
    }

    /// Just enough to tell whether there is room at all.
    pub(crate) fn short() -> Self {
        Self {
            look: 0,
            rounds: 1,
            tries: 2_000,
            most: 20_000,
        }
    }
}

/// It cools this many times in a round, each time by the same part.
pub(crate) const COOLINGS: usize = 64;
/// How warm it is at first: more than a wire costs.
const WARM: i64 = 200_000;
/// What is left of it each time, in thousandths. At the end it is still worth
/// some crossings: the last of them go when each part is looked at once more.
const COOLER: i64 = 937;

/// Another part on one of the nets of a part: by which leg, which part and by
/// which of its legs.
type Mate = (usize, usize, usize);

struct Search<'a> {
    board: &'a mut Board,
    /// The pieces that can move.
    moving: &'a [usize],
    mates: Vec<Vec<Mate>>,
    /// The choices of each piece that put a leg on a strip.
    on: Vec<Vec<Vec<usize>>>,
    dice: Dice,
    /// How many places were tried.
    steps: usize,
}

/// The choice of each piece, and what the whole of them costs.
pub(crate) type Found = (i64, Vec<Option<usize>>);

/// The best places found each time it starts again, from those that cost the
/// least, and how many steps it took. The pieces are left in the first.
pub(crate) fn search(board: &mut Board, moving: &[usize], effort: Effort) -> (Vec<Found>, usize) {
    let mates = (0..board.pieces.len())
        .map(|piece| mates(board, piece))
        .collect();
    let on = (0..board.pieces.len())
        .map(|piece| on(board, piece))
        .collect();
    let mut search = Search {
        board,
        moving,
        mates,
        on,
        dice: Dice::new(effort.look),
        steps: 0,
    };
    let found = search.run(effort);
    (found, search.steps)
}

fn mates(board: &Board, piece: usize) -> Vec<Mate> {
    let mut mates = Vec::new();
    for (leg, joint) in board.pieces[piece].joints.iter().enumerate() {
        let Some(joint) = joint else { continue };
        for (other, by) in &board.joints[*joint].legs {
            if *other != piece {
                mates.push((leg, *other, *by));
            }
        }
    }
    mates
}

/// How many legs a part has at most.
const LEGS: usize = 16;

fn on(board: &Board, piece: usize) -> Vec<Vec<usize>> {
    let mut on = vec![Vec::new(); crate::place::STRIPS * LEGS];
    for (n, choice) in board.pieces[piece].choices.iter().enumerate() {
        for (leg, strip) in choice.strips.iter().enumerate() {
            if let Some(all) = on.get_mut(strip.saturating_mul(LEGS).saturating_add(leg)) {
                all.push(n);
            }
        }
    }
    on
}

impl Search<'_> {
    fn run(&mut self, effort: Effort) -> Vec<Found> {
        self.greedy();
        let start = (self.board.total, self.board.at.clone());
        let mut all = Vec::new();
        for _ in 0..effort.rounds {
            self.board.set(&start.1, self.moving);
            let mut best = start.clone();
            let mut warmth = WARM;
            for n in 0..effort.tries {
                if n % (effort.tries / COOLINGS).max(1) == 0 && n > 0 {
                    warmth = warmth * COOLER / 1_000;
                }
                self.steps += 1;
                let Some(moves) = self.think() else { continue };
                let dice = &mut self.dice;
                let kept = self.board.attempt(&moves, || dice.limit(warmth));
                if kept.is_some() && self.board.total < best.0 {
                    best = (self.board.total, self.board.at.clone());
                }
            }
            all.push(best);
        }
        all.sort_unstable();
        for one in &mut all {
            self.board.set(&one.1, self.moving);
            self.descend(effort.most);
            *one = (self.board.total, self.board.at.clone());
        }
        all.sort_unstable();
        all.dedup();
        if let Some((_, best)) = all.first() {
            self.board.set(best, self.moving);
        }
        all
    }

    /// One part after another, those with more legs and more to do with what
    /// is there first.
    fn greedy(&mut self) {
        let mut left = self.moving.to_vec();
        let mut there: Vec<usize> = (0..self.board.at.len())
            .filter(|piece| !left.contains(piece))
            .collect();
        while !left.is_empty() {
            let weigh = |piece: &usize| {
                let own = &self.board.pieces[*piece].joints;
                let joined = own.iter().flatten().filter(|joint| {
                    let legs = &self.board.joints[**joint].legs;
                    legs.iter().any(|(other, _)| there.contains(other))
                });
                let worth = joined.map(|joint| match self.board.joints[*joint].kind {
                    NetKind::Signal => 50,
                    _ => 1,
                });
                worth.sum::<usize>() + 3 * own.len()
            };
            // The first of the best ones.
            let best = left.iter().map(weigh).max();
            let next = left.iter().position(|piece| Some(weigh(piece)) == best);
            let piece = left.remove(next.unwrap_or(0));
            if let Some(choice) = self.best_of(piece, i64::MAX) {
                self.board.attempt(&[(piece, choice)], || i64::MAX);
            }
            there.push(piece);
        }
    }

    /// The best place for a piece with all others where they are, if one adds
    /// no more than that to the total.
    fn best_of(&mut self, piece: usize, mut most: i64) -> Option<usize> {
        let mut best = None;
        for choice in 0..self.board.pieces[piece].choices.len() {
            if self.board.at[piece] == Some(choice) {
                continue;
            }
            self.steps += 1;
            if let Some(change) = self.board.attempt(&[(piece, choice)], || most) {
                self.board.undo();
                best = Some(choice);
                // The next one has to be better than this.
                most = change - 1;
            }
        }
        best
    }

    /// Moves one part at a time for as long as it helps, up to so many steps.
    fn descend(&mut self, most: usize) {
        let mut helped = true;
        while helped {
            helped = false;
            for piece in self.moving {
                if self.steps > most {
                    return;
                }
                if let Some(choice) = self.best_of(*piece, -1) {
                    self.board.attempt(&[(*piece, choice)], || i64::MAX);
                    helped = true;
                }
            }
        }
    }

    /// Something to try.
    fn think(&mut self) -> Option<Vec<(usize, usize)>> {
        let way = self.dice.throw(100);
        let piece = *self.moving.get(self.dice.throw(self.moving.len()))?;
        match way {
            0..45 => self.one(piece, way < 30),
            45..70 => self.two(piece),
            70..80 => self.slide(),
            80..90 => self.together(piece),
            _ => self.swap(piece),
        }
    }

    /// A choice of a piece that puts a leg on the strip where a mate is.
    fn beside(&mut self, piece: usize, (leg, other, by): Mate) -> Option<usize> {
        let strip = *self.board.choice(other)?.strips.get(by)?;
        self.on_strip(piece, leg, strip)
    }

    fn on_strip(&mut self, piece: usize, leg: usize, strip: usize) -> Option<usize> {
        let all = self.on[piece].get(strip.checked_mul(LEGS)?.checked_add(leg)?)?;
        all.get(self.dice.throw(all.len())).copied()
    }

    fn any(&mut self, piece: usize) -> Option<usize> {
        let count = self.board.pieces[piece].choices.len();
        (count > 0).then(|| self.dice.throw(count))
    }

    /// One part anywhere, or on the strip of another it is joined to.
    fn one(&mut self, piece: usize, is_beside: bool) -> Option<Vec<(usize, usize)>> {
        let mate = self.dice.throw(self.mates[piece].len());
        let mate = self.mates[piece].get(mate).filter(|_| is_beside).copied();
        let choice = mate.and_then(|mate| self.beside(piece, mate));
        let choice = choice.or_else(|| self.any(piece))?;
        Some(vec![(piece, choice)])
    }

    /// Whether a mate is one by a net that is not power, and can move.
    fn is_close(&self, piece: usize, (leg, other, _): &Mate) -> bool {
        let joint = self.board.pieces[piece].joints[*leg];
        joint.is_some_and(|joint| !self.board.joints[joint].is_power())
            && self.moving.contains(other)
    }

    /// Two parts that are joined, to somewhere else and on the same strip.
    fn two(&mut self, piece: usize) -> Option<Vec<(usize, usize)>> {
        let close = |mate: &&Mate| self.is_close(piece, mate);
        let close: Vec<Mate> = self.mates[piece].iter().filter(close).copied().collect();
        let (leg, other, by) = *close.get(self.dice.throw(close.len()))?;
        let mut choice = self.any(piece)?;
        let rest = self.mates[piece].iter().filter(|mate| mate.1 != other);
        let rest: Vec<Mate> = rest.copied().collect();
        if let Some(mate) = rest.get(self.dice.throw(rest.len()))
            && self.dice.throw(3) > 0
        {
            choice = self.beside(piece, *mate).unwrap_or(choice);
        }
        let strip = self.board.pieces[piece].choices[choice].strips[leg];
        let beside = self.on_strip(other, by, strip)?;
        Some(vec![(piece, choice), (other, beside)])
    }

    /// The choice of a piece that is so many columns aside.
    fn aside(&self, piece: usize, by: isize) -> Option<usize> {
        let to = self.board.at[piece]?.checked_add_signed(by)?;
        let there = self.board.pieces[piece].choices.get(to)?;
        (there.shape == self.board.choice(piece)?.shape).then_some(to)
    }

    fn all_aside(&self, pieces: &[usize], by: isize) -> Option<Vec<(usize, usize)>> {
        let moves = pieces
            .iter()
            .map(|piece| Some((*piece, self.aside(*piece, by)?)));
        let moves: Vec<_> = moves.collect::<Option<_>>()?;
        (!moves.is_empty()).then_some(moves)
    }

    /// All that is right of a column, a little aside: to open room, or to
    /// close it.
    fn slide(&mut self) -> Option<Vec<(usize, usize)>> {
        let from = self.dice.throw(WIDE);
        let by = [-2, -1, 1, 2][self.dice.throw(4)];
        let is_right = |piece: &usize| {
            let choice = self.board.choice(*piece);
            choice.is_some_and(|choice| choice.holes.iter().all(|hole| hole % WIDE >= from))
        };
        let pieces: Vec<usize> = self.moving.iter().copied().filter(is_right).collect();
        self.all_aside(&pieces, by)
    }

    /// A part and most of those it is joined to, aside.
    fn together(&mut self, piece: usize) -> Option<Vec<(usize, usize)>> {
        let mut pieces = vec![piece];
        for mate in self.mates[piece].clone() {
            let is_new = !pieces.contains(&mate.1) && self.board.at[mate.1].is_some();
            if is_new && self.is_close(piece, &mate) && self.dice.throw(3) > 0 {
                pieces.push(mate.1);
            }
        }
        let far = isize::try_from(1 + self.dice.throw(8)).unwrap_or(1);
        let by = if self.dice.throw(2) == 0 { far } else { -far };
        self.all_aside(&pieces, by)
    }

    /// Two of the same kind, each in the place of the other.
    fn swap(&mut self, piece: usize) -> Option<Vec<(usize, usize)>> {
        let other = *self.moving.get(self.dice.throw(self.moving.len()))?;
        let pieces = &self.board.pieces;
        if other == piece || pieces[piece].sort != pieces[other].sort {
            return None;
        }
        let (own, its) = (self.board.at[piece]?, self.board.at[other]?);
        // Rails are only for some, so not all have the same choices.
        let is_same = pieces[piece].choices.get(its).map(|choice| &choice.holes)
            == pieces[other].choices.get(its).map(|choice| &choice.holes)
            && pieces[piece].choices.get(own).map(|choice| &choice.holes)
                == pieces[other].choices.get(own).map(|choice| &choice.holes);
        is_same.then(|| vec![(piece, its), (other, own)])
    }
}
