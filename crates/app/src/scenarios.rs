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

/// What they add to the window.
pub(crate) const FEATURE: Feature = Feature::new("scenarios")
    .actions(ACTIONS)
    .places(&[("scenarios", "the scenarios")])
    .shows(&[("the scenarios", App::has_scenarios_open)])
    .each_frame(App::scenarios_watch)
    .tools(on_desk!(crate::mcp::scenarios::TOOLS));

const ACTIONS: &[Action] = &[Action::new(
    "scenarios",
    Section::Panels,
    ["Scenarios", "Cenários"],
    "test tests try expect check automatic script yaml ci teste testes testar provar \
     automatico roteiro cenario",
    Sign::Drawn(panel::checked),
    |app, _| app.open_scenarios(),
)
.at(86)];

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
const OWN: [(&str, &str, &str); 15] = own!(
    "blink" "chaser" "crossing" "dimmer" "fan" "melody" "nightlight" "parking" "plotter"
    "rainbow" "safe" "talk" "thermometer" "volume" "weather"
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

impl App {
    /// The scenarios of what is on the bench: those beside the file that is
    /// followed, or those that came with an example.
    fn scenario_texts(&self) -> Result<Texts, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = self.file.as_ref().and_then(crate::follow::File::path) {
            return crate::trials::beside(path);
        }
        Ok(own_of(&self.sim.opened.project))
    }
}
