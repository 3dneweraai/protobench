//! Where what is measured can be written: beside the wire or the part it is
//! of, and over nothing.

use std::collections::BTreeSet;

use crate::{
    Area, Pin, PinOf, Point, Schematic, Symbol, What,
    size::{PIN, width},
};

/// How high the letters of a note are.
pub const NOTE: f64 = 0.95;
/// How high the room of one is.
const HIGH: f64 = 1.1;
/// The widest there are.
pub(crate) const VOLTS: &str = "-0.00 V";
const AMPERES: &str = "00.0 mA";
/// How much a wire takes to each side of its line.
const CLEAR: f64 = 0.12;

/// Where there is room for a note. What has none around it is not here.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Notes {
    /// For the voltage of a net that has wires: which net, and where.
    pub nets: Vec<(usize, Area)>,
    /// For the current of a part: its index, and where.
    pub parts: Vec<(usize, Area)>,
}

impl Schematic {
    /// Finds room for the voltage of each net and the current of each part.
    pub fn notes(&self) -> Notes {
        let rooms = self.symbols.iter().flat_map(|symbol| &symbol.room);
        let flags = self.flags.iter().map(|flag| &flag.area);
        let mut taken: Vec<Area> = rooms.chain(flags).copied().collect();
        for (_, points) in self.lines() {
            taken.extend(points.array_windows().map(|[one, other]| {
                let line = Area::between(*one, *other);
                Area {
                    from: Point::new(line.from.x - CLEAR, line.from.y - CLEAR),
                    to: Point::new(line.to.x + CLEAR, line.to.y + CLEAR),
                }
            }));
        }
        let mut notes = Notes::default();
        let around = around_a_point();
        let nets: BTreeSet<usize> = self.wires.iter().map(|wire| wire.net).collect();
        for net in nets {
            let inside = || self.beside_pin(net);
            let beside = || self.beside_net(net, &around, &taken);
            if let Some(area) = inside().or_else(beside) {
                taken.push(area);
                notes.nets.push((net, area));
            }
        }
        for symbol in &self.symbols {
            if let What::Part(part) = symbol.what
                && let Some(area) = beside_part(symbol, &taken)
            {
                taken.push(area);
                notes.parts.push((part, area));
            }
        }
        notes
    }

    /// The room beside the name of the pin of the board a net has, inside the
    /// board.
    fn beside_pin(&self, net: usize) -> Option<Area> {
        let mut symbols = self.symbols.iter();
        let board = symbols.find(|symbol| symbol.what == What::Board)?;
        let body = *board.room.first()?;
        let on = |pin: &Pin| match pin.of {
            PinOf::Board(terminal) if pin.net == net => {
                let name = width(&terminal.to_string(), PIN);
                let far = 0.9 + name + width(VOLTS, NOTE) / 2.0;
                if pin.at.x < body.from.x {
                    Some(Point::new(body.from.x + far, pin.at.y))
                } else if pin.at.x > body.to.x {
                    Some(Point::new(body.to.x - far, pin.at.y))
                } else {
                    None
                }
            }
            _ => None,
        };
        let middle = board.pins.iter().find_map(on)?;
        Some(note(middle, width(VOLTS, NOTE)))
    }

    /// The nearest room to any wire of a net, or to a leg on it, where no
    /// other net is nearer.
    fn beside_net(&self, net: usize, around: &[(f64, f64)], taken: &[Area]) -> Option<Area> {
        let mut from: Vec<Point> = Vec::new();
        // The wires come first.
        for (_, points) in self.lines().filter(|(of, _)| *of == net) {
            let middle = |[one, other]: &[Point; 2]| {
                Point::new(f64::midpoint(one.x, other.x), f64::midpoint(one.y, other.y))
            };
            from.extend(points.array_windows().map(middle));
            from.extend(points);
        }
        let wide = width(VOLTS, NOTE);
        around.iter().find_map(|(x, y)| {
            from.iter().find_map(|at| {
                let middle = Point::new(at.x + x, at.y + y);
                let area = note(middle, wide);
                let is_own = || self.nearest(middle).is_some_and(|(near, _)| near == net);
                (is_free(area, taken) && is_own()).then_some(area)
            })
        })
    }
}

/// The room of a note around its middle.
fn note(middle: Point, wide: f64) -> Area {
    Area {
        from: Point::new(middle.x - wide / 2.0, middle.y - HIGH / 2.0),
        to: Point::new(middle.x + wide / 2.0, middle.y + HIGH / 2.0),
    }
}

fn is_free(area: Area, taken: &[Area]) -> bool {
    !taken.iter().any(|other| area.meets(*other))
}

/// Every place a note of a point may be at, from the point to the middle of the
/// note: near it, and over it or under it before at its side.
fn around_a_point() -> Vec<(f64, f64)> {
    let wide = width(VOLTS, NOTE);
    let mut all: Vec<(f64, (f64, f64))> = Vec::new();
    for down in -12..=12_i32 {
        for along in -16..=16_i32 {
            let (x, y) = (f64::from(along) * 0.25, f64::from(down) * 0.2);
            let gap = (x.abs() - wide / 2.0).max(0.0);
            let gap = gap.hypot((y.abs() - HIGH / 2.0).max(0.0));
            if (0.1..2.0).contains(&gap) {
                all.push((gap + 0.08 * x.abs(), (x, y)));
            }
        }
    }
    all.sort_by(|one, other| one.0.total_cmp(&other.0));
    all.into_iter().map(|(_, offset)| offset).collect()
}

/// The nearest room to the body of a part: under it, over it, and then at its
/// sides.
fn beside_part(symbol: &Symbol, taken: &[Area]) -> Option<Area> {
    let body = *symbol.room.first()?;
    let wide = width(AMPERES, NOTE);
    let middle = Point::new(
        f64::midpoint(body.from.x, body.to.x),
        f64::midpoint(body.from.y, body.to.y),
    );
    for gap in [0.1, 0.4, 0.8, 1.3] {
        let sides = [
            (Point::new(middle.x, body.to.y + gap + HIGH / 2.0), true),
            (Point::new(middle.x, body.from.y - gap - HIGH / 2.0), true),
            (Point::new(body.to.x + gap + wide / 2.0, middle.y), false),
            (Point::new(body.from.x - gap - wide / 2.0, middle.y), false),
        ];
        for slide in [0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0] {
            for (at, is_flat) in sides {
                let long = if is_flat { body.width() } else { body.height() };
                if slide > long / 2.0 {
                    continue;
                }
                for slide in [slide, -slide] {
                    let at = if is_flat {
                        Point::new(at.x + slide, at.y)
                    } else {
                        Point::new(at.x, at.y + slide)
                    };
                    let area = note(at, wide);
                    if is_free(area, taken) {
                        return Some(area);
                    }
                }
            }
        }
    }
    None
}
