//! While something is carried: where it lands, shown before it is let go.
//!
//! What lands where is what [`Snap`] answers. Here are the hand it is asked
//! for and what is drawn: the holes the legs take, lit, the name of the point
//! the end of a wire goes to, and why something cannot stay.

use eframe::egui::{Painter, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use protobench_project::Terminal;
use protobench_view::Snap;

use crate::{
    app::{App, Carry},
    carry::reason,
    points, theme,
};

/// How far around the pointer, and around a finger, the end of a wire looks
/// for something to go in, in millimeters.
const BY_POINTER: f32 = 4.0;
const BY_FINGER: f32 = 6.5;
/// How wide what is said beside the pointer is at most.
const WIDE: f32 = 230.0;
/// How far over a finger it is, for the hand not to cover it.
const OVER_FINGER: f32 = 56.0;

/// Whether the person holds the key that lets things land right where they are
/// held.
fn is_free(ui: &Ui) -> bool {
    ui.input(|i| i.modifiers.alt)
}

/// Where a note of this size goes beside the pointer, or over a finger, whole
/// inside the window.
fn beside(pointer: Pos2, size: Vec2, by_finger: bool, window: Rect) -> Rect {
    let corner = if by_finger {
        pointer - vec2(size.x / 2.0, OVER_FINGER + size.y)
    } else {
        pointer + vec2(16.0, 18.0)
    };
    let room = window.shrink(8.0);
    let last = (room.max - size).max(room.min);
    let corner = pos2(
        corner.x.clamp(room.min.x, last.x),
        corner.y.clamp(room.min.y, last.y),
    );
    Rect::from_min_size(corner, size)
}

impl App {
    /// What tells where things land, as the keys that are held have it.
    pub(crate) fn snap(&self, ui: &Ui) -> Snap<'_> {
        Snap {
            project: &self.sim.opened.project,
            scene: &self.sim.scene,
            is_free: is_free(ui),
        }
    }

    /// Where a wire that is pulled out of there starts: beside the leg that is
    /// in that hole.
    pub(crate) fn wire_start(&self, at: Terminal) -> Terminal {
        let snap = Snap {
            project: &self.sim.opened.project,
            scene: &self.sim.scene,
            is_free: false,
        };
        snap.room(at)
    }

    /// How far around, for the hand that holds a wire.
    pub(crate) fn wire_reach(ui: &Ui) -> f32 {
        if ui.input(eframe::egui::InputState::any_touches) {
            BY_FINGER
        } else {
            BY_POINTER
        }
    }

    /// Lights the holes that what is in hand would take, and says beside the
    /// pointer what it would be joined to, or why it cannot be there.
    pub(crate) fn landing_in_hand(&self, ui: &Ui, painter: &Painter, rect: Rect, pointer: Pos2) {
        let t = theme::of(ui);
        let project = &self.sim.opened.project;
        let (what, why) = match &self.carry {
            Some(Carry::Part {
                kind,
                legs: Some(legs),
                refused,
                ..
            }) => {
                let ink = if refused.is_some() {
                    t.danger
                } else {
                    t.accent
                };
                let seen = self.projection(rect);
                for (at, scale) in kind
                    .holes(legs)
                    .iter()
                    .filter_map(|leg| seen(self.sim.scene.place(*leg)))
                {
                    let wide = (scale * 1.1).clamp(3.5, 11.0);
                    painter.circle_filled(at, wide, ink.gamma_multiply(0.35));
                    painter.circle_stroke(at, wide, Stroke::new(2.0, ink));
                }
                (None, *refused)
            }
            Some(Carry::Wire { from, to: Some(to) }) => {
                let refused = project.allows(&[*from, *to], None).err();
                (Some(points::near(*to, project)), refused.map(reason))
            }
            _ => return,
        };
        let line = |text: String, font, ink| painter.layout(text, font, ink, WIDE);
        let what = what.map(|what| line(what, theme::bold(12.5), t.ink));
        let why = why.map(|why| line(why.to_owned(), theme::medium(12.0), t.danger));
        let lines: Vec<_> = what.into_iter().chain(why).collect();
        if lines.is_empty() {
            return;
        }
        let wide = lines.iter().map(|line| line.size().x).fold(0.0, f32::max);
        let tall: f32 = lines.iter().map(|line| line.size().y).sum();
        let size = vec2(wide + 18.0, tall + 10.0);
        let by_finger = ui.input(eframe::egui::InputState::any_touches);
        let label = beside(pointer, size, by_finger, rect);
        let edge = Stroke::new(1.0, t.rule_strong);
        painter.rect(label, 7.0, t.surface, edge, StrokeKind::Inside);
        let mut at = label.min + vec2(9.0, 5.0);
        for line in lines {
            let down = line.size().y;
            painter.galley(at, line, t.ink);
            at.y += down;
        }
    }
}

#[cfg(test)]
mod tests;
