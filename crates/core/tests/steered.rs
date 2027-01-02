//! What amplifiers, comparators and regulators do, against what is on paper.

use protobench_contracts::{
    Ampere, Change, Circuit, DiodeModel, Drive, Element, ElementId, Farad, Netlist, NodeId, Ohm,
    PortId, Side, Span, Steering, Time, Volt,
};
use protobench_core::Resistive;

/// A circuit being drawn: nodes are numbers, and node 0 is the ground.
struct Drawn {
    elements: Vec<Element>,
    drives: Vec<(u32, f64)>,
    nodes: u32,
}

/// An amplifier, by its datasheet.
#[derive(Clone, Copy)]
struct Amplifier {
    hertz: f64,
    slew: f64,
    /// How near it gets to its higher supply and to the lower, and the most it
    /// gives and takes.
    drops: [f64; 2],
    most: [f64; 2],
}

const LM358: Amplifier = Amplifier {
    hertz: 1e6,
    slew: 5e5,
    drops: [1.5, 0.005],
    most: [0.04, 0.02],
};

impl Drawn {
    fn new() -> Self {
        Self {
            elements: Vec::new(),
            drives: vec![(0, 0.0)],
            nodes: 1,
        }
    }

    fn put(&mut self, element: Element) -> ElementId {
        let (a, b) = element.nodes();
        let highest = element.others().chain([a, b]).map(|node| node.0).max();
        self.nodes = self.nodes.max(highest.unwrap_or(0) + 1);
        self.elements.push(element);
        ElementId(u32::try_from(self.elements.len() - 1).unwrap())
    }

    fn resistor(&mut self, a: u32, b: u32, ohms: f64) -> ElementId {
        self.put(Element::Resistor {
            a: NodeId(a),
            b: NodeId(b),
            resistance: Ohm(ohms),
        })
    }

    fn capacitor(&mut self, a: u32, b: u32, farads: f64) -> ElementId {
        self.put(Element::Capacitor {
            a: NodeId(a),
            b: NodeId(b),
            capacitance: Farad(farads),
        })
    }

    fn diode(&mut self, anode: u32, cathode: u32) -> ElementId {
        self.put(Element::Diode {
            anode: NodeId(anode),
            cathode: NodeId(cathode),
            model: DiodeModel {
                saturation: Ampere(2.5e-9),
                emission: 1.75,
                series: Ohm(0.6),
            },
        })
    }

    /// Between `high` and `low`, with its output on `out`.
    fn amplifier(&mut self, is: Amplifier, [plus, minus]: [u32; 2], out: u32, feed: [u32; 2]) {
        let side = |n: usize| Side {
            node: NodeId(feed[n]),
            drop: Volt(is.drops[n]),
            most: Ampere(is.most[n]),
        };
        self.put(Element::Steered {
            out: NodeId(out),
            high: Some(side(0)),
            low: Some(side(1)),
            steering: Steering {
                from: NodeId(feed[1]),
                of: Some([NodeId(plus), NodeId(minus)]),
                volts: Volt(0.0),
                gain: 1e5,
                hertz: is.hertz,
                slew: is.slew,
                series: Ohm(50.0),
            },
        });
    }

    fn feed(&mut self, node: u32, volts: f64) -> PortId {
        self.nodes = self.nodes.max(node + 1);
        self.drives.push((node, volts));
        PortId(u32::try_from(self.drives.len() - 1).unwrap())
    }

    fn done(self) -> Running {
        let mut circuit = Resistive::new();
        let netlist = Netlist {
            nodes: self.nodes,
            elements: self.elements,
            ports: self.drives.iter().map(|(node, _)| NodeId(*node)).collect(),
        };
        circuit.load(Time::ZERO, &netlist).unwrap();
        let mut running = Running { circuit, events: 0 };
        for (port, (_, volts)) in (0..).zip(&self.drives) {
            running.drive(PortId(port), *volts);
        }
        running.circuit.settle().unwrap();
        running
    }
}

struct Running {
    circuit: Resistive,
    events: u32,
}

