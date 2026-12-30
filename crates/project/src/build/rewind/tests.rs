use protobench_contracts::{PinId, Span, Time};
use protobench_core::BenchError;
use protobench_engine_avr::{PINS, parse_hex};

use super::Built;
use crate::{Did, FORMAT, Kind, License, Part, Project, Terminal, Wire, build, kind::every};

#[path = "../../../tests/all/mod.rs"]
mod all;

/// The same part after a hand did something to it, the `n`th time.
fn touched(kind: Kind, n: u32) -> Kind {
    let (is_odd, share) = (n % 2 == 1, f64::from(n % 10) / 10.0);
    match kind {
        Kind::Switch { .. } => Kind::Switch { closed: is_odd },
        Kind::MotionSensor { .. } => Kind::MotionSensor { moving: is_odd },
        Kind::Encoder { position } => Kind::Encoder {
            position: position + if is_odd { 3 } else { -2 },
        },
        Kind::LightSensor { .. } => Kind::LightSensor { light: share },
        Kind::Potentiometer { ohms, .. } => Kind::Potentiometer { ohms, turn: share },
        Kind::TemperatureSensor { .. } => Kind::TemperatureSensor {
            celsius: 10.0 + 40.0 * share,
        },
        Kind::DistanceSensor { .. } => Kind::DistanceSensor {
            cm: 5.0 + 200.0 * share,
        },
        Kind::Dht11 { .. } => Kind::Dht11 {
            celsius: 10.0 + share,
            humidity: 50.0 + share,
        },
        Kind::Dht22 { .. } => Kind::Dht22 {
            celsius: 10.0 + share,
            humidity: 50.0 + share,
        },
        other => other,
    }
}

/// A bench and all that is done to it, one step after another. The steps are
/// not all as long.
struct Run {
    project: Project,
    built: Built,
}

impl Run {
    fn new(project: &Project, program: &[u16]) -> Self {
        Self {
            project: project.clone(),
            built: build(project, program).unwrap(),
        }
    }

    /// Does the `n`th step, and tells all there is to tell of it.
    fn step(&mut self, n: u32) -> (Did, Vec<u8>) {
        let built = &mut self.built;
        for (at, part) in self.project.parts.iter().enumerate() {
            if n % 7 != 3 {
                continue;
            }
            let kind = touched(built.kind(at).unwrap(), n / 7);
            built.set(at, kind).unwrap();
            if matches!(part.kind, Kind::Button | Kind::Encoder { .. }) {
                built.press(at, (n / 7).is_multiple_of(3)).unwrap();
            }
            if part.kind == Kind::Keypad {
                let key = usize::try_from(n / 14 % 16).unwrap();
                built.press_key(at, key, (n / 7).is_multiple_of(2)).unwrap();
            }
        }
        if n % 11 == 5 {
            built.serial.send(built.bench.now(), b"on\nknob\n");
        }
        let long = if n % 5 == 4 { 370 } else { 1_000 };
        let until = built.bench.now() + Span::from_us(long);
        built.run_until(until).unwrap();
        (built.did(), built.serial.take())
    }

    fn state(&self) -> Vec<u8> {
        let mut kept = Vec::new();
        self.built.snapshot(&mut kept).unwrap();
        kept
    }
}

/// Where two states are not the same, instead of all of both.
fn is_same(one: &[u8], other: &[u8], what: &str) {
    let first = one.iter().zip(other).position(|(a, b)| a != b);
    assert_eq!((first, one.len()), (None, other.len()), "{what}");
}

