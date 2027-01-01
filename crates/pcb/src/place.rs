//! Where each part goes on a board: near what it is joined to, over nothing
//! else, and at the edge when a cable comes to it.
//!
//! All of them start somewhere and are moved about, one at a time: a move that
//! makes it better stays, and one that makes it worse stays now and then, less
//! and less. The same circuit always ends the same.

use crate::shape::{Area, At, Length, MM, mm};

/// What parts are put on: half of the distance between two pins.
pub(crate) const STEP: Length = 12_700;
/// What is left between the rooms of two parts.
const GAP: Length = 5_000;

/// Something to put on a board.
#[derive(Debug, Clone)]
pub(crate) struct Item {
    /// The room it takes around its origin, before it is turned.
    pub(crate) room: Area,
    /// Its pads, each with its net.
    pub(crate) pads: Vec<(At, usize)>,
    /// The side that wants to be at the edge, as the quarters of a turn that
    /// bring it from the right.
    pub(crate) front: Option<u8>,
}

/// Where something is, and how many quarters it is turned to the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Spot {
    /// Where its origin is.
    pub at: At,
    /// Quarters of a turn.
    pub quarters: u8,
}

/// What there is before anything is put.
#[derive(Debug, Clone)]
pub(crate) struct Ground {
    /// The board.
    pub(crate) board: Area,
    /// What is taken.
    pub(crate) taken: Vec<Area>,
    /// Where no pad may be.
    pub(crate) shut: Vec<Area>,
    /// The pads that are there, each with its net.
    pub(crate) pads: Vec<(At, usize)>,
    /// How much a millimeter of each net counts.
    pub(crate) weights: Vec<f64>,
}

/// Numbers that look thrown by dice, and are the same every time.
#[derive(Debug)]
pub(crate) struct Dice(u64);

impl Dice {
    pub(crate) fn new(seed: u32) -> Self {
        Self((u64::from(seed) + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u32::try_from(self.0 >> 32).unwrap_or(0)
    }

    /// From zero to almost one.
    fn part(&mut self) -> f64 {
        f64::from(self.next()) / (f64::from(u32::MAX) + 1.0)
    }

    /// One of the first so many whole numbers.
    fn below(&mut self, count: usize) -> usize {
        let count = u32::try_from(count).unwrap_or(u32::MAX).max(1);
        usize::try_from(self.next() % count).unwrap_or(0)
    }

    fn between(&mut self, from: Length, to: Length) -> Length {
        let part = self.part() * f64::from(to - from);
        from + crate::shape::length(part / f64::from(MM))
    }
}

struct Table<'a> {
    items: &'a [Item],
    ground: &'a Ground,
    spots: Vec<Spot>,
    rooms: Vec<Area>,
    /// The items each net goes to.
    of_net: Vec<Vec<usize>>,
    /// The nets each item is on.
    of_item: Vec<Vec<usize>>,
    /// How long each net is.
    long: Vec<f64>,
    /// What is wrong counts this many times: more and more, as in the end
    /// nothing is worth it.
    press: f64,
}

/// Puts everything on a board. `None` when something is left over something
/// else, or out of it.
pub(crate) fn place(items: &[Item], ground: &Ground, seed: u32) -> Option<Vec<Spot>> {
    let mut dice = Dice::new(seed);
    let mut table = Table::new(items, ground, &mut dice);
    table.settle(&mut dice);
    let is_good = (0..items.len()).all(|n| table.wrong(n, table.spots.get(n).copied()) == 0.0);
    is_good.then_some(table.spots)
}

fn snapped(at: At) -> At {
    let near = |x: Length| (x + STEP / 2).div_euclid(STEP) * STEP;
    At::new(near(at.x), near(at.y))
}

impl Item {
    fn room_at(&self, spot: Spot) -> Area {
        self.room.turned(spot.quarters).moved(spot.at)
    }