impl Running {
    fn drive(&mut self, port: PortId, volts: f64) {
        let drive = Drive::Source {
            voltage: Volt(volts),
            resistance: Ohm(0.01),
        };
        self.circuit.change(Change::Drive { port, drive }).unwrap();
    }

    fn set(&mut self, port: PortId, volts: f64) {
        self.drive(port, volts);
        self.circuit.settle().unwrap();
    }

    fn volts(&self, node: u32) -> f64 {
        self.circuit.voltage(NodeId(node)).unwrap().0
    }

    fn amps(&self, element: ElementId) -> f64 {
        self.circuit.current(element).0
    }

    /// Goes on for so many seconds, and tells `see` of each step.
    fn run_and(&mut self, seconds: f64, mut see: impl FnMut(f64, &Self)) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let end = self.circuit.now() + Span::from_ps((seconds * 1e12).round() as u64);
        while let Some(at) = self.circuit.next_event().filter(|at| *at < end) {
            self.circuit.advance(at).unwrap();
            self.events += 1;
            see((at - Time::ZERO).as_secs_f64(), self);
        }
        self.circuit.advance(end).unwrap();
        see((end - Time::ZERO).as_secs_f64(), self);
    }

    fn run(&mut self, seconds: f64) {
        self.run_and(seconds, |_, _| {});
    }
}

#[track_caller]
fn near(is: f64, paper: f64, within: f64) {
    assert!((is - paper).abs() <= within, "{is}, and on paper {paper}");
}

/// Node 1 is 5 V, 2 the signal, 3 the output.
fn follower() -> (Running, PortId) {
    let mut drawn = Drawn::new();
    drawn.feed(1, 5.0);
    let signal = drawn.feed(2, 0.0);
    drawn.amplifier(LM358, [2, 3], 3, [1, 0]);
    drawn.resistor(3, 0, 10e3);
    (drawn.done(), signal)
}

#[test]
fn a_follower_gives_what_it_is_given_between_its_ends() {
    let (mut run, signal) = follower();
    for (given, out) in [
        (0.5, 0.5),
        (1.0, 1.0),
        (2.5, 2.5),
        (3.4, 3.4),
        (4.5, 3.5),
        (5.0, 3.5),
        (0.1, 0.1),
        (0.0, 0.005),
    ] {
        run.set(signal, given);
        run.run(1e-4);
        // The load goes through 50 ohms of it when it is at an end.
        near(run.volts(3), out, if given > 3.5 { 0.03 } else { 0.006 });
    }
}

/// Node 1 is 5 V, 2 the signal, 3 the output, 4 its input −, 5 half way.
fn inverting(times: f64) -> (Running, PortId) {
    let mut drawn = Drawn::new();
    drawn.feed(1, 5.0);
    let signal = drawn.feed(2, 1.75);
    drawn.feed(5, 1.75);
    drawn.amplifier(LM358, [5, 4], 3, [1, 0]);
    drawn.resistor(2, 4, 10e3);
    drawn.resistor(4, 3, 10e3 * times);
    (drawn.done(), signal)
}

#[test]
fn an_inverting_amplifier_gives_the_ratio_of_its_resistors() {
    let (mut run, signal) = inverting(10.0);
    for given in [1.65, 1.70, 1.749, 1.751, 1.80, 1.85, 1.9] {
        run.set(signal, given);
        run.run(1e-4);
        near(run.volts(3), 1.75 - 10.0 * (given - 1.75), 1.5e-3);
        // Nothing is between its inputs while it holds them so.
        near(run.volts(4), 1.75, 1e-4);
    }
    run.set(signal, 1.0);
    run.run(1e-4);
    near(run.volts(3), 3.5, 0.005);
}

