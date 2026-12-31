//! What takes too much gets hot, in the time it takes to see it, and only
//! that: on a bench where all is well nothing does.

mod table;

use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;
use protobench_project::{
    Built, Check, Deed, Harm, Hurt, Kind, Project, Record, Severity, State, Suffers, Terminal,
    Trouble, Wish, build, findings, why,
};
use table::{RED, forever, high, ohms, table, toggle, wait};

struct Run {
    project: Project,
    built: Built,
    record: Record,
}

impl Run {
    fn new(project: Project, program: &[u16]) -> Self {
        let built = build(&project, program).unwrap();
        Self {
            project,
            built,
            record: Record::default(),
        }
    }

    fn run(&mut self, ms: u64) {
        for _ in 0..ms / 5 {
            let until = self.built.bench.now() + Span::from_ms(5);
            self.built.run_until(until).unwrap();
            let did = self.built.did();
            self.record.note(&self.project, &self.built, &did);
        }
    }

    fn after(mut self, ms: u64) -> Self {
        self.run(ms);
        self
    }

    fn all(&self) -> Vec<Harm> {
        self.built.harms()
    }

    /// What happens to a part, and how far it went.
    fn part(&self, part: usize) -> Option<(Hurt, f64)> {
        let all = self.all();
        let found = all.iter().find(|harm| harm.what == Suffers::Part(part));
        found.map(|harm| (harm.hurt, harm.heat))
    }
}

/// A light on 5 V with this much in line with it.
fn lamp(value: f64) -> Project {
    let parts = [("D1", *RED), ("R1", ohms(value))];
    table(&parts, &[["5V", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]])
}

#[test]
fn a_light_with_too_much_through_it_is_lost_in_seconds_and_a_right_one_never() {
    let idle = forever(&[], &[]);
    let mut run = Run::new(lamp(47.0), &idle).after(200);
    let (hurt, heat) = run.part(0).unwrap();
    assert!(
        hurt == Hurt::Glares && (0.01..0.5).contains(&heat),
        "{heat}"
    );
    assert!(!run.built.is_lost(0));
    run.run(8_000);
    assert!(run.built.is_lost(0));
    // The resistor stands it: a quarter of a watt is more than that.
    assert_eq!(run.part(1), None);

    assert_eq!(Run::new(lamp(220.0), &idle).after(2_000).all(), []);
}

#[test]
fn a_resistor_is_warmed_by_what_goes_through_it_on_average() {
    let across = |value| table(&[("R1", ohms(value))], &[["5V", "R1.1"], ["R1.2", "GND"]]);
    let idle = forever(&[], &[]);
    // Half a watt.
    let run = Run::new(across(50.0), &idle).after(6_000);
    assert_eq!(run.part(0).unwrap().0, Hurt::Chars);
    assert!(run.built.is_lost(0));
    // The checker says the same of it.
    let found = findings(&run.project, Some(&run.record.facts()));
    assert_eq!((found.len(), found[0].severity), (1, Severity::Breaks));
    let limit = (0.25_f64 / 50.0).sqrt();
    assert!(matches!(
        found[0].trouble,
        Trouble::PartOver { limit: Some(told), .. } if (told - limit).abs() < 1e-9
    ));
    // A quarter of it.
    let run = Run::new(across(200.0), &idle).after(1_000);
    assert_eq!(run.all(), []);
}

#[test]
fn a_capacitor_the_wrong_way_around_swells_and_one_that_is_right_does_not() {
    let kind = Kind::ours("electrolytic").with("farads", 1e-4);
    let on = |plus, minus| table(&[("C1", kind)], &[[plus, "C1.+"], [minus, "C1.-"]]);
    let idle = forever(&[], &[]);
    let run = Run::new(on("GND", "5V"), &idle).after(1_500);
    let (hurt, heat) = run.part(0).unwrap();
    assert!(hurt == Hurt::Swells && (0.3..0.7).contains(&heat), "{heat}");
    assert_eq!(Run::new(on("5V", "GND"), &idle).after(1_500).all(), []);
}

#[test]
fn a_pin_that_gives_too_much_glows_and_cools_once_it_stops() {
    let project = table(&[("R1", ohms(30.0))], &[["D8", "R1.1"], ["R1.2", "GND"]]);
    let run = Run::new(project, &forever(&[high(8)], &[])).after(600);
    let pin = |run: &Run| {
        let all = run.all();
        let found = all
            .iter()
            .find(|harm| harm.what == Suffers::Pin(Terminal::Digital(8)));
        found.copied()
    };
    let hot = pin(&run).unwrap();
    assert!(hot.hurt == Hurt::Glows && hot.heat >= 1.0);
    // On for a while, and then never again.
    let project = run.project.clone();
    let once = [high(8), wait(40), toggle(8)];
    let mut run = Run::new(project, &forever(&once, &[])).after(480);
    assert!(pin(&run).is_some());
    run.run(4_000);
    assert_eq!(run.all(), []);
}

