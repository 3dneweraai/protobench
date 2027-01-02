//! Why a part does not do what was expected: each way for the chain to break
//! in a circuit that is broken in that one way, and every example, which works.

mod table;

use protobench_contracts::{Span, Time};
use protobench_engine_avr::parse_hex;
use protobench_library::{Files, Package};
use protobench_project::{
    Answer, Built, Check, Deed, Kind, Project, Proof, Record, State, Step, Talk, Terminal, Trouble,
    Wish, build, why,
};
use table::{
    RED, follows, forever, high, measures, ohms, output, pause, pulled_up, reads, table, toggle,
    wait,
};

/// A project that runs, and what is kept of the run.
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

    /// The one with these parts, after a program that does this once and then
    /// nothing went on for a while.
    fn once(project: Project, once: &[Vec<u16>]) -> Self {
        Self::new(project, &forever(once, &[])).after(100)
    }

    fn after(mut self, ms: u64) -> Self {
        self.run(ms);
        self
    }

    fn run(&mut self, ms: u64) {
        for _ in 0..ms {
            let until = self.built.bench.now() + Span::from_ms(1);
            self.built.run_until(until).unwrap();
            let did = self.built.did();
            self.record.note(&self.project, &self.built, &did);
        }
    }

    fn part(&self, id: &str) -> usize {
        self.project.parts.iter().position(|p| p.id == id).unwrap()
    }

    /// Presses a button for a while, and lets go of it for as long.
    fn press(&mut self, id: &str, ms: u64) {
        for pressed in [true, false] {
            self.built.press(self.part(id), pressed).unwrap();
            self.run(ms);
        }
    }

    fn set(&mut self, id: &str, kind: Kind) {
        let part = self.part(id);
        self.built.set(part, kind).unwrap();
        self.project.parts[part].kind = kind;
    }

    fn why(&self, id: &str, deed: Deed) -> Answer {
        self.asked(id, deed, None)
    }

    fn asked(&self, id: &str, deed: Deed, when: Option<&str>) -> Answer {
        let wish = Wish {
            part: self.part(id),
            deed,
            when: when.map(|id| self.part(id)),
        };
        let answer = why(&self.project, &self.built, &self.record, wish).unwrap();
        self.is_told(&answer);
        answer
    }

    /// Every step is told in both languages, with nothing left to fill in.
    fn is_told(&self, answer: &Answer) {
        let last = answer.steps.len() - 1;
        for (n, step) in answer.steps.iter().enumerate() {
            assert!(n == last || step.state == State::Passed, "{answer:?}");
            let [english, portuguese] =
                [|en, _| en, |_, pt| pt].map(|pick| step.words(&self.project, pick, |p| &p.id));
            assert_ne!(english.what, portuguese.what);
            assert_eq!(english.cure.is_some(), step.state != State::Passed);
            for told in [english, portuguese] {
                for text in [Some(told.what), told.cure].into_iter().flatten() {
                    let is_whole = text.ends_with('.') && !text.contains(['{', '}']);
                    assert!(is_whole, "{text}");
                    assert!(!text.contains("  "), "{text}");
                }
            }
        }
    }

    /// It does what is expected.
    fn works(&self, id: &str, deed: Deed) -> Answer {
        let answer = self.why(id, deed);
        assert!(answer.works(), "{id} {deed:?}: {:?}", answer.stop());
        assert!(answer.steps.len() > 1);
        answer
    }

    /// It does not, and this is where the chain ends.
    fn stops(&self, id: &str, deed: Deed) -> Step {
        let answer = self.why(id, deed);
        let step = answer.stop();
        step.unwrap_or_else(|| panic!("{:?}", answer.steps)).clone()
    }
}

fn tags(answer: &Answer) -> Vec<&'static str> {
    answer.steps.iter().map(|step| step.check.tag()).collect()
}

const HALF: u16 = 20;

/// An LED on pin 8 by a resistor, as it should be.
fn lamp() -> Project {
    let parts = [("R1", ohms(220.0)), ("D1", *RED)];
    table(&parts, &[["D8", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]])
}

/// Blinks pin 8, twice a second.
fn blinks() -> Vec<u16> {
    forever(&[output(8)], &[toggle(8), wait(HALF)])
}

#[test]
fn a_light_that_blinks_has_each_step_with_what_proves_it() {
    let run = Run::new(lamp(), &blinks()).after(3_000);
    let answer = run.works("D1", Deed::Blinks);
    assert_eq!(
        tags(&answer),
        [
            "joined", "fed", "output", "high", "returns", "carries", "visible"
        ]
    );
    let proof = |n: usize| answer.steps[n].proof.clone().unwrap();
    let pin = Terminal::Digital(8);
    let is_output = true;
    assert_eq!(proof(2), Proof::Direction { pin, is_output });
    assert_eq!(proof(2).words(), "DDB0 = 1");
    assert!(matches!(proof(3), Proof::Volts(volts) if volts > 4.5));
    assert!(matches!(proof(5), Proof::Amps(amps) if (0.008..0.02).contains(&amps)));
    assert!(matches!(proof(6), Proof::Hertz(hertz) if (1.9..2.2).contains(&hertz)));
    // It says by what the current gets there.
    let fed = answer.steps[1].words(&run.project, |en, _| en, |part| &part.id);
    assert_eq!(fed.what, "D8 feeds D1 (+), through R1.");
}

