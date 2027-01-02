//! How far the built-in solver is from ngspice, in every voltage and every
//! current: of the circuits of any textbook, over the values people use, and
//! of the examples, in every state their programs and a hand put them in.
//!
//! Needs the library (Debian and Ubuntu: `libngspice0`):
//! `cargo test -p protobench-circuit-ngspice --test accuracy -- --ignored`
#![cfg(not(target_arch = "wasm32"))]

use std::{
    collections::HashSet,
    fs,
    path::Path,
    sync::{Arc, Mutex},
};

use protobench_accuracy::{Case, Measure, Reference, Unit};
use protobench_circuit_ngspice::Ngspice;
use protobench_contracts::{
    Ampere, Change, Circuit, DiodeModel, Drive, Element, ElementId, EngineError, Farad, FieldModel,
    Henry, Netlist, NodeId, Ohm, PortId, Span, Time, TransistorModel, Volt,
};
use protobench_core::{Bench, Resistive};
use protobench_engine_avr::parse_hex;
use protobench_project::{Built, Project, build_on};

/// What every voltage is compared to: the supply of the board.
const SUPPLY: f64 = 5.0;
/// Currents under a milliampere are compared to one: an LED does not show the
/// difference, and nobody measures it.
const MILLIAMPERE: f64 = 1e-3;
/// How far each may be, in parts in a hundred.
const VOLTAGE: f64 = 0.1;
/// What holds a node lets this much through, or has less than this between it
/// and what drives it. An open contact and a junction that blocks do not: the
/// voltage of a wire with nothing else on it is only what each solver takes a
/// leak to be, and is not compared.
const HOLDS: Ampere = Ampere(1e-9);
const REACHES: Ohm = Ohm(1e8);
const CURRENT: f64 = 1.0;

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

fn diode(anode: u32, cathode: u32, model: DiodeModel) -> Element {
    Element::Diode {
        anode: NodeId(anode),
        cathode: NodeId(cathode),
        model,
    }
}

/// An LED that takes so many volts at 20 mA.
fn led(volts: f64, series: f64) -> DiodeModel {
    let junction = volts - 0.02 * series;
    DiodeModel {
        saturation: Ampere(0.02 * (-junction / (2.0 * 0.025_852)).exp()),
        emission: 2.0,
        series: Ohm(series),
    }
}

/// A 1N4148.
const SMALL_SIGNAL: DiodeModel = DiodeModel {
    saturation: Ampere(2.5e-9),
    emission: 1.75,
    series: Ohm(0.6),
};

/// A 2N2222.
const SWITCH: TransistorModel = TransistorModel {
    saturation: Ampere(1e-14),
    gain: 200.0,
    reverse_gain: 3.0,
};

/// A 2N7000, and a power MOSFET of logic level.
const GATES: [FieldModel; 2] = [
    FieldModel {
        threshold: Volt(2.1),
        steepness: 0.1,
    },
    FieldModel {
        threshold: Volt(1.5),
        steepness: 15.0,
    },
];

/// The nodes that something holds.
fn held(netlist: &Netlist, drives: &[Drive], solved: &dyn Circuit) -> Vec<bool> {
    let mut held = vec![false; netlist.nodes as usize];
    for (node, drive) in netlist.ports.iter().zip(drives) {
        held[node.0 as usize] |= *drive != Drive::HighZ;
    }
    let mut ties = Vec::new();
    for (n, element) in (0..).map(ElementId).zip(&netlist.elements) {
        let (a, b) = element.nodes();
        let is_tied = match element {
            Element::Resistor { resistance, .. } => resistance.0 <= REACHES.0,
            Element::Capacitor { .. } | Element::Coil { .. } => true,
            _ => solved.current(n).0.abs() >= HOLDS.0,
        };
        if is_tied {
            ties.push((a, b));
        }
        if let Some(base) = element.base()
            && solved.base_current(n).0.abs() >= HOLDS.0
        {
            // The current goes out through either end.
            ties.extend([(base, a), (base, b)]);
        }
    }
    let ends = |(a, b): (NodeId, NodeId)| (a.0 as usize, b.0 as usize);
    while let Some((a, b)) = ties
        .iter()
        .copied()
        .map(ends)
        .find(|&(a, b)| held[a] != held[b])
    {
        (held[a], held[b]) = (true, true);
    }
    held
}

/// Every voltage and every current of a circuit on both solvers.
struct Compared {
    voltages: Case,
    currents: Case,
}

