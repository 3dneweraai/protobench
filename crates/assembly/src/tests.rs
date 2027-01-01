use std::{
    pin::pin,
    task::{Context, Poll, Waker},
};

use protobench_arrange::{Way, arrange, change_board, is_same_circuit};
use protobench_project::{Board, Kind, Project, Terminal, Wire};
use protobench_selftest::{Judge, Plan, Simulated, Verdict, run};

use crate::{Assembly, Stage, What};

fn at(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

/// Every example there is, by the name of its folder.
fn examples() -> Vec<(String, Project)> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let mut all = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap().path();
        let name = entry.file_name().unwrap().to_str().unwrap().to_owned();
        let file = entry.join(format!("{name}.json"));
        // One folder has only sketches.
        if let Ok(text) = std::fs::read_to_string(file) {
            all.push((name, Project::read(&text).unwrap()));
        }
    }
    all.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(all.len() >= 18, "{}", all.len());
    all
}

/// The examples that fit on a Nano, on one.
fn on_a_nano() -> Vec<(String, Project)> {
    let nano = Board::named("nano").unwrap();
    let all = examples().into_iter();
    let fit = all.filter_map(|(name, project)| {
        let there = change_board(&project, nano).ok()?;
        Some((format!("{name} on a Nano"), there.project))
    });
    let fit: Vec<_> = fit.collect();
    assert!(fit.len() >= 15, "{}", fit.len());
    fit
}

fn dimmer() -> Project {
    let own = examples().into_iter().find(|(name, _)| name == "dimmer");
    own.unwrap().1
}

/// The project somebody has who does only what the steps say: every leg and
/// every end where the words of the step put it, and nothing else.
fn followed(assembly: &Assembly) -> Project {
    let made = assembly.project();
    let mut table = Project {
        parts: Vec::new(),
        wires: Vec::new(),
        ..made.clone()
    };
    let mut parts = vec![None; made.parts.len()];
    for step in assembly.steps() {
        let words = assembly.words(*step);
        match step.what {
            What::Part(n) => {
                let mut part = made.parts[n].clone();
                if !part.is_loose() {
                    part.legs = words.spots.iter().map(|spot| spot.at).collect();
                }
                assert!(parts[n].replace(part).is_none(), "{n} is placed twice");
            }
            What::Wire(n) => {
                let [from, to] = &words.spots[..] else {
                    panic!("a wire has two ends: {words:?}");
                };
                table.wires.push(Wire {
                    from: from.at,
                    to: to.at,
                    color: made.wires[n].color.clone(),
                });
            }
            // Its corners, for who puts it in to count the holes from.
            What::Board if made.board.is_on_breadboard() => {
                let holes: Vec<String> = words.spots.iter().map(|s| s.at.to_string()).collect();
                assert_eq!(holes, ["c1", "c15", "g1", "g15"]);
            }
            _ => assert_eq!(words.spots, []),
        }
    }
    table.parts = parts.into_iter().map(Option::unwrap).collect();
    table
}

/// Whether the steps of a project end in the same circuit, and in one that
/// can be on a table.
fn holds(name: &str, project: &Project) -> Assembly {
    let assembly = Assembly::new(project);
    let table = followed(&assembly);
    table.check().unwrap_or_else(|why| panic!("{name}: {why}"));
    let mut bare = project.clone();
    bare.generators.clear();
    assert!(is_same_circuit(&bare, &table), "{name} is another circuit");
    assert_eq!(assembly.built(assembly.steps().len()), *assembly.project());
    // No hole has two things in it, but where the project had.
    let shared = |project: &Project, spare: &[Terminal]| {
        let wires = project.wires.iter().flat_map(|wire| [wire.from, wire.to]);
        let legs = project.parts.iter().flat_map(|part| part.legs.clone());
        let mut all: Vec<Terminal> = wires.chain(legs).chain(spare.iter().copied()).collect();
        all.retain(|at| !matches!(at, Terminal::Loose(_)));
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        count - all.len()
    };
    let spare: Vec<Terminal> = (0..table.parts.len())
        .flat_map(|part| assembly.spare(part).to_vec())
        .collect();
    assert_eq!(shared(&table, &spare), shared(project, &[]), "{name}");
    // The third leg of a switch joins nothing: its strip has nothing else in it.
    // Those of a button are joined to the ones with a name.
    let switches = (0..table.parts.len())
        .filter(|part| table.parts[*part].kind.is("switch"))
        .flat_map(|part| assembly.spare(part).to_vec());
    let spare: Vec<Terminal> = switches.collect();
    let ends = table.wires.iter().flat_map(|wire| [wire.from, wire.to]);
    let legs = table.parts.iter().flat_map(|part| part.legs.clone());
    for end in ends.chain(legs) {
        let touches = |spare: &&Terminal| spare.is_joined_to(end);
        assert_eq!(spare.iter().find(touches), None, "{name}: {end}");
    }
    assembly
}

