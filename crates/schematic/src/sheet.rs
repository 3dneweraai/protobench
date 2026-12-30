//! The board, the clusters around it, and every symbol where it goes.

use std::collections::BTreeMap;

use protobench_project::{Kind, Terminal};

use crate::{
    Anchor, Area, Fill, Flag, Pin, PinOf, Point, Schematic, Sign, Symbol, Text, Tone, What, Wire,
    cluster::{Block, BoardPin, Cluster, Form, GAP, Hung, RELAY_LABEL, Reach},
    draft::{Draft, Line},
    look::{self, Look, Outline},
    notes::{NOTE, VOLTS},
    route::Routed,
    size::{LABEL, LINE, PIN, Spot, count, down, point, up, width},
    symbols::{self, Pen},
};

/// Everything that has a place, before there are wires.
#[derive(Debug)]
pub(crate) struct Sheet {
    pub(crate) symbols: Vec<Symbol>,
    pub(crate) flags: Vec<Flag>,
    /// The pins wires go to.
    pub(crate) wired: Vec<Wired>,
    /// The wires there are already: from a pin to a sign that is not at it.
    pub(crate) stubs: Vec<Wire>,
}

/// A pin a wire goes to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wired {
    pub(crate) net: usize,
    pub(crate) at: Spot,
    /// Which way it faces: no wire comes to it from behind.
    pub(crate) face: Spot,
}

/// How large the name of the board is.
const TITLE: f64 = 1.5;

/// A cluster, and how far down it is.
type Placed<'a> = (Cluster<'a>, i32);

impl Sheet {
    pub(crate) fn new(draft: &Draft) -> Self {
        let (left, right, free) = gather(draft);
        let (left, right) = (pile(draft, left), pile(draft, right));
        let mut sheet = Self {
            symbols: Vec::new(),
            flags: Vec::new(),
            wired: Vec::new(),
            stubs: Vec::new(),
        };
        // The ends of the pins of the board, on each side, or of what stands
        // for them.
        let (board, ends) = match draft.look {
            Look::Own => {
                let board = sheet.board(draft, &left, &right);
                (board, (down(board.from.x) - 1, up(board.to.x) + 1))
            }
            Look::Kicad { board, .. } => sheet.fixed_board(draft, board, &left, &right),
        };
        let mut bottom = up(board.to.y) + 4;
        let mut sides = (ends.0, ends.1);
        for (pile, end, way) in [(&left, ends.0, -1), (&right, ends.1, 1)] {
            for (cluster, drop) in pile {
                sheet.lay(draft, cluster, end, *drop, way);
                bottom = bottom.max(cluster.bottom + drop);
                sides.0 = sides.0.min(end + way * cluster.wide);
                sides.1 = sides.1.max(end + way * cluster.wide);
            }
        }
        // What has no pin of the board goes under it all, in lines.
        let least = match draft.look {
            Look::Own => 50,
            // The board is narrow there, and high, and sheets lie.
            Look::Kicad { .. } => 130,
        };
        let wide = (sides.1 - sides.0).max(least);
        if let Look::Kicad { .. } = draft.look {
            sides.0 = i32::midpoint(sides.0, sides.1) - wide / 2;
        }
        let (mut x, mut y, mut high) = (sides.0, bottom + 2, 0);
        for parts in free {
            let cluster = Cluster::new(draft, &parts, Vec::new());
            if x > sides.0 && x + cluster.wide > sides.0 + wide {
                (x, y, high) = (sides.0, y + high + 2, 0);
            }
            sheet.lay(draft, &cluster, x, y - cluster.top, 1);
            x += cluster.wide + 3;
            high = high.max(cluster.bottom - cluster.top);
        }
        sheet
    }

    /// The drawing, with its wires.
    pub(crate) fn finish(self, routed: Routed) -> Schematic {
        let symbols = self.symbols.iter().map(|symbol| symbol.area);
        let mut area = symbols
            .chain(self.flags.iter().map(|flag| flag.area))
            .reduce(Area::with)
            .unwrap_or_default();
        let mut wires = routed.wires;
        wires.extend(self.stubs);
        for at in wires.iter().flat_map(|wire| &wire.points) {
            area = area.with(Area::between(*at, *at));
        }
        Schematic {
            symbols: self.symbols,
            flags: self.flags,
            wires,
            dots: routed.dots,
            area,
        }
    }

