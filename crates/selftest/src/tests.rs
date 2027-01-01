use std::{
    collections::HashSet,
    pin::pin,
    task::{Context, Poll, Waker},
};

use protobench_contracts::{Span, Time};
use protobench_flash::{Lost, Transport};
use protobench_project::{Board, Built, Kind, LedColor, Project, Terminal};

use super::*;
use crate::{
    expect::{scaled, set},
    faults::with,
    protocol::{line, read},
    shape::Shape,
};

fn at(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

fn done<T>(what: impl Future<Output = T>) -> T {
    match pin!(what).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => panic!("a simulated board waits for nothing"),
    }
}

/// What a table wired as `there` says to the plan of `project`.
fn heard(project: &Project, there: &Project) -> Heard {
    let plan = Plan::new(project).unwrap();
    let mut board = Simulated::new(there).unwrap();
    done(run(&mut board, &plan, |_, _| {})).unwrap()
}

fn judged(project: &Project, there: &Project) -> Verdict {
    let plan = Plan::new(project).unwrap();
    Judge::new(project, &plan, heard(project, there))
        .unwrap()
        .finish()
}

fn english(one: &'static str, _: &'static str) -> &'static str {
    one
}

fn told(verdict: &Verdict, project: &Project) -> String {
    match verdict {
        Verdict::Right { .. } => format!("{verdict:?}"),
        Verdict::Wrong { found, unexplained } => {
            let words = |fault: &Fault| fault.words(project, english, |part| part.id.as_str());
            let found = found.iter().map(|found| {
                let may_be: Vec<String> = found.may_be.iter().map(words).collect();
                may_be.join("\n  or ")
            });
            let found: Vec<String> = found.collect();
            format!("{}\nunexplained: {unexplained:?}", found.join("\nand "))
        }
    }
}

/// That a table with `fault` is told to be wrong, that the fault is among
/// what it may be, and that nothing else is.
fn catches(project: &Project, fault: Fault) {
    let there = with(project, &[fault]).unwrap();
    let verdict = judged(project, &there);
    let Verdict::Wrong { found, unexplained } = &verdict else {
        panic!("{fault:?} was not seen");
    };
    let told = told(&verdict, project);
    assert!(unexplained.is_empty(), "{fault:?}:\n{told}");
    assert_eq!(found.len(), 1, "{fault:?}:\n{told}");
    assert!(found[0].may_be.contains(&fault), "{fault:?}:\n{told}");
}

fn blink() -> Project {
    Project::read(include_str!("../../../examples/blink/blink.json")).unwrap()
}

/// A red LED behind 220 Ω on a pin, with the middle on A0.
fn seen_by_the_converter() -> Project {
    let mut project = Project::empty("seen", "seen.hex");
    project.add_part(
        Kind::ours("resistor").with("ohms", 220.0),
        vec![at("a5"), at("a9")],
    );
    let red = LedColor::Red;
    project.add_part(
        Kind::ours("led").with_chosen("color", red.word()),
        vec![at("b9"), at("b10")],
    );
    for (from, to) in [("D8", "b5"), ("A0", "c9"), ("GND", "c10")] {
        project.add_wire(at(from), at(to));
    }
    project
}

#[test]
fn a_line_that_was_spoiled_is_not_taken() {
    let good = String::from_utf8(line("p 05 00000 0002 0ffff 001 002 003 004 005 3ff")).unwrap();
    let good = good.trim_end();
    let Some(Answer::Seen(seen)) = read(good) else {
        panic!("{good} was not read");
    };
    assert_eq!((seen.took, seen.high), (Some(2), 0xffff));
    assert_eq!(seen.counts, [1, 2, 3, 4, 5, 1_023]);
    assert_eq!(read(&good.replacen("0002", "0003", 1)), None);
    assert_eq!(read(&good.replace('*', " ")), None);
    for odd in ["", "*", "*00", "p*70", "*é", "light:512", "s 05*+8"] {
        assert_eq!(read(odd), None, "{odd}");
    }
    let never = String::from_utf8(line("p 05 00000 ffff 0 0 0 0 0 0 0")).unwrap();
    let Some(Answer::Seen(seen)) = read(never.trim_end()) else {
        panic!("{never} was not read");
    };
    assert_eq!(seen.took, None);
}