#[test]
fn a_pin_that_is_no_output_or_stays_low_is_told_from_the_chip() {
    // Set high with no pinMode: the pull-up of the chip is all there is.
    let step = Run::once(lamp(), &[pulled_up(8)]).stops("D1", Deed::Lights);
    assert_eq!((step.check, step.stray), (Check::Output, None));
    assert_eq!(step.proof.unwrap().words(), "DDB0 = 0");
    let step = Run::once(lamp(), &[output(8)]).stops("D1", Deed::Lights);
    assert_eq!(step.check, Check::High);
    // The program is for another pin, which has nothing on it.
    let run = Run::once(lamp(), &[high(9)]);
    let step = run.stops("D1", Deed::Lights);
    assert_eq!(step.check, Check::Output);
    assert_eq!(step.stray.unwrap().pin, Terminal::Digital(9));
    let told = step.words(&run.project, |en, _| en, |part| &part.id);
    assert!(
        told.what
            .ends_with("The program uses D9, and nothing is on it.")
    );
}

#[test]
fn a_light_that_changes_too_fast_or_never_is_told_apart() {
    // 40 times a second.
    let fast = forever(&[output(8)], &[toggle(8), wait(1)]);
    let run = Run::new(lamp(), &fast).after(1_000);
    run.works("D1", Deed::Lights);
    let step = run.stops("D1", Deed::Blinks);
    assert_eq!(step.check, Check::Visible);
    assert!(matches!(step.proof, Some(Proof::Hertz(hertz)) if (35.0..45.0).contains(&hertz)));
    let step = Run::once(lamp(), &[high(8)]).stops("D1", Deed::Blinks);
    assert_eq!((step.check, step.proof), (Check::Visible, None));
}

#[test]
fn only_the_last_seconds_count() {
    // On for half a second, and never again.
    let once = [high(8), wait(40), toggle(8)];
    let mut run = Run::new(lamp(), &forever(&once, &[])).after(1_000);
    run.works("D1", Deed::Lights);
    run.run(11_000);
    let answer = run.why("D1", Deed::Lights);
    assert_eq!(answer.stop().unwrap().check, Check::High);
    assert!((9.0..10.5).contains(&answer.seconds), "{}", answer.seconds);
}

#[test]
fn an_earlier_instant_has_the_answer_it_had() {
    let mut run = Run::new(lamp(), &blinks());
    run.built.remember(1 << 24);
    run.run(700);
    let early = (run.built.bench.now(), run.why("D1", Deed::Blinks));
    run.run(4_000);
    let later = (run.built.bench.now(), run.why("D1", Deed::Blinks));
    run.run(12_000);
    let end = (run.built.bench.now(), run.why("D1", Deed::Blinks));
    for (at, was) in [&early, &later, &end, &early] {
        run.built.seek(*at).unwrap();
        run.record = Record::default();
        run.record.recall(&run.project, &mut run.built).unwrap();
        run.record.note_now(&run.built);
        assert_eq!(run.built.bench.now(), *at);
        let is = run.why("D1", Deed::Blinks);
        assert_eq!(tags(&is), tags(was), "{at:?}");
        assert!((is.seconds - was.seconds).abs() < 0.5, "{at:?} {is:?}");
        assert!(is.works() && was.works());
    }
}

/// When the pin to blame last changed, by what the bench remembers, and
/// whether the part worked until then. In milliseconds.
fn since(run: &mut Run, deed: Deed) -> Option<(u64, bool)> {
    let answer = run.why("D1", deed);
    let now = run.built.bench.now();
    let found = run.built.find_back(answer.sought()?).unwrap()?;
    let until = answer.worked_until(&found);
    assert!(until.is_none_or(|until| until == found.at()));
    // The bench is there, where it can be seen, and goes back to now.
    assert_eq!(run.built.bench.now(), found.at());
    run.built.seek(now).unwrap();
    assert_eq!(run.built.bench.now(), now);
    let at = (found.at() - Time::ZERO).as_ps() / 1_000_000_000;
    Some((at, until.is_some()))
}

#[test]
fn what_stopped_is_told_with_until_when_it_worked() {
    let remembers = |project: Project, once: &[Vec<u16>], ms: u64| {
        let mut run = Run::new(project, &forever(once, &[]));
        run.built.remember(1 << 24);
        run.after(ms)
    };
    let is_half = |at: u64| (450..550).contains(&at);
    // On for half a second, off for good: it is looked for past what is kept of
    // the last seconds.
    let once = [high(8), wait(40), toggle(8)];
    let mut run = remembers(lamp(), &once, 13_000);
    let (at, worked) = since(&mut run, Deed::Lights).unwrap();
    assert!(is_half(at) && worked, "{at} {worked}");
    // It blinked, and stayed on.
    let once = [high(8), wait(HALF), toggle(8), wait(HALF), toggle(8)];
    let mut run = remembers(lamp(), &once, 13_000);
    let (at, worked) = since(&mut run, Deed::Blinks).unwrap();
    assert!(is_half(at) && !worked, "{at} {worked}");
    // The other way around, it lights while the pin is low.
    let parts = [("R1", ohms(220.0)), ("D1", *RED)];
    let sinks = table(&parts, &[["5V", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "D8"]]);
    let once = [output(8), wait(40), toggle(8)];
    let mut run = remembers(sinks, &once, 13_000);
    let (at, worked) = since(&mut run, Deed::Lights).unwrap();
    assert!(is_half(at) && worked, "{at} {worked}");
    // One that never worked did not stop, though the pin was let go of.
    let mut run = remembers(lamp(), &[output(8)], 1_000);
    let never = since(&mut run, Deed::Lights);
    assert!(never.is_none_or(|(_, worked)| !worked), "{never:?}");
    // Nor is there anything to look for when it works, or where the wrong is
    // not in a pin.
    let mut run = remembers(lamp(), &[high(8)], 1_000);
    assert_eq!(run.works("D1", Deed::Lights).sought(), None);
    run = Run::once(
        table(&parts, &[["D8", "R1.1"], ["D1.-", "GND"]]),
        &[high(8)],
    );
    assert_eq!(run.why("D1", Deed::Lights).sought(), None);
}