#[test]
fn a_large_step_goes_as_fast_as_it_can_and_a_small_one_by_its_hertz() {
    let (mut run, signal) = follower();
    run.set(signal, 0.25);
    run.run(1e-4);
    run.set(signal, 3.25);
    let (mut half, mut events) = (0.0, 0);
    let (mut since, mut was) = (1e-4, run.volts(3));
    run.run_and(1e-4, |at, run| {
        let is = run.volts(3);
        if was < 1.75 && is >= 1.75 {
            half = since + (at - since) * (1.75 - was) / (is - was);
        }
        (since, was) = (at, is);
        events += 1;
    });
    // 1.5 V at half a volt a microsecond.
    near(half, 1e-4 + 3e-6, 0.3e-6);
    assert!((5..60).contains(&events), "{events} steps");

    let (mut run, signal) = inverting(10.0);
    run.run(1e-4);
    run.set(signal, 1.74);
    let paper = |after: f64| 0.1 * (1.0 - libm::exp(-after * std::f64::consts::TAU * 1e6 / 11.0));
    let steps = run.events;
    for n in 1..=30 {
        run.run(1e-6);
        near(run.volts(3), 1.75 + paper(1e-6 * f64::from(n)), 1e-3);
    }
    let steps = run.events - steps;
    assert!(steps < 10, "{steps} steps");
}

#[test]
fn what_it_gives_comes_out_of_its_supply_and_is_no_more_than_it_can() {
    let mut drawn = Drawn::new();
    let supply = drawn.feed(1, 9.0);
    drawn.feed(2, 3.0);
    drawn.amplifier(LM358, [2, 3], 3, [1, 0]);
    let load = drawn.resistor(3, 0, 1e3);
    let mut run = drawn.done();
    run.run(1e-4);
    near(run.amps(load), 3e-3, 1e-5);
    near(run.circuit.port_current(supply).0, 3e-3, 1e-5);

    let mut drawn = Drawn::new();
    let supply = drawn.feed(1, 9.0);
    drawn.feed(2, 3.0);
    drawn.amplifier(LM358, [2, 3], 3, [1, 0]);
    drawn.resistor(3, 0, 10.0);
    let mut run = drawn.done();
    run.run(1e-4);
    near(run.volts(3), 0.4, 1e-3);
    near(run.circuit.port_current(supply).0, 0.04, 1e-4);
}

#[test]
fn gain_goes_as_hertz_allow() {
    // 11 times, at the hertz where a megahertz gives 0.707 of that.
    for (hertz, share) in [
        (1e3, 1.0),
        (1e6 / 11.0, 0.5_f64.sqrt()),
        (9e5 / 1.1 / 2.0, 0.217),
    ] {
        let (mut run, signal) = inverting(10.0);
        run.run(1e-3);
        let (mut high, mut low) = (f64::MIN, f64::MAX);
        let steps = 64;
        for n in 0..steps * 12 {
            let turn = std::f64::consts::TAU * f64::from(n) / f64::from(steps);
            run.set(signal, 1.75 + 0.005 * libm::sin(turn));
            run.run_and(1.0 / hertz / f64::from(steps), |_, run| {
                if n > steps * 8 {
                    (high, low) = (high.max(run.volts(3)), low.min(run.volts(3)));
                }
            });
        }
        near((high - low) / 0.1, share, 0.03);
    }
}

/// Two supplies: node 1 is +9 V and 2 is −9 V. The output is on 3.
fn two_sided(is: Amplifier, of: [u32; 2]) -> Drawn {
    let mut drawn = Drawn::new();
    drawn.feed(1, 9.0);
    drawn.feed(2, -9.0);
    drawn.amplifier(is, of, 3, [1, 2]);
    drawn
}

const LM741: Amplifier = Amplifier {
    drops: [1.0, 1.0],
    most: [0.025, 0.025],
    ..LM358
};

#[test]
fn a_schmitt_trigger_turns_where_its_resistors_say() {
    // A tenth of the output is what the signal has to get over: 0.8 V.
    let mut drawn = two_sided(LM741, [4, 5]);
    drawn.resistor(3, 4, 90e3);
    drawn.resistor(4, 0, 10e3);
    let signal = drawn.feed(5, -2.0);
    let mut run = drawn.done();
    run.run(1e-3);
    near(run.volts(3), 8.0, 0.02);
    let mut turned = Vec::new();
    let up = (-200..200).map(|n| f64::from(n) / 100.0 + 0.005);
    let down = (-200..200).rev().map(|n| f64::from(n) / 100.0 + 0.005);
    for given in up.chain(down) {
        let was = run.volts(3);
        run.set(signal, given);
        run.run(1e-4);
        let is = run.volts(3);
        near(is.abs(), 8.0, 0.02);
        if is * was < 0.0 {
            turned.push(given);
        }
    }
    assert_eq!(turned.len(), 2, "{turned:?}");
    near(turned[0], 0.8, 0.011);
    near(turned[1], -0.8, 0.011);
}