    /// Where its origin goes for the middle of its room to be somewhere.
    fn around(&self, middle: At, quarters: u8) -> Spot {
        let own = self.room.turned(quarters).middle();
        let at = snapped(At::new(middle.x - own.x, middle.y - own.y));
        Spot { at, quarters }
    }
}

impl<'a> Table<'a> {
    fn new(items: &'a [Item], ground: &'a Ground, dice: &mut Dice) -> Self {
        let nets = ground.weights.len();
        let mut table = Self {
            items,
            ground,
            spots: Vec::new(),
            rooms: Vec::new(),
            of_net: vec![Vec::new(); nets],
            of_item: Vec::new(),
            long: vec![0.0; nets],
            press: 1.0,
        };
        for (n, item) in items.iter().enumerate() {
            let spot = table.anywhere(item, dice);
            table.rooms.push(item.room_at(spot));
            table.spots.push(spot);
            let mut own: Vec<usize> = item.pads.iter().map(|(_, net)| *net).collect();
            own.sort_unstable();
            own.dedup();
            for net in &own {
                if let Some(all) = table.of_net.get_mut(*net) {
                    all.push(n);
                }
            }
            table.of_item.push(own);
        }
        for net in 0..nets {
            let long = table.measured(net);
            table.long[net] = long;
        }
        table
    }

    fn anywhere(&self, item: &Item, dice: &mut Dice) -> Spot {
        let board = self.ground.board;
        let middle = At::new(
            dice.between(board.from.x, board.to.x),
            dice.between(board.from.y, board.to.y),
        );
        let quarters = u8::try_from(dice.below(4)).unwrap_or(0);
        item.around(middle, quarters)
    }

    /// Half of the way around all the pads of a net, by what it counts.
    fn measured(&self, net: usize) -> f64 {
        let mut all: Option<Area> = None;
        let mut add = |at: At| {
            let point = Area::between(at, at);
            all = Some(all.map_or(point, |all| all.with(point)));
        };
        for (at, _) in self.ground.pads.iter().filter(|(_, own)| *own == net) {
            add(*at);
        }
        for n in &self.of_net[net] {
            let spot = self.spots[*n];
            for (at, _) in self.items[*n].pads.iter().filter(|(_, own)| *own == net) {
                add(at.turned(spot.quarters).plus(spot.at));
            }
        }
        all.map_or(0.0, |all| {
            (mm(all.width()) + mm(all.height())) * self.ground.weights[net]
        })
    }

    /// How much is wrong with where an item is: nothing, for one that may stay
    /// there.
    fn wrong(&self, n: usize, spot: Option<Spot>) -> f64 {
        let (Some(spot), Some(item)) = (spot, self.items.get(n)) else {
            return 0.0;
        };
        let room = item.room_at(spot);
        let over = |other: &Area| {
            let (wide, high) = room.grown(GAP / 2).shared(other.grown(GAP / 2));
            if wide == 0 || high == 0 {
                return 0.0;
            }
            3.0 + 6.0 * mm(wide.min(high))
        };
        let others = self
            .rooms
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != n);
        let mut wrong: f64 = others.map(|(_, other)| over(other)).sum();
        wrong += self.ground.taken.iter().map(over).sum::<f64>();
        let board = self.ground.board;
        let out = (board.from.x - room.from.x).max(0)
            + (board.from.y - room.from.y).max(0)
            + (room.to.x - board.to.x).max(0)
            + (room.to.y - board.to.y).max(0);
        if out > 0 {
            wrong += 5.0 + 10.0 * mm(out);
        }
        for (at, _) in &item.pads {
            let at = at.turned(spot.quarters).plus(spot.at);
            for shut in &self.ground.shut {
                if shut.meets(Area::between(at, at).grown(MM)) {
                    wrong += 8.0;
                }
            }
        }
        wrong
    }