    /// Draws the board, high enough for the pins of what is on both sides.
    fn board(&mut self, draft: &Draft, left: &[Placed], right: &[Placed]) -> Area {
        let rows = |pile: &[Placed]| -> Vec<(BoardPin, i32)> {
            let each = pile.iter().flat_map(|(cluster, drop)| {
                let rows = cluster.rows.iter().map(move |row| row + drop);
                cluster.pins.iter().copied().zip(rows)
            });
            each.collect()
        };
        let sides = [rows(left), rows(right)];
        let supply = |terminal| Some((terminal, draft.netlist.of_terminal(terminal)?));
        let five = supply(Terminal::Five);
        let ground = supply(Terminal::Ground);
        let all = || sides.iter().flatten().map(|(_, row)| *row);
        let top = all().min().unwrap_or(0) - 3 - i32::from(five.is_some());
        let bottom = all().max().unwrap_or(0) + 3 + i32::from(ground.is_some());
        let bottom = bottom.max(top + 10);
        let pins = sides.iter().flatten().map(|(pin, _)| pin.terminal);
        let name = pins.map(|terminal| width(&terminal.to_string(), PIN));
        // As wide with one pin as with all, or a wire more would move the
        // rest. Beside the name of each there is room for its voltage.
        let name = name.fold(width("D13", PIN), f64::max);
        let side = name + width(VOLTS, NOTE) + 1.3;
        let wide = up(width("Arduino", TITLE) + 2.0 * side);

        let mut maker = SymbolMaker::new(What::Board);
        let body = Area::between(point((0, top)), point((wide, bottom)));
        maker.block(body, Fill::Board);
        for (line, under) in [("Arduino", -0.9), ("Uno", 0.9)] {
            let at = Point::new(
                body.width() / 2.0,
                f64::midpoint(body.from.y, body.to.y) + under,
            );
            maker.write(at, Anchor::Middle, TITLE, Tone::Strong, line);
        }
        for (side, edge, way) in [(&sides[0], 0, -1), (&sides[1], wide, 1)] {
            for (pin, row) in side {
                let (of, name) = (PinOf::Board(pin.terminal), pin.terminal.to_string());
                let sign = draft.sign(pin.net);
                maker.pin(of, &name, pin.net, (edge, *row), (way, 0));
                self.end(draft, sign, pin.net, (edge + way, *row), (way, 0));
            }
        }
        for (pin, edge, way) in [(five, top, -1), (ground, bottom, 1)] {
            let Some((terminal, net)) = pin else {
                continue;
            };
            let at = (wide / 2, edge);
            maker.pin(
                PinOf::Board(terminal),
                &terminal.to_string(),
                net,
                at,
                (0, way),
            );
            self.end(draft, draft.sign(net), net, (at.0, at.1 + way), (0, way));
        }
        self.symbols.push(maker.finish());
        body
    }

