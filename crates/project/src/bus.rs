//! Who is on a bus of a project.

use std::collections::BTreeMap;

use protobench_library::{How, OnBus};

use crate::{Board, Kind, NetKind, Netlist, Project, Terminal};

/// How a leg is held before anything runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    High,
    Low,
}

impl Kind {
    /// The address it answers at on I²C, with nothing on the legs that change
    /// it. `None` for what is not on one.
    pub fn i2c_address(self) -> Option<u8> {
        self.package().i2c.as_ref().map(|bus| bus.address)
    }
}

impl Project {
    /// The parts on the I²C bus of these two wires, by their address: what a
    /// person calls each.
    pub fn on_i2c(&self, sda: Terminal, scl: Terminal) -> BTreeMap<u8, String> {
        let netlist = Netlist::new(self);
        let (sda, scl) = (netlist.of_terminal(sda), netlist.of_terminal(scl));
        let mut all = BTreeMap::new();
        for (n, part) in self.parts.iter().enumerate() {
            let Some(bus) = &part.kind.package().i2c else {
                continue;
            };
            let is_there = |(leg, net): &(usize, Option<usize>)| {
                let own = netlist.of_leg(n, *leg);
                own.is_some() && own == *net
            };
            if [(bus.sda, sda), (bus.scl, scl)].iter().all(is_there) {
                let called = part.called().to_owned();
                all.entry(self.address_of(&netlist, n, bus))
                    .and_modify(|all: &mut String| *all = format!("{all}, {called}"))
                    .or_insert(called);
            }
        }
        all
    }

    /// Takes the I²C of a circuit that goes from a board to another to where
    /// that one has it: `A4` and `A5` of an Uno are `D20` and `D21` of a Mega.
    /// Nothing changes when no part is on it, nor while the board it is on has
    /// not those pins or has something on them: it is asked before and after
    /// the circuit goes.
    pub fn move_bus(&mut self, from: Board, to: Board) {
        let (here, there) = (from.two_wire(), to.two_wire());
        let has = |at: &Terminal| self.board.has(*at);
        let all_there = here.iter().chain(&there).all(has);
        if here == there || !all_there || self.board.is_on_breadboard() {
            return;
        }
        let mut wired = self.wires.iter().flat_map(|wire| [wire.from, wire.to]);
        if wired.any(|end| there.contains(&end)) || self.on_i2c(here[0], here[1]).is_empty() {
            return;
        }
        let ends = self.wires.iter_mut();
        let ends = ends.flat_map(|wire| [&mut wire.from, &mut wire.to]);
        let clips = self.generators.iter_mut().flat_map(|one| &mut one.to);
        let arrows = self.notes.iter_mut().filter_map(|note| note.to.as_mut());
        for end in ends.chain(clips.flatten()).chain(arrows) {
            if let Some(line) = here.iter().position(|pin| pin == end) {
                *end = there[line];
            }
        }
    }

    /// The address a part answers at where it is, by what its legs are joined
    /// to. A leg that only a pin of the chip holds counts as if nothing did:
    /// what the program does with it is not known here.
    fn address_of(&self, netlist: &Netlist, part: usize, bus: &OnBus) -> u8 {
        let fed = self.parts[part].kind.package().code.as_ref();
        let fed = fed.and_then(|code| code.fed);
        let held = |net: usize| {
            let is_leg = |leg: usize| netlist.of_leg(part, leg) == Some(net);
            match netlist.nets()[net].kind {
                NetKind::Ground => Some(Held::Low),
                NetKind::Supply => Some(Held::High),
                _ if fed.is_some_and(|fed| is_leg(fed.by)) => Some(Held::High),
                _ if fed.is_some_and(|fed| is_leg(fed.against)) => Some(Held::Low),
                _ => None,
            }
        };
        bus.address_with(|leg| {
            let Some(net) = netlist.of_leg(part, leg) else {
                return false;
            };
            held(net).map_or_else(
                || self.is_pulled_up(netlist, net, held),
                |held| held == Held::High,
            )
        })
    }