impl Compared {
    fn new(name: &str) -> Self {
        Self {
            voltages: Case::new(format!("{name}, voltages")),
            currents: Case::new(format!("{name}, currents")),
        }
    }

    fn see(
        &mut self,
        (netlist, drives): (&Netlist, &[Drive]),
        ours: &dyn Circuit,
        theirs: &dyn Circuit,
        what: &str,
    ) {
        let held = held(netlist, drives, theirs);
        let nodes = (0..netlist.nodes).map(NodeId);
        for (node, _) in nodes.zip(held).filter(|(_, is_held)| *is_held) {
            let (a, b) = (ours.voltage(node), theirs.voltage(node));
            let apart = match (a, b) {
                (Some(a), Some(b)) => (a.0 - b.0).abs() / SUPPLY * 100.0,
                _ => f64::INFINITY,
            };
            self.voltages.saw(apart <= VOLTAGE, apart, || {
                format!("{what}, at {}: {a:?}, not {b:?}", node.0)
            });
        }
        for (n, element) in (0..).zip(&netlist.elements) {
            let id = ElementId(n);
            let mut both = vec![(ours.current(id).0, theirs.current(id).0)];
            if element.base().is_some() {
                both.push((ours.base_current(id).0, theirs.base_current(id).0));
            }
            for (a, b) in both {
                let apart = (a - b).abs() / b.abs().max(MILLIAMPERE) * 100.0;
                self.currents.saw(apart <= CURRENT, apart, || {
                    format!("{what}, through {element:?}: {a} A, not {b} A")
                });
            }
        }
    }

    /// A circuit with its ports driven, at some instants.
    fn at(
        &mut self,
        theirs: &mut Ngspice,
        (netlist, drives): (&Netlist, &[Drive]),
        instants: &[f64],
        what: &str,
    ) {
        let mut ours = Resistive::new();
        for circuit in [&mut ours as &mut dyn Circuit, theirs] {
            circuit.load(Time::ZERO, netlist).unwrap();
            drive_all(circuit, drives);
            circuit.settle().unwrap();
        }
        self.see((netlist, drives), &ours, theirs, what);
        for &seconds in instants {
            let to = Time::ZERO + span(seconds);
            go(&mut ours, to).unwrap();
            go(theirs, to).unwrap();
            let what = format!("{what}, after {seconds} s");
            self.see((netlist, drives), &ours, theirs, &what);
        }
    }

    fn cases(self) -> [Case; 2] {
        [self.voltages, self.currents]
    }
}

/// Seconds as a span, to the nanosecond.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn span(seconds: f64) -> Span {
    Span::from_ns((seconds * 1e9) as u64)
}

fn drive_all(circuit: &mut dyn Circuit, drives: &[Drive]) {
    for (port, drive) in (0..).map(PortId).zip(drives) {
        let drive = *drive;
        circuit.change(Change::Drive { port, drive }).unwrap();
    }
}

/// Moves a circuit to an instant, stopping wherever it asks to.
fn go(circuit: &mut dyn Circuit, to: Time) -> Result<(), EngineError> {
    while let Some(next) = circuit.next_event().filter(|next| *next < to) {
        circuit.advance(next)?;
    }
    circuit.advance(to)
}

/// Keeps a measure, and holds it to ngspice: everything as it says but the
/// cases named, of which at least the share beside each is, in parts in a
/// hundred.
fn keep(id: &str, cases: Vec<Case>, known: &[(&str, u64)]) {
    let measure = Measure {
        id: id.into(),
        against: Reference::Ngspice,
        unit: Unit::Percent,
        cases,
    };
    println!("{}", measure.told());
    for case in &measure.cases {
        println!("  {}: {} % at most", case.name, case.worst);
    }
    measure.keep().unwrap();
    for case in &measure.cases {
        let known = known.iter().find(|(name, _)| *name == case.name);
        let least = known.map_or(100, |(_, share)| *share);
        let is_well = case.compared > 0 && case.matched * 100 >= case.compared * least;
        assert!(is_well, "{}", measure.told());
    }
}