    /// Draws a board whose pins are where they are, whatever is on its sides:
    /// each is told by name, there and where the wire of it starts. Answers
    /// what it takes, and where those wires start on each side.
    fn fixed_board(
        &mut self,
        draft: &Draft,
        outline: &Outline,
        left: &[Placed],
        right: &[Placed],
    ) -> (Area, (i32, i32)) {
        let all = || left.iter().chain(right);
        let top = all().map(|(cluster, drop)| cluster.top + drop).min();
        let bottom = all().map(|(cluster, drop)| cluster.bottom + drop).max();
        let middle = i32::midpoint(top.unwrap_or(0), bottom.unwrap_or(0));
        let net = |terminal| draft.netlist.of_terminal(terminal);

        let mut maker = SymbolMaker::new(What::Board);
        let at = point((0, middle));
        let body = look::moved(outline.body, at);
        maker.room.push(body);
        let mut widest = draft.width("D13", PIN);
        let mut furthest = up(outline.body.to.x);
        // How far out of its pins what is beside them goes.
        let mut out = widest + 0.6;
        for tip in &outline.tips {
            let end = (tip.at.0, tip.at.1 + middle);
            furthest = furthest.max(tip.at.0.abs());
            let terminal = match tip.of {
                Some(PinOf::Board(terminal)) => Some(terminal),
                _ => None,
            };
            let own = terminal.and_then(|terminal| Some((terminal, net(terminal)?)));
            let Some((terminal, net)) = own else {
                self.end(draft, Some(Sign::Open), 0, end, tip.face);
                continue;
            };
            if look::is_ground_again(terminal) {
                // It is joined to the first of them there.
                continue;
            }
            maker.point_at(PinOf::Board(terminal), net, end);
            let sign = draft.sign(net).unwrap_or(Sign::Name);
            if sign == Sign::Name {
                widest = widest.max(draft.width(draft.name(net), PIN));
            }
            let under = match outline.under(tip) {
                Some(PinOf::Board(terminal)) => draft.netlist.of_terminal(terminal),
                _ => None,
            };
            let stub = under.map_or(0, |under| {
                let own = draft.sign(under).unwrap_or(Sign::Name);
                look::stub(Some(sign), Some(own), draft.name(under))
            });
            if tip.face.1 == 0 {
                out = out.max(f64::from(stub) + look::beside(Some(sign), draft.name(net)));
            }
            let end = self.stub(net, end, tip.face, stub);
            self.end(draft, Some(sign), net, end, tip.face);
        }
        let names = furthest + up(out);
        // No wire goes by among all that is around it.
        let all = Area {
            from: point((-names, down(body.from.y) - 6)),
            to: point((names, up(body.to.y) + 8)),
        };
        maker.room.push(all);
        let label = look::BOARD.map(|line| (line.to_owned(), Tone::Strong));
        let y = body.from.y - 0.3 - LINE * f64::from(count(label.len())) / 2.0;
        maker.beside(draft, &label, at.x + 7.0, y);
        self.symbols.push(maker.finish());

        let half = (names + up(widest + 0.6) + 2).max(24);
        for (pile, end, way) in [(left, -half, -1), (right, half, 1)] {
            for (cluster, drop) in pile {
                for (pin, row) in cluster.pins.iter().zip(&cluster.rows) {
                    let at = (end, row + drop);
                    self.end(draft, Some(Sign::Name), pin.net, at, (-way, 0));
                    self.end(draft, None, pin.net, at, (way, 0));
                }
            }
        }
        (all, (-half, half))
    }

    /// Puts what is at the end of a pin: a sign, or the wire that will come.
    fn end(&mut self, draft: &Draft, sign: Option<Sign>, net: usize, at: Spot, face: Spot) {
        if let Some(sign) = sign {
            let name = draft.name(net);
            let flag = match draft.look {
                Look::Own => symbols::flag,
                Look::Kicad { .. } => look::flag,
            };
            self.flags.push(flag(sign, net, name, at, face));
        } else {
            self.wired.push(Wired { net, at, face });
        }
    }

    /// Draws the wire from a pin to a sign that is some way out of it, and
    /// answers where the sign is.
    fn stub(&mut self, net: usize, at: Spot, face: Spot, long: i32) -> Spot {
        let end = (at.0 + face.0 * long, at.1 + face.1 * long);
        if long > 0 {
            let points = vec![point(at), point(end)];
            self.stubs.push(Wire { net, points });
        }
        end
    }

