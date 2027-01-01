//! Who is on a bus of a project.

use std::collections::BTreeMap;

use crate::{Board, Kind, Netlist, Project, Terminal};

impl Kind {
    /// The address it answers at on I²C. `None` for what is not on one.
    pub fn i2c_address(self) -> Option<u8> {
        self.package().i2c.map(|bus| bus.address)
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
            let Some(bus) = part.kind.package().i2c else {
                continue;
            };
            let is_there = |(leg, net): &(usize, Option<usize>)| {
                let own = netlist.of_leg(n, *leg);
                own.is_some() && own == *net
            };
            if [(bus.sda, sda), (bus.scl, scl)].iter().all(is_there) {
                let called = part.called().to_owned();
                all.entry(bus.address)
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
}