#[test]
fn the_steps_of_every_example_end_in_its_circuit() {
    for (name, project) in examples() {
        let assembly = holds(&name, &project);
        let (parts, wires) = (assembly.project().parts.len(), &assembly.project().wires);
        let boards = if project.uses_breadboard() { 2 } else { 1 };
        // One thing a step, and each of them once.
        assert_eq!(assembly.steps().len(), boards + parts + wires.len() + 1);
    }
}

#[test]
fn an_example_put_in_order_is_built_as_well() {
    for (name, project) in examples() {
        for way in [Way::Breadboard, Way::Direct] {
            if let Ok(arranged) = arrange(&project, way) {
                holds(&format!("{name} {way:?}"), &arranged.project);
            }
        }
    }
}

#[test]
fn the_boards_come_first_and_the_power_last() {
    for (name, project) in examples() {
        let assembly = Assembly::new(&project);
        let steps = assembly.steps();
        assert!(steps.is_sorted_by_key(|step| step.stage), "{name}");
        assert_eq!(steps[0].what, What::Board, "{name}");
        assert_eq!(steps.last().unwrap().what, What::Cable, "{name}");
        // Nothing has 5 V until the last wire is in.
        let five = |step: &What| match step {
            What::Wire(n) => {
                let wire = &assembly.project().wires[*n];
                wire.from == Terminal::Five || wire.to == Terminal::Five
            }
            _ => false,
        };
        let fives = steps.iter().filter(|step| five(&step.what)).count();
        let last = steps.iter().rev().skip(1).take(fives);
        assert_eq!(
            last.filter(|step| five(&step.what)).count(),
            fives,
            "{name}"
        );
        // What is on the table after any step is a project of its own.
        for done in 0..=steps.len() {
            let built = assembly.built(done);
            built
                .check()
                .unwrap_or_else(|why| panic!("{name}, {done}: {why}"));
        }
    }
}

#[test]
fn what_is_on_a_nano_is_built_around_it() {
    for (name, project) in on_a_nano() {
        let assembly = holds(&name, &project);
        let steps = assembly.steps();
        assert!(steps.is_sorted_by_key(|step| step.stage), "{name}");
        // It goes in the breadboard, so that one is there before.
        assert_eq!(steps[0].what, What::Breadboard, "{name}");
        assert_eq!(steps[1].what, What::Board, "{name}");
        for done in 0..=steps.len() {
            let built = assembly.built(done);
            built
                .check()
                .unwrap_or_else(|why| panic!("{name}, {done}: {why}"));
        }
        for (at, step) in steps.iter().enumerate() {
            let picture = assembly.drawing(at);
            assert!(!picture.contains(">UNO<"), "{name}: {at}");
            assert!(!picture.contains("NaN"), "{name}: {at}");
            for spot in assembly.words(*step).spots {
                if let Terminal::Hole { .. } = spot.at {
                    let label = format!(">{}</text>", spot.at);
                    assert!(picture.contains(&label), "{name}: {at} {label}");
                }
            }
        }
        if let Some(folder) = std::env::var_os("PROTOBENCH_PICTURES") {
            let file = format!("steps-{}-0.html", name.replace(' ', "-"));
            let page = assembly.page(&project, 0);
            std::fs::write(std::path::Path::new(&folder).join(file), page).unwrap();
        }
    }
}