/// The ports of each: the supply, through the resistance of a pin, and ground.
#[test]
#[ignore = "needs libngspice"]
fn the_circuits_of_a_textbook_are_as_in_ngspice() {
    let pin = [source(5.0, 25.0), source(0.0, 0.05)];
    let ends = vec![NodeId(0), NodeId(1)];
    let mut theirs = ngspice();
    let mut cases = Vec::new();

    let mut divider = Compared::new("a divider");
    let values = [220.0, 1e3, 4.7e3, 10e3, 47e3, 100e3, 1e6];
    for high in values {
        for low in values {
            let netlist = Netlist {
                nodes: 3,
                elements: vec![resistor(0, 2, high), resistor(2, 1, low)],
                ports: ends.clone(),
            };
            divider.at(
                &mut theirs,
                (&netlist, &pin),
                &[],
                &format!("{high} Ω over {low} Ω"),
            );
        }
    }
    cases.extend(divider.cases());

    let mut light = Compared::new("an LED and its resistor");
    for (volts, series) in [(1.8, 5.0), (2.0, 5.0), (2.1, 6.0), (3.0, 8.0)] {
        for ohms in [47.0, 100.0, 220.0, 330.0, 470.0, 1e3, 10e3, 100e3] {
            for supply in [5.0, 3.3, 1.0, -5.0] {
                let netlist = Netlist {
                    nodes: 3,
                    elements: vec![resistor(0, 2, ohms), diode(2, 1, led(volts, series))],
                    ports: ends.clone(),
                };
                let drives = [source(supply, 25.0), pin[1]];
                let what = format!("{volts} V, {ohms} Ω, from {supply} V");
                light.at(&mut theirs, (&netlist, &drives), &[], &what);
            }
        }
    }
    cases.extend(light.cases());

    // An input that goes far past the supply, held near it by two diodes.
    let mut clamp = Compared::new("a clamp of two diodes");
    for input in -12..=12 {
        for ohms in [1e3, 10e3, 100e3] {
            let netlist = Netlist {
                nodes: 4,
                elements: vec![
                    resistor(3, 2, ohms),
                    diode(2, 0, SMALL_SIGNAL),
                    diode(1, 2, SMALL_SIGNAL),
                ],
                ports: vec![NodeId(0), NodeId(1), NodeId(3)],
            };
            let drives = [source(5.0, 0.5), pin[1], source(f64::from(input), 1.0)];
            clamp.at(
                &mut theirs,
                (&netlist, &drives),
                &[],
                &format!("{input} V, {ohms} Ω"),
            );
        }
    }
    cases.extend(clamp.cases());

    // A pin into the base, and a load from the supply to the collector.
    let mut switch = Compared::new("a transistor as a switch");
    for base in [330.0, 1e3, 4.7e3, 10e3, 100e3] {
        for load in [60.0, 220.0, 1e3, 10e3] {
            for level in [0.0, 0.5, 0.7, 5.0] {
                let netlist = Netlist {
                    nodes: 5,
                    elements: vec![
                        resistor(0, 2, load),
                        Element::Transistor {
                            collector: NodeId(2),
                            base: NodeId(3),
                            emitter: NodeId(1),
                            model: SWITCH,
                        },
                        resistor(4, 3, base),
                    ],
                    ports: vec![NodeId(0), NodeId(1), NodeId(4)],
                };
                let drives = [source(5.0, 0.5), pin[1], source(level, 25.0)];
                let what = format!("{base} Ω, load of {load} Ω, {level} V");
                switch.at(&mut theirs, (&netlist, &drives), &[], &what);
            }
        }
    }
    cases.extend(switch.cases());

    // The same with a voltage in place of a current. Both are the square law
    // well over the threshold; right under it ngspice has nothing at all.
    let mut gated = Compared::new("a field-effect transistor as a switch");
    for model in GATES {
        for load in [10.0, 60.0, 220.0, 1e3, 10e3] {
            for level in [0.0, 1.0, 2.5, 3.3, 5.0] {
                let netlist = Netlist {
                    nodes: 4,
                    elements: vec![
                        resistor(0, 2, load),
                        Element::Field {
                            drain: NodeId(2),
                            gate: NodeId(3),
                            source: NodeId(1),
                            model,
                        },
                    ],
                    ports: vec![NodeId(0), NodeId(1), NodeId(3)],
                };
                let drives = [source(5.0, 0.5), pin[1], source(level, 25.0)];
                let what = format!("{} A/V², {load} Ω, {level} V", model.steepness);
                gated.at(&mut theirs, (&netlist, &drives), &[], &what);
            }
        }
    }
    cases.extend(gated.cases());

    let mut charge = Compared::new("a capacitor that charges");
    for ohms in [1e3, 10e3, 100e3] {
        for farads in [100e-9, 1e-6, 10e-6, 100e-6] {
            let netlist = Netlist {
                nodes: 3,
                elements: vec![
                    resistor(0, 2, ohms),
                    Element::Capacitor {
                        a: NodeId(2),
                        b: NodeId(1),
                        capacitance: Farad(farads),
                    },
                ],
                ports: ends.clone(),
            };
            // From a tenth of its time constant to five of them.
            let instants = [0.1, 0.5, 1.0, 2.0, 3.0, 5.0].map(|n| n * ohms * farads);
            let what = format!("{ohms} Ω, {farads} F");
            charge.at(&mut theirs, (&netlist, &pin), &instants, &what);
        }
    }
    cases.extend(charge.cases());

    // The same with a current in place of a voltage, and then one against the
    // other, which goes around.
    let mut wound = Compared::new("a coil, alone and with a capacitor");
    for henries in [1e-3, 1e-2, 1e-1] {
        for (ohms, farads) in [
            (10.0, None),
            (100.0, None),
            (10.0, Some(1e-6)),
            (100.0, Some(1e-7)),
        ] {
            let node = if farads.is_some() { 3 } else { 1 };
            let mut elements = vec![
                resistor(0, 2, ohms),
                Element::Coil {
                    a: NodeId(2),
                    b: NodeId(node),
                    inductance: Henry(henries),
                    series: Ohm(20.0),
                },
            ];
            elements.extend(farads.map(|farads| Element::Capacitor {
                a: NodeId(3),
                b: NodeId(1),
                capacitance: Farad(farads),
            }));
            let netlist = Netlist {
                nodes: if farads.is_some() { 4 } else { 3 },
                elements,
                ports: ends.clone(),
            };
            let own = farads.map_or(henries / (ohms + 45.0), |f: f64| (henries * f).sqrt());
            let instants = [0.1, 0.5, 1.0, 2.0, 3.0, 5.0].map(|n| n * own);
            let what = format!("{ohms} Ω, {henries} H, {farads:?} F");
            wound.at(&mut theirs, (&netlist, &pin), &instants, &what);
        }
    }
    cases.extend(wound.cases());
    keep("circuits", cases, &[]);
}

