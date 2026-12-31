//! Generators on the bench: what they put on a line goes through the circuit
//! as all else does, and they are kept with the project.

use protobench_contracts::{Span, Time};
use protobench_engine_avr::parse_hex;
use protobench_instruments::{Decoder, Level, What};
use protobench_project::{
    Built, Generator, Kind, Last, Project, Record, Recording, Severity, Terminal, Trouble, Wave,
    build, findings,
};

mod recorded;
use recorded::record_by;

/// A chip that does nothing at all: `rjmp .-2`.
const IDLE: [u16; 1] = [0xCFFF];

fn at(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

fn square(hertz: f64) -> Wave {
    Wave::Square { hertz, duty: 0.25 }
}

/// Always at one voltage.
fn steady(volts: f64) -> Wave {
    Wave::Table {
        steps: vec![(0.0, Some(volts))],
        every: None,
    }
}

/// A board with nothing on it but a generator.
fn alone(wave: Wave, to: &[&str]) -> Project {
    let mut project = Project::empty("Test", "test.hex");
    let to = to.iter().map(|name| Some(at(name))).collect();
    project.add_generator(wave, to);
    project.check().unwrap();
    project
}

/// Puts a part on the desk, each of its legs on a pin.
fn put(project: &mut Project, kind: Kind, pins: &[&str]) {
    let legs = project.loose(pins.len());
    project.add_part(kind, legs.clone());
    for (leg, pin) in legs.into_iter().zip(pins) {
        project.add_wire(leg, at(pin));
    }
}

fn volts(built: &Built, name: &str) -> Option<f64> {
    let net = built.net(at(name)).unwrap();
    built.bench.voltage(net).map(|volts| volts.0)
}

fn run(built: &mut Built, ms: u64) {
    let until = built.bench.now() + Span::from_ms(ms);
    built.run_until(until).unwrap();
}

#[test]
fn a_pin_is_driven_with_no_program_for_it() {
    let project = alone(square(2_000.0), &["D2"]);
    let mut built = build(&project, &IDLE).unwrap();
    let ms = Span::from_ms;
    let capture = record_by(&mut built, &[at("D2")], ms(10), ms(3), |_| {});
    let measure = capture.lines()[0].measure(0, 10_000_000_000);
    assert_eq!(measure.hertz(), Some(2_000.0));
    assert!((measure.duty().unwrap() - 0.25).abs() < 1e-9);
}

#[test]
fn what_it_gives_goes_through_its_own_resistance() {
    let mut project = alone(steady(5.0), &["D2"]);
    put(
        &mut project,
        Kind::ours("resistor").with("ohms", 50.0),
        &["D2", "GND"],
    );
    let mut built = build(&project, &IDLE).unwrap();
    run(&mut built, 1);
    // Half of it is lost in the generator, as on a real table. The ground of
    // the board has a little resistance of its own.
    let there = volts(&built, "D2").unwrap();
    assert!((there - 2.5).abs() < 5e-3, "{there}");
}

#[test]
fn it_fights_a_pin_that_drives_the_same_line_and_the_checker_says_so() {
    // `sbi DDRD, 3`, `sbi PORTD, 3`: the pin goes high and stays there.
    let program = [0x9a53, 0x9a5b, 0xCFFF];
    let ran = |project: &Project| {
        let mut built = build(project, &program).unwrap();
        let mut record = Record::default();
        for _ in 0..5 {
            run(&mut built, 1);
            let did = built.did();
            record.note(project, &built, &did);
        }
        let there = volts(&built, "D3").unwrap();
        (there, findings(project, Some(&record.facts())))
    };
    let mut project = alone(steady(0.0), &["D3"]);
    // 25 Ω of the pin against 50 Ω of the generator.
    let (there, found) = ran(&project);
    assert!((there - 5.0 * 50.0 / 75.0).abs() < 1e-6, "{there}");
    let [found] = &found[..] else {
        panic!("{found:?}")
    };
    let fights = Trouble::GeneratorFights {
        generator: 0,
        other: None,
    };
    assert_eq!((found.trouble, found.severity), (fights, Severity::Breaks));
    assert_eq!(found.id(&project), "generator-fights:D3");
    let words = found.words(&project, |english, _| english, |part| part.called());
    let expected = "G1 and D3 drive the same point, and push against each other.";
    assert_eq!(words.what, expected);

    // Behind 1 kΩ nothing burns, and the pin has its way.
    project.generators[0].ohms = 1_000.0;
    let (there, found) = ran(&project);
    assert!(there > 4.8, "{there}");
    assert_eq!(found[0].severity, Severity::Fails);

    // Off, it is as if it was not there.
    project.generators[0].on = false;
    let (there, found) = ran(&project);
    assert!((there - 5.0).abs() < 1e-6, "{there}");
    let is_fight = |trouble| matches!(trouble, Trouble::GeneratorFights { .. });
    assert!(!found.iter().any(|one| is_fight(one.trouble)), "{found:?}");
}

#[test]
fn a_generator_against_another_or_against_the_supply_is_found_with_no_run() {
    let mut project = alone(square(50.0), &["D2"]);
    assert_eq!(findings(&project, None), []);
    project.add_generator(steady(0.0), vec![Some(at("D2"))]);
    let found = findings(&project, None);
    let both = Trouble::GeneratorFights {
        generator: 0,
        other: Some(1),
    };
    assert_eq!((found.len(), found[0].trouble), (1, both));
    let words = found[0].words(&project, |_, portuguese| portuguese, |part| part.called());
    assert!(words.what.starts_with("G1 e G2 "), "{}", words.what);

    let found = findings(&alone(steady(0.0), &["5V"]), None);
    assert_eq!((found.len(), &found[0].at[..]), (1, &[at("5V")][..]));
}

#[test]
fn a_display_answers_a_generator_that_talks_to_it() {
    let talk = |address, byte| Wave::I2c {
        address,
        write: vec![byte],
        read: 0,
        hertz: 100_000.0,
        every: None,
    };
    let points = [at("A4"), at("A5")];
    let ask = |address: u8, byte: u8| {
        let mut project = alone(talk(address, byte), &["A4", "A5"]);
        put(&mut project, Kind::ours("lcd"), &["GND", "5V", "A4", "A5"]);
        assert_eq!(findings(&project, None), []);
        let mut built = build(&project, &IDLE).unwrap();
        let ms = Span::from_ms;
        let capture = record_by(&mut built, &points, ms(3), ms(1), |_| {});
        let read = Decoder::I2c { sda: 0, scl: 1 }.read(capture.lines(), 0);
        let acks = read.items.iter().filter_map(|item| match item.what {
            What::Address { ack, .. } | What::Data { ack, .. } => Some(ack),
            _ => None,
        });
        let is_lit = built.screen(0).unwrap().is_lit();
        (acks.collect::<Vec<_>>(), is_lit)
    };
    // The light behind it goes by one bit of what it is sent.
    assert_eq!(ask(0x27, 0x08), (vec![true, true], true));
    assert_eq!(ask(0x27, 0x00), (vec![true, true], false));
    // Nobody is there, and nothing happens.
    assert_eq!(ask(0x3C, 0x00), (vec![false, false], true));
}

#[test]
fn a_program_hears_what_a_generator_says_on_its_serial_port() {
    let text = include_str!("../../../examples/talk/talk.json");
    let mut project = Project::read(text).unwrap();
    let hex = parse_hex(include_str!("../../../examples/talk/talk.hex")).unwrap();
    let light = project.parts.iter().position(|part| part.id == "D1");
    let says = |text: &str| Wave::Serial {
        text: text.to_owned(),
        baud: 9_600.0,
        // The first time the chip is still waking up.
        every: Some(0.1),
    };
    let mut lit = Vec::new();
    for text in ["on\n", "off\n"] {
        project.generators.clear();
        project.add_generator(says(text), vec![Some(at("D0"))]);
        let mut built = build(&project, &hex).unwrap();
        run(&mut built, 400);
        lit.push(built.current(light.unwrap()) > 1e-3);
    }
    assert_eq!(lit, [true, false]);
}

#[test]
fn it_is_turned_off_and_changed_while_all_goes_on() {
    let project = alone(steady(5.0), &["D2"]);
    let mut built = build(&project, &IDLE).unwrap();
    let points = [at("D2")];
    run(&mut built, 7);
    let mut now = project.generators[0].clone();
    now.on = false;
    built.set_generator(0, &now);
    let ms = Span::from_ms;
    let capture = record_by(&mut built, &points, ms(1), ms(1), |_| {});
    // From that very instant, and nothing holds the line any more.
    assert_eq!(capture.lines()[0].level(7_000_000_000), Level::Open);
    (now.on, now.wave) = (true, square(1_000.0));
    built.set_generator(0, &now);
    let capture = record_by(&mut built, &points, ms(5), ms(1), |_| {});
    let line = &capture.lines()[0];
    assert_eq!(line.level(8_000_000_000), Level::High);
    let measure = line.measure(8_000_000_000, 13_000_000_000);
    assert_eq!(measure.hertz(), Some(1_000.0));
    // One there is not is nothing to turn off.
    built.set_generator(9, &now);
}

#[test]
fn a_bench_goes_back_to_the_middle_of_what_a_generator_was_saying() {
    let says = Wave::Serial {
        text: "back".to_owned(),
        baud: 9_600.0,
        every: Some(6e-3),
    };
    let project = alone(says, &["D2"]);
    let mut built = build(&project, &IDLE).unwrap();
    // Inside the third byte of the second time.
    built
        .run_until(built.bench.now() + Span::from_us(8_300))
        .unwrap();
    let mut kept = Vec::new();
    built.snapshot(&mut kept).unwrap();
    let ms = Span::from_ms;
    let once = record_by(&mut built, &[at("D2")], ms(9), ms(2), |_| {});
    let mut end = Vec::new();
    built.snapshot(&mut end).unwrap();
    assert!(once.lines()[0].edges().len() > 20);

    // Another wave since then, and off: it is as it was, all the same. And so
    // is one that was built again.
    let mut other = project.generators[0].clone();
    (other.wave, other.on) = (square(1_000.0), false);
    built.set_generator(0, &other);
    run(&mut built, 3);
    for mut built in [built, build(&project, &IDLE).unwrap()] {
        built.rewind(&kept).unwrap();
        let again = record_by(&mut built, &[at("D2")], ms(9), ms(2), |_| {});
        assert_eq!(again.lines(), once.lines());
        let mut state = Vec::new();
        built.snapshot(&mut state).unwrap();
        assert!(state == end, "it ends in another state");
    }
}

#[test]
fn a_recording_shows_what_was_done_since_the_run_went_back_and_not_before() {
    let project = alone(square(1_000.0), &["D2"]);
    let mut built = build(&project, &IDLE).unwrap();
    let points = [("D2".to_owned(), at("D2"))];
    let mut recording = Recording::new(&mut built, &points).unwrap();
    run(&mut built, 5);
    let mut kept = Vec::new();
    built.snapshot(&mut kept).unwrap();
    run(&mut built, 5);
    let mut later = Vec::new();
    built.snapshot(&mut later).unwrap();
    recording.collect(&mut built);
    let first = recording.capture().lines()[0].clone();

    built.rewind(&kept).unwrap();
    let mut off = project.generators[0].clone();
    off.on = false;
    built.set_generator(0, &off);
    run(&mut built, 3);
    recording.collect(&mut built);
    let line = &recording.capture().lines()[0];
    assert_eq!((line.from(), line.until()), (0, 8_000_000_000));
    // The same up to there, and open since.
    let until = 5_000_000_000;
    assert_eq!(line.between(0, until - 1), first.between(0, until - 1));
    assert!(line.edges().len() > 8);
    assert_eq!(line.level(until), Level::Open);
    assert_eq!(line.between(until + 1, u64::MAX), []);
    // What was after is of a run that is no more, and nothing is known of the
    // two milliseconds before.
    built.rewind(&later).unwrap();
    recording.collect(&mut built);
    let line = &recording.capture().lines()[0];
    assert_eq!((line.from(), line.edges().len()), (10_000_000_000, 0));
}

#[test]
fn a_recording_takes_in_a_point_and_lets_go_of_one_as_it_goes() {
    let project = alone(square(1_000.0), &["D2"]);
    let mut built = build(&project, &IDLE).unwrap();
    let points = [("D2".to_owned(), at("D2"))];
    let mut recording = Recording::new(&mut built, &points).unwrap();
    let ms = |ms: u64| Time::ZERO + Span::from_ms(ms);
    built.run_until(ms(2)).unwrap();
    assert!(recording.add(&mut built, "D3".to_owned(), at("D3")));
    assert!(!recording.add(&mut built, "c9".to_owned(), at("c9")));
    let lines = recording.capture().lines();
    // The first is known up to there, and of the other nothing is before.
    assert_eq!(lines[0].edges().len(), 4);
    assert_eq!(lines[1].until(), ms(2).as_ps());
    recording.remove(&mut built, 1);
    built.run_until(ms(3)).unwrap();
    recording.collect(&mut built);
    let capture = recording.left();
    assert_eq!(capture.names(), ["D2"]);
    assert_eq!(capture.lines()[0].edges().len(), 6);
}

/// What went another way looks the same here: the recording is not to be
/// fooled, for the bench says so.
#[test]
fn a_recording_asks_the_bench_whether_the_run_went_another_way() {
    let project = alone(square(1_000.0), &["D2"]);
    let ms = |ms: u64| Time::ZERO + Span::from_ms(ms);
    let points = [("D2".to_owned(), at("D2"))];
    let begun = |most: usize| {
        let mut built = build(&project, &IDLE).unwrap();
        built.remember(most);
        let recording = Recording::new(&mut built, &points).unwrap();
        (built, recording)
    };
    let range = |recording: &Recording| {
        let (from, until) = recording.capture().range();
        (from / 1_000_000_000, until / 1_000_000_000)
    };
    let (mut built, mut recording) = begun(1 << 24);
    for n in 1..=400 {
        built.run_until(ms(n)).unwrap();
        recording.collect(&mut built);
    }
    let whole = recording.capture().lines().to_vec();

    // Back, and on again, and it is all there: none of it is read twice.
    for to in [333, 150, 151, 20, 400] {
        built.seek(ms(to)).unwrap();
        recording.collect(&mut built);
        assert_eq!(range(&recording), (0, to));
    }
    assert_eq!(recording.capture().lines(), whole);

    // The same is done to it from there, and it is another run all the same.
    built.seek(ms(150)).unwrap();
    recording.collect(&mut built);
    built.set_generator(0, &project.generators[0]);
    built.run_until(ms(180)).unwrap();
    recording.collect(&mut built);
    assert_eq!(range(&recording), (0, 180));
    built.seek(ms(400)).unwrap();
    recording.collect(&mut built);
    assert_eq!((built.bench.now(), range(&recording)), (ms(180), (0, 180)));

    // Asked late, after it went back twice and another way at the first: what
    // it has after that is of a run that is no more, and none of it is shown.
    built.seek(ms(60)).unwrap();
    built.set_generator(0, &project.generators[0]);
    for n in 61..=290 {
        built.run_until(ms(n)).unwrap();
    }
    built.seek(ms(250)).unwrap();
    recording.collect(&mut built);
    let (from, until) = range(&recording);
    assert!(from > 60 && until == 250, "{from} to {until}");
}

#[test]
fn only_what_a_generator_plays_is_changed_with_the_bench_going_on() {
    let was = alone(square(50.0), &["D2"]);
    let changed = |change: fn(&mut Project)| {
        let mut now = was.clone();
        change(&mut now);
        now.tuned(&was)
    };
    assert_eq!(changed(|_| {}), Some(vec![]));
    assert_eq!(
        changed(|now| now.generators[0].wave = square(60.0)),
        Some(vec![0])
    );
    assert_eq!(changed(|now| now.generators[0].on = false), Some(vec![0]));
    // On another point, one more of them, another wire, or what none plays.
    assert_eq!(changed(|now| now.generators[0].to = vec![None]), None);
    assert_eq!(changed(|now| now.generators.clear()), None);
    assert_eq!(
        changed(|now| put(
            now,
            Kind::ours("resistor").with("ohms", 220.0),
            &["D3", "D4"]
        )),
        None
    );
    assert_eq!(changed(|now| now.generators[0].volts = 9.0), None);
}

#[test]
fn it_is_kept_in_the_file_and_so_is_what_a_later_version_writes() {
    let project = alone(square(50.0), &["D2"]);
    let text = project.write().unwrap();
    assert_eq!(Project::read(&text).unwrap(), project);
    // By hand no more is needed than what it plays and where.
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value["generators"] = serde_json::json!([
        {"id": "G1", "wave": "square", "hertz": 50.0, "duty": 0.25, "to": ["D2"]}
    ]);
    assert_eq!(Project::read(&value.to_string()).unwrap(), project);

    // What this version does not know is let through, and not lost.
    value["probes"] = serde_json::json!([{"at": "A0"}]);
    let read = Project::read(&value.to_string()).unwrap();
    assert_eq!(read.generators, project.generators);
    let back: serde_json::Value = serde_json::from_str(&read.write().unwrap()).unwrap();
    assert_eq!(back["probes"], value["probes"]);

    // A project with none is written as it always was, so that the versions
    // before this one go on opening it.
    let text = Project::empty("Test", "test.hex").write().unwrap();
    assert!(!text.contains("generators") && !text.contains("rest"));
}

/// The names of the wave are beside those of the generator in the file, and
/// none may be the same.
#[test]
fn every_wave_goes_through_the_file() {
    let every = Some(0.5);
    let waves = [
        square(50.0),
        steady(2.0),
        Wave::Pulses {
            count: 3,
            high: 1e-3,
            low: 2e-3,
            every,
        },
        Wave::Sine {
            hertz: 50.0,
            low: 1.0,
            high: 4.0,
        },
        Wave::Ramp {
            start: 0.0,
            end: 5.0,
            seconds: 0.1,
        },
        Wave::Serial {
            text: "on\n".to_owned(),
            baud: 9_600.0,
            every,
        },
        Wave::I2c {
            address: 0x27,
            write: vec![1, 2],
            read: 3,
            hertz: 100_000.0,
            every,
        },
        Wave::Spi {
            bytes: vec![0x93],
            hertz: 1e6,
            mode: 3,
            lowest_first: true,
            every,
        },
    ];
    let pins = ["D2", "D3", "D4"];
    for wave in waves {
        let to = &pins[..wave.outputs().len()];
        let project = alone(wave, to);
        let text = project.write().unwrap();
        assert_eq!(Project::read(&text).unwrap(), project, "{text}");
    }
}

#[test]
fn one_that_could_not_be_on_a_table_is_refused() {
    let wrong = |change: fn(&mut Generator)| {
        let mut project = alone(square(50.0), &["D2"]);
        change(&mut project.generators[0]);
        project.check().unwrap_err()
    };
    assert!(wrong(|one| one.volts = 12.0).contains("`volts`"));
    assert!(wrong(|one| one.ohms = 0.0).contains("`ohms`"));
    assert!(wrong(|one| one.to.push(None)).contains("`to`"));
    assert!(wrong(|one| one.wave = square(0.0)).contains("`hertz`"));
    assert!(wrong(|one| one.id.clear()).contains("`id`"));
}

#[test]
fn it_is_on_the_same_leg_when_all_is_laid_again() {
    let mut was = Project::empty("Test", "test.hex");
    was.add_part(
        Kind::ours("resistor").with("ohms", 220.0),
        vec![at("c3"), at("c7")],
    );
    // One in the column of a leg, one on a pin, and one on nothing.
    for on in ["a7", "D2", "a20"] {
        was.add_generator(square(50.0), vec![Some(at(on))]);
    }
    let mut now = was.clone();
    now.parts[0].legs = vec![at("d10"), at("d14")];
    now.refit_generators(&was);
    let to: Vec<_> = now.generators.iter().map(|one| one.to[0]).collect();
    assert_eq!(to, [Some(at("d14")), Some(at("D2")), None]);
}

#[test]
fn two_hands_put_generators_on_the_same_bench() {
    let base = alone(square(50.0), &["D2"]);
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.generators[0].on = false;
    theirs.add_generator(square(100.0), vec![Some(at("D3"))]);
    let merged = Project::merge(&base, &ours, &theirs, Last::Theirs).project;
    let told: Vec<_> = merged
        .generators
        .iter()
        .map(|g| (&g.id[..], g.on))
        .collect();
    assert_eq!(told, [("G1", false), ("G2", true)]);
    // One that is taken away stays away.
    let mut none = base.clone();
    none.generators.clear();
    let merged = Project::merge(&base, &none, &base, Last::Theirs).project;
    assert_eq!(merged.generators, []);
}

#[test]
fn it_goes_along_with_the_leg_it_is_clipped_to() {
    let mut project = Project::empty("Test", "test.hex");
    let legs = project.loose(2);
    let part = project.add_part(Kind::ours("resistor").with("ohms", 220.0), legs.clone());
    project.add_generator(square(50.0), vec![Some(legs[1])]);
    project.move_part(part, vec![at("c3"), at("c7")]);
    assert_eq!(project.generators[0].to, [Some(at("c7"))]);
    // Taken away, there is nothing left to drive, and that is no reason for
    // the bench not to run.
    project.move_part(part, project.loose(2));
    project.generators[0].to = vec![Some(project.parts[part].legs[0])];
    project.remove_part(part);
    assert_eq!(project.generators[0].to, [None]);
    run(&mut build(&project, &IDLE).unwrap(), 1);
}