#[test]
fn the_board_does_nothing_it_was_not_given_leave_for() {
    let mut board = Simulated::new(&blink()).unwrap();
    let mut ask = |line: &[u8]| {
        done(board.write(line)).unwrap();
        let mut said = [0; 64];
        let mut all = Vec::new();
        loop {
            let count = done(board.read(&mut said, std::time::Duration::from_millis(60))).unwrap();
            if count == 0 {
                break;
            }
            all.extend_from_slice(&said[..count]);
        }
        read(String::from_utf8(all).unwrap().trim_end())
    };
    assert!(matches!(ask(&line("?")), Some(Answer::Hello(220..=230))));
    for step in [
        "p 08", "s 08", "h 08", "p 00", "p ff", "s", "x", "p 8", "m 1 2 3",
    ] {
        assert_eq!(ask(&line(step)), Some(Answer::Wrong), "{step}");
    }
    // The cable is not given, however it is asked for.
    assert_eq!(ask(&line("m fffff 00100 00000")), Some(Answer::Set));
    assert_eq!(ask(&line("p 01")), Some(Answer::Wrong));
    assert!(matches!(ask(&line("p 08")), Some(Answer::Seen(_))));
    assert!(matches!(ask(&line("s 08")), Some(Answer::Seen(_))));
    assert_eq!(ask(&line("s 09")), Some(Answer::Wrong));
    assert_eq!(ask(&line("h 08")), Some(Answer::Wrong));
    // One that was changed on the way, and one with no end to it.
    assert_eq!(ask(b"p 08*00\n"), Some(Answer::Wrong));
    assert_eq!(ask(&[b'p'; 90]), None);
    assert_eq!(ask(b"\n"), Some(Answer::Wrong));
    assert!(matches!(ask(&line("p 08")), Some(Answer::Seen(_))));
}

#[test]
fn a_right_circuit_is_right() {
    let project = blink();
    let verdict = judged(&project, &project);
    // Pressed by nobody, the button changes nothing, and so do its wires.
    let Verdict::Right {
        unfelt_parts,
        unfelt_wires,
    } = &verdict
    else {
        panic!("{}", told(&verdict, &project));
    };
    assert!(!verdict.is_blind(&project));
    let none = Verdict::Right {
        unfelt_parts: (0..project.parts.len()).collect(),
        unfelt_wires: (0..project.wires.len()).collect(),
    };
    assert!(none.is_blind(&project));
    let ids: Vec<&str> = unfelt_parts
        .iter()
        .map(|part| project.parts[*part].id.as_str())
        .collect();
    assert_eq!(ids, ["S1"]);
    assert!(unfelt_wires.len() < project.wires.len());
}

#[test]
fn a_nano_is_right_and_what_is_wrong_on_it_is_found() {
    let nano = Board::named("nano").unwrap();
    let onto = |project: &Project| {
        let done = protobench_arrange::change_board(project, nano);
        done.unwrap().project
    };
    // On pin 13 there is the light of the board, and it is tried on another.
    let mut on_its_light = Project::empty("light", "light.hex");
    on_its_light.add_part(
        Kind::ours("resistor").with("ohms", 220.0),
        vec![at("a5"), at("a9")],
    );
    let red = LedColor::Red;
    on_its_light.add_part(
        Kind::ours("led").with_chosen("color", red.word()),
        vec![at("b9"), at("b10")],
    );
    for (from, to) in [("D13", "b5"), ("GND", "c10")] {
        on_its_light.add_wire(at(from), at(to));
    }
    let turned = |project: &Project| Fault::Backwards {
        part: project
            .parts
            .iter()
            .position(|part| part.id == "D1")
            .unwrap(),
    };
    for project in [blink(), seen_by_the_converter(), on_its_light.clone()] {
        let project = onto(&project);
        assert_eq!(project.board, nano);
        let verdict = judged(&project, &project);
        let is_right = matches!(verdict, Verdict::Right { .. });
        assert!(is_right, "{}", told(&verdict, &project));
    }
    for project in [blink(), seen_by_the_converter()] {
        let project = onto(&project);
        catches(&project, turned(&project));
    }
    // The light of the board holds its pin low with the LED or without it: one
    // that is backwards there is not seen on either board.
    for project in [onto(&on_its_light), on_its_light] {
        let there = with(&project, &[turned(&project)]).unwrap();
        let verdict = judged(&project, &there);
        assert!(matches!(verdict, Verdict::Right { .. }), "{verdict:?}");
    }
}

