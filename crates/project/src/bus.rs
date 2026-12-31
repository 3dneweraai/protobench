//! Who is on a bus of a project.

use std::collections::BTreeMap;

use crate::{Kind, Netlist, Project, Terminal};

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
}

#[cfg(test)]
mod tests {
    use super::*;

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