#[test]
fn a_short_circuit_heats_the_wires_that_carry_it_and_no_other() {
    let wires = [["5V", "a1"], ["b1", "GND"], ["D8", "a9"]];
    let idle = forever(&[], &[]);
    let run = Run::new(table(&[], &wires), &idle).after(600);
    let hot = |run: &Run| -> Vec<Suffers> { run.all().iter().map(|harm| harm.what).collect() };
    assert_eq!(hot(&run), [Suffers::Wire(0), Suffers::Wire(1)]);

    // By a button, only while it is held.
    let wires = [["5V", "S1.1"], ["S1.2", "GND"], ["D8", "a9"]];
    let mut run = Run::new(table(&[("S1", Kind::ours("button"))], &wires), &idle).after(100);
    assert_eq!(run.all(), []);
    run.built.press(0, true).unwrap();
    run.run(600);
    assert_eq!(hot(&run), [Suffers::Wire(0), Suffers::Wire(1)]);
    run.built.press(0, false).unwrap();
    run.run(4_000);
    assert_eq!(run.all(), []);
}

#[test]
fn a_part_that_burns_opens_the_circuit_until_another_takes_its_place() {
    let mut run = Run::new(lamp(47.0), &forever(&[], &[]));
    let lights = |run: &Run| run.built.current(0) > 0.001;
    assert_eq!(run.built.lost(), [0; 0]);
    run.run(8_000);
    assert!(lights(&run));
    assert_eq!(run.built.lost(), [0]);
    assert!(run.built.burn(0).unwrap() && run.built.is_burnt(0));
    run.run(4_000);
    assert!(!lights(&run));
    assert_eq!(run.built.lost(), [0; 0]);
    // Cold, it is still burnt.
    let all = run.all();
    assert!(
        all.len() == 1 && all[0].is_burnt && all[0].heat <= 0.0,
        "{all:?}"
    );

    // Asked why it does not light, that is what is told, and what did it.
    let wish = Wish {
        part: 0,
        deed: Deed::Lights,
        when: None,
    };
    let answer = why(&run.project, &run.built, &run.record, wish).unwrap();
    let stop = answer.stop().unwrap();
    assert_eq!((stop.check, stop.state), (Check::Whole, State::Broken));
    let cause = stop.finding.as_ref().map(|finding| finding.trouble);
    assert!(
        matches!(cause, Some(Trouble::Burnt { most: Some(_), .. })),
        "{cause:?}"
    );
    // And so when it is another that it is in line with.
    let line = [("D1", *RED), ("R1", ohms(220.0)), ("D2", *RED)];
    let wires = [
        ["5V", "R1.1"],
        ["R1.2", "D1.+"],
        ["D1.-", "D2.+"],
        ["D2.-", "GND"],
    ];
    let mut two = Run::new(table(&line, &wires), &forever(&[], &[]));
    two.built.burn(2).unwrap();
    two.run(400);
    let answer = why(&two.project, &two.built, &two.record, wish).unwrap();
    let stop = answer.stop().unwrap();
    assert_eq!((stop.check, &stop.parts[..]), (Check::Whole, &[2][..]));

    run.built.replace(0).unwrap();
    assert_eq!(run.all(), []);
    run.run(100);
    assert!(lights(&run) && !run.built.is_lost(0));
}

#[test]
fn what_burned_is_a_problem_with_what_burned_it_until_another_takes_its_place() {
    let idle = forever(&[], &[]);
    let told = |run: &Run| {
        let all = findings(&run.project, Some(&run.record.facts()));
        all.into_iter()
            .map(|it| (it.trouble, it.severity, it.parts))
            .collect::<Vec<_>>()
    };
    let mut run = Run::new(lamp(47.0), &idle).after(5_000);
    let through = run.built.current(0);
    run.built.burn(0).unwrap();
    // Long after nothing goes through it any more.
    run.run(4_000);
    let all = told(&run);
    let [
        (
            Trouble::Burnt {
                most: Some(most),
                reversed: None,
            },
            Severity::Breaks,
            parts,
        ),
    ] = &all[..]
    else {
        panic!("{all:?}");
    };
    assert!((most - through).abs() < 1e-3 && *most > 0.03, "{most}");
    assert_eq!(parts, &[0]);
    assert_eq!(run.built.burnt_by(0), Some(*most));

    // On the bench that takes the place of this one it is told the same, and
    // what is replaced is told as such with nothing having run.
    let mut other = Run::new(lamp(220.0), &idle);
    other.built.burn_by(0, *most).unwrap();
    other.run(100);
    assert_eq!(told(&other), all);
    other.built.replace(0).unwrap();
    other.record.note_now(&other.built);
    assert_eq!((told(&other), other.built.burnt_by(0)), (Vec::new(), None));

    // A capacitor bursts by its voltage, and not by a current.
    let kind = Kind::ours("electrolytic").with("farads", 1e-4);
    let wires = [["GND", "C1.+"], ["5V", "C1.-"]];
    let mut run = Run::new(table(&[("C1", kind)], &wires), &idle).after(4_000);
    assert_eq!(run.built.lost(), [0]);
    run.built.burn(0).unwrap();
    run.run(100);
    let found = told(&run).into_iter().find_map(|(it, ..)| match it {
        Trouble::Burnt { most, reversed } => Some((most, reversed)),
        _ => None,
    });
    let (most, reversed) = found.unwrap();
    assert!(most.is_none() && reversed.is_some_and(|volts| (4.5..5.5).contains(&volts)));
}

