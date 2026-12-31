//! The bench from straight above, where it reads like the drawings in a book:
//! rows and columns straight, and nothing leaning over what is beside it.
//!
//! The camera is the view's: [`protobench_view::Camera::from_above`]. A hand
//! does there all it does in 3D, and one that slides over the empty desk moves
//! it instead of turning it. Whether the bench is seen so is told by the
//! camera alone, so that nothing else has to keep up with it.

use eframe::egui::{
    Align2, Color32, InputState, Key, Modifiers, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, vec2,
};
use protobench_project::{COLUMNS, Terminal};
use protobench_view::Camera;

use crate::{
    app::App,
    bars::{Bar, OnBar},
    feature::{Action, Feature, Section, Sign},
    text::tr,
    theme,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("above")
    .actions(ACTIONS)
    // The bars are full in the window of a laptop. There it is in the panel.
    .bar(&[OnBar::new("from above", Bar::Views, 33)
        .when_narrow()
        .leaves(3)])
    .shows(&[("the bench from above", App::is_above)]);

const ACTIONS: &[Action] = &[Action::new(
    "from above",
    Section::Bench,
    ["From above", "Vista de cima"],
    "top view flat 2d plan drawing camera straight down orthographic cima topo plana planta \
     desenho reto",
    Sign::Drawn(eye_over),
    |app, _| app.toggle_above(),
)
.key(Modifiers::NONE, Key::T)
.on(App::is_above)
.at(65)];

/// How far apart the holes are, in millimeters, and what is printed on the
/// breadboard from the holes at its edges.
const APART: f32 = 2.54;
const BESIDE: f32 = 2.7;
const OVER: f32 = 2.3;

/// The rows that have their letter, with the holes so many points apart: all
/// of them, or the ones at the edges of each half when they are too close.
fn lettered(apart: f32) -> &'static [u8] {
    if apart >= 8.0 {
        &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]
    } else {
        &[0, 4, 5, 9]
    }
}

/// How large they are written, with so many points to a millimeter.
fn large(scale: f32) -> f32 {
    (scale * APART).clamp(8.5, 15.0)
}

/// The angle the person had before going above, to go back to: around the
/// bench, and up.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct Before(Option<(f32, f32)>);

/// A board on the desk, and what looks at it from over it.
fn eye_over(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.4, ink);
    let board = Rect::from_min_max(at(-7.0, 2.0), at(7.0, 7.0));
    painter.rect_stroke(board, 1.5, stroke, StrokeKind::Middle);
    painter.line_segment([at(0.0, -7.5), at(0.0, -1.0)], stroke);
    for side in [-3.0, 3.0] {
        painter.line_segment([at(side, -4.0), at(0.0, -1.0)], stroke);
    }
}

impl App {
    /// The button of the panel that looks from above and goes back.
    pub(crate) fn above_button(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let is_touched = ui.input(InputState::has_touch_screen);
        let tall = if is_touched { theme::FINGER } else { 28.0 };
        let ink = if self.is_above() { t.accent } else { t.ink };
        let name = tr("From above", "Vista de cima");
        let button = theme::button_as_tall(ui, tall, name, ink, eye_over);
        if button.on_hover_text(tr("Key T", "Tecla T")).clicked() {
            self.toggle_above();
        }
    }

    /// Whether the bench is seen from straight above, or is about to be.
    pub(crate) fn is_above(&self) -> bool {
        let now = self.flight.or(self.camera);
        now.is_some_and(|camera| camera.is_from_above())
    }

    /// Goes to look from straight above at what is being looked at, or back to
    /// the angle it was seen from.
    pub(crate) fn toggle_above(&mut self) {
        let Some(mut now) = self.flight.or(self.camera) else {
            return;
        };
        let is_above = now.is_from_above();
        if self.is_seeing_all() {
            // All of it takes another distance from there.
            let all = self.view_of_all_from(self.whole_rect, !is_above);
            (now.target, now.distance) = (all.target, all.distance);
        }
        self.flight = Some(if is_above {
            let whole = Camera::whole(1.0);
            let angle = self.before_above.0.take();
            let (yaw, pitch) = angle.unwrap_or((whole.yaw, whole.pitch));
            Camera { yaw, pitch, ..now }
        } else {
            self.before_above = Before(Some((now.yaw, now.pitch)));
            now.from_above()
        });
    }

    /// The letters of the rows and the numbers of the columns, from above. They
    /// are printed on the breadboard too, too small to be read from far. What
    /// is not looked at `is_faded` into the desk, and they with it.
    pub(crate) fn names_of_holes(&self, ui: &Ui, is_faded: bool) {
        let scene = &self.sim.scene;
        let is_above = self.camera.is_some_and(|camera| camera.is_from_above());
        if !is_above || !scene.has_breadboard() {
            return;
        }
        let project = self.projection(ui.max_rect());
        // The plastic is as light at night, until it fades.
        let t = if is_faded {
            theme::of(ui)
        } else {
            theme::tokens(false)
        };
        let write = |at: glam::Vec3, text: String| {
            if let Some((at, scale)) = project(at) {
                let font = theme::bold(large(scale));
                let painter = ui.painter();
                let text = painter.layout_no_wrap(text, font, t.ink_dim);
                let at = Align2::CENTER_CENTER.anchor_size(at, text.size()).min;
                // An edge of the plastic, to be read over a wire too.
                for by in [
                    vec2(-1.0, 0.0),
                    vec2(1.0, 0.0),
                    vec2(0.0, -1.0),
                    vec2(0.0, 1.0),
                ] {
                    painter.galley_with_override_text_color(at + by, text.clone(), t.surface);
                }
                painter.galley(at, text, t.ink_dim);
            }
        };
        let place = |row, column| scene.place(Terminal::Hole { row, column });
        let Some((_, scale)) = project(place(0, 1)) else {
            return;
        };
        // Clear of the numbers at the corners when it is all small.
        let beside = BESIDE.max(large(scale) / scale.max(0.1));
        for row in lettered(scale * APART) {
            let letter = char::from(b'a' + row).to_string();
            write(place(*row, 1) - glam::Vec3::X * beside, letter.clone());
            write(place(*row, COLUMNS) + glam::Vec3::X * beside, letter);
        }
        let columns = (1..=COLUMNS).filter(|column| *column == 1 || column % 5 == 0);
        for column in columns {
            write(place(0, column) + glam::Vec3::Z * OVER, column.to_string());
            write(place(9, column) - glam::Vec3::Z * OVER, column.to_string());
        }
    }

    /// The camera a bit nearer to where it is going, if it is going anywhere.
    /// A hand that `takes` it stops it, but not halfway up: there it would be
    /// neither from above nor from an angle.
    pub(crate) fn fly(&mut self, ui: &Ui, camera: Camera, takes: bool) -> Option<Camera> {
        let there = self.flight?;
        if takes {
            self.flight = None;
            return there.is_from_above().then(|| camera.from_above());
        }
        ui.ctx().request_repaint();
        let step = 1.0 - (-ui.input(|i| i.stable_dt).min(0.1) * 11.0).exp();
        let now = camera.toward(there, step);
        if now.is_at(&there) {
            self.flight = None;
            return Some(there);
        }
        Some(now)
    }
}

#[cfg(test)]
mod tests;