#[test]
fn a_relaxation_oscillator_has_the_period_of_the_textbook() {
    for (ohms, farads) in [(10e3, 1e-7), (100e3, 1e-7), (4.7e3, 1e-8)] {
        let mut drawn = two_sided(LM741, [4, 5]);
        drawn.resistor(3, 4, 10e3);
        drawn.resistor(4, 0, 10e3);
        drawn.resistor(3, 5, ohms);
        drawn.capacitor(5, 0, farads);
        let mut run = drawn.done();
        // `2 RC ln 3`, and it goes from end to end at its own speed: in those
        // 32 us the capacitor goes on by what the output is at then.
        let (lasts, slew, across) = (ohms * farads, 5e5, 32e-6);
        let left = libm::exp(-across / lasts);
        let then = slew * lasts * (1.0 - left) - 4.0 * left;
        let paper = 2.0 * (across + lasts * libm::log(then / 4.0));
        let (mut was, mut ups) = (0.0, Vec::new());
        let before = run.events;
        run.run_and(paper * 10.0, |at, run| {
            let is = run.volts(3);
            if was < 0.0 && is >= 0.0 {
                ups.push(at);
            }
            was = is;
        });
        assert!(ups.len() >= 8, "{} turns", ups.len());
        let turns = u32::try_from(ups.len() - 2).unwrap();
        let each = (ups[ups.len() - 1] - ups[1]) / f64::from(turns);
        // It leaves an end a little late.
        near(each, paper, 5e-3 * paper + 1.5e-6);
        // Some four hundred each time around, with the turns of its output.
        assert!(run.events - before < 4_500, "{} steps", run.events - before);
    }
}

#[test]
fn an_integrator_goes_up_in_a_straight_line() {
    let mut drawn = two_sided(LM741, [0, 4]);
    let signal = drawn.feed(5, 0.0);
    drawn.resistor(5, 4, 10e3);
    drawn.capacitor(4, 3, 1e-7);
    let mut run = drawn.done();
    run.run(1e-3);
    // It came up from its lower end, and the capacitor took some of that.
    let from = run.volts(3);
    near(from, 0.0, 0.1);
    run.set(signal, -1.0);
    // 1 V by 10 kOhm into 100 nF: a volt each millisecond.
    run.run_and(5e-3, |at, run| {
        near(run.volts(3), from + (at - 1e-3) * 1e3, 1e-3);
    });
    run.run(20e-3);
    near(run.volts(3), 8.0, 0.02);
}

#[test]
fn two_in_a_row_and_three_together_settle() {
    // Eleven times, and then eleven times again.
    let mut drawn = two_sided(LM741, [4, 5]);
    let signal = drawn.feed(4, 0.0);
    drawn.resistor(3, 5, 10e3);
    drawn.resistor(5, 0, 1e3);
    drawn.amplifier(LM741, [3, 7], 6, [1, 2]);
    drawn.resistor(6, 7, 10e3);
    drawn.resistor(7, 0, 1e3);
    let mut run = drawn.done();
    for given in [0.01, -0.02, 0.05, 0.0] {
        run.set(signal, given);
        run.run(1e-3);
        near(run.volts(6), 121.0 * given, 0.03);
    }
    // The three of an instrumentation amplifier: (1 + 2 * 10k / 1k) times.
    let mut drawn = two_sided(LM741, [4, 5]);
    let one = drawn.feed(4, 1.0);
    drawn.feed(6, 1.0);
    drawn.amplifier(LM741, [6, 7], 8, [1, 2]);
    drawn.resistor(3, 5, 10e3);
    drawn.resistor(5, 7, 1e3);
    drawn.resistor(7, 8, 10e3);
    drawn.amplifier(LM741, [9, 10], 11, [1, 2]);
    drawn.resistor(3, 9, 10e3);
    drawn.resistor(9, 0, 10e3);
    drawn.resistor(8, 10, 10e3);
    drawn.resistor(10, 11, 10e3);
    let mut run = drawn.done();
    for given in [1.1, 0.95, 1.0] {
        run.set(one, given);
        run.run(1e-3);
        near(run.volts(11), 21.0 * (given - 1.0), 0.02);
    }
}