/// Runs to the end, and goes back to each of these steps and on to the end
/// again, the last first and then the other way; and to the middle one in a
/// bench that never ran.
fn goes_back(name: &str, project: &Project, program: &[u16], steps: [u32; 4], end: u32) {
    let mut run = Run::new(project, program);
    let (mut kept, mut did) = (Vec::new(), Vec::new());
    for n in 0..end {
        if steps.contains(&n) {
            let kinds: Vec<_> = (0..project.parts.len())
                .map(|p| run.built.kind(p))
                .collect();
            kept.push((n, run.built.bench.now(), kinds, run.state()));
        }
        did.push(run.step(n));
    }
    let last = run.state();

    let again = |run: &mut Run, which: usize| {
        let (step, now, kinds, state) = &kept[which];
        let what = format!("{name} from step {step}");
        run.built.rewind(state).unwrap();
        assert_eq!(run.built.bench.now(), *now, "{what}");
        for (part, kind) in kinds.iter().enumerate() {
            assert_eq!(run.built.kind(part), *kind, "{what}");
        }
        is_same(&run.state(), state, &what);
        for n in *step..end {
            let same = run.step(n) == did[n as usize];
            assert!(same, "{what}: step {n} is not what it was");
        }
        is_same(&run.state(), &last, &what);
    };
    for which in [3, 2, 1, 0, 2] {
        again(&mut run, which);
    }
    again(&mut Run::new(project, program), 2);
}

#[test]
fn every_example_goes_back_to_any_instant_and_on_again_to_the_last_bit() {
    for (name, project, hex) in all::EXAMPLES {
        let project = Project::read(project).unwrap();
        // Before anything ran; as it starts; and well into it.
        goes_back(
            name,
            &project,
            &parse_hex(hex).unwrap(),
            [0, 1, 40, 97],
            130,
        );
    }
}

/// Puts another number on the pins of its three ports, all the time:
/// ldi r16,0xff; out DDRB; out DDRC; out DDRD; ldi r17,1; ldi r18,0x1d;
/// then for ever: lsl r17; brcc .+2; eor r17,r18; out PORTB,r17;
/// mov r20,r17; swap r20; out PORTC,r20; out PORTD,r20; and it waits:
/// ldi r19,200; dec r19; brne .-4; rjmp
const RESTLESS: [u16; 18] = [
    0xef0f, 0xb904, 0xb907, 0xb90a, 0xe011, 0xe12d, 0x0f11, 0xf408, 0x2712, 0xb915, 0x2f41, 0x9542,
    0xb948, 0xb94b, 0xec38, 0x953a, 0xf7f1, 0xcff4,
];

/// A part with power on the legs that take it, and a pin on each other.
fn alone(kind: Kind) -> Project {
    let mut pins = (2..14)
        .map(Terminal::Digital)
        .chain((0..6).map(Terminal::Analog));
    let names = kind.legs();
    let loose = |n: usize| Terminal::Loose(u16::try_from(n + 1).unwrap());
    let mut to = |name: &str| match name {
        "VCC" => Terminal::Five,
        "+" if names.len() > 2 => Terminal::Five,
        "GND" | "-" => Terminal::Ground,
        _ => pins.next().unwrap(),
    };
    let wires = names.iter().enumerate().map(|(n, name)| Wire {
        from: loose(n),
        to: to(name),
        color: "#2b2d31".into(),
    });
    let wires = wires.collect();
    Project {
        format: FORMAT,
        name: "Alone".into(),
        license: License::Cc0,
        author: None,
        firmware: "alone.hex".into(),
        source: None,
        repository: None,
        apart: false,
        breadboard: true,
        parts: vec![Part {
            id: "X1".into(),
            kind,
            legs: (0..names.len()).map(loose).collect(),
            stand: None,
            turn: 0,
            name: None,
            locked: false,
        }],
        wires,
        generators: Vec::new(),
        rest: serde_json::Map::new(),
    }
}

#[test]
fn every_kind_of_part_goes_back_to_any_instant_and_on_again_to_the_last_bit() {
    for kind in every() {
        let name = format!("{kind:?}");
        goes_back(&name, &alone(kind), &RESTLESS, [0, 1, 18, 26], 40);
    }
}