    /// Whether the resistors on a net take it above half of what is between
    /// what holds their other ends.
    fn is_pulled_up(
        &self,
        netlist: &Netlist,
        net: usize,
        held: impl Fn(usize) -> Option<Held>,
    ) -> bool {
        // In siemens, to each side.
        let (mut up, mut down) = (0.0, 0.0);
        for (n, part) in self.parts.iter().enumerate() {
            let settings = part.kind.settings();
            let ways = part.kind.branches().iter();
            for (branch, (from, to)) in part.kind.package().branches.iter().zip(ways) {
                let ends = [*from, *to].map(|leg| netlist.of_leg(n, leg));
                let other = match ends {
                    [Some(one), Some(other)] if one == net && other != net => other,
                    [Some(other), Some(one)] if one == net && other != net => other,
                    _ => continue,
                };
                let ohms = branch.is.ohms(&settings);
                let ohms = ohms.filter(|ohms| branch.how == How::Resists && *ohms > 0.0);
                match (ohms, held(other)) {
                    (Some(ohms), Some(Held::High)) => up += 1.0 / ohms,
                    (Some(ohms), Some(Held::Low)) => down += 1.0 / ohms,
                    _ => {}
                }
            }
        }
        up > down
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bus_goes_where_the_other_board_has_it() {
        let text = include_str!("../../../examples/plotter/plotter.json");
        let before = Project::read(text).unwrap();
        let [uno, mega] = ["uno", "mega"].map(|id| Board::named(id).unwrap());
        // An Uno has no pin 20.
        let mut project = before.clone();
        project.move_bus(uno, mega);
        assert_eq!(project, before);
        let mut project = project.on(mega);
        let raw = project.clone();
        project.move_bus(uno, mega);
        let [data, clock] = [Terminal::Digital(20), Terminal::Digital(21)];
        assert_eq!(project.on_i2c(data, clock).len(), 1);
        assert!(project.check().is_ok());
        // And back, before it goes.
        project.move_bus(mega, uno);
        assert_eq!(project, raw);
        // With something where it would go, it stays.
        let mut taken = raw.clone();
        taken.add_wire(data, Terminal::parse("a30").unwrap());
        let held = taken.clone();
        taken.move_bus(uno, mega);
        assert_eq!(taken, held);
        // With no part of a bus, `A4` is as any other pin.
        let mut alone = raw;
        alone.parts.retain(|part| part.kind.i2c_address().is_none());
        let as_it_was = alone.clone();
        alone.move_bus(uno, mega);
        assert_eq!(alone, as_it_was);
    }

    #[test]
    fn a_display_is_found_on_the_wires_it_is_on() {
        let text = include_str!("../../../examples/plotter/plotter.json");
        let mut project = Project::read(text).unwrap();
        let [data, clock] = [Terminal::Analog(4), Terminal::Analog(5)];
        let found = project.on_i2c(data, clock);
        assert_eq!(found.keys().copied().collect::<Vec<_>>(), [0x3C]);
        // The wrong way around it is not on it, nor where nothing is.
        assert_eq!(project.on_i2c(clock, data), BTreeMap::new());
        let (one, other) = (Terminal::Digital(5), Terminal::Digital(6));
        assert_eq!(project.on_i2c(one, other), BTreeMap::new());
        // By the name a person gave it.
        let display = project
            .parts
            .iter_mut()
            .find(|p| p.kind == Kind::ours("oled"));
        display.unwrap().name = Some("Screen".to_owned());
        assert_eq!(project.on_i2c(data, clock)[&0x3C], "Screen");
    }

    #[test]
    fn a_leg_joined_to_the_supply_or_pulled_to_it_changes_the_address() {
        // A motion sensor, as if its AD0 added one to its address. Its board
        // holds it low by 4.7 kΩ.
        let text = include_str!("../../../examples/level/level.json");
        let on = |wires: &[[&str; 2]], more: &str| {
            let mut told: serde_json::Value = serde_json::from_str(text).unwrap();
            let parts = told["parts"].as_array_mut().unwrap();
            if !more.is_empty() {
                parts.push(serde_json::from_str(more).unwrap());
            }
            let all = told["wires"].as_array_mut().unwrap();
            all.extend(
                wires
                    .iter()
                    .map(|[a, b]| serde_json::json!({"from": a, "to": b, "color": "red"})),
            );
            let project = Project::read(&told.to_string()).unwrap();
            let part = project.parts.iter().position(|part| part.id == "U1");
            let part = part.unwrap();
            let kind = project.parts[part].kind;
            let strap = kind.legs().iter().position(|leg| *leg == "AD0").unwrap();
            let mut bus = kind.package().i2c.clone().unwrap();
            bus.adds = vec![(strap, 1)];
            project.address_of(&Netlist::new(&project), part, &bus)
        };
        let by = |ohms: u32| {
            let legs = "\"legs\": [\"b14\", \"b18\"]";
            format!("{{\"id\": \"R1\", \"kind\": \"resistor\", \"ohms\": {ohms}, {legs}}}")
        };
        assert_eq!(on(&[], ""), 0x68);
        assert_eq!(on(&[["a14", "B+14"]], ""), 0x69);
        assert_eq!(on(&[["a14", "B-14"]], ""), 0x68);
        // What the program does with a pin is not known.
        assert_eq!(on(&[["D7", "a14"]], ""), 0x68);
        // Of two resistors, the one that holds it harder.
        assert_eq!(on(&[["a18", "B+18"]], &by(1_000)), 0x69);
        assert_eq!(on(&[["a18", "B+18"]], &by(10_000)), 0x68);
    }
}
