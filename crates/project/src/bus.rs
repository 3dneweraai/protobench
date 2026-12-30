//! Who is on a bus of a project.

use std::collections::BTreeMap;

use crate::{Kind, Netlist, Project, Terminal};

impl Kind {
    /// The address it answers at on I²C. `None` for what is not on one.
    pub fn i2c_address(self) -> Option<u8> {
        match self {
            Self::Lcd => Some(0x27),
            Self::Oled => Some(0x3C),
            _ => None,
        }
    }
}

impl Project {
    /// The parts on the I²C bus of these two wires, by their address: what a
    /// person calls each.
    pub fn on_i2c(&self, sda: Terminal, scl: Terminal) -> BTreeMap<u8, String> {
        let netlist = Netlist::new(self);
        let nets = [("SDA", sda), ("SCL", scl)];
        let nets = nets.map(|(name, at)| (name, netlist.of_terminal(at)));
        let mut all = BTreeMap::new();
        for (n, part) in self.parts.iter().enumerate() {
            let Some(address) = part.kind.i2c_address() else {
                continue;
            };
            let is_there = |(name, net): &(&str, Option<usize>)| {
                let leg = part.kind.legs().iter().position(|leg| leg == name);
                let own = leg.and_then(|leg| netlist.of_leg(n, leg));
                own.is_some() && own == *net
            };
            if nets.iter().all(is_there) {
                let called = part.called().to_owned();
                all.entry(address)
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
        let display = project.parts.iter_mut().find(|p| p.kind == Kind::Oled);
        display.unwrap().name = Some("Screen".to_owned());
        assert_eq!(project.on_i2c(data, clock)[&0x3C], "Screen");
    }
}
