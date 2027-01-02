//! The scenarios of a project: what a person does on the bench and what must
//! then be true, tried by itself. How one is written is in
//! `docs/scenarios.md`.

use protobench_project::Project;
use protobench_scenario::read;

use crate::{
    app::App,
    feature::{Action, Feature, Section, Sign, on_desk},
    text::tr,
};

mod panel;
mod record;

/// What they add to the window.
pub(crate) const FEATURE: Feature = Feature::new("scenarios")
    .actions(ACTIONS)
    .places(&[
        ("scenarios", "the scenarios"),
        ("recording", "the recording of a scenario"),
    ])
    .shows(&[
        ("the scenarios", App::has_scenarios_open),
        ("the recording of a scenario", App::is_recording),
    ])
    .each_frame(App::scenarios_watch)
    .stands_in(App::scenarios_frame)
    .tools(on_desk!(crate::mcp::scenarios::TOOLS));

const ACTIONS: &[Action] = &[
    Action::new(
        "scenarios",
        Section::Panels,
        ["Scenarios", "Cenários"],
        "test tests try expect check automatic script yaml ci teste testes testar provar \
         automatico roteiro cenario",
        Sign::Drawn(panel::checked),
        |app, _| app.open_scenarios(),
    )
    .at(86),
    Action::new(
        "record-scenario",
        Section::Panels,
        ["Record a scenario", "Gravar um cenário"],
        "test recording script macro inputs teste gravacao roteiro entradas",
        Sign::Drawn(record::dot),
        |app, _| app.record_scenario(),
    )
    .unless(|app| {
        app.is_recording()
            .then(|| tr("One is being recorded already", "Já tem um sendo gravado"))
    })
    .at(87),
];

/// Files of scenarios: what each is called and its text, in order.
type Texts = Vec<(String, String)>;

macro_rules! own {
    ($($name:literal)*) => {
        [$((
            concat!($name, ".hex"),
            concat!("tests/", $name, ".yaml"),
            include_str!(concat!("../../../examples/", $name, "/tests/", $name, ".yaml")),
        )),*]
    };
}

/// The scenarios that come with the examples: the program of each, what the
/// file is called, and its text.
const OWN: [(&str, &str, &str); 20] = own!(
    "alarm" "blink" "chaser" "conveyor" "crossing" "dimmer" "fan" "level" "melody" "nightlight"
    "parking" "plotter" "rainbow" "remote" "safe" "talk" "thermometer" "turntable" "volume" "weather"
);

/// What a file is called with no folder and no ending: so is a scenario of it
/// with no name.
pub(crate) fn stem(file: &str) -> &str {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// The scenarios that came with the example a project is, while they still are
/// of it.
fn own_of(project: &Project) -> Texts {
    let own = OWN.iter().filter(|(program, file, text)| {
        *program == project.firmware && read(text, stem(file), project, tr).is_ok()
    });
    own.map(|(_, file, text)| ((*file).to_owned(), (*text).to_owned()))
        .collect()
}

/// What the file of one that was recorded is called, the first and after.
pub(crate) fn recorded(count: usize) -> String {
    if count == 1 {
        "tests/recorded.yaml".to_owned()
    } else {
        format!("tests/recorded-{count}.yaml")
    }
}

impl App {
    /// The scenarios of what is on the bench: those beside the file that is
    /// followed, or those that came with an example.
    #[cfg_attr(target_arch = "wasm32", allow(clippy::unnecessary_wraps))] // No file to read there.
    pub(crate) fn scenario_texts(&self) -> Result<Texts, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = self.file.as_ref().and_then(crate::follow::File::path) {
            return crate::trials::beside(path);
        }
        let project = &self.sim.opened.project;
        let mut all = own_of(project);
        let made = self.states.get::<record::Tape>().made.iter();
        let made = made.filter(|(file, text)| read(text, stem(file), project, tr).is_ok());
        all.extend(made.cloned());
        Ok(all)
    }
}