#[test]
fn what_is_on_a_mega_is_built_beside_it() {
    let mega = Board::named("mega").unwrap();
    for (name, project) in examples() {
        let there = change_board(&project, mega);
        let there = there.unwrap_or_else(|why| panic!("{name}: {why:?}"));
        let assembly = holds(&name, &there.project);
        let steps = assembly.steps();
        assert!(steps.is_sorted_by_key(|step| step.stage), "{name}");
        assert_eq!(steps[0].what, What::Board, "{name}");
        for at in 0..steps.len() {
            let picture = assembly.drawing(at);
            assert!(!picture.contains(">UNO<"), "{name}: {at}");
            assert!(!picture.contains("NaN"), "{name}: {at}");
        }
        if let Some(folder) = std::env::var_os("PROTOBENCH_PICTURES") {
            let file = format!("steps-{name}-on-a-Mega-0.html");
            let page = assembly.page(&there.project, 0);
            std::fs::write(std::path::Path::new(&folder).join(file), page).unwrap();
        }
    }
}

#[test]
fn each_ground_of_a_mega_is_told_by_the_pin_beside_it() {
    let mut project = Project::empty("Power", "a.hex").on(Board::named("mega").unwrap());
    project.add_wire(at("GND4"), at("a20"));
    project.add_wire(at("5V2"), at("a21"));
    project.add_wire(at("GND3"), at("a22"));
    project.add_wire(at("D53"), at("a23"));
    let told = told(&project).join("\n");
    for place in [
        "GND, beside pin 52",
        "5V, beside pin 22",
        "GND, beside pin 13",
        "pin 53",
    ] {
        assert!(told.contains(place), "{place}: {told}");
    }
}

#[test]
fn a_hole_beside_a_pin_of_a_nano_is_told_with_the_pin() {
    let nano = Board::named("nano").unwrap();
    let mut project = Project::empty("Light", "a.hex").on(nano);
    project.add_part(
        Kind::ours("resistor").with("ohms", 220.0),
        vec![at("h4"), at("h8")],
    );
    project.add_wire(at("b14"), at("a20"));
    let told = told(&project);
    assert!(
        told[1].starts_with("Arduino Nano. pin D13: hole c1; "),
        "{}",
        told[1]
    );
    assert!(
        told[2].contains("hole h4, in line with pin D9"),
        "{}",
        told[2]
    );
    assert!(
        told[3].contains("hole b14, in line with pin GND; hole a20"),
        "{}",
        told[3]
    );
}

#[test]
fn a_real_button_is_not_given_the_holes_under_a_nano() {
    let nano = Board::named("nano").unwrap();
    let mut project = Project::empty("Button", "a.hex").on(nano);
    // Two legs in one column: a real one with four needs another beside it.
    project.add_part(Kind::ours("button"), vec![at("e18"), at("f18")]);
    project.add_wire(at("h8"), at("a18"));
    project.add_wire(at("j18"), at("b14"));
    let assembly = holds("button beside a Nano", &project);
    assert_eq!(assembly.project().parts[0].legs, ["e18", "f20"].map(at));
    // With that taken, the other side is under the board.
    project.add_wire(at("j20"), at("h9"));
    let assembly = holds("button with no room beside a Nano", &project);
    assert_eq!(assembly.project().parts[0].legs, ["e18", "f18"].map(at));
}

/// What the steps of a project say, in English.
fn told(project: &Project) -> Vec<String> {
    let assembly = Assembly::new(project);
    let steps = assembly.steps().iter();
    steps.map(|step| assembly.words(*step).text(0)).collect()
}