#[test]
fn a_diode_in_the_loop_is_a_rectifier_with_no_drop() {
    let mut drawn = two_sided(LM741, [4, 5]);
    let signal = drawn.feed(4, 0.0);
    drawn.diode(3, 5);
    drawn.resistor(5, 0, 10e3);
    let mut run = drawn.done();
    for (given, out) in [
        (1.0, 1.0),
        (-1.0, 0.0),
        (0.05, 0.05),
        (-3.0, 0.0),
        (3.0, 3.0),
    ] {
        run.set(signal, given);
        run.run(1e-3);
        near(run.volts(5), out, 2e-3);
    }
}

fn regulator(volts: f64, drop: f64, most: f64, from: u32, out: u32, feeds: u32) -> Element {
    Element::Steered {
        out: NodeId(out),
        high: Some(Side {
            node: NodeId(feeds),
            drop: Volt(drop),
            most: Ampere(most),
        }),
        low: None,
        steering: Steering {
            from: NodeId(from),
            of: None,
            volts: Volt(volts),
            gain: 1.0,
            hertz: f64::INFINITY,
            slew: f64::INFINITY,
            series: Ohm(0.01),
        },
    }
}

#[test]
fn a_regulator_holds_its_output_until_it_cannot() {
    for (fed, load, out) in [
        (9.0, 100.0, 5.0),
        (7.5, 10.0, 5.0),
        (12.0, 1e6, 5.0),
        (6.0, 100.0, 4.0),
        (1.0, 100.0, 0.0),
        // A short: all it can, and no more.
        (9.0, 1.0, 1.5),
    ] {
        let mut drawn = Drawn::new();
        let supply = drawn.feed(1, fed);
        let chip = drawn.put(regulator(5.0, 2.0, 1.5, 0, 2, 1));
        drawn.resistor(2, 0, load);
        drawn.capacitor(2, 0, 1e-5);
        let mut run = drawn.done();
        run.run(0.5);
        near(run.volts(2), out, 0.02);
        near(run.amps(chip), out / load, 2e-3);
        near(run.circuit.port_current(supply).0, out / load, 2e-3);
    }
}

#[test]
fn one_told_from_its_middle_leg_gives_what_two_resistors_say() {
    let mut drawn = Drawn::new();
    drawn.feed(1, 12.0);
    drawn.put(regulator(1.25, 1.7, 1.5, 3, 2, 1));
    drawn.resistor(2, 3, 240.0);
    drawn.resistor(3, 0, 720.0);
    let run = drawn.done();
    near(run.volts(2), 1.25 * (1.0 + 720.0 / 240.0), 1e-3);
}

#[test]
fn a_shunt_reference_takes_what_holds_it_where_its_divider_says() {
    for (one, other, out) in [(0.01, 1e9, 2.495), (10e3, 10e3, 4.99)] {
        let mut drawn = Drawn::new();
        drawn.feed(1, 9.0);
        drawn.resistor(1, 2, 470.0);
        drawn.resistor(2, 3, one);
        drawn.resistor(3, 0, other);
        let chip = drawn.put(Element::Steered {
            out: NodeId(2),
            high: None,
            low: Some(Side {
                node: NodeId(0),
                drop: Volt(2.0),
                most: Ampere(0.1),
            }),
            steering: Steering {
                from: NodeId(0),
                of: Some([NodeId(0), NodeId(3)]),
                volts: Volt(2.495),
                gain: 1e3,
                hertz: 1e6,
                slew: 2e6,
                series: Ohm(0.2),
            },
        });
        let mut run = drawn.done();
        run.run(1e-3);
        near(run.volts(2), out, 0.03);
        near(run.amps(chip), (9.0 - out) / 470.0, 5e-4);
    }
}

