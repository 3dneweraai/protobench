//! The Wi-Fi around the bench, for a board whose chip has a radio: its network
//! and what goes on in it, beside the bench, and what an assistant asks of it.

use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke, vec2};

use crate::{
    app::App,
    bars::{Bar, OnBar},
    column::Column,
    feature::{Action, Feature, Section, Sign, on_desk},
};

mod html;
mod panel;
mod standing;
#[cfg(not(target_arch = "wasm32"))]
mod steps;
#[cfg(not(target_arch = "wasm32"))]
mod tools;

use standing::Standing;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use steps::{DOES, read, tell};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("wifi")
    .actions(ACTIONS)
    .places(&[("wifi", "the Wi-Fi")])
    .shows(&[("the Wi-Fi", |app| app.is_in_column(&COLUMN))])
    .column(&COLUMN)
    .bar(&[OnBar::new("wifi", Bar::Views, 55)
        .leaves(20)
        .mark(|app, t| {
            // The program waits for something that only a person can set.
            let standing = Standing::of(app.sim.built.air()?);
            standing.is_stuck().then_some(t.warn)
        })])
    .tools(on_desk!(tools::TOOLS));

/// It is where the inspector is.
const COLUMN: Column = Column::new("wifi", App::wifi).share(0.7).only(has_radio);

const ACTIONS: &[Action] = &[Action::new(
    "wifi",
    Section::Panels,
    ["Wi-Fi of the bench", "Wi-Fi da bancada"],
    "wireless network internet web page browser http mqtt password ssid router rede sem fio \
     pagina navegador senha roteador",
    Sign::Drawn(sign),
    |app, _| app.toggle_column(&COLUMN),
)
.only(has_radio)
.on(|app| app.shows_in_column(&COLUMN))];

fn has_radio(app: &App) -> bool {
    app.sim.opened.project.board.chip().has_radio()
}

/// Three waves over a point.
fn sign(painter: &Painter, middle: Pos2, ink: Color32) {
    let from = middle + vec2(0.0, 5.5);
    painter.circle_filled(from, 1.6, ink);
    for far in [4.8_f32, 8.4, 12.0] {
        let arc = (0..=12_u8).map(|n| {
            let angle = (f32::from(n) / 12.0 - 0.5) * 1.6;
            from + vec2(angle.sin(), -angle.cos()) * far
        });
        painter.add(Shape::line(arc.collect(), Stroke::new(1.5, ink)));
    }
}

#[cfg(test)]
mod tests;