#[test]
fn the_dimmer_is_told_as_it_is_built() {
    let (_, dimmer) = examples().remove(3);
    assert_eq!(dimmer.name, "Dimmer");
    let told = told(&dimmer);
    let expected = [
        "Arduino Uno. Keep the USB cable out until the last step.",
        "Breadboard. To the right of the Arduino",
        "Potentiometer 10 kΩ, R1. 1: hole c3; OUT: hole c4; 2: hole c5.",
        "Push button, S1. hole e22; hole f24. It goes across the gap, with its four legs in e22, \
         e24, f22 and f24.",
        "Resistor 220 Ω, R2. hole c10; hole c14. Bands: red, red, brown, and gold. With five \
         bands: red, red, black, black, and the last one. Either way round.",
        "White LED, 5 mm, D1. + (long leg): hole d14; − (short leg): hole d15. The wrong way",
        "Yellow wire. pin A0; hole a4.",
        "Orange wire. pin 9; hole a10.",
        "Blue wire. pin 2; hole a22.",
        "Black wire. hole a3; − rail beside row a, near column 3. Any hole of that rail will do",
        "Black wire. hole a15; − rail beside row a, near column 15.",
        "Black wire. hole j24; − rail beside row j, near column 24.",
        "Black wire. − rail beside row j, near column 30; − rail beside row a, near column 30.",
        "Black wire. GND, beside 5V; − rail beside row a, near column 1.",
        "Red wire. hole a5; + rail beside row a, near column 5.",
        "Red wire. 5V; + rail beside row a, near column 2.",
        "USB cable. First look it over",
    ];
    assert_eq!(told.len(), expected.len(), "{told:#?}");
    for (told, expected) in told.iter().zip(expected) {
        assert!(told.starts_with(expected), "{told}\nis not\n{expected}");
    }
}

#[test]
fn what_is_on_a_cable_takes_a_wire_for_each_leg() {
    let mut project = Project::empty("Display", "a.hex");
    let legs = ["a1", "a2", "a3", "a4"].map(at).to_vec();
    project.add_part(Kind::ours("lcd"), legs);
    for (from, to) in [("GND", "b1"), ("5V", "b2"), ("A4", "b3"), ("A5", "b4")] {
        project.add_wire(at(from), at(to));
    }
    project.wires[2].color = "#3aa861".to_owned();
    let assembly = holds("display", &project);
    let told = told(&project);
    assert_eq!(assembly.project().wires.len(), 8);
    // A wire to it has the color of the net it goes on with.
    let expected = [
        "LCD display 16 × 2, with I²C adapter, LCD1. Go by the names printed on it",
        "Green wire. hole a3; SDA of LCD1. A male to female wire.",
    ];
    for (told, expected) in told[2..].iter().zip(expected) {
        assert!(told.starts_with(expected), "{told}\nis not\n{expected}");
    }
    // What to buy is the same, told by the bench or by the table.
    let wires = |project: &Project| {
        let list = project.shopping();
        let of = |of: &str| {
            let good = list.iter().filter(|buy| buy.good.key() == "jumper");
            let mut good = good.filter(|buy| buy.good.value().as_deref() == Some(of));
            good.next().map(|buy| buy.count)
        };
        [of("male-male"), of("male-female")]
    };
    assert_eq!(wires(&project), wires(assembly.project()));
}

#[test]
fn a_button_with_no_room_for_four_legs_says_so() {
    let build = |others: &[&str]| {
        let mut project = Project::empty("Button", "a.hex");
        project.add_part(Kind::ours("button"), vec![at("e10"), at("f10")]);
        project.add_wire(at("D2"), at("a10"));
        project.add_wire(at("j10"), at("GND"));
        for (n, hole) in (3..).zip(others) {
            project.add_wire(Terminal::Digital(n), at(hole));
        }
        project
    };
    let legs = |others: &[&str]| {
        let assembly = holds("button", &build(others));
        let part = &assembly.project().parts[0];
        let legs: Vec<String> = part.legs.iter().map(ToString::to_string).collect();
        (legs.join(" "), assembly.spare(0).len())
    };
    assert_eq!(legs(&[]), ("e10 f12".to_owned(), 2));
    assert_eq!(legs(&["j12"]), ("e10 f8".to_owned(), 2));
    // Under it.
    assert_eq!(legs(&["f11"]), ("e10 f8".to_owned(), 2));
    assert_eq!(legs(&["b12", "g8"]), ("e10 f10".to_owned(), 0));
    let told = told(&build(&["b12", "g8"]));
    assert!(
        told[2].contains("takes a button with two legs"),
        "{}",
        told[2]
    );

    // One that stands on four already is built as it stands, wires and all,
    // whatever is beside it.
    let mut project = build(&["b13", "g8"]);
    project.parts[0].legs[1] = at("f12");
    project.wires[1].from = at("j12");
    let assembly = holds("four legs", &project);
    let built = assembly.project();
    assert_eq!(built.parts[0].legs, project.parts[0].legs);
    assert_eq!(assembly.spare(0), ["f10", "e12"].map(at));
    let ends = |project: &Project| -> Vec<[Terminal; 2]> {
        let wires = project.wires.iter();
        wires.map(|wire| [wire.from, wire.to]).collect()
    };
    assert_eq!(ends(built), ends(&project));

    // With a leg of something else on that side, the other side moves.
    let mut project = build(&[]);
    project.add_part(
        Kind::ours("resistor").with("ohms", 1e3),
        vec![at("h10"), at("h14")],
    );
    let assembly = holds("held on one side", &project);
    assert_eq!(assembly.project().parts[0].legs, ["e12", "f10"].map(at));
}