/// States of a circuit compared in one example, at most: a strip of lights
/// goes through as many as there are colors.
const STATES: usize = 400;

/// The built-in solver, with ngspice asked about every new state of it.
struct Checked {
    ours: Resistive,
    theirs: Ngspice,
    /// The circuit as it is now, with what a hand moved.
    netlist: Netlist,
    drives: Vec<Drive>,
    seen: HashSet<String>,
    /// Neither has solved anything until it is first told to settle.
    is_solved: bool,
    found: Arc<Mutex<Compared>>,
}

impl Checked {
    /// With a capacitor the state is also what each of them holds, so ngspice
    /// goes along all the way. Without one it is only asked what it has not
    /// been.
    fn has_memory(&self) -> bool {
        let mut elements = self.netlist.elements.iter();
        elements.any(|element| matches!(element, Element::Capacitor { .. }))
    }

    fn compare(&self) {
        let what = format!("at {} s", (self.ours.now() - Time::ZERO).as_secs_f64());
        let mut found = self.found.lock().unwrap();
        let circuit = (&self.netlist, &self.drives[..]);
        found.see(circuit, &self.ours, &self.theirs, &what);
    }
}

impl Circuit for Checked {
    fn load(&mut self, at: Time, netlist: &Netlist) -> Result<(), EngineError> {
        self.netlist = netlist.clone();
        self.drives = vec![Drive::HighZ; netlist.ports.len()];
        self.seen.clear();
        self.is_solved = false;
        self.theirs.load(at, netlist)?;
        self.ours.load(at, netlist)
    }

    fn now(&self) -> Time {
        self.ours.now()
    }

    fn next_event(&self) -> Option<Time> {
        self.ours.next_event()
    }

    fn advance(&mut self, to: Time) -> Result<(), EngineError> {
        self.ours.advance(to)?;
        if self.has_memory() {
            go(&mut self.theirs, to)?;
            if self.is_solved {
                self.compare();
            }
        }
        Ok(())
    }

