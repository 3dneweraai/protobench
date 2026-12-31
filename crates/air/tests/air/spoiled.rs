//! Frames that make no sense do no harm.

use protobench_air::{Crossing, Leaving};
use protobench_contracts::{Span, State, Time};

use crate::{
    host::{Host, Wire, sign},
    station::Station,
    whole::{PASSWORD, a_whole_visit, air},
};

/// Numbers that are the same every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(limit).unwrap()).unwrap()
    }

    fn byte(&mut self) -> u8 {
        u8::try_from(self.below(256)).unwrap()
    }

    /// Changes a few bytes, and at times the length.
    fn spoil(&mut self, frame: &mut Vec<u8>, from: usize) {
        for _ in 0..=self.below(4) {
            if frame.len() > from {
                let place = from + self.below(frame.len() - from);
                frame[place] = match self.below(3) {
                    0 => self.byte(),
                    1 => [0, 1, 0x7f, 0x80, 0xff][self.below(5)],
                    _ => frame[place] ^ 1 << self.below(8),
                };
            }
        }
        match self.below(6) {
            0 => frame.truncate(self.below(frame.len() + 1)),
            1 => {
                let more = self.below(60);
                frame.extend((0..more).map(|_| self.byte()));
            }
            _ => {}
        }
    }
}

#[test]
fn frames_on_the_air_that_are_spoiled_do_no_harm() {
    let mut dice = Dice(0x5eed);
    let mut spoiled = 0;
    for (password, crossing) in [(None, Crossing::Clear), (Some(PASSWORD), Crossing::Clear)] {
        let said = a_whole_visit(password, crossing).link.said;
        let mut air = air(password, crossing);
        let mut start = Vec::new();
        air.save(&mut start);
        for _ in 0..100 {
            air.restore(&mut &start[..]).unwrap();
            for Leaving { at, frame } in &said {
                let mut frame = frame.clone();
                if dice.below(2) == 0 {
                    spoiled += 1;
                    dice.spoil(&mut frame, 0);
                }
                air.hear(*at, &frame);
            }
            let end = said.last().unwrap().at + Span::from_ms(5000);
            air.run(end);
            // It is still there for who comes next.
            let mut station = Station::new(air);
            station.now = end;
            assert!(station.look_for("").is_some());
            air = station.air;
        }
    }
    assert!(spoiled > 2000, "{spoiled}");
}

#[test]
fn frames_on_the_wire_that_are_spoiled_do_no_harm() {
    let mut dice = Dice(0xf00d);
    let visit = a_whole_visit(None, Crossing::Clear).link;
    let said: Vec<(Time, Vec<u8>)> = visit
        .said
        .iter()
        .filter(|one| one.frame[0] & 0xf == 8 && one.frame.len() > 34)
        .map(|Leaving { at, frame }| {
            let body = if frame[0] & 0x80 == 0 { 24 } else { 26 };
            let ethernet = [&frame[16..22], &frame[10..16], &frame[body + 6..]].concat();
            (*at, ethernet)
        })
        .collect();
    assert!(said.len() > 20);
    let mut network = air(None, Crossing::Clear);
    let network = network.network_mut();
    network.set_outside(true);
    let mut start = Vec::new();
    network.save(&mut start);
    let mut spoiled = 0;
    for _ in 0..400 {
        network.restore(&mut &start[..]).unwrap();
        for (at, frame) in &said {
            let mut frame = frame.clone();
            if dice.below(3) == 0 {
                spoiled += 1;
                let from = [0, 14, 34, 54][dice.below(4)];
                dice.spoil(&mut frame, from);
                // With the right sums, it goes as deep as it can.
                sign(&mut frame);
            }
            network.take(*at, &frame);
        }
        network.run(said.last().unwrap().0 + Span::from_ms(20_000));
    }
    assert!(spoiled > 2000, "{spoiled}");
    let later = Time::ZERO + Span::from_ms(100_000);
    network.run(later);
    let kept = std::mem::replace(
        network,
        protobench_air::Network::new(network.settings().clone()),
    );
    let mut host = Host::new(Wire::new(kept));
    host.link.now = later;
    host.lease();
    assert!(host.resolve("web.test").is_some());
}
