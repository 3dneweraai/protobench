//! ngspice against what is known on paper, against the built-in solver, and on
//! a bench with a processor.
//!
//! Needs the library (Debian and Ubuntu: `libngspice0`):
//! `cargo test -p protobench-circuit-ngspice -- --ignored`
#![cfg(not(target_arch = "wasm32"))]

use protobench_circuit_ngspice::Ngspice;
use protobench_contracts::{
    Ampere, Change, Circuit, DiodeModel, Drive, Element, ElementId, Farad, Hertz, Netlist, NodeId,
    Ohm, PortId, Span, Time, TransistorModel, Volt,
};
use protobench_core::{Bench, Resistive};
use protobench_engine_avr::{Atmega328p, pb};
use protobench_parts::Load;

const RED: DiodeModel = DiodeModel {
    saturation: Ampere(1.5e-17),
    emission: 2.0,
    series: Ohm(5.0),
};

fn ngspice() -> Ngspice {
    Ngspice::open(&Ngspice::find().expect("libngspice is not installed")).unwrap()
}

fn source(volts: f64, ohms: f64) -> Drive {
    Drive::Source {
        voltage: Volt(volts),
        resistance: Ohm(ohms),
    }
}

fn resistor(a: u32, b: u32, ohms: f64) -> Element {
    Element::Resistor {
        a: NodeId(a),
        b: NodeId(b),
        resistance: Ohm(ohms),
    }
}

fn capacitor(a: u32, b: u32, farads: f64) -> Element {
    Element::Capacitor {
        a: NodeId(a),
        b: NodeId(b),
        capacitance: Farad(farads),
    }
}

fn drive(circuit: &mut dyn Circuit, port: u32, drive: Drive) {
    let port = PortId(port);
    circuit.change(Change::Drive { port, drive }).unwrap();
}

#[test]
#[ignore = "needs libngspice"]
fn it_agrees_with_the_built_in_solver() {
    let netlist = Netlist {
        nodes: 5,
        elements: vec![
            resistor(0, 1, 220.0),
            Element::Diode {
                anode: NodeId(1),
                cathode: NodeId(2),
                model: RED,
            },
            resistor(0, 3, 10_000.0),
            resistor(3, 2, 4_700.0),
        ],
        ports: vec![NodeId(0), NodeId(2), NodeId(4)],
    };
    let mut circuits: [Box<dyn Circuit>; 2] = [Box::new(ngspice()), Box::new(Resistive::new())];
    let [ours, theirs] = circuits.each_mut().map(|circuit| {
        circuit.load(Time::ZERO, &netlist).unwrap();
        drive(circuit.as_mut(), 0, source(5.0, 25.0));
        drive(circuit.as_mut(), 1, source(0.0, 0.05));
        circuit.settle().unwrap();
        circuit
    });
    for node in 0..4 {
        let (a, b) = (ours.voltage(NodeId(node)), theirs.voltage(NodeId(node)));
        assert!(
            (a.unwrap().0 - b.unwrap().0).abs() < 1e-3,
            "node {node}: {a:?} {b:?}"
        );
    }
    assert_eq!(ours.voltage(NodeId(4)), None);
    for element in 0..4 {
        let (a, b) = (
            ours.current(ElementId(element)),
            theirs.current(ElementId(element)),
        );
        assert!(
            (a.0 / b.0 - 1.0).abs() < 1e-2,
            "element {element}: {a:?} {b:?}"
        );
    }
    assert_eq!(ours.next_event(), None);
}

#[test]
#[ignore = "needs libngspice"]
fn a_transistor_and_a_capacitor_agree_with_the_built_in_solver() {
    // A pin through 1 kΩ into the base; a load of 60 Ω with 10 µF across it.
    let npn = Element::Transistor {
        collector: NodeId(1),
        base: NodeId(2),
        emitter: NodeId(3),
        model: TransistorModel {
            saturation: Ampere(1e-14),
            gain: 200.0,
            reverse_gain: 3.0,
        },
    };
    let netlist = Netlist {
        nodes: 5,
        elements: vec![
            resistor(0, 1, 60.0),
            npn,
            resistor(4, 2, 1_000.0),
            capacitor(0, 1, 10e-6),
        ],
        ports: vec![NodeId(0), NodeId(3), NodeId(4)],
    };
    let at = |mut circuit: Box<dyn Circuit>, until: Span| {
        circuit.load(Time::ZERO, &netlist).unwrap();
        drive(circuit.as_mut(), 0, source(5.0, 0.5));
        drive(circuit.as_mut(), 1, source(0.0, 0.05));
        drive(circuit.as_mut(), 2, source(5.0, 25.0));
        circuit.settle().unwrap();
        let end = Time::ZERO + until;
        while let Some(next) = circuit.next_event().filter(|next| *next < end) {
            circuit.advance(next).unwrap();
        }
        circuit.advance(end).unwrap();
        let mut all: Vec<f64> = (0..5)
            .map(|n| circuit.voltage(NodeId(n)).unwrap().0)
            .collect();
        all.push(circuit.current(ElementId(1)).0 * 10.0);
        all.push(circuit.base_current(ElementId(1)).0 * 100.0);
        all
    };
    for micros in [20, 60, 200, 5_000] {
        let until = Span::from_ps(micros * 1_000_000);
        let ours = at(Box::new(Resistive::new()), until);
        let theirs = at(Box::new(ngspice()), until);
        for (n, (a, b)) in ours.iter().zip(&theirs).enumerate() {
            assert!(
                (a - b).abs() < 0.03 + 0.015 * b.abs(),
                "{micros} µs, {n}: {a} and {b}"
            );
        }
    }
}