#[test]
fn a_wire_on_the_wrong_row_is_told_with_where_the_pin_goes() {
    let parts = [("R1", ohms(220.0)), ("D1", *RED)];
    let wires = [
        ["D8", "a6"],
        ["R1.1", "a5"],
        ["R1.2", "D1.+"],
        ["D1.-", "GND"],
    ];
    let run = Run::new(table(&parts, &wires), &blinks()).after(100);
    let step = run.stops("D1", Deed::Blinks);
    assert_eq!(step.check, Check::Fed);
    let stray = step.stray.unwrap();
    assert_eq!(stray.pin, Terminal::Digital(8));
    assert_eq!(stray.hole, Terminal::parse("a6"));
}

#[test]
fn a_current_with_no_way_back_is_told() {
    let parts = [("R1", ohms(220.0)), ("D1", *RED)];
    // A rail that nothing takes to ground.
    let wires = [["D8", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "T-4"]];
    let run = Run::new(table(&parts, &wires), &blinks()).after(100);
    let step = run.stops("D1", Deed::Blinks);
    assert_eq!(step.check, Check::Returns);
    let rail = step.finding.unwrap().trouble;
    assert_eq!(rail, Trouble::UnfedRail { plus: false });
    // Two that share it are not told to be the wrong way around.
    let parts = [
        ("R1", ohms(220.0)),
        ("D1", *RED),
        ("D2", *RED),
        ("R2", ohms(220.0)),
    ];
    let wires = [
        ["D8", "R1.1"],
        ["R1.2", "D1.+"],
        ["D9", "R2.1"],
        ["R2.2", "D2.+"],
        ["D1.-", "T-4"],
        ["D2.-", "T-6"],
    ];
    let run = Run::once(table(&parts, &wires), &[high(8), high(9)]);
    assert_eq!(run.stops("D1", Deed::Lights).check, Check::Returns);
    // And a leg that is joined to nothing at all.
    let parts = [("R1", ohms(220.0)), ("D1", *RED)];
    let bare = table(&parts, &[["D8", "R1.1"], ["R1.2", "D1.+"]]);
    let step = Run::once(bare, &[high(8)]).stops("D1", Deed::Lights);
    assert_eq!(step.check, Check::Joined);
}

#[test]
fn a_part_the_wrong_way_around_has_the_finding_that_turns_it() {
    let parts = [("R1", ohms(220.0)), ("D1", *RED)];
    let wires = [["D8", "R1.1"], ["R1.2", "D1.-"], ["D1.+", "GND"]];
    let step = Run::once(table(&parts, &wires), &[high(8)]).stops("D1", Deed::Lights);
    assert_eq!(step.check, Check::Faces);
    assert_eq!(step.finding.unwrap().trouble, Trouble::Backwards);
}

#[test]
fn a_light_with_no_resistor_or_too_much_of_one_is_told_by_its_current() {
    let bare = table(&[("D1", *RED)], &[["D8", "D1.+"], ["D1.-", "GND"]]);
    let step = Run::once(bare, &[high(8)]).stops("D1", Deed::Lights);
    assert_eq!(step.check, Check::Within);
    assert!(matches!(step.proof, Some(Proof::Amps(amps)) if amps > 0.03));
    let trouble = step.finding.unwrap().trouble;
    assert!(matches!(trouble, Trouble::NoResistor { .. }));

    let parts = [("R1", ohms(100e3)), ("D1", *RED)];
    let wires = [["D8", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "GND"]];
    let step = Run::once(table(&parts, &wires), &[high(8)]).stops("D1", Deed::Lights);
    assert!(matches!(step.check, Check::Carries { .. }));
    assert!(matches!(step.proof, Some(Proof::Amps(amps)) if amps < 1e-4));
}

#[test]
fn a_light_that_a_pin_takes_to_ground_is_followed_to_that_pin() {
    let parts = [("R1", ohms(220.0)), ("D1", *RED)];
    let wires = [["5V", "R1.1"], ["R1.2", "D1.+"], ["D1.-", "D8"]];
    let project = table(&parts, &wires);
    Run::once(project.clone(), &[output(8)]).works("D1", Deed::Lights);
    let step = Run::once(project, &[high(8)]).stops("D1", Deed::Lights);
    assert_eq!(
        (step.check, step.at),
        (Check::Low, vec![Terminal::Digital(8)])
    );
}

/// A motor that a transistor on pin 3 turns on.
fn fan(base: &'static str) -> Project {
    let parts = [
        ("M1", Kind::ours("motor")),
        ("Q1", Kind::ours("transistor")),
        ("R1", ohms(1_000.0)),
    ];
    let wires = [
        ["5V", "M1.1"],
        ["M1.2", "Q1.C"],
        ["Q1.E", "GND"],
        ["R1.2", "Q1.B"],
        ["R1.1", base],
    ];
    table(&parts, &wires)
}

#[test]
fn a_motor_is_followed_through_the_transistor_to_the_pin() {
    let run = Run::once(fan("D3"), &[high(3)]).after(500);
    let answer = run.works("M1", Deed::Turns);
    let tags = tags(&answer);
    assert!(
        tags.contains(&"opens") && tags.contains(&"output"),
        "{tags:?}"
    );
    run.works("Q1", Deed::LetsThrough);
    run.works("R1", Deed::LetsThrough);

    let step = Run::once(fan("D3"), &[]).stops("M1", Deed::Turns);
    assert_eq!(step.check, Check::Output);
    // Its base goes to a row with nothing else.
    let run = Run::once(fan("a9"), &[high(3)]);
    let step = run.stops("M1", Deed::Turns);
    assert_eq!((step.check, step.parts[0]), (Check::Fed, run.part("Q1")));
    assert_eq!(step.stray.unwrap().pin, Terminal::Digital(3));

    let straight = table(
        &[("M1", Kind::ours("motor"))],
        &[["D3", "M1.1"], ["M1.2", "GND"]],
    );
    let step = Run::once(straight, &[high(3)]).stops("M1", Deed::Turns);
    assert_eq!(step.check, Check::Within);
}