    /// Draws a cluster from `x` outwards: to the right when `way` is 1, and to
    /// the left when it is -1.
    fn lay(&mut self, draft: &Draft, cluster: &Cluster, x: i32, drop: i32, way: i32) {
        for (node, start) in cluster.nodes() {
            let place = Place {
                x: x + way * start,
                y: node.y + drop,
                drop,
                way,
            };
            match &node.form {
                Form::Passing => {}
                Form::Lying {
                    part,
                    first,
                    before,
                    lift,
                } => {
                    let near = place.at(*before, 0);
                    let far = place.at(before + draft.long(*part), 0);
                    let ends = if *first == 0 {
                        [near, far]
                    } else {
                        [far, near]
                    };
                    let mut maker = self.plain(draft, *part, ends);
                    let middle = f64::midpoint(f64::from(near.0), f64::from(far.0));
                    maker.over(draft, draft.label_over(*part), middle, place.y, *lift);
                    self.symbols.push(maker.finish());
                }
                Form::Standing { part, low } => {
                    let before = draft.before(*part);
                    let along = if way > 0 { before } else { node.wide - before };
                    self.stand(draft, (*part, *low), place.at(along, 0), -1);
                    let net = draft.ends(*part)[*low].net;
                    let sign = draft.sign(net);
                    self.end(draft, sign, net, place.at(along, 0), (0, 1));
                }
                Form::Hanging(columns) => {
                    for (along, pair) in columns {
                        let along = if way > 0 { *along } else { node.wide - along };
                        for (hung, side) in pair.iter().zip([-1, 1]) {
                            if let Some(hung) = hung {
                                let at = place.at(along, 0);
                                self.stand(draft, *hung, at, side);
                                let net = draft.ends(hung.0)[hung.1].net;
                                let face = (0, -side);
                                self.wired.push(Wired { net, at, face });
                            }
                        }
                    }
                }
                Form::Rigid {
                    part,
                    legs,
                    before,
                    lift,
                } => {
                    let place = Place {
                        x: place.x + way * before,
                        ..place
                    };
                    self.rigid(draft, *part, legs, *lift, place);
                }
                Form::Block(block) => self.block(draft, block, place),
                Form::Drawn {
                    part,
                    outline,
                    before,
                    label,
                } => {
                    let place = Place {
                        x: place.x + way * before,
                        ..place
                    };
                    self.drawn(draft, *part, outline, *label, place);
                }
            }
        }
    }

    /// Draws a part of two legs between two points, with no name yet.
    fn plain(&mut self, draft: &Draft, part: usize, ends: [Spot; 2]) -> SymbolMaker {
        let kind = draft.kinds[part];
        let mut maker = SymbolMaker::new(What::Part(part));
        let legs = [0, 1].map(|leg| draft.ends(part)[leg]);
        let [one, other] = ends.map(point);
        let is_lying = ends[0].1 == ends[1].1;
        let (over, under) = if let Some(outline) = draft.outline(part) {
            maker.room.push(outline.between(ends));
            // Between its body and its legs there is only their line.
            (0.0, 0.0)
        } else {
            symbols::plain(kind, ends, legs.map(|end| end.net), &mut maker.pen);
            draft.girth(part, is_lying)
        };
        let area = Area::between(one, other);
        let area = if is_lying {
            Area {
                from: Point::new(area.from.x + 1.0, area.from.y - over),
                to: Point::new(area.to.x - 1.0, area.to.y + under),
            }
        } else {
            Area {
                from: Point::new(area.from.x - over, area.from.y + 1.0),
                to: Point::new(area.to.x + under, area.to.y - 1.0),
            }
        };
        maker.room.push(area);
        if kind == Kind::Motor && draft.outline(part).is_none() {
            let at = Point::new(f64::midpoint(one.x, other.x), f64::midpoint(one.y, other.y));
            maker.write(at, Anchor::Middle, TITLE, Tone::Strong, "M");
        }
        for (leg, end) in legs.into_iter().enumerate() {
            maker.point_at(PinOf::Leg(leg), end.net, ends[leg]);
            if is_lying {
                let face = ((ends[leg].0 - ends[1 - leg].0).signum(), 0);
                self.end(draft, end.sign, end.net, ends[leg], face);
            }
        }
        maker
    }

    /// Draws a part that stands on the end it hangs by: over it when `side`
    /// is -1, and under it when it is 1. What is at that end is not drawn.
    fn stand(&mut self, draft: &Draft, (part, leg): Hung, at: Spot, side: i32) {
        let far = (at.0, at.1 + side * draft.long(part));
        let ends = if leg == 0 { [at, far] } else { [far, at] };
        let mut maker = self.plain(draft, part, ends);
        let x = f64::from(at.0) + draft.aside(part);
        let y = f64::midpoint(f64::from(at.1), f64::from(far.1));
        maker.beside(draft, draft.label(part), x, y);
        self.symbols.push(maker.finish());
        let end = draft.ends(part)[1 - leg];
        let far = self.stub(end.net, far, (0, side), draft.past(part, end));
        self.end(draft, end.sign, end.net, far, (0, side));
    }