#[test]
fn a_comparator_that_only_takes_needs_something_to_hold_it_up() {
    for (has_pull_up, high) in [(true, 5.0), (false, 0.0)] {
        let mut drawn = Drawn::new();
        drawn.feed(1, 5.0);
        drawn.feed(2, 2.5);
        let signal = drawn.feed(4, 0.0);
        drawn.amplifier(
            Amplifier {
                hertz: 1e8,
                slew: 2e7,
                drops: [1.5, 0.1],
                most: [0.0, 0.016],
            },
            [4, 2],
            3,
            [1, 0],
        );
        drawn.resistor(3, 0, 1e6);
        if has_pull_up {
            drawn.resistor(1, 3, 10e3);
        }
        let mut run = drawn.done();
        for (given, out) in [(3.0, high), (2.4, 0.1_f64.min(high)), (2.6, high)] {
            run.set(signal, given);
            run.run(1e-4);
            near(run.volts(3), out, 0.06);
        }
    }
}

#[test]
fn light_carries_a_current_to_a_side_with_no_ground_in_common() {
    // Node 1 feeds an LED that ends on 0; its last 2 ohms steer what goes from
    // 4 to 5, which are on a battery of their own.
    let mut drawn = Drawn::new();
    drawn.feed(1, 5.0);
    drawn.resistor(1, 2, 380.0);
    drawn.diode(2, 3);
    let led = drawn.resistor(3, 0, 2.0);
    drawn.feed(4, 105.0);
    drawn.feed(6, 100.0);
    let given = drawn.resistor(5, 6, 100.0);
    drawn.put(Element::Steered {
        out: NodeId(5),
        high: Some(Side {
            node: NodeId(4),
            drop: Volt(0.1),
            most: Ampere(0.05),
        }),
        low: None,
        steering: Steering {
            from: NodeId(5),
            of: Some([NodeId(3), NodeId(0)]),
            volts: Volt(0.0),
            gain: 10.0,
            hertz: f64::INFINITY,
            slew: f64::INFINITY,
            series: Ohm(20.0),
        },
    });
    let run = drawn.done();
    assert!(run.amps(led) > 0.01);
    near(run.amps(given), run.amps(led), 1e-5);
}

#[test]
fn what_follows_something_slow_costs_what_it_always_did() {
    let (mut run, signal) = inverting(10.0);
    run.run(1e-3);
    run.events = 0;
    let steps = 256;
    for n in 0..steps * 20 {
        let turn = std::f64::consts::TAU * f64::from(n) / f64::from(steps);
        run.set(signal, 1.75 + 0.1 * libm::sin(turn));
        run.run(1e-3 / f64::from(steps));
    }
    // Besides one for each of the 5120 times that the signal moved.
    assert!(run.events < 600, "{} steps for 20 turns", run.events);
}

/// It only takes, from `out` to the ground, at once and up to `most`.
fn taker(out: u32, of: [u32; 2], volts: f64, gain: f64, drop: f64, most: f64) -> Element {
    Element::Steered {
        out: NodeId(out),
        high: None,
        low: Some(Side {
            node: NodeId(0),
            drop: Volt(drop),
            most: Ampere(most),
        }),
        steering: Steering {
            from: NodeId(0),
            of: Some(of.map(NodeId)),
            volts: Volt(volts),
            gain,
            hertz: f64::INFINITY,
            slew: f64::INFINITY,
            series: Ohm(0.2),
        },
    }
}