#[test]
fn every_example_is_right_on_a_table_like_it() {
    for (name, text) in examples() {
        let project = Project::read(text).unwrap();
        let plan = match Plan::new(&project) {
            Ok(plan) => plan,
            Err(refusal) => panic!("{name}: {refusal:?}"),
        };
        let is_right = |there: &Project, which: &str| {
            let judge = Judge::new(&project, &plan, heard(&project, there)).unwrap();
            assert!(
                judge.is_right(),
                "{name}, {which}: {}",
                told(&judge.finish(), &project)
            );
        };
        is_right(&project, "the same");
        // And on one with other resistors, its switches and knobs left
        // elsewhere, and the air as it is.
        for (side, scale) in [(true, 1.2), (false, 0.85)] {
            let mut there = project.clone();
            for part in &mut there.parts {
                part.kind = scaled(set(part.kind, side), scale);
            }
            is_right(&there, if side { "all up" } else { "all down" });
        }
    }
}

#[test]
fn a_cable_that_is_slow_changes_nothing() {
    let filter = include_str!("../../../examples/filter/filter.json");
    let project = Project::read(filter).unwrap();
    let plan = Plan::new(&project).unwrap();
    // Its capacitor fills for longer.
    for ms in [2, 9, 16] {
        let late = plan.later(std::time::Duration::from_millis(ms));
        let mut board = Simulated::new(&project).unwrap();
        let heard = done(run(&mut board, &late, |_, _| {})).unwrap();
        let judge = Judge::new(&project, &plan, heard).unwrap();
        assert!(
            judge.is_right(),
            "{ms}: {}",
            told(&judge.finish(), &project)
        );
    }
}

fn examples() -> Vec<(&'static str, &'static str)> {
    vec![
        ("blink", include_str!("../../../examples/blink/blink.json")),
        (
            "crossing",
            include_str!("../../../examples/crossing/crossing.json"),
        ),
        (
            "dimmer",
            include_str!("../../../examples/dimmer/dimmer.json"),
        ),
        ("fan", include_str!("../../../examples/fan/fan.json")),
        (
            "filter",
            include_str!("../../../examples/filter/filter.json"),
        ),
        (
            "melody",
            include_str!("../../../examples/melody/melody.json"),
        ),
        (
            "nightlight",
            include_str!("../../../examples/nightlight/nightlight.json"),
        ),
        (
            "parking",
            include_str!("../../../examples/parking/parking.json"),
        ),
        (
            "plotter",
            include_str!("../../../examples/plotter/plotter.json"),
        ),
        (
            "rainbow",
            include_str!("../../../examples/rainbow/rainbow.json"),
        ),
        ("safe", include_str!("../../../examples/safe/safe.json")),
        (
            "chaser",
            include_str!("../../../examples/chaser/chaser.json"),
        ),
        ("talk", include_str!("../../../examples/talk/talk.json")),
        (
            "thermometer",
            include_str!("../../../examples/thermometer/thermometer.json"),
        ),
        (
            "volume",
            include_str!("../../../examples/volume/volume.json"),
        ),
        (
            "weather",
            include_str!("../../../examples/weather/weather.json"),
        ),
    ]
}

#[test]
fn what_a_hand_gets_wrong_is_told_as_what_it_is() {
    let project = blink();
    let part = |id: &str| project.parts.iter().position(|part| part.id == id).unwrap();
    let (led, resistor) = (part("D1"), part("R1"));
    catches(&project, Fault::Backwards { part: led });
    catches(&project, Fault::Missing { part: resistor });
    let wire = project
        .wires
        .iter()
        .position(|wire| wire.from == at("D8") || wire.to == at("D8"));
    let wire = wire.unwrap();
    catches(&project, Fault::NoWire { wire });
    let is_to = project.wires[wire].to == at("D8");
    let to = at("D9");
    catches(&project, Fault::End { wire, is_to, to });
}

#[test]
fn a_leg_a_row_over_is_told_with_the_row() {
    let project = blink();
    let to = at("d11");
    let fault = Fault::Leg {
        part: 1,
        leg: 0,
        to,
    };
    catches(&project, fault);
    let words = fault.words(&project, english, |part| part.id.as_str());
    assert_eq!(
        words,
        "The long leg of D1 goes in d12, and seems to be in d11."
    );
}