#[test]
fn what_is_not_a_state_of_this_bench_is_refused() {
    let button = alone(Kind::Button);
    let mut run = Run::new(&button, &RESTLESS);
    run.step(0);
    let state = run.state();
    let other = Run::new(&alone(Kind::Keypad), &RESTLESS).state();
    assert_eq!(run.built.rewind(&other), Err(BenchError::Unfit));
    assert_eq!(run.built.rewind(&[]), Err(BenchError::Unfit));
    let mut longer = state.clone();
    longer.push(0);
    assert_eq!(run.built.rewind(&longer), Err(BenchError::Unfit));
    for part in 1..64 {
        let cut = &state[..state.len() * part / 64];
        assert!(run.built.rewind(cut).is_err(), "{} bytes", cut.len());
    }
    // And after all that it still goes back to its own.
    run.built.rewind(&state).unwrap();
    is_same(&run.state(), &state, "its own");
}

/// All there is to see of a bench, the sums it made on the way with them, to
/// the last bit.
fn look(built: &Built) -> (Vec<u64>, String) {
    let parts = 0..built.parts.len();
    let mut all = vec![built.bench.now().as_ps(), built.bench.events()];
    for part in parts.clone() {
        all.extend(built.currents(part).into_iter().map(f64::to_bits));
        let charges = built.branch_charges(part).into_iter().flatten();
        all.extend(charges.map(f64::to_bits));
        all.push(built.volt_seconds(part).to_bits());
        all.push(built.voltage(part).to_bits());
        all.push(built.moves(part).angle.to_bits());
    }
    for pin in 0..PINS {
        let energy = built.bench.energy(built.chip, PinId(pin)).unwrap();
        all.extend([energy.delivered.0, energy.dissipated.0].map(f64::to_bits));
    }
    let chip = built.avr().unwrap();
    all.extend([chip.cycles(), u64::from(chip.program_counter())]);
    all.extend((0..0x900).map(|at| chip.data(at).map_or(256, u64::from)));
    let shown = parts.map(|part| {
        let panel = built.panel(part).map(crate::Panel::dots);
        let screen = built.screen(part).map(crate::Screen::dots);
        format!("{panel:?} {screen:?} {:?}", built.pixels(part))
    });
    (all, shown.collect())
}

#[test]
fn a_run_a_debugger_stopped_goes_as_one_that_ended_at_those_instants() {
    let (mut stops, mut others) = (0, Vec::new());
    for (name, project, hex) in all::EXAMPLES {
        let (project, program) = (Project::read(project).unwrap(), parse_hex(hex).unwrap());
        let [mut stopped, mut cut] = [(); 2].map(|()| build(&project, &program).unwrap());
        let at = |ms| Time::ZERO + Span::from_ms(ms);
        for built in [&mut stopped, &mut cut] {
            built.run_until(at(60)).unwrap();
        }
        // Somewhere it comes back to, more often than not.
        let here = stopped.avr().unwrap().program_counter();
        stopped.avr_mut().unwrap().stop_at(&[here]);
        for _ in 0..200 {
            let ran = stopped.run_until(at(80));
            cut.run_until(stopped.bench.now()).unwrap();
            assert_eq!(cut.bench.now(), stopped.bench.now(), "{name}");
            if ran.is_ok() {
                break;
            }
            assert_eq!(ran, Err(BenchError::Paused), "{name}");
            stops += 1;
        }
        stopped.avr_mut().unwrap().stop_at(&[]);
        for built in [&mut stopped, &mut cut] {
            built.run_until(at(90)).unwrap();
        }
        // All of them are told, and where: one alone says little of why.
        let ((one, shown), (other, wants)) = (look(&stopped), look(&cut));
        let first = one.iter().zip(&other).position(|(a, b)| a != b);
        let is_same = (shown == wants, stopped.did() == cut.did());
        if (first, is_same) != (None, (true, true)) {
            others.push((name, first, is_same));
        }
        assert_eq!(stopped.serial.take(), cut.serial.take(), "{name}");
    }
    assert_eq!(others, []);
    assert!(stops > 300, "{stops}");
}
