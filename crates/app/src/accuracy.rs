//! How accurate the simulation is, which is told on a page of ours, in the
//! numbers that the last run left there: this opens it.

use eframe::egui::{Color32, Context, OpenUrl, Painter, Pos2, Stroke};

use crate::feature::{Action, Feature, Section, Sign};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("accuracy").actions(ACTIONS);

const ACTIONS: &[Action] = &[Action::new(
    "accuracy",
    Section::Window,
    ["How accurate it is", "Qual é a precisão"],
    "accuracy precision error datasheet simavr ngspice trust precisao exatidao erro fidelidade \
     confianca",
    Sign::Drawn(target),
    |_, ctx| open(ctx),
)];

/// Where that page is.
const PAGE: &str = "https://paginas.leandroferreira.me/protobench/accuracy/";

fn open(ctx: &Context) {
    ctx.open_url(OpenUrl::new_tab(PAGE));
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
        assert_eq!(commands, [OutputCommand::OpenUrl(OpenUrl::new_tab(PAGE))]);
    }
}