    /// Draws a symbol whose legs are always at the same place.
    fn rigid(&mut self, draft: &Draft, part: usize, legs: &[Reach], lift: f64, place: Place) {
        let mut maker = SymbolMaker::new(What::Part(part));
        let ends = draft.ends(part);
        let at = place.at(0, 0);
        let along = f64::from(place.way);
        let nets: Vec<usize> = legs.iter().map(|reach| ends[reach.leg].net).collect();
        let side = |x: f64| f64::from(at.0) + along * x;
        let wide = draft.label_width(part);
        // What is written reads to the right, on whichever side it is.
        let words = |x: f64| side(x) - if place.way > 0 { 0.0 } else { wide };
        let y = f64::from(at.1);
        match (draft.kinds[part], &nets[..]) {
            (Kind::Relay, &[high, low, common, first, second]) => {
                let is_down = legs[2].face.1 > 0;
                // The third leg of a relay is the one it rests on.
                let rests = if legs[3].leg == 2 { -1.0 } else { 1.0 };
                let nets = [high, low, common, first, second];
                maker.pen.strokes = symbols::relay(at, along, nets, is_down, rests);
                let body = [
                    Point::new(side(0.0), y - 3.0),
                    Point::new(side(8.0), y + 3.0),
                ];
                maker.room.push(Area::between(body[0], body[1]));
                for (reach, y) in [(legs[3], y - 1.2), (legs[4], y + 1.2)] {
                    let name = draft.kinds[part].legs()[reach.leg];
                    let at = Point::new(side(7.3), y);
                    maker.write(at, Anchor::Middle, 0.8, Tone::Plain, name);
                }
                let half = LINE / 2.0 * f64::from(count(draft.label(part).len()));
                let label = draft.label(part);
                maker.beside(draft, label, words(RELAY_LABEL), y - lift - half);
            }
            (kind, &[near, high, low]) => {
                let nets = [near, high, low];
                let is_transistor = kind == Kind::Transistor;
                maker.pen.strokes = if is_transistor {
                    symbols::transistor(at, along, nets)
                } else {
                    symbols::potentiometer(at, along, nets)
                };
                let body = [
                    Point::new(side(1.0), y - 2.0),
                    Point::new(side(4.0), y + 2.0),
                ];
                maker.room.push(Area::between(body[0], body[1]));
                let far = if is_transistor { 4.6 } else { 4.4 };
                maker.beside(draft, draft.label(part), words(far), y);
            }
            _ => {}
        }
        for reach in legs {
            let (net, at) = (ends[reach.leg].net, place.at(reach.at.0, reach.at.1));
            let face = (reach.face.0 * place.way, reach.face.1);
            maker.point_at(PinOf::Leg(reach.leg), net, at);
            self.end(draft, ends[reach.leg].sign, net, at, face);
        }
        self.symbols.push(maker.finish());
    }

    /// Draws a symbol of KiCad, as wide as it is and with its pins where they
    /// are.
    fn drawn(&mut self, draft: &Draft, part: usize, outline: &Outline, label: Point, place: Place) {
        let mut maker = SymbolMaker::new(What::Part(part));
        let ends = draft.ends(part);
        let at = point(place.at(0, 0));
        let along = f64::from(place.way);
        let on = |area: Area| {
            let side = |x: f64| at.x + along * x;
            Area::between(
                Point::new(side(area.from.x), at.y + area.from.y),
                Point::new(side(area.to.x), at.y + area.to.y),
            )
        };
        maker.room.push(on(outline.body));
        maker.room.extend(outline.stems().map(on));
        // What is written reads to the right, on whichever side it is.
        let wide = draft.label_width(part);
        let x = at.x + along * label.x - if place.way > 0 { 0.0 } else { wide };
        maker.beside(draft, draft.label(part), x, at.y + label.y);
        for tip in &outline.tips {
            let Some(PinOf::Leg(leg)) = tip.of else {
                continue;
            };
            let (end, at) = (ends[leg], place.at(tip.at.0, tip.at.1));
            let face = (tip.face.0 * place.way, tip.face.1);
            maker.point_at(PinOf::Leg(leg), end.net, at);
            let sign = self.stub(end.net, at, face, draft.stub(part, outline, tip));
            if sign != at {
                maker.room.push(Area::between(point(at), point(sign)));
            }
            self.end(draft, end.sign, end.net, sign, face);
        }
        self.symbols.push(maker.finish());
    }