#[test]
fn where_the_converter_sees_the_middle_there_is_less_to_look_at() {
    let project = seen_by_the_converter();
    let Verdict::Right {
        unfelt_parts,
        unfelt_wires,
    } = judged(&project, &project)
    else {
        panic!("it is right");
    };
    assert_eq!((unfelt_parts, unfelt_wires), (vec![], vec![]));
    // A0 goes up with the pin: the resistor is there, and the LED is not.
    let there = with(&project, &[Fault::Backwards { part: 1 }]).unwrap();
    let Verdict::Wrong { found, .. } = judged(&project, &there) else {
        panic!("it was not seen");
    };
    assert_eq!(found[0].may_be[0], Fault::Backwards { part: 1 });
    assert!(!found[0].may_be.iter().any(|fault| fault.part() == Some(0)));
    catches(&project, Fault::Missing { part: 0 });
    // With a9 and a10 joined: the LED is passed by, and A0 is at 0 V.
    let bridge = Fault::Bridge {
        one: at("a9").strip(),
        other: at("a10").strip(),
    };
    catches(&project, bridge);
}

#[test]
fn a_table_is_no_simulation_and_is_still_right() {
    // Resistors a tenth off, a pull-up of 23 kΩ, and an LED of another make,
    // which takes a tenth of a volt more.
    let project = seen_by_the_converter();
    let mut there = project.clone();
    there.parts[0].kind = Kind::ours("resistor").with("ohms", 242.0 * 1.5);
    let yellow = LedColor::Yellow;
    there.parts[1].kind = Kind::ours("led").with_chosen("color", yellow.word());
    assert!(matches!(judged(&project, &there), Verdict::Right { .. }));
}

/// The most any pin of the chip gives or takes in a whole test, but for what
/// is over in less than a microsecond.
fn hardest(project: &Project, there: &Project) -> f64 {
    let plan = Plan::new(project).unwrap();
    // One with its 5V on GND does not start.
    let Some(mut board) = Simulated::new(there) else {
        return 0.0;
    };
    let mut most: f64 = 0.0;
    let mut port = Watched {
        board: &mut board,
        most: &mut most,
    };
    // One that stops half way was still watched until there.
    let _ = done(run(&mut port, &plan, |_, _| {}));
    most
}

struct Watched<'a> {
    board: &'a mut Simulated,
    most: &'a mut f64,
}

#[allow(clippy::unused_async_trait_impl)]
impl Transport for Watched<'_> {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Lost> {
        self.board.write(bytes).await
    }

    async fn read(&mut self, into: &mut [u8], wait: std::time::Duration) -> Result<usize, Lost> {
        // In short steps, with a look at the pins after each.
        let until = self.board.clock() + wait;
        while self.board.clock() < until {
            let short = std::time::Duration::from_micros(97);
            let count = self.board.read(into, short).await?;
            let built = self.board.built();
            let amps = |built: &Built| built.busiest_pin().map_or(0.0, |(_, amps)| amps);
            let mut now = amps(built);
            if now > *self.most {
                // The pulse a way to 5V is felt with is over by then.
                let then = built.bench.now() + Span::from_us(1);
                built.run_until(then).map_err(|_| Lost)?;
                now = now.min(amps(built));
            }
            *self.most = self.most.max(now);
            if count > 0 {
                return Ok(count);
            }
        }
        Ok(0)
    }

    async fn lines(&mut self, on: bool) -> Result<(), Lost> {
        self.board.lines(on).await
    }

    async fn rate(&mut self, baud: u32) -> Result<(), Lost> {
        self.board.rate(baud).await
    }

    fn clock(&self) -> std::time::Duration {
        self.board.clock()
    }

    async fn pause(&mut self, time: std::time::Duration) {
        self.board.pause(time).await;
    }
}

#[test]
fn no_pin_works_hard_whatever_is_wrong_on_the_table() {
    let mut projects = vec![blink(), seen_by_the_converter()];
    projects.push(Project::read(include_str!("../../../examples/safe/safe.json")).unwrap());
    projects.push(Project::read(include_str!("../../../examples/talk/talk.json")).unwrap());
    for project in projects {
        let mut seen = HashSet::new();
        for fault in faults::all(&project) {
            let Some(there) = with(&project, &[fault]) else {
                continue;
            };
            if !seen.insert(Shape::of(&there)) || ways::Ways::new(&there).is_short() {
                continue;
            }
            let most = hardest(&project, &there);
            // All eighteen pull-ups into one pin are less than this.
            assert!(most < 0.005, "{}: {fault:?}: {most} A", project.name);
        }
    }
}