#[test]
#[ignore = "needs libngspice"]
fn a_capacitor_charges_as_on_paper() {
    // 1 kΩ in all and 1 µF: 1 ms.
    let netlist = Netlist {
        nodes: 3,
        elements: vec![resistor(0, 1, 975.0), capacitor(1, 2, 1e-6)],
        ports: vec![NodeId(0), NodeId(2)],
    };
    let mut circuit = ngspice();
    circuit.load(Time::ZERO, &netlist).unwrap();
    drive(&mut circuit, 0, source(5.0, 25.0));
    drive(&mut circuit, 1, source(0.0, 1e-3));
    circuit.settle().unwrap();
    let mut events = 0;
    while let Some(at) = circuit.next_event() {
        circuit.advance(at).unwrap();
        events += 1;
        let paper = 5.0 * (1.0 - (-(at - Time::ZERO).as_secs_f64() / 1e-3).exp());
        let volts = circuit.voltage(NodeId(1)).unwrap().0;
        assert!(
            (volts - paper).abs() < 0.01,
            "at {at:?}: {volts} V, not {paper} V"
        );
        assert!(events < 1_000, "it never rests");
    }
    assert!(events > 100, "{events} events");
    assert!((circuit.voltage(NodeId(1)).unwrap().0 - 5.0).abs() < 1e-3);

    // It holds its charge when the source lets go, and goes down from there.
    drive(&mut circuit, 0, source(0.0, 25.0));
    circuit.settle().unwrap();
    let start = circuit.now();
    let half = start + Span::from_ps(693_147_181);
    while circuit.next_event().is_some_and(|at| at < half) {
        circuit.advance(circuit.next_event().unwrap()).unwrap();
    }
    circuit.advance(half).unwrap();
    assert!((circuit.voltage(NodeId(1)).unwrap().0 - 2.5).abs() < 0.01);
}

#[test]
#[ignore = "needs libngspice"]
fn a_program_sees_a_capacitor_charge() {
    // sbi DDRB,5 · sbi PORTB,5 · wait: sbis PINB,0 · rjmp wait · sbi DDRB,1 ·
    // sbi PORTB,1 · end: rjmp end. Pin 5 charges a capacitor through 10 kΩ, and
    // pin 1 goes up once pin 0 reads it as high, at 3 V.
    let program = [0x9a25, 0x9a2d, 0x9b18, 0xcffe, 0x9a21, 0x9a29, 0xcfff];
    let mut bench = Bench::with_circuit(Box::new(ngspice()));
    let clock = Hertz::new(16_000_000).unwrap();
    let chip = bench.add(Atmega328p::new(&program, clock, Volt(5.0)).unwrap());
    let ground = bench.add(Load::new(Volt(0.0), Ohm(0.05)));
    let names = ["out", "slow", "done", "ground"];
    let [out, slow, done, zero] = names.map(|name| bench.net(name));
    bench.connect(out, chip, pb(5)).unwrap();
    bench.connect(slow, chip, pb(0)).unwrap();
    bench.connect(done, chip, pb(1)).unwrap();
    bench.connect(zero, ground, Load::PIN).unwrap();
    bench.part(resistor(0, 0, 10_000.0), out, slow).unwrap();
    let part = bench.part(capacitor(0, 0, 10e-9), slow, zero).unwrap();

    // -ln(1 - 3/5) of 100.25 µs, give or take the 20 mV it is told by.
    let paper = 100.25 * -(1.0_f64 - 0.6).ln();
    let mut seen = None;
    for us in 0..200 {
        bench.run_until(Time::ZERO + Span::from_us(us)).unwrap();
        if seen.is_none() && bench.voltage(done).is_some_and(|v| v.0 > 4.0) {
            seen = Some(us);
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let seen = seen.expect("the program never saw it") as f64;
    assert!((seen - paper).abs() < 3.0, "{seen} µs, not {paper} µs");

    bench.run_until(Time::ZERO + Span::from_us(2_000)).unwrap();
    // All charged up: C·V, and half of C·V² kept.
    let usage = bench.usage(part).unwrap();
    assert!((usage.charge.0 / 50e-9 - 1.0).abs() < 0.01, "{usage:?}");
    assert!((usage.energy.0 / 125e-9 - 1.0).abs() < 0.02, "{usage:?}");
}