#[test]
fn many_of_them_by_one_supply_all_find_their_place() {
    // Two regulators, one with too little to give its 5 V, and two references,
    // one of twice its volts, all on a supply that gives no more than 0.3 A.
    for fed in [9.0, 12.0, 24.0] {
        let mut drawn = Drawn::new();
        drawn.feed(1, fed);
        drawn.put(regulator(fed, 0.0, 0.3, 0, 2, 1));
        drawn.feed(3, 6.0);
        drawn.put(regulator(5.0, 2.0, 1.5, 0, 4, 2));
        drawn.put(regulator(5.0, 2.0, 1.5, 0, 5, 3));
        drawn.capacitor(4, 0, 1e-5);
        drawn.resistor(4, 0, 220.0);
        drawn.resistor(5, 0, 220.0);
        drawn.resistor(2, 6, 1000.0);
        drawn.put(taker(6, [0, 6], 2.495, 1e4, 1.9, 0.1));
        drawn.resistor(2, 7, 470.0);
        drawn.resistor(7, 8, 10e3);
        drawn.resistor(8, 0, 10e3);
        drawn.put(taker(7, [0, 8], 2.495, 1e4, 1.9, 0.1));
        // And what joins them, as the legs of a board do.
        drawn.resistor(4, 5, 1e8);
        drawn.resistor(5, 6, 1e8);
        drawn.resistor(6, 7, 1e8);
        let mut run = drawn.done();
        run.run(0.1);
        for (node, paper) in [(2, fed), (4, 5.0), (5, 4.0), (6, 2.495), (7, 4.99)] {
            near(run.volts(node), paper, 0.01);
        }
    }
}

#[test]
fn what_feeds_itself_is_at_one_side_or_the_other_and_never_between() {
    // An open collector held up by 10 kOhm, and 100 kOhm from there to its
    // input +, which two of 10 kOhm hold at the half.
    let mut drawn = Drawn::new();
    let supply = drawn.feed(1, 5.0);
    let signal = drawn.feed(2, 2.5);
    drawn.put(taker(3, [4, 2], 0.0, 1e5, 0.0, 0.016));
    drawn.resistor(1, 3, 10e3);
    drawn.resistor(3, 4, 100e3);
    drawn.resistor(1, 4, 10e3);
    drawn.resistor(4, 0, 10e3);
    let mut run = drawn.done();
    let is_high = |run: &Running| {
        let out = run.volts(3);
        assert!(!(0.01..4.7).contains(&out), "{out}");
        out > 4.7
    };
    is_high(&run);
    let (mut was, mut turned) = (is_high(&run), Vec::new());
    let up = (0..500).map(|n| f64::from(n) / 100.0 + 0.005);
    for given in up.clone().chain(up.rev()) {
        run.set(signal, given);
        let is = is_high(&run);
        if is != was {
            turned.push(given);
        }
        was = is;
    }
    let last = &turned[turned.len() - 2..];
    near(last[0], (0.5 + 5.0 / 110.0) / (0.2 + 1.0 / 110.0), 0.011);
    near(last[1], 0.5 / 0.21, 0.011);
    // With nothing fed, all of it is on a corner.
    for volts in [0.0, 5.0, 0.0] {
        run.set(signal, 0.0);
        run.set(supply, volts);
        near(run.volts(3), volts * (1.0 - 5.0 / 115.0), 1e-3);
    }
}

#[test]
fn it_goes_back_in_time_to_the_last_bit() {
    let mut drawn = two_sided(LM741, [4, 5]);
    drawn.resistor(3, 4, 10e3);
    drawn.resistor(4, 0, 10e3);
    drawn.resistor(3, 5, 10e3);
    drawn.capacitor(5, 0, 1e-8);
    let mut run = drawn.done();
    run.run(3.33e-4);
    let mut state = Vec::new();
    run.circuit.snapshot(&mut state).unwrap();
    let seen = |run: &mut Running| {
        let mut all = Vec::new();
        run.run_and(1e-3, |at, run| {
            all.push((at.to_bits(), run.volts(3).to_bits(), run.volts(5).to_bits()));
        });
        all
    };
    let first = seen(&mut run);
    run.circuit.rewind(&mut &state[..]).unwrap();
    assert_eq!(first, seen(&mut run));
    assert!(first.len() > 50);
}