#[test]
fn a_pin_a_button_puts_on_5v_is_never_held_low() {
    let mut project = Project::empty("button", "button.hex");
    project.add_part(Kind::ours("button"), vec![at("a5"), at("a8")]);
    project.add_part(
        Kind::ours("resistor").with("ohms", 10e3),
        vec![at("b8"), at("b14")],
    );
    for (from, to) in [("5V", "c5"), ("D4", "c8"), ("GND", "c14")] {
        project.add_wire(at(from), at(to));
    }
    let plan = Plan::new(&project).unwrap();
    assert_eq!(plan.left(), [(at("D4"), Left::Five)]);
    assert!(!plan.steps().contains(&Step::Hold(4)));
    assert!(plan.steps().contains(&Step::Pull(4)));
    // Its resistor is felt all the same.
    let missing = Fault::Missing { part: 1 };
    catches(&project, missing);

    // On the table it is on D5, which is held low: pressed just then, the pin
    // lets go.
    let mut there = project.clone();
    there.wires[1].from = at("D5");
    let mut board = Simulated::new(&there).unwrap();
    let ask = |board: &mut Simulated, body: &str| {
        done(board.write(&line(body))).unwrap();
    };
    ask(&mut board, "m ffffc ffffc 00000");
    board
        .built()
        .run_until(Time::ZERO + Span::from_ms(20))
        .unwrap();
    ask(&mut board, "s 05");
    let now = board.built().bench.now();
    board.built().run_until(now + Span::from_ms(5)).unwrap();
    board.built().press(0, true).unwrap();
    let now = board.built().bench.now();
    board.built().run_until(now + Span::from_us(60)).unwrap();
    let (pin, amps) = board.built().busiest_pin().unwrap();
    assert!(amps < 0.001, "{pin} is at {amps} A");
}

#[test]
fn a_pin_that_5v_gets_to_through_an_led_alone_is_never_held_low() {
    let mut project = Project::empty("lights", "lights.hex");
    let red = LedColor::Red;
    project.add_part(
        Kind::ours("led").with_chosen("color", red.word()),
        vec![at("a3"), at("a4")],
    );
    project.add_part(
        Kind::ours("led").with_chosen("color", red.word()),
        vec![at("a8"), at("a9")],
    );
    project.add_part(
        Kind::ours("resistor").with("ohms", 220.0),
        vec![at("b9"), at("b13")],
    );
    for (from, to) in [
        ("5V", "B+1"),
        ("B+3", "c3"),
        ("B+8", "c8"),
        ("D6", "c4"),
        ("D7", "c13"),
    ] {
        project.add_wire(at(from), at(to));
    }
    let plan = Plan::new(&project).unwrap();
    assert_eq!(plan.left(), [(at("D6"), Left::Five)]);
}

#[test]
fn a_circuit_that_is_not_safe_is_refused() {
    let mut project = blink();
    project.add_wire(at("5V"), at("GND2"));
    assert_eq!(Plan::new(&project), Err(Refusal::Short));

    let mut project = blink();
    let part = project.add_part(Kind::ours("button"), vec![at("a24"), at("a27")]);
    project.add_wire(at("D1"), at("b24"));
    assert_eq!(Plan::new(&project), Err(Refusal::Cable(vec![part])));

    // The program that feels the wires is for the chip of an Uno.
    let mega = Project::empty("one", "one.hex").on(Board::named("mega").unwrap());
    assert_eq!(Plan::new(&mega), Err(Refusal::Chip));
}

#[test]
fn a_circuit_with_no_ground_yet_is_right_as_far_as_it_goes() {
    // Everything on its pins and nothing on GND or 5V: a digit, an LED of three
    // colors and a buzzer hold each other through their leaks alone.
    let parking = include_str!("../../../examples/parking/parking.json");
    let mut project = Project::read(parking).unwrap();
    let is_supply = |end: Terminal| end == at("GND") || end == at("5V");
    let before = project.wires.len();
    let wires = project.wires.iter();
    let wires = wires.filter(|wire| !is_supply(wire.from) && !is_supply(wire.to));
    project.wires = wires.cloned().collect();
    assert_eq!(project.wires.len(), before - 2);
    let verdict = judged(&project, &project);
    assert!(matches!(verdict, Verdict::Right { .. }), "{verdict:?}");
}