#[test]
fn a_button_in_line_with_a_light_has_to_be_pressed_first() {
    let parts = [
        ("S1", Kind::ours("button")),
        ("R1", ohms(220.0)),
        ("D1", *RED),
    ];
    let wires = [
        ["5V", "S1.1"],
        ["S1.2", "R1.1"],
        ["R1.2", "D1.+"],
        ["D1.-", "GND"],
    ];
    let mut run = Run::once(table(&parts, &wires), &[]);
    let step = run.stops("D1", Deed::Lights);
    assert_eq!((step.check, step.state), (Check::Closes, State::Untried));
    assert_eq!(step.parts, [run.part("S1")]);
    // That is what it is for, where no pin hears it.
    let usual = Wish::usual(&run.project, run.part("S1")).unwrap();
    assert_eq!(usual.deed, Deed::LetsThrough);
    run.press("S1", 50);
    run.works("D1", Deed::Lights);
    run.works("S1", Deed::LetsThrough);
}

/// A button on pin 2, its other side here.
fn button(other: &'static str) -> Project {
    let wires = [["D2", "S1.1"], ["S1.2", other]];
    table(&[("S1", Kind::ours("button"))], &wires)
}

#[test]
fn a_button_is_followed_from_the_finger_to_the_program() {
    let heard = [pulled_up(2), reads(2)];
    let mut run = Run::once(button("GND"), &heard);
    let usual = Wish::usual(&run.project, 0).unwrap();
    assert_eq!(usual.deed, Deed::IsHeard);
    let step = run.stops("S1", Deed::IsHeard);
    assert_eq!((step.check, step.state), (Check::Tried, State::Untried));
    run.press("S1", 50);
    let answer = run.works("S1", Deed::IsHeard);
    assert_eq!(
        tags(&answer),
        [
            "joined", "on-pin", "returns", "reads", "held", "tried", "changes"
        ]
    );

    let step = Run::once(button("GND"), &[reads(2)]).stops("S1", Deed::IsHeard);
    assert_eq!(step.check, Check::Held);
    let trouble = step.finding.unwrap().trouble;
    assert!(matches!(
        trouble,
        Trouble::NoPull {
            to_ground: true,
            ..
        }
    ));
    // The program reads the pin beside it.
    let beside = [pulled_up(3), reads(3)];
    let step = Run::once(button("GND"), &beside).stops("S1", Deed::IsHeard);
    assert_eq!(step.check, Check::Reads);
    assert_eq!(step.stray.unwrap().pin, Terminal::Digital(3));
    let step = Run::once(button("T-3"), &heard).stops("S1", Deed::IsHeard);
    assert_eq!(step.check, Check::Returns);
    // Pulled up, and to 5 V when it closes: nothing changes.
    let mut run = Run::once(button("5V"), &heard);
    run.press("S1", 50);
    assert_eq!(run.stops("S1", Deed::IsHeard).check, Check::Changes);

    let wires = [["5V", "S1.1"], ["S1.2", "R1.1"], ["R1.2", "GND"]];
    let parts = [("S1", Kind::ours("button")), ("R1", ohms(1_000.0))];
    let step = Run::once(table(&parts, &wires), &heard).stops("S1", Deed::IsHeard);
    assert_eq!(step.check, Check::OnPin);
}

#[test]
fn a_light_that_a_button_turns_on_has_to_follow_it() {
    let parts = [
        ("S1", Kind::ours("button")),
        ("R1", ohms(220.0)),
        ("D1", *RED),
    ];
    let wires = [
        ["D2", "S1.1"],
        ["S1.2", "GND"],
        ["D8", "R1.1"],
        ["R1.2", "D1.+"],
        ["D1.-", "GND"],
    ];
    let project = table(&parts, &wires);
    let setup = [pulled_up(2), output(8)];
    let mut run = Run::new(project.clone(), &forever(&setup, &[follows(2, 8)])).after(50);
    let answer = run.asked("D1", Deed::Lights, Some("S1"));
    assert_eq!(answer.stop().unwrap().check, Check::Tried);
    run.press("S1", 50);
    let answer = run.asked("D1", Deed::Lights, Some("S1"));
    assert!(answer.works(), "{:?}", answer.stop());
    assert_eq!(tags(&answer).last(), Some(&"reacts"));

    // One that is lit whatever the button does.
    let setup = [pulled_up(2), reads(2), high(8)];
    let mut run = Run::once(project, &setup);
    run.press("S1", 50);
    run.works("D1", Deed::Lights);
    let answer = run.asked("D1", Deed::Lights, Some("S1"));
    assert_eq!(answer.stop().unwrap().check, Check::Reacts);
}

#[test]
fn a_sensor_that_resists_needs_another_resistor_and_a_pin_that_measures() {
    let ldr = Kind::ours("light_sensor").with("light", 0.5);
    let parts = [("R1", ldr), ("R2", ohms(10e3))];
    let on = |pin| {
        let wires = [
            ["5V", "R1.1"],
            ["R1.2", pin],
            [pin, "R2.1"],
            ["R2.2", "GND"],
        ];
        table(&parts, &wires)
    };
    let answer = Run::once(on("A0"), &[measures()]).works("R1", Deed::IsHeard);
    let volts = answer.steps.last().unwrap().proof.clone();
    assert!(matches!(volts, Some(Proof::Volts(volts)) if (0.5..4.5).contains(&volts)));
    let step = Run::once(on("D3"), &[measures()]).stops("R1", Deed::IsHeard);
    assert_eq!(step.check, Check::Measures);
    let step = Run::once(on("A1"), &[measures()]).stops("R1", Deed::IsHeard);
    assert_eq!(step.check, Check::Reads);
    assert_eq!(step.stray.unwrap().pin, Terminal::Analog(0));

    let alone = table(&[("R1", ldr)], &[["5V", "R1.1"], ["R1.2", "A0"]]);
    let step = Run::once(alone, &[measures()]).stops("R1", Deed::IsHeard);
    assert_eq!(step.check, Check::Divides { to_ground: true });
}