    fn change(&mut self, change: Change) -> Result<(), EngineError> {
        match change {
            Change::Drive { port, drive } => self.drives[port.0 as usize] = drive,
            Change::Resistance {
                element,
                resistance: new,
            } => {
                let element = &mut self.netlist.elements[element.0 as usize];
                if let Element::Resistor { resistance, .. } = element {
                    *resistance = new;
                }
            }
            _ => {}
        }
        self.theirs.change(change)?;
        self.ours.change(change)
    }

    fn settle(&mut self) -> Result<(), EngineError> {
        self.ours.settle()?;
        if !self.has_memory() {
            if self.seen.len() >= STATES {
                return Ok(());
            }
            let state = format!("{:?}{:?}", self.drives, self.netlist.elements);
            if !self.seen.insert(state) {
                return Ok(());
            }
        }
        self.theirs.settle()?;
        self.is_solved = true;
        self.compare();
        Ok(())
    }

    fn piece(&self, node: NodeId) -> u32 {
        self.ours.piece(node)
    }

    fn voltage(&self, node: NodeId) -> Option<Volt> {
        self.ours.voltage(node)
    }

    fn current(&self, element: ElementId) -> Ampere {
        self.ours.current(element)
    }

    fn base_current(&self, element: ElementId) -> Ampere {
        self.ours.base_current(element)
    }

    fn port_current(&self, port: PortId) -> Ampere {
        self.ours.port_current(port)
    }
}

fn wait(built: &mut Built, ms: u64) {
    let until = built.bench.now() + Span::from_ms(ms);
    built.run_until(until).unwrap();
}

/// Runs an example, and moves all there is to move on it.
fn play(name: &str, folder: &Path) -> Compared {
    let read = |path: &Path| fs::read_to_string(path).unwrap();
    let project = Project::read(&read(&folder.join(format!("{name}.json")))).unwrap();
    // Some have the program of another.
    let own = folder.join(format!("{name}.hex"));
    let blink = folder.join("../blink/blink.hex");
    let program = parse_hex(&read(if own.exists() { &own } else { &blink })).unwrap();
    let found = Arc::new(Mutex::new(Compared::new(name)));
    let bench = Bench::with_circuit(Box::new(Checked {
        ours: Resistive::new(),
        theirs: ngspice(),
        netlist: Netlist::default(),
        drives: Vec::new(),
        seen: HashSet::new(),
        is_solved: false,
        found: Arc::clone(&found),
    }));
    let mut built = build_on(bench, &project, &program).unwrap();
    wait(&mut built, 200);
    for (n, part) in project.parts.iter().enumerate() {
        match part.kind.package().id.as_str() {
            "button" => {
                built.press(n, true).unwrap();
                wait(&mut built, 60);
                built.press(n, false).unwrap();
                wait(&mut built, 40);
            }
            "potentiometer" => {
                for turn in [0.0, 0.3, 1.0] {
                    built.set(n, part.kind.with("turn", turn)).unwrap();
                    wait(&mut built, 50);
                }
            }
            "light_sensor" => {
                for light in [0.0, 0.5, 1.0] {
                    built.set(n, part.kind.with("light", light)).unwrap();
                    wait(&mut built, 50);
                }
            }
            _ => {}
        }
    }
    drop(built);
    let found = Arc::into_inner(found).expect("the bench is gone");
    found.into_inner().unwrap()
}

#[test]
#[ignore = "needs libngspice"]
fn the_circuits_of_the_examples_are_as_in_ngspice() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut names: Vec<String> = fs::read_dir(&examples)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| examples.join(name).join(format!("{name}.json")).exists())
        .collect();
    names.sort_unstable();
    assert!(names.len() >= 18, "{names:?}");
    // Each has a library of its own, so they go side by side.
    let cases = std::thread::scope(|scope| {
        let running: Vec<_> = names
            .iter()
            .map(|name| (name, examples.join(name)))
            .map(|(name, folder)| scope.spawn(move || play(name, &folder)))
            .collect();
        let found = running.into_iter().map(|one| one.join().unwrap());
        found.flat_map(Compared::cases).collect()
    });
    // Ours moves a capacitor by 20 mV a step at least, and takes one that is
    // 2 mV from where it is going to be there. The one of the fan charges
    // through a tenth of an ohm: its last steps are as long as its time
    // constant, and 2 mV are a current of 20 mA. That of the conveyor, beside
    // its supply, through a hundredth: they are 200 mA there.
    let known = [("conveyor, currents", 95), ("fan, currents", 95)];
    keep("examples", cases, &known);
}