    /// How far what wants to be at the edge is from it.
    fn away(&self, n: usize) -> f64 {
        let (item, spot, room) = (&self.items[n], self.spots[n], self.rooms[n]);
        let Some(front) = item.front else {
            return 0.0;
        };
        let board = self.ground.board;
        let away = match (front + spot.quarters) % 4 {
            0 => board.to.x - room.to.x,
            1 => room.from.y - board.from.y,
            2 => room.from.x - board.from.x,
            _ => board.to.y - room.to.y,
        };
        mm(away.abs()) * 3.0
    }

    /// Moves a few items at once, and answers by how much it got worse.
    fn moved(&mut self, moves: &[(usize, Spot)]) -> f64 {
        let own = |table: &Self| -> f64 {
            let one = |(n, _): &(usize, Spot)| {
                table.press * table.wrong(*n, table.spots.get(*n).copied()) + table.away(*n)
            };
            moves.iter().map(one).sum()
        };
        let mut nets: Vec<usize> = Vec::new();
        for (n, _) in moves {
            nets.extend(&self.of_item[*n]);
        }
        nets.sort_unstable();
        nets.dedup();
        let mut by = -own(self);
        for (n, spot) in moves {
            self.spots[*n] = *spot;
            self.rooms[*n] = self.items[*n].room_at(*spot);
        }
        by += own(self);
        for net in nets {
            let long = self.measured(net);
            by += long - self.long[net];
            self.long[net] = long;
        }
        by
    }

    fn settle(&mut self, dice: &mut Dice) {
        const HOT: f64 = 25.0;
        const COLD: f64 = 0.05;
        let count = self.items.len();
        if count == 0 {
            return;
        }
        let rounds = (count * 2_500).clamp(8_000, 60_000);
        let cooler = (COLD / HOT).powf(1.0 / f64::from(u32::try_from(rounds).unwrap_or(1)));
        let mut heat = HOT;
        for _ in 0..rounds {
            heat *= cooler;
            self.press = 1.0 + 24.0 * (1.0 - heat / HOT).powi(3);
            let n = dice.below(count);
            let was = self.spots[n];
            // The hotter it is, the farther it goes.
            let far = crate::shape::length(1.5 + 30.0 * (heat / HOT).sqrt());
            let mut moves = vec![(n, was)];
            match dice.below(10) {
                0..=5 => {
                    let by = At::new(dice.between(-far, far), dice.between(-far, far));
                    moves[0].1.at = snapped(was.at.plus(by));
                }
                6 | 7 => {
                    let middle = self.rooms[n].middle();
                    let quarters =
                        (was.quarters + 1 + u8::try_from(dice.below(3)).unwrap_or(0)) % 4;
                    moves[0].1 = self.items[n].around(middle, quarters);
                }
                8 => moves[0].1 = self.anywhere(&self.items[n], dice),
                _ => {
                    let other = dice.below(count);
                    if other != n {
                        let (one, two) = (self.rooms[n].middle(), self.rooms[other].middle());
                        let turned = self.spots[other].quarters;
                        moves[0].1 = self.items[n].around(two, was.quarters);
                        moves.push((other, self.items[other].around(one, turned)));
                    }
                }
            }
            let back: Vec<(usize, Spot)> =
                moves.iter().map(|(n, _)| (*n, self.spots[*n])).collect();
            let by = self.moved(&moves);
            if by > 0.0 && dice.part() >= (-by / heat).exp() {
                self.moved(&back);
            }
        }
    }
}