#[test]
fn a_servo_wants_pulses_and_power() {
    let wires = [["GND", "M1.GND"], ["5V", "M1.VCC"], ["D9", "M1.SIG"]];
    let project = table(&[("M1", Kind::ours("servo"))], &wires);
    // High for 1.5 ms: the middle.
    let pulses = [toggle(9), pause(31), toggle(9), wait(1)];
    let run = Run::new(project.clone(), &forever(&[output(9)], &pulses)).after(500);
    let answer = run.works("M1", Deed::Turns);
    let angle = answer.steps.last().unwrap().proof.clone();
    assert!(matches!(angle, Some(Proof::Degrees(angle)) if (80.0..100.0).contains(&angle)));
    let step = Run::once(project, &[high(9)]).stops("M1", Deed::Turns);
    assert_eq!(step.check, Check::Told(Talk::Place));
    assert!(matches!(step.proof, Some(Proof::Volts(volts)) if volts > 4.0));

    let wires = [["GND", "M1.GND"], ["T+2", "M1.VCC"], ["D9", "M1.SIG"]];
    let unfed = table(&[("M1", Kind::ours("servo"))], &wires);
    let step = Run::once(unfed, &[high(9)]).stops("M1", Deed::Turns);
    assert_eq!(step.check, Check::Fed);
}

#[test]
fn a_stepper_wants_power_and_coils_that_do_not_fight() {
    let pins = [8, 9, 10, 11];
    let outputs = pins.map(output);
    let wires = |fed| {
        [
            ["GND", "M1.GND"],
            [fed, "M1.VCC"],
            ["D8", "M1.IN1"],
            ["D9", "M1.IN2"],
            ["D10", "M1.IN3"],
            ["D11", "M1.IN4"],
        ]
    };
    let on = |fed, coils: [u16; 2]| {
        let project = table(&[("M1", Kind::ours("stepper"))], &wires(fed));
        let coils = coils.map(high);
        Run::once(project, &[&outputs[..], &coils].concat())
    };
    // Two side by side pull it half way between them.
    let answer = on("5V", [8, 9]).works("M1", Deed::Turns);
    let angle = answer.steps.last().unwrap().proof.clone();
    assert!(matches!(angle, Some(Proof::Degrees(angle)) if angle.abs() < 1.0));
    // Two that face each other are what comes of the pins in the order they
    // are printed.
    let step = on("5V", [8, 10]).stops("M1", Deed::Turns);
    assert_eq!(step.check, Check::Does(Deed::Turns));
    let step = on("T+2", [8, 9]).stops("M1", Deed::Turns);
    assert_eq!(step.check, Check::Fed);
}

#[test]
fn a_sensor_with_its_two_pins_swapped_is_told() {
    let sensor = Kind::ours("distance_sensor").with("cm", 30.0);
    let wires = [
        ["5V", "U1.VCC"],
        ["D3", "U1.TRIG"],
        ["D2", "U1.ECHO"],
        ["GND", "U1.GND"],
    ];
    // It asks on 2, and hears on 3.
    let program = [output(2), reads(3)];
    let step = Run::once(table(&[("U1", sensor)], &wires), &program).stops("U1", Deed::IsHeard);
    assert_eq!(step.check, Check::Crossed);
    // On the right pins, it still has to be asked by a pulse.
    let program = [output(3), reads(2)];
    let step = Run::once(table(&[("U1", sensor)], &wires), &program).stops("U1", Deed::IsHeard);
    assert_eq!(step.check, Check::Told(Talk::Trigger));
}

#[test]
fn a_display_wants_the_bus_and_something_to_show() {
    let on = |sda, scl| {
        let wires = [
            ["GND", "LCD1.GND"],
            ["5V", "LCD1.VCC"],
            [sda, "LCD1.SDA"],
            [scl, "LCD1.SCL"],
        ];
        table(&[("LCD1", Kind::ours("lcd"))], &wires)
    };
    let step = Run::once(on("A5", "A4"), &[]).stops("LCD1", Deed::Shows);
    assert_eq!(step.check, Check::OnBus);
    assert!(step.finding.is_some());
    let step = Run::once(on("A4", "A5"), &[]).stops("LCD1", Deed::Shows);
    assert_eq!(step.check, Check::Told(Talk::Bits));
}

#[test]
fn a_shift_register_held_empty_is_told_by_the_leg_that_does_it() {
    let on = |reset| {
        let wires = [
            ["5V", "U1.VCC"],
            ["GND", "U1.GND"],
            ["GND", "U1.OE"],
            [reset, "U1.MR"],
            ["D11", "U1.DS"],
            ["D13", "U1.SHCP"],
            ["D10", "U1.STCP"],
        ];
        table(&[("U1", Kind::ours("shift_register"))], &wires)
    };
    let step = Run::once(on("GND"), &[]).stops("U1", Deed::Outputs);
    assert_eq!((step.check, step.leg), (Check::High, Some(9)));
    // Clocked with its data low, all it holds is zeros.
    let program = [output(11), output(13), output(10)];
    let clocks = [toggle(13), pause(1), toggle(10), pause(1)];
    let run = Run::new(on("5V"), &forever(&program, &clocks)).after(50);
    assert_eq!(
        run.stops("U1", Deed::Outputs).check,
        Check::Does(Deed::Outputs)
    );
}