#[test]
fn a_switch_has_its_third_leg_where_nothing_is() {
    let mut project = Project::empty("Switch", "a.hex");
    project.add_part(
        Kind::ours("switch").with("closed", 0.0),
        vec![at("c10"), at("c12")],
    );
    project.add_wire(at("D2"), at("a10"));
    project.add_wire(at("a12"), at("GND"));
    let assembly = holds("switch", &project);
    assert_eq!(assembly.project().parts[0].legs, ["c10", "c11"].map(at));
    assert_eq!(assembly.spare(0), [at("c9")]);
    assert_eq!(assembly.project().wires[1].from, at("a11"));
}

#[test]
fn each_kind_is_told_in_both_languages() {
    let kinds = [
        Kind::ours("led").with_chosen("color", "red"),
        Kind::ours("diode"),
        Kind::ours("electrolytic").with("farads", 100e-6),
        Kind::ours("buzzer"),
        Kind::ours("shift_register"),
        Kind::ours("seven_segment"),
        Kind::ours("transistor"),
    ];
    for kind in kinds {
        let mut project = Project::empty("One", "a.hex");
        let legs = project.loose(kind.legs().len());
        project.add_part(kind, legs);
        let assembly = Assembly::new(&project);
        // A board, the part and the cable: there is no breadboard to lay.
        let [_, part, _] = assembly.steps() else {
            panic!("{:?}", assembly.steps());
        };
        assert_eq!(part.stage, Stage::Parts);
        let words = assembly.words(*part);
        assert!(words.notes[0].is_care, "{kind:?} has a side to mind");
        for note in &words.notes {
            assert_ne!(note.text[0], note.text[1]);
        }
    }
}

/// What a real board says of a table wired as `there`, against `project`.
fn judged(project: &Project, there: &Project) -> Result<Verdict, String> {
    let plan = Plan::new(project).map_err(|refusal| format!("{refusal:?}"))?;
    let mut board = Simulated::new(there).ok_or("it does not start")?;
    let mut heard = pin!(run(&mut board, &plan, |_, _| {}));
    let heard = heard.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    let Poll::Ready(heard) = heard else {
        panic!("a simulated board waits for nothing");
    };
    let heard = heard.map_err(|failure| format!("{failure:?}"))?;
    let judge = Judge::new(project, &plan, heard).ok_or("it is not judged")?;
    Ok(judge.finish())
}

/// How many steps are done at the end of each stage.
fn ends_of_stages(assembly: &Assembly) -> Vec<usize> {
    let steps = assembly.steps();
    let ends =
        (1..=steps.len()).filter(|n| steps.get(*n).map(|s| s.stage) != Some(steps[n - 1].stage));
    ends.collect()
}

#[test]
fn a_real_board_finds_every_example_right_at_the_end_of_each_stage() {
    let mut asked = 0;
    let mut odd = Vec::new();
    for (name, project) in examples() {
        let assembly = Assembly::new(&project);
        if Plan::new(assembly.project()).is_err() {
            // A circuit that is not tested whole is not tested in part either.
            continue;
        }
        for done in ends_of_stages(&assembly) {
            let so_far = assembly.built(done);
            let verdict = judged(&so_far, &so_far);
            asked += 1;
            if !matches!(verdict, Ok(Verdict::Right { .. })) {
                odd.push(format!("{name}, {done}: {verdict:?}"));
            }
        }
    }
    assert!(odd.is_empty(), "{odd:#?}");
    assert!(asked > 50, "{asked}");
}