/// Puts everything in rows at the right of what is there, over nothing: for
/// what fits on no board that is routed. Answers how far they go, too.
pub(crate) fn rows(items: &[Item], ground: &Ground) -> (Vec<Spot>, Area) {
    let mut all = ground.board;
    let from = At::new(ground.board.to.x + 5 * MM, ground.board.from.y + 5 * MM);
    let most = 100 * MM;
    let (mut at, mut wide) = (from, 0);
    let mut spots = Vec::new();
    for item in items {
        let room = item.room.grown(MM);
        if at.y > from.y && at.y + room.height() > from.y + most {
            at = At::new(at.x + wide, from.y);
            wide = 0;
        }
        let own = At::new(at.x - room.from.x, at.y - room.from.y);
        let spot = Spot {
            at: At::new(snapped(own).x + STEP, snapped(own).y + STEP),
            quarters: 0,
        };
        all = all.with(item.room_at(spot).grown(2 * MM));
        at.y += room.height() + 2 * STEP;
        wide = wide.max(room.width() + 2 * STEP);
        spots.push(spot);
    }
    (spots, all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: Length, y: Length) -> At {
        At::new(x * STEP, y * STEP)
    }

    /// A part of two pads on two nets.
    fn small(one: usize, other: usize) -> Item {
        Item {
            room: Area::between(at(-1, -1), at(5, 1)),
            pads: vec![(at(0, 0), one), (at(4, 0), other)],
            front: None,
        }
    }

    fn ground(wide: Length, high: Length) -> Ground {
        Ground {
            board: Area::between(at(0, 0), at(wide, high)),
            taken: vec![Area::between(at(0, 0), at(wide, 3))],
            shut: vec![Area::between(at(0, 3), at(8, 10))],
            pads: vec![(at(1, 1), 0), (at(9, 1), 1)],
            weights: vec![1.0; 4],
        }
    }

    #[test]
    fn everything_has_a_place_of_its_own() {
        let mut items = vec![small(0, 2), small(2, 3), small(3, 1), small(1, 0)];
        items[3].front = Some(0);
        let ground = ground(30, 24);
        for seed in 0..5 {
            let spots = place(&items, &ground, seed).unwrap();
            let rooms = items
                .iter()
                .zip(&spots)
                .map(|(item, spot)| item.room_at(*spot));
            let rooms: Vec<Area> = rooms.collect();
            for (n, room) in rooms.iter().enumerate() {
                assert!(ground.board.holds(*room));
                assert!(!room.meets(ground.taken[0]));
                assert!(rooms[..n].iter().all(|other| !room.meets(*other)));
            }
            for (item, spot) in items.iter().zip(&spots) {
                for (pad, _) in &item.pads {
                    let pad = pad.turned(spot.quarters).plus(spot.at);
                    assert!(!ground.shut[0].meets(Area::between(pad, pad).grown(1)));
                }
            }
            // The one with a cable looks out of the board, from its edge.
            let (room, turned) = (rooms[3], spots[3].quarters);
            let away = [
                ground.board.to.x - room.to.x,
                room.from.y,
                room.from.x,
                ground.board.to.y - room.to.y,
            ];
            assert!(away[usize::from(turned)] <= 2 * STEP, "{away:?} {turned}");
            assert_eq!(place(&items, &ground, seed), Some(spots));
        }
    }

    /// What wants to be at an edge that is taken stays where there is room.
    #[test]
    fn a_large_part_is_not_over_the_pins_to_be_at_the_edge() {
        let mut large = small(0, 1);
        large.room = Area::between(at(-7, -2), at(11, 6));
        large.front = Some(3);
        let items = vec![large, small(1, 2), small(2, 3)];
        let mut ground = ground(28, 22);
        ground.shut.clear();
        ground.taken.push(Area::between(at(0, 20), at(28, 22)));
        for seed in 0..5 {
            assert!(place(&items, &ground, seed).is_some(), "{seed}");
        }
    }

    #[test]
    fn what_does_not_fit_is_said_and_goes_in_rows() {
        let items = vec![small(0, 1); 12];
        let ground = ground(12, 8);
        assert_eq!(place(&items, &ground, 0), None);
        let (spots, all) = rows(&items, &ground);
        let rooms = items
            .iter()
            .zip(&spots)
            .map(|(item, spot)| item.room_at(*spot));
        let rooms: Vec<Area> = rooms.collect();
        for (n, room) in rooms.iter().enumerate() {
            assert!(all.holds(*room) && !room.meets(ground.board));
            assert!(rooms[..n].iter().all(|other| !room.meets(*other)));
        }
    }
}