#[test]
fn a_short_circuit_comes_before_anything_else() {
    let parts = [("R1", ohms(220.0)), ("D1", *RED)];
    let wires = [
        ["D8", "R1.1"],
        ["R1.2", "D1.+"],
        ["D1.-", "GND"],
        ["5V", "GND"],
    ];
    let step = Run::once(table(&parts, &wires), &[high(8)]).stops("D1", Deed::Lights);
    assert_eq!(step.check, Check::Supply);
    assert_eq!(step.finding.unwrap().trouble, Trouble::Short);
}

#[test]
fn what_makes_no_sense_to_expect_has_no_answer() {
    let run = Run::once(lamp(), &[high(8)]);
    let ask = |part, deed, when| {
        let wish = Wish { part, deed, when };
        why(&run.project, &run.built, &run.record, wish)
    };
    assert_eq!(ask(9, Deed::Lights, None), None);
    assert_eq!(ask(0, Deed::Lights, None), None);
    assert_eq!(ask(1, Deed::Lights, Some(1)), None);
    assert_eq!(ask(1, Deed::Lights, Some(0)), None);
    assert_eq!(Wish::usual(&run.project, 9), None);
}

macro_rules! example {
    ($name:literal) => {{
        let project = include_str!(concat!("../../../examples/", $name, "/", $name, ".json"));
        let hex = include_str!(concat!("../../../examples/", $name, "/", $name, ".hex"));
        Run::new(Project::read(project).unwrap(), &parse_hex(hex).unwrap())
    }};
}

/// Asks everything of every part, for none to be told in a way that is not
/// whole.
fn ask_all(run: &Run) {
    for part in &run.project.parts {
        for (deed, _) in part.kind.deeds() {
            run.why(&part.id, *deed);
        }
    }
}

#[test]
fn the_lights_of_the_examples_do_what_they_are_for() {
    let mut run = example!("blink").after(2_000);
    run.works("D1", Deed::Blinks);
    run.works("R1", Deed::LetsThrough);
    // It blinks by itself, and that has to be told from what the button does.
    run.press("S1", 50);
    run.works("S1", Deed::IsHeard);
    let answer = run.asked("D1", Deed::Lights, Some("S1"));
    let step = answer.stop().unwrap();
    assert_eq!((step.check, step.state), (Check::Reacts, State::Untried));
    run.press("S1", 1_500);
    let answer = run.asked("D1", Deed::Lights, Some("S1"));
    assert!(answer.works(), "{:?}", answer.stop());
    ask_all(&run);

    let run = example!("chaser").after(4_000);
    run.works("U1", Deed::Outputs);
    // By way of the chip that drives it.
    let answer = run.works("D1", Deed::Blinks);
    assert!(tags(&answer).contains(&"told"), "{:?}", tags(&answer));
    ask_all(&run);

    let run = example!("rainbow").after(500);
    run.works("PX1", Deed::Lights);
    ask_all(&run);

    let run = example!("dimmer").after(500);
    run.works("R1", Deed::IsHeard);
    run.works("D1", Deed::Lights);
    ask_all(&run);

    let mut run = example!("crossing").after(500);
    run.works("D3", Deed::Lights);
    run.works("R6", Deed::IsHeard);
    run.press("S1", 100);
    run.works("S1", Deed::IsHeard);
    ask_all(&run);
}

#[test]
fn what_moves_and_sounds_in_the_examples_does_what_it_is_for() {
    let run = example!("fan").after(1_500);
    for sensor in ["R1", "R2"] {
        run.works(sensor, Deed::IsHeard);
    }
    run.works("M1", Deed::Turns);
    run.works("M2", Deed::Turns);
    run.works("Q1", Deed::LetsThrough);
    run.works("C1", Deed::Charges);
    ask_all(&run);

    let mut run = example!("nightlight").after(200);
    assert_eq!(run.stops("U1", Deed::IsHeard).state, State::Untried);
    run.set("U1", Kind::ours("motion_sensor").with("moving", 1.0));
    run.run(500);
    run.works("U1", Deed::IsHeard);
    run.works("K1", Deed::Pulls);
    run.works("D2", Deed::Lights);
    ask_all(&run);

    let run = example!("filter").after(1_500);
    run.works("R1", Deed::IsHeard);
    run.works("C1", Deed::Charges);
    ask_all(&run);

    let run = example!("melody").after(1_000);
    run.works("B1", Deed::Sounds);
    ask_all(&run);
}

#[test]
fn what_measures_and_shows_in_the_examples_does_what_it_is_for() {
    let run = example!("parking").after(1_500);
    run.works("U1", Deed::IsHeard);
    run.works("D1", Deed::Lights);
    run.works("D2", Deed::Lights);
    run.works("B1", Deed::Sounds);
    ask_all(&run);

    let run = example!("thermometer").after(1_500);
    run.works("R1", Deed::IsHeard);
    let answer = run.works("LCD1", Deed::Shows);
    let text = answer.steps.last().unwrap().proof.clone();
    assert!(matches!(text, Some(Proof::Text(text)) if !text.is_empty()));
    ask_all(&run);

    let run = example!("plotter").after(1_500);
    run.works("OLED1", Deed::Shows);
    ask_all(&run);

    let run = example!("weather").after(4_000);
    run.works("U1", Deed::IsHeard);
    ask_all(&run);

    let mut run = example!("volume").after(200);
    assert_eq!(run.stops("ENC1", Deed::IsHeard).state, State::Untried);
    run.set("ENC1", Kind::ours("encoder").with("position", 2.0));
    run.run(800);
    run.works("ENC1", Deed::IsHeard);
    run.works("D1", Deed::Lights);
    ask_all(&run);

    let mut run = example!("safe").after(200);
    assert_eq!(run.stops("KP1", Deed::IsHeard).state, State::Untried);
    run.built.press_key(run.part("KP1"), 5, true).unwrap();
    run.run(200);
    run.works("KP1", Deed::IsHeard);
    ask_all(&run);
}

