//! The same circuit with less to it, on a breadboard or without one: what
//! `protobench-arrange` finds, for a person and for an assistant. How it
//! decides is in `docs/arrange.md`.

use eframe::egui::{Key, Modifiers};
use protobench_arrange::{Measure, Way};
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
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use self::tools::onto;

/// What it adds.
pub(crate) const FEATURE: Feature = Feature::new("arrange")
    .actions(ACTIONS)
    .places(&[("arrange", "arranging the circuit")])
    .shows(&[("arranging the circuit", App::is_arranging)])
    .each_frame(App::arrange_watch)
    .stands_in(App::arrange_frame)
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

/// Whether what was found is worth changing the bench for. One that is laid that
/// way already is only touched to gain by it, and it is no gain when wires cross
/// more than they did.
fn is_worth_it(project: &Project, way: Way, before: Measure, after: Measure) -> bool {
    !is_laid(project, way) || after < before && !crosses_more(before, after)
}

fn crosses_more(before: Measure, after: Measure) -> bool {
    after.crossings > before.crossings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fewer_wires_that_cross_more_are_no_gain() {
        let takes = |wires, crossings| Measure {
            wires,
            crossings,
            length: 500,
        };
        let mut project = Project::empty("one", "one.hex");
        let is_worth =
            |project: &Project, after| is_worth_it(project, Way::Breadboard, takes(20, 4), after);
        project.breadboard = true;
        assert!(is_worth(&project, takes(16, 4)));
        assert!(!is_worth(&project, takes(16, 5)));
        assert!(!is_worth(&project, takes(20, 4)));
        // To go to the other way is for the person to say.
        project.breadboard = false;
        assert!(is_worth(&project, takes(16, 5)));
    }
}
