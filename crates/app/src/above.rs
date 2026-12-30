//! The bench from straight above, where it reads like the drawings in a book:
//! rows and columns straight, and nothing leaning over what is beside it.
//!
//! The camera is the view's: [`protobench_view::Camera::from_above`]. A hand
//! does there all it does in 3D, and one that slides over the empty desk moves
//! it instead of turning it. Whether the bench is seen so is told by the
//! camera alone, so that nothing else has to keep up with it.

use eframe::egui::{Color32, Key, Modifiers, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, vec2};
use protobench_view::Camera;

use crate::{
    app::App,
    feature::{Action, Feature, Section, Sign},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("above")
    .actions(ACTIONS)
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
