//! A run repeats itself: the same project run twice, and run at once or in
//! many small steps, ends in the same state at the same simulated time.

use protobench_contracts::{PinId, Span, Time};
use protobench_engine_avr::{PINS, parse_hex};
use protobench_project::{Built, Kind, Project, build};

macro_rules! examples {
    ($($project:literal $program:literal),* $(,)?) => {
        [$((
            $project,
            include_str!(concat!("../../../examples/", $project, "/", $project, ".json")),
            include_str!(concat!("../../../examples/", $program, "/", $program, ".hex")),
        )),*]
    };
}

const EXAMPLES: [(&str, &str, &str); 18] = examples![
    "blink" "blink",
    "chaser" "chaser",
    "crossing" "crossing",
    "dimmer" "dimmer",
    "fan" "fan",
    "filter" "filter",
    "loose" "blink",
    "melody" "melody",
    "nightlight" "nightlight",
    "parking" "parking",
    "plotter" "plotter",
    "rainbow" "rainbow",
    "safe" "safe",
    "stored" "blink",
    "talk" "talk",
    "thermometer" "thermometer",
    "volume" "volume",
    "weather" "weather",
];

/// Long enough for every program to be past its start.
const LASTS: Span = Span::from_ms(260);

/// What is so or not so, and has to be the same to the last bit.
#[derive(Debug, PartialEq)]
struct State {
    now: Time,
    /// How often the wires changed.
    events: u64,
    volts: Vec<Option<u64>>,
    amperes: Vec<u64>,
    said: Vec<u8>,
    /// What displays and strips show, and what buzzers were given.
    shown: Vec<String>,
}

/// What adds up over time: a sum made in more pieces is rounded more often.
struct Sums(Vec<f64>);

impl Sums {
    fn is_near(&self, other: &Self) -> bool {
        let near = |(a, b): (&f64, &f64)| (a - b).abs() <= 1e-9 * a.abs().max(b.abs());
        self.0.len() == other.0.len() && self.0.iter().zip(&other.0).all(near)
    }
}

/// Runs a project, never for more than `step` at a time.
fn run(project: &str, hex: &str, step: Span) -> (State, Sums) {
    let project = Project::read(project).unwrap();
    let mut built = build(&project, &parse_hex(hex).unwrap()).unwrap();
    // Someone does something half way.
    for end in [LASTS.as_ps() / 2, LASTS.as_ps()].map(Time::from_ps) {
        while built.bench.now() < end {
            let next = (built.bench.now() + step).min(end);
            built.run_until(next).unwrap();
        }
        built.serial.send(end, b"on\nknob\n");
        for (n, part) in project.parts.iter().enumerate() {
            if part.kind == Kind::Button {
                built.press(n, true).unwrap();
            }
        }
    }
    look(&project, &built)
}

fn look(project: &Project, built: &Built) -> (State, Sums) {
    let parts = 0..project.parts.len();
    let ends = project.wires.iter().flat_map(|w| [w.from, w.to]);
    let legs = project.parts.iter().flat_map(|p| p.legs.iter().copied());
    let nets = ends.chain(legs).filter_map(|t| built.net(t));
    let pins = (0..PINS).map(|n| built.bench.energy(built.chip, PinId(n)).unwrap());
    let shown = |n: usize| {
        let strip = built.pixels(n).map(|p| (p.colors(), p.shows(), p.strays()));
        let panel = built.panel(n).map(protobench_parts::Panel::dots);
        let screen = built.screen(n).map(protobench_parts::Screen::dots);
        let tone = built.tone(n).map(protobench_parts::Tone::rises);
        format!(
            "{strip:?} {panel:?} {screen:?} {tone:?} {:?}",
            built.moves(n)
        )
    };
    let state = State {
        now: built.bench.now(),
        events: built.bench.events(),
        volts: nets
            .map(|net| built.bench.voltage(net).map(|v| v.0.to_bits()))
            .collect(),
        amperes: parts
            .clone()
            .flat_map(|n| built.currents(n))
            .map(f64::to_bits)
            .collect(),
        said: built.serial.take(),
        shown: parts.clone().map(shown).collect(),
    };
    let sums = parts
        .flat_map(|n| {
            let charges = built.branch_charges(n).into_iter().flatten();
            charges.chain([built.volt_seconds(n)])
        })
        .chain(pins.flat_map(|e| [e.delivered.0, e.dissipated.0]))
        .collect();
    (state, Sums(sums))
}

#[test]
fn the_same_project_run_twice_ends_the_same() {
    for (name, project, hex) in EXAMPLES {
        let (first, sums) = run(project, hex, Span::from_ms(1));
        let (second, others) = run(project, hex, Span::from_ms(1));
        assert_eq!(first, second, "{name}");
        assert!(first.now == Time::ZERO + LASTS, "{name}");
        let bits = |sums: Sums| sums.0.into_iter().map(f64::to_bits).collect::<Vec<_>>();
        assert_eq!(bits(sums), bits(others), "{name}");
    }
}

#[test]
fn a_project_run_at_once_or_in_small_steps_ends_the_same() {
    for (name, project, hex) in EXAMPLES {
        let kinds = Project::read(project).unwrap().parts;
        let has = |is: fn(&Kind) -> bool| kinds.iter().any(|part| is(&part.kind));
        // A capacitor moves in steps of its own, and a step of the run ends
        // one: how it is cut shows in the last digits of its voltage.
        if has(|k| matches!(k, Kind::Capacitor { .. } | Kind::Electrolytic { .. })) {
            continue;
        }
        // What moves is looked at once a millisecond from where a run began,
        // so there a step is a whole number of them.
        let moves = has(|k| {
            use Kind::{Encoder, Lcd, Motor, Oled, Relay, Servo, Ws2812};
            matches!(
                k,
                Encoder { .. } | Lcd | Motor | Oled | Relay | Servo | Ws2812
            )
        });
        let step = if moves {
            Span::from_ms(1)
        } else {
            Span::from_ps(37_123_457)
        };
        let (whole, sums) = run(project, hex, LASTS);
        let (cut, others) = run(project, hex, step);
        assert_eq!(whole, cut, "{name}");
        assert!(sums.is_near(&others), "{name}");
    }
}