    /// Draws a box with its pins around it.
    fn block(&mut self, draft: &Draft, block: &Block, place: Place) {
        let part = block.part;
        let names = draft.kinds[part].legs();
        let ends = draft.ends(part);
        let mut maker = SymbolMaker::new(What::Part(part));
        let top = block.top + place.drop;
        let bottom = block.bottom + place.drop;
        let near = place.x + place.way;
        let far = near + place.way * block.wide;
        let body = Area::between(point((near, top)), point((far, bottom)));
        maker.block(body, Fill::Body);

        // Its name is in the middle of what its pins leave free.
        let widest = |legs: &[usize]| {
            let wide = legs.iter().map(|leg| width(names[*leg], PIN));
            wide.fold(0.0, f64::max)
        };
        let (left, right) = if place.way > 0 {
            (widest(&block.ins), widest(&block.outs))
        } else {
            (widest(&block.outs), widest(&block.ins))
        };
        let x = f64::midpoint(body.from.x + left, body.to.x - right);
        let room = |legs: &[usize]| if legs.is_empty() { 0.0 } else { 2.0 };
        let high = body.from.y + room(&block.tops);
        let low = body.to.y - room(&block.bottoms);
        let label = draft.label(part);
        let first = f64::midpoint(high, low) - 0.75 * f64::from(count(label.len()) - 1);
        for (n, (line, tone)) in label.iter().enumerate() {
            let at = Point::new(x, first + 1.5 * f64::from(count(n)));
            maker.write(at, Anchor::Middle, LABEL, *tone, line);
        }

        for (legs, edge, way) in [
            (&block.ins, near, -place.way),
            (&block.outs, far, place.way),
        ] {
            for leg in legs {
                let row = block.at.get(leg).copied().unwrap_or(block.top) + place.drop;
                let end = ends[*leg];
                let (of, name) = (PinOf::Leg(*leg), names[*leg]);
                maker.pin(of, name, end.net, (edge, row), (way, 0));
                self.end(draft, end.sign, end.net, (edge + way, row), (way, 0));
            }
        }
        for (legs, edge, way) in [(&block.tops, top, -1), (&block.bottoms, bottom, 1)] {
            let all = block.step * (count(legs.len()) - 1);
            let mut x = near.min(far) + (block.wide - all) / 2;
            for leg in legs {
                let end = ends[*leg];
                let (of, name) = (PinOf::Leg(*leg), names[*leg]);
                maker.pin(of, name, end.net, (x, edge), (0, way));
                self.end(draft, end.sign, end.net, (x, edge + way), (0, way));
                x += block.step;
            }
        }
        self.symbols.push(maker.finish());
    }
}

/// Where a node starts.
#[derive(Debug, Clone, Copy)]
struct Place {
    x: i32,
    /// Its row.
    y: i32,
    /// How far down its cluster is.
    drop: i32,
    /// 1 to the right, and -1 to the left.
    way: i32,
}

impl Place {
    /// So far outwards, and so far down.
    fn at(self, along: i32, down: i32) -> Spot {
        (self.x + self.way * along, self.y + down)
    }
}

/// A symbol being drawn.
#[derive(Debug)]
struct SymbolMaker {
    what: What,
    pen: Pen,
    room: Vec<Area>,
    pins: Vec<Pin>,
    texts: Vec<Text>,
}