#[test]
fn two_blue_lights_in_line_are_too_much_for_five_volts() {
    // Each step is right, and still too little goes through.
    let blue = Kind::ours("led").with_chosen("color", "blue");
    let parts = [("D1", blue), ("D2", blue), ("R1", ohms(220.0))];
    let wires = [
        ["5V", "D1.+"],
        ["D1.-", "D2.+"],
        ["D2.-", "R1.1"],
        ["R1.2", "GND"],
    ];
    let step = Run::once(table(&parts, &wires), &[]).stops("D1", Deed::Lights);
    assert!(matches!(step.check, Check::Carries { .. }));
}

#[test]
fn a_motion_sensor_is_heard_once_the_program_reads_it() {
    let run = example!("level").after(300);
    run.works("U1", Deed::IsHeard);
    ask_all(&run);

    // A program that never asks it anything.
    let text = include_str!("../../../examples/level/level.json");
    let hex = include_str!("../../../examples/thermometer/thermometer.hex");
    let project = Project::read(text).unwrap();
    let run = Run::new(project, &parse_hex(hex).unwrap()).after(300);
    let step = run.stops("U1", Deed::IsHeard);
    assert_eq!(step.check, Check::Answers);
}

#[test]
fn a_receiver_of_a_remote_says_which_wire_keeps_it_from_being_heard() {
    let text = include_str!("../../../examples/remote/remote.json");
    let hex = include_str!("../../../examples/remote/remote.hex");
    let program = parse_hex(hex).unwrap();
    let with = |changes: &[(&str, &str)]| {
        let text = changes.iter().fold(text.to_owned(), |text, (from, to)| {
            assert!(text.contains(from), "{from}");
            text.replace(from, to)
        });
        Run::new(Project::read(&text).unwrap(), &program).after(300)
    };
    // With its ground and its supply swapped, as some are sold.
    let swapped = with(&[
        ("\"to\": \"B-9\"", "\"to\": \"B+9\""),
        ("\"to\": \"B+10\"", "\"to\": \"B-10\""),
    ]);
    assert_eq!(swapped.stops("U1", Deed::IsHeard).check, Check::Faces);
    // And with nothing on its output.
    let loose = with(&[("\"to\": \"a8\"", "\"to\": \"a7\"")]);
    assert_eq!(loose.stops("U1", Deed::IsHeard).check, Check::Joined);
    ask_all(&with(&[]));
}

#[test]
fn a_motor_on_a_supply_of_its_own_wants_its_ground_on_that_of_the_board() {
    let parts = [("PS1", Kind::ours("supply")), ("M1", Kind::ours("motor"))];
    let around = [["PS1.+", "M1.1"], ["PS1.-", "M1.2"]];
    let on = |more: &[[&str; 2]]| {
        let project = table(&parts, &[&around[..], more].concat());
        Run::once(project, &[])
    };
    let run = on(&[["PS1.-", "GND"]]);
    run.works("M1", Deed::Turns);
    run.works("PS1", Deed::Outputs);
    let step = on(&[]).stops("PS1", Deed::Outputs);
    let found = step.finding.unwrap().trouble;
    assert_eq!(found, Trouble::NoCommonGround);
}

#[test]
fn a_motor_of_four_wires_wants_its_driver_awake_fed_and_told_to_step() {
    let parts = |volts| {
        [
            ("PS1", Kind::ours("supply").with("volts", volts)),
            ("U1", Kind::ours("a4988")),
            ("M1", Kind::ours("nema17")),
        ]
    };
    let wires = [
        ["PS1.-", "GND"],
        ["PS1.+", "U1.VMOT"],
        ["5V", "U1.VDD"],
        ["GND", "U1.GND"],
        ["D3", "U1.STEP"],
        ["D4", "U1.DIR"],
        ["U1.1A", "M1.A+"],
        ["U1.1B", "M1.A-"],
        ["U1.2A", "M1.B+"],
        ["U1.2B", "M1.B-"],
    ];
    let on = |volts, more: &[[&str; 2]], does: &[Vec<u16>]| {
        let project = table(&parts(volts), &[&wires[..], more].concat());
        Run::new(project, &forever(&[output(3), output(4)], does)).after(300)
    };
    let steps = [toggle(3), wait(HALF)];
    let awake = [["U1.RESET", "U1.SLEEP"]];
    let run = on(12.0, &awake, &steps);
    run.works("M1", Deed::Turns);
    run.works("U1", Deed::Outputs);

    // A forgotten wire between RESET and SLEEP, and RESET held low.
    let step = on(12.0, &[], &steps).stops("M1", Deed::Turns);
    assert!(matches!(
        step.finding.unwrap().trouble,
        Trouble::LooseLegs { .. }
    ));
    let low = [["U1.RESET", "GND"]];
    let step = on(12.0, &low, &steps).stops("M1", Deed::Turns);
    assert_eq!(step.check, Check::High);
    // ENABLE held high.
    let off = [awake[0], ["U1.ENABLE", "5V"]];
    let step = on(12.0, &off, &steps).stops("M1", Deed::Turns);
    assert_eq!(step.check, Check::Low);
    // Too few volts for the motor.
    let step = on(5.0, &awake, &steps).stops("M1", Deed::Turns);
    assert_eq!(step.check, Check::Powered { least: 8.0 });
    // Held still by its driver, nobody told it to step.
    let step = on(12.0, &awake, &[]).stops("M1", Deed::Turns);
    assert_eq!(step.check, Check::Told(Talk::Bits));
}

