//! The same circuit with less to it, on a breadboard or without one: what
//! `protobench-arrange` finds, for a person and for an assistant. How it
//! decides is in `docs/arrange.md`.

use eframe::egui::{Key, Modifiers};
use protobench_arrange::Way;
use protobench_project::Project;

use crate::{
    app::App,
    bars::{Bar, OnBar},
    feature::{Action, Feature, Section, Sign, on_desk},
    keys::hands_free,
};

mod panel;
pub(crate) use self::panel::{line, quiet_button, room, sign};
#[cfg(not(target_arch = "wasm32"))]
mod tools;

/// What it adds.
pub(crate) const FEATURE: Feature = Feature::new("arrange")
    .actions(ACTIONS)
    .places(&[("arrange", "arranging the circuit")])
    .shows(&[("arranging the circuit", App::is_arranging)])
    .each_frame(App::arrange_watch)
    // It is the first button to leave, once words are told in a sign: in the
    // window of a laptop the bar is full, and it is in the panel beside the
    // bench.
    .bar(&[
        OnBar::new("arrange", Bar::Views, 22)
            .when_wide()
            .leaves_to_another(6),
        OnBar::new("arrange", Bar::Views, 22)
            .when_narrow()
            .leaves(6),
    ])
    .tools(on_desk!(tools::TOOLS));

const ACTIONS: &[Action] = &[Action::new(
    "arrange",
    Section::Panels,
    ["Arrange the circuit", "Organizar o circuito"],
    "tidy clean order neat simplify layout fewer wires auto arrumar ordenar simplificar \
     menos fios automatico",
    Sign::Drawn(panel::in_order),
    |app, _| app.open_arrange(),
)
.key(Modifiers::NONE, Key::A)
.when(hands_free)
.at(85)];

/// Whether a project is laid that way already, but for what is locked.
fn is_laid(project: &Project, way: Way) -> bool {
    match way {
        Way::Direct => !project.breadboard,
        Way::Breadboard => {
            let mut parts = project.parts.iter();
            project.breadboard && parts.all(|part| part.locked || !part.is_loose())
        }
    }
}
