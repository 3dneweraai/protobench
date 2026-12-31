//! How accurate the simulation is, which is told on a page of ours, in the
//! numbers that the last run left there: this opens it, and tells them to an
//! assistant.

use eframe::egui::{Color32, Context, OpenUrl, Painter, Pos2, Stroke};
use protobench_publish::PAGE;

use crate::feature::{Action, Feature, Section, Sign, on_desk};

#[cfg(not(target_arch = "wasm32"))]
mod tools;

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("accuracy")
    .actions(ACTIONS)
    .tools(on_desk!(tools::TOOLS));

const ACTIONS: &[Action] = &[Action::new(
    "accuracy",
    Section::Window,
    ["How accurate it is", "Qual é a precisão"],
    "accuracy precision error datasheet simavr ngspice trust precisao exatidao erro fidelidade \
     confianca",
    Sign::Drawn(target),
    |_, ctx| open(ctx),
)
.at(15)];

/// The folder of that page, where Protobench itself is.
const FOLDER: &str = "accuracy/";

fn open(ctx: &Context) {
    ctx.open_url(OpenUrl::new_tab(format!("{PAGE}{FOLDER}")));
}

/// A target, around a point.
fn target(painter: &Painter, middle: Pos2, ink: Color32) {
    for radius in [7.5, 4.0] {
        painter.circle_stroke(middle, radius, Stroke::new(1.4, ink));
    }
    painter.circle_filled(middle, 1.4, ink);
}

#[cfg(test)]
mod tests {
    use eframe::egui::OutputCommand;

    use super::*;
    use crate::palette::tests::finds;

    #[test]
    fn it_is_found_by_what_people_call_it() {
        finds(&[
            ("accuracy", "accuracy"),
            ("datasheet", "accuracy"),
            ("precisão", "accuracy"),
            ("exatidão", "accuracy"),
        ]);
    }

    #[test]
    fn it_opens_the_page_in_a_tab_of_its_own() {
        let ctx = Context::default();
        open(&ctx);
        let commands = ctx.output(|output| output.commands.clone());
        let [OutputCommand::OpenUrl(opened)] = &commands[..] else {
            panic!("{commands:?}");
        };
        assert!(opened.new_tab, "{opened:?}");
        assert!(opened.url.ends_with("/protobench/accuracy/"), "{opened:?}");
        // And the page is there, in what is published.
        let page = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/accuracy/index.html");
        assert!(std::path::Path::new(page).is_file());
    }
}