#[test]
fn a_part_that_drives_a_pin_is_not_driven_against() {
    let mut project = Project::empty("motion", "motion.hex");
    let legs = project.loose(3);
    let kind = Kind::ours("motion_sensor").with("moving", 0.0);
    project.add_part(kind, legs.clone());
    for (from, to) in [
        (at("5V"), legs[0]),
        (at("D7"), legs[1]),
        (at("GND"), legs[2]),
    ] {
        project.add_wire(from, to);
    }
    let plan = Plan::new(&project).unwrap();
    assert_eq!(plan.left(), [(at("D7"), Left::Pushed)]);
    let mut there = project.clone();
    there.parts[0].kind = Kind::ours("motion_sensor").with("moving", 1.0);
    // Moving or not, it is as it should be.
    for there in [&project, &there] {
        let judge = Judge::new(&project, &plan, heard(&project, there)).unwrap();
        assert!(judge.is_right());
    }
}

/// What a table says to each line it is told, for one that is played
/// elsewhere.
struct Heeds {
    board: Simulated,
    asked: String,
    said: std::collections::BTreeMap<String, String>,
}

impl Transport for Heeds {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Lost> {
        self.asked = String::from_utf8(bytes.to_vec()).unwrap();
        self.said.insert(self.asked.clone(), String::new());
        self.board.write(bytes).await
    }

    async fn read(&mut self, into: &mut [u8], wait: std::time::Duration) -> Result<usize, Lost> {
        let count = self.board.read(into, wait).await?;
        let said = String::from_utf8(into[..count].to_vec()).unwrap();
        self.said.get_mut(&self.asked).unwrap().push_str(&said);
        Ok(count)
    }

    async fn lines(&mut self, on: bool) -> Result<(), Lost> {
        self.board.lines(on).await
    }

    async fn rate(&mut self, baud: u32) -> Result<(), Lost> {
        self.board.rate(baud).await
    }

    fn clock(&self) -> std::time::Duration {
        self.board.clock()
    }

    async fn pause(&mut self, time: std::time::Duration) {
        self.board.pause(time).await;
    }
}

/// The Uno of the test of the page, `scripts/web-tests/fake-uno.js`, cannot run
/// the test program: it says what is written in this file. With
/// `PROTOBENCH_WRITE` set the file is written anew.
#[test]
fn the_uno_of_the_page_says_what_this_table_does() {
    const FILE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scripts/web-tests/crossing-table.json"
    );
    let crossing = include_str!("../../../examples/crossing/crossing.json");
    let project = Project::read(crossing).unwrap();
    // The first of its LEDs is the wrong way round there.
    let mut there = project.clone();
    let mut parts = there.parts.iter_mut();
    let led = parts.find(|part| part.kind.is("led"));
    led.unwrap().legs.reverse();
    let plan = Plan::new(&project).unwrap();
    let mut board = Heeds {
        board: Simulated::new(&there).unwrap(),
        asked: String::new(),
        said: std::collections::BTreeMap::new(),
    };
    let heard = done(run(&mut board, &plan, |_, _| {})).unwrap();
    let verdict = Judge::new(&project, &plan, heard).unwrap().finish();
    assert!(matches!(verdict, Verdict::Wrong { .. }), "{verdict:?}");
    assert!(board.said.values().all(|said| said.ends_with('\n')));
    let lines = board
        .said
        .iter()
        .map(|(asked, said)| format!("  {asked:?}: {said:?}"));
    let lines: Vec<String> = lines.collect();
    let text = format!("{{\n{}\n}}\n", lines.join(",\n"));
    if std::env::var_os("PROTOBENCH_WRITE").is_some() {
        std::fs::write(FILE, &text).unwrap();
    }
    let kept = std::fs::read_to_string(FILE).unwrap_or_default();
    assert_eq!(
        kept.replace('\r', ""),
        text,
        "run this test with PROTOBENCH_WRITE=1"
    );
}