impl SymbolMaker {
    fn new(what: What) -> Self {
        Self {
            what,
            pen: Pen::plain(),
            room: Vec::new(),
            pins: Vec::new(),
            texts: Vec::new(),
        }
    }

    fn finish(mut self) -> Symbol {
        self.pins.sort_by_key(|pin| pin.of);
        let pins = self.pins.iter().map(|pin| Area::between(pin.at, pin.at));
        let area = self.room.iter().copied().chain(pins).reduce(Area::with);
        Symbol {
            what: self.what,
            area: area.unwrap_or_default(),
            room: self.room,
            pins: self.pins,
            strokes: self.pen.strokes,
            texts: self.texts,
        }
    }

    fn write(&mut self, at: Point, anchor: Anchor, size: f64, tone: Tone, text: &str) {
        self.texts.push(Text {
            at,
            anchor,
            size,
            tone,
            text: text.to_owned(),
        });
    }

    /// The box of a block.
    fn block(&mut self, body: Area, fill: Fill) {
        let corner = |at: Point| (at.x, at.y);
        self.pen.rectangle(corner(body.from), corner(body.to), fill);
        self.room.push(body);
    }

    fn point_at(&mut self, of: PinOf, net: usize, at: Spot) {
        let at = point(at);
        self.pins.push(Pin { of, net, at });
    }

    /// A pin of a block, from its edge outwards, with its name inside.
    fn pin(&mut self, of: PinOf, name: &str, net: usize, edge: Spot, face: Spot) {
        let end = (edge.0 + face.0, edge.1 + face.1);
        let (from, to) = (point(edge), point(end));
        self.pen.lead(net, &[(from.x, from.y), (to.x, to.y)]);
        self.point_at(of, net, end);
        let (anchor, inside) = match face.0 {
            0 => (Anchor::Middle, 1.0),
            1 => (Anchor::End, 0.5),
            _ => (Anchor::Start, 0.5),
        };
        let at = Point::new(
            from.x - f64::from(face.0) * inside,
            from.y - f64::from(face.1) * inside,
        );
        self.write(at, anchor, PIN, Tone::Plain, name);
    }

    /// What a part that lies is called, over it.
    fn over(&mut self, draft: &Draft, lines: Vec<&[Line]>, middle: f64, row: i32, lift: f64) {
        let mut y = f64::from(row) - lift - 0.02 - LINE / 2.0;
        for line in lines.into_iter().rev() {
            let gaps = GAP * f64::from(count(line.len()) - 1);
            let wide = line.iter().map(|(text, _)| draft.width(text, LABEL));
            let wide: f64 = wide.sum();
            let wide = wide + gaps;
            let mut x = middle - wide / 2.0;
            self.room.push(Area {
                from: Point::new(x, y - 0.7),
                to: Point::new(x + wide, y + 0.7),
            });
            for (text, tone) in line {
                self.write(Point::new(x, y), Anchor::Start, LABEL, *tone, text);
                x += draft.width(text, LABEL) + GAP;
            }
            y -= LINE;
        }
    }

    /// What a part is called, at its side: from `x`, and around `y`.
    fn beside(&mut self, draft: &Draft, lines: &[Line], x: f64, y: f64) {
        let many = f64::from(count(lines.len()));
        let wide = lines.iter().map(|(text, _)| draft.width(text, LABEL));
        let wide = wide.fold(0.0, f64::max);
        self.room.push(Area {
            from: Point::new(x, y - many * 0.72),
            to: Point::new(x + wide, y + many * 0.72),
        });
        for (n, (text, tone)) in lines.iter().enumerate() {
            let down = (f64::from(count(n)) - (many - 1.0) / 2.0) * LINE;
            self.write(Point::new(x, y + down), Anchor::Start, LABEL, *tone, text);
        }
    }
}

/// Parts that wires hold together, and the pins of the board they are joined
/// to.
type Held = (Vec<usize>, Vec<BoardPin>);

/// The last of those that hold something, each held by the next.
fn last(held: &[usize], mut at: usize) -> usize {
    while held[at] != at {
        at = held[at];
    }
    at
}