#[test]
fn a_clock_is_heard_once_the_program_asks_it_the_time() {
    let text = include_str!("../../../examples/alarm/alarm.json");
    let hex = include_str!("../../../examples/alarm/alarm.hex");
    let project = Project::read(text).unwrap();
    let program = parse_hex(hex).unwrap();
    let mut run = Run::new(project.clone(), &program);
    run = run.after(300);
    run.works("U1", Deed::IsHeard);

    // A program that talks to the display alone never asks it.
    let hex = include_str!("../../../examples/thermometer/thermometer.hex");
    let run = Run::new(project, &parse_hex(hex).unwrap()).after(300);
    let step = run.stops("U1", Deed::IsHeard);
    assert_eq!(step.check, Check::Answers);
}

#[test]
fn the_older_clock_is_not_heard_on_three_volts() {
    let hex = include_str!("../../../examples/alarm/alarm.hex");
    let program = parse_hex(hex).unwrap();
    let on = |kind, volts| {
        let parts = [
            ("PS1", Kind::ours("supply").with("volts", volts)),
            ("U1", Kind::ours(kind)),
        ];
        let wires = [
            ["GND", "PS1.-"],
            ["GND", "U1.GND"],
            ["PS1.+", "U1.VCC"],
            ["A4", "U1.SDA"],
            ["A5", "U1.SCL"],
        ];
        Run::new(table(&parts, &wires), &program).after(300)
    };
    on("ds1307", 5.0).works("U1", Deed::IsHeard);
    on("ds3231", 3.3).works("U1", Deed::IsHeard);
    let step = on("ds1307", 3.3).stops("U1", Deed::IsHeard);
    assert_eq!(step.check, Check::Powered { least: 4.5 });
}

/// The example goes on when its clock is not there, and says it.
#[test]
fn the_alarm_clock_says_that_no_clock_answers() {
    let text = include_str!("../../../examples/alarm/alarm.json");
    let hex = include_str!("../../../examples/alarm/alarm.hex");
    let mut project = Project::read(text).unwrap();
    // The two wires of its bus.
    let bus = ["e23", "d24"].map(|hole| Terminal::parse(hole).unwrap());
    let wires = project.wires.len();
    project.wires.retain(|wire| !bus.contains(&wire.to));
    assert_eq!(project.wires.len(), wires - 2);
    let run = Run::new(project, &parse_hex(hex).unwrap()).after(600);
    let [_, second] = run.built.screen(run.part("LCD1")).unwrap().lines();
    assert_eq!(second, "    No clock    ");
}

/// A module that says the same on two legs: on DO as yes or no, and on AO as a
/// voltage.
fn module() -> Kind {
    let part = r#"{
        "format": 1, "id": "module", "letter": "U",
        "legs": [{"name": "VCC"}, {"name": "GND"}, {"name": "DO"}, {"name": "AO"}],
        "must_join": [{"all": ["VCC", "GND"]}],
        "branches": [
            {"between": ["VCC", "GND"], "how": "supply", "ohms": 1000},
            {"between": ["VCC", "DO"], "how": "resists", "ohms": 10000},
            {"between": ["VCC", "AO"], "how": "resists", "ohms": 10000}
        ],
        "deeds": [{"does": "is-heard", "needs": ["joined", {"power": 3}, {"either": ["DO", "AO"]}]}],
        "shopping": {"name": ["Module", "Módulo"]},
        "stands": {"holes": "row", "placed": 5}
    }"#;
    let files = Files {
        part,
        symbol: r#"{"kicad": [{"library": "Connector", "name": "Conn_01x04", "footprint": "A:B"}]}"#,
        drawing: r#"{"body": {"half": [1, 1], "tall": [0, 1]}, "paints": {}, "shapes": []}"#,
        guide: r#"{
            "name": {"name": ["Module", "Módulo"]}, "short": "Module", "search": "module",
            "shelf": "inputs", "hint": ["Feels", "Sente"], "what": ["A module.", "Um módulo."],
            "how": ["It feels.", "Ele sente."], "note": "a module", "facts": [], "needs": [],
            "practice": ["It feels.", "Ele sente."], "wiring": {"rows": []}
        }"#,
        practice: "void setup() {}",
        code: None,
    };
    Kind::of(Box::leak(Box::new(Package::read(&files).unwrap())))
}

#[test]
fn a_module_that_says_it_on_two_legs_is_heard_on_either() {
    let on = |more: &[[&str; 2]], once: &[Vec<u16>]| {
        let fed = [["5V", "U1.VCC"], ["GND", "U1.GND"]];
        Run::once(table(&[("U1", module())], &[&fed[..], more].concat()), once)
    };
    on(&[["U1.DO", "D2"]], &[reads(2)]).works("U1", Deed::IsHeard);
    on(&[["U1.AO", "A0"]], &[measures()]).works("U1", Deed::IsHeard);
    // With both on a pin it is enough that the program looks at one.
    let both = [["U1.DO", "D2"], ["U1.AO", "A0"]];
    let answer = on(&both, &[measures()]).works("U1", Deed::IsHeard);
    assert!(answer.steps.iter().any(|step| step.leg == Some(3)));
    let step = on(&both, &[]).stops("U1", Deed::IsHeard);
    assert_eq!(
        (step.check, step.at),
        (Check::Reads, vec![Terminal::Digital(2)])
    );

    let run = on(&[], &[reads(2)]);
    let step = run.stops("U1", Deed::IsHeard);
    assert_eq!(step.check, Check::OneOnPin(&[2, 3]));
    assert_eq!(step.stray.unwrap().pin, Terminal::Digital(2));
    let told = step.words(&run.project, |english, _| english, |part| &part.id);
    assert!(
        told.what
            .starts_with("No pin of the board is on DO or AO of U1.")
    );
}