#[test]
fn a_wire_one_hole_over_is_found_before_the_rest_is_built() {
    let blink = examples().into_iter().find(|(name, _)| name == "blink");
    let assembly = Assembly::new(&blink.unwrap().1);
    let steps = assembly.steps().iter();
    let done = steps.take_while(|step| step.stage <= Stage::Ground).count();
    let so_far = assembly.built(done);
    // The one that lights the LED.
    let mut there = so_far.clone();
    let pin = at("D8");
    let mut wires = there.wires.iter_mut();
    let wire = wires.find(|wire| wire.from == pin || wire.to == pin);
    let wire = wire.unwrap();
    for end in [&mut wire.from, &mut wire.to] {
        if let Terminal::Hole { column, .. } = end {
            *column -= 1;
        }
    }
    let verdict = judged(&so_far, &there);
    let Ok(Verdict::Wrong { found, .. }) = verdict else {
        panic!("nobody saw it: {verdict:?}");
    };
    let english = |one: &'static str, _: &'static str| one;
    let told = found.iter().flat_map(|found| &found.may_be);
    let mut told = told.map(|fault| fault.words(&so_far, english, |part| &part.id));
    assert!(told.any(|words| words.contains('8')), "{found:?}");
}

/// How many pictures there are in it.
fn drawn(text: &str) -> usize {
    text.matches("viewBox=").count()
}

#[test]
fn every_step_of_every_example_has_a_picture_with_the_places_it_names() {
    for (name, project) in examples() {
        let assembly = Assembly::new(&project);
        for (at, step) in assembly.steps().iter().enumerate() {
            let picture = assembly.drawing(at);
            assert!(picture.ends_with("</svg>"), "{name}: {at}");
            assert!(
                !picture.contains("NaN") && !picture.contains("inf"),
                "{name}: {at}"
            );
            // Each hole that is told is named on it.
            for spot in assembly.words(*step).spots {
                if let Terminal::Hole { .. } = spot.at {
                    let label = format!(">{}</text>", spot.at);
                    assert!(picture.contains(&label), "{name}: {at} {label}");
                }
            }
        }
        // And one more of all of it.
        let done = assembly.drawing(assembly.steps().len());
        assert_eq!(drawn(&done), 1, "{name}");
    }
}

#[test]
fn the_page_has_every_step_in_words_and_in_pictures_and_asks_for_nothing() {
    for (name, project) in examples() {
        let assembly = Assembly::new(&project);
        for language in 0..2 {
            let page = assembly.page(&project, language);
            assert_eq!(drawn(&page), assembly.steps().len(), "{name}");
            // Where it is shown lets in no style but the one at its top.
            assert!(!page.contains(" style="), "{name}");
            for step in assembly.steps() {
                let words = assembly.words(*step);
                assert!(page.contains(&words.title[language]), "{name}");
                for note in &words.notes {
                    assert!(page.contains(&note.text[language]), "{name}");
                }
            }
            for asked in ["http://", "https://", "<script", "src="] {
                let own = "http://www.w3.org/2000/svg";
                assert!(!page.replace(own, "").contains(asked), "{name}: {asked}");
            }
            // To be looked at, as the pictures of the window are.
            if let Some(folder) = std::env::var_os("PROTOBENCH_PICTURES") {
                let file = format!("steps-{name}-{language}.html");
                std::fs::write(std::path::Path::new(&folder).join(file), &page).unwrap();
            }
            // A person sends it by a message, or keeps many.
            assert!(page.len() < 900_000, "{name}: {}", page.len());
        }
    }
}

#[test]
fn what_a_stranger_wrote_in_a_project_is_only_text_on_the_page() {
    let mut project = dimmer();
    project.name = "<script>alert(1)</script>\u{202e}".to_owned();
    project.author = Some("\"><img onerror=x>".to_owned());
    project.parts[0].name = Some("<b>bold</b>".to_owned());
    project.wires[0].color = "red;}</style><script>".to_owned();
    let assembly = Assembly::new(&project);
    let page = assembly.page(&project, 0);
    for bad in ["<script", "<img", "<b>", "\u{202e}"] {
        assert!(!page.contains(bad), "{bad}");
    }
}
