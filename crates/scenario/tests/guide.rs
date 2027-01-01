//! What the guide to GitHub Actions tells a person to write does what it
//! says it does, in both languages.

use std::sync::Arc;

use protobench_engine_avr::parse_hex;
use protobench_project::{Pick, Project};
use protobench_scenario::{Report, Tried, read, run};

const ENGLISH: Pick = |english, _| english;
const GUIDES: [&str; 2] = [
    include_str!("../../../docs/github-actions.md"),
    include_str!("../../../docs/github-actions.pt-BR.md"),
];

/// What a person copies, in order.
fn blocks(guide: &str) -> Vec<String> {
    let guide = guide.replace("\r\n", "\n");
    let inside = guide.split("```").skip(1).step_by(2);
    inside
        .map(|block| block.split_once('\n').unwrap().1.to_owned())
        .collect()
}

fn tried(scenario: &str) -> Report {
    let project = Project::read(include_str!("../../../examples/blink/blink.json")).unwrap();
    let program = parse_hex(include_str!("../../../examples/blink/blink.hex")).unwrap();
    let scenes = read(scenario, "button", &project, ENGLISH).unwrap();
    let outcomes = scenes.into_iter().map(|scene| {
        let scene = Arc::new(scene);
        run(&project, &program, &scene, ENGLISH, None)
    });
    Report {
        project: project.name.clone(),
        tried: vec![Tried {
            file: "tests/button.yaml".to_owned(),
            outcomes: outcomes.collect(),
            flaws: Vec::new(),
        }],
    }
}

#[test]
fn what_is_copied_is_the_same_in_both_languages() {
    assert_eq!(blocks(GUIDES[0]), blocks(GUIDES[1]));
}

#[test]
fn the_scenario_passes_and_fails_as_it_is_told() {
    let blocks = blocks(GUIDES[0]);
    let [scenario, workflow, _, failure, key, _] = &blocks[..] else {
        panic!("{blocks:#?}")
    };
    assert!(tried(scenario).is_passed(), "{scenario}");
    let wrong = tried(&scenario.replace("lit", "dark"));
    assert!(!wrong.is_passed());
    let said = wrong.human(1.0, ENGLISH);
    assert!(said.starts_with(failure.as_str()), "{said}\n{failure}");

    // The action is asked for by a whole commit, which never changes.
    let commit = workflow.split_once("3dneweraai/protobench@").unwrap().1;
    let commit = commit.lines().next().unwrap();
    assert_eq!(commit.len(), 40, "{commit}");
    assert!(commit.chars().all(|c| c.is_ascii_hexdigit()), "{commit}");
    // The name the program looks for the key of a private library by.
    assert!(key.contains(" PROTOBENCH_LIBRARY_TOKEN: "), "{key}");
}