/// Gathers the parts that wires hold together, those with the first pin of the
/// board first: what goes on its left, on its right, and under it.
fn gather(draft: &Draft) -> (Vec<Held>, Vec<Held>, Vec<Vec<usize>>) {
    let parts = draft.kinds.len();
    // Everything is held by one other, and the last by itself.
    let mut held: Vec<usize> = (0..parts + draft.netlist.nets().len()).collect();
    for part in 0..parts {
        for net in draft.ends(part).iter().filter_map(|end| end.wired()) {
            let (one, other) = (last(&held, part), last(&held, parts + net));
            held[one] = other;
        }
    }
    let mut pins: Vec<BoardPin> = Vec::new();
    for (net, on) in draft.netlist.nets().iter().enumerate() {
        let is_signal = |t: &&Terminal| !matches!(t, Terminal::Ground | Terminal::Five);
        let on = on.pins.iter().filter(is_signal);
        pins.extend(on.map(|terminal| BoardPin {
            terminal: *terminal,
            net,
        }));
    }
    pins.sort_unstable_by_key(|pin| pin.terminal);

    let mut order: Vec<Held> = Vec::new();
    let mut index: BTreeMap<usize, usize> = BTreeMap::new();
    for pin in pins {
        if draft.sign(pin.net).is_some() {
            if let Look::Kicad { .. } = draft.look {
                // It is told at the pin itself.
                continue;
            }
            // One with a sign is by itself.
            order.push((Vec::new(), vec![pin]));
            continue;
        }
        let root = last(&held, parts + pin.net);
        let at = *index.entry(root).or_insert_with(|| {
            order.push((Vec::new(), Vec::new()));
            order.len() - 1
        });
        order[at].1.push(pin);
    }
    for part in 0..parts {
        let root = last(&held, part);
        let at = *index.entry(root).or_insert_with(|| {
            order.push((Vec::new(), Vec::new()));
            order.len() - 1
        });
        order[at].0.push(part);
    }

    let (mut left, mut right, mut free) = (Vec::new(), Vec::new(), Vec::new());
    for (parts, pins) in order {
        if parts.is_empty() && matches!(draft.look, Look::Kicad { .. }) {
            // Pins of the board joined to each other have the same name.
            continue;
        }
        if pins.is_empty() {
            free.push(parts);
        } else if goes_left(draft, &parts, &pins) {
            left.push((parts, pins));
        } else {
            right.push((parts, pins));
        }
    }
    (left, right, free)
}

/// Whether something is there to tell the board of the world, and not the
/// other way around: that goes on its left.
fn goes_left(draft: &Draft, parts: &[usize], pins: &[BoardPin]) -> bool {
    let kinds = || parts.iter().map(|part| draft.kinds[*part]);
    let tells = |kind: Kind| {
        matches!(
            kind,
            Kind::Button
                | Kind::Switch { .. }
                | Kind::LightSensor { .. }
                | Kind::Potentiometer { .. }
                | Kind::TemperatureSensor { .. }
                | Kind::DistanceSensor { .. }
                | Kind::MotionSensor { .. }
                | Kind::Dht11 { .. }
                | Kind::Dht22 { .. }
                | Kind::Encoder { .. }
                | Kind::Keypad
        )
    };
    let is_between = |kind: Kind| {
        matches!(
            kind,
            Kind::Resistor { .. }
                | Kind::Capacitor { .. }
                | Kind::Electrolytic { .. }
                | Kind::Diode
                | Kind::Transistor
        )
    };
    if kinds().all(is_between) {
        return pins
            .iter()
            .all(|pin| matches!(pin.terminal, Terminal::Analog(_)));
    }
    kinds().any(tells) && kinds().all(|kind| tells(kind) || is_between(kind))
}

/// Lays out clusters one under another.
fn pile<'a>(draft: &'a Draft<'a>, all: Vec<Held>) -> Vec<Placed<'a>> {
    let mut y = 0;
    let mut pile = Vec::new();
    for (parts, pins) in all {
        let cluster = Cluster::new(draft, &parts, pins);
        let drop = y - cluster.top;
        y = cluster.bottom + drop + 1;
        pile.push((cluster, drop));
    }
    pile
}