#[test]
fn what_has_a_chip_inside_does_not_burn() {
    let parts = [("U1", Kind::ours("shift_register"))];
    let wires = [["5V", "U1.VCC"], ["U1.GND", "GND"]];
    let mut run = Run::new(table(&parts, &wires), &forever(&[], &[]));
    assert!(!run.built.burn(0).unwrap() && !run.built.is_burnt(0));
}

#[test]
fn what_burnt_is_whole_again_before_the_instant_it_burnt() {
    let state = |run: &Run| {
        let mut state = Vec::new();
        run.built.snapshot(&mut state).unwrap();
        state
    };
    let told = |run: &Run| (run.all(), run.built.burnt_by(0), run.built.current(0));
    let idle = forever(&[], &[]);
    let mut run = Run::new(lamp(47.0), &idle).after(400);
    let (warm, was) = (state(&run), told(&run));
    assert!(
        was.1.is_none() && was.0.len() == 1 && was.2 > 0.001,
        "{was:?}"
    );
    run.run(2_000);
    assert!(run.built.burn(0).unwrap());
    run.run(500);
    let (burnt, is) = (state(&run), told(&run));
    assert!(is.1.is_some_and(|by| by > 0.03) && is.2 < 1e-6, "{is:?}");

    // In the same bench, and in one where nothing ran.
    for mut other in [run, Run::new(lamp(47.0), &idle)] {
        other.built.rewind(&warm).unwrap();
        assert_eq!(told(&other), was);
        // It takes as long to burn as it took, and is the same then.
        other.run(2_000);
        assert_eq!(other.built.lost(), [0]);
        other.built.burn(0).unwrap();
        other.run(500);
        assert!(told(&other) == is && state(&other) == burnt);
        // To where it was burnt it goes too, and one put in its place works.
        other.built.rewind(&warm).unwrap();
        other.built.rewind(&burnt).unwrap();
        assert_eq!(told(&other), is);
        other.built.replace(0).unwrap();
        other.run(5);
        assert!(other.built.current(0) > 0.001);
    }
}

#[test]
fn whatever_burns_goes_back_to_it_and_on_again_to_the_last_bit() {
    let parts = [
        ("R1", ohms(220.0)),
        ("D1", *RED),
        ("C1", Kind::ours("electrolytic").with("farads", 1e-4)),
        ("R2", ohms(1_000.0)),
        ("Q1", Kind::ours("transistor")),
        ("R3", ohms(100.0)),
        ("S1", Kind::ours("button")),
    ];
    let wires = [
        ["D8", "R1.1"],
        ["R1.2", "D1.+"],
        ["R1.2", "C1.+"],
        ["C1.-", "GND"],
        ["D1.-", "GND"],
        ["D8", "R2.1"],
        ["R2.2", "Q1.B"],
        ["5V", "R3.1"],
        ["R3.2", "Q1.C"],
        ["Q1.E", "GND"],
        ["5V", "S1.1"],
        ["S1.2", "a1"],
    ];
    let blinks = [toggle(8), wait(2)].concat();
    let program = forever(&[high(8)], &[blinks]);
    let step = |run: &mut Run| {
        let until = run.built.bench.now() + Span::from_ms(5);
        run.built.run_until(until).unwrap();
        let currents: Vec<_> = (0..parts.len()).map(|n| run.built.currents(n)).collect();
        (run.built.did(), currents)
    };
    for (part, (id, _)) in parts.iter().enumerate() {
        let mut run = Run::new(table(&parts, &wires), &program).after(20);
        assert!(run.built.burn(part).unwrap());
        step(&mut run);
        let mut kept = Vec::new();
        run.built.snapshot(&mut kept).unwrap();
        let did: Vec<_> = (0..20).map(|_| step(&mut run)).collect();
        run.built.replace(part).unwrap();
        step(&mut run);
        run.built.rewind(&kept).unwrap();
        assert!(run.built.is_burnt(part));
        for did in did {
            assert!(step(&mut run) == did, "{id}");
        }
    }
}

macro_rules! example {
    ($name:literal) => {{
        let project = include_str!(concat!("../../../examples/", $name, "/", $name, ".json"));
        let hex = include_str!(concat!("../../../examples/", $name, "/", $name, ".hex"));
        Run::new(Project::read(project).unwrap(), &parse_hex(hex).unwrap())
    }};
}

#[test]
fn nothing_gets_hot_in_the_examples() {
    for run in [
        example!("blink"),
        example!("chaser"),
        example!("fan"),
        example!("filter"),
        example!("parking"),
        example!("thermometer"),
    ] {
        let run = run.after(1_000);
        assert_eq!(run.all(), [], "{}", run.project.name);
    }
}
