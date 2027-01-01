//! The bench while it is being built: only what is there so far, what goes in
//! now marked with where each leg of it goes, and seen from near.

use eframe::egui::{Color32, Pos2, Rect, Shape, Stroke, Ui, vec2};
use protobench_assembly::{Assembly, Step, What};
use protobench_project::{Part, Terminal};
use protobench_view::{Body, Camera, Thing};

use super::panel::{Guide, room};
use crate::{
    app::{App, EDGE, NARROW},
    callouts::Named,
    explain::pin_name,
    text::{self, tr},
    theme,
};

/// From how far a step is seen, when it is no larger than that shows.
const NEAR: f32 = 105.0;
/// The room left around what goes in, in millimeters: the letters and the
/// numbers of the breadboard have to be there to be read.
const AROUND: f32 = 12.0;
/// How thick the color of a wire is, in its glow: a little less than it.
const WIRE: f32 = 1.1;

/// What of the bench a step is about.
pub(super) fn thing(step: Step) -> Thing {
    match step.what {
        What::Board => Thing::Board,
        What::Breadboard => Thing::Breadboard,
        What::Part(n) => Thing::Part(n),
        What::Wire(n) => Thing::Wire(n),
        What::Cable => Thing::Usb,
    }
}

/// What does not show at the step of that number: what comes after it.
pub(super) fn not_yet(assembly: &Assembly, at: usize) -> Vec<Thing> {
    let after = assembly.steps().iter().skip(at + 1);
    // A board beside the breadboard is where all is seen from: it always shows.
    let stands = assembly.project().board.is_on_breadboard();
    let after = after.filter(|step| match step.what {
        What::Board => stands,
        What::Cable => false,
        _ => true,
    });
    after.map(|step| thing(*step)).collect()
}

/// Whether something of what is built before the step of that number gets to a
/// pin that a real board feels. Pins 0 and 1 carry the talk with it.
pub(super) fn is_felt(assembly: &Assembly, at: usize) -> bool {
    let project = assembly.project();
    let is_felt = |end: Terminal| match project.board.pin_by(end).unwrap_or(end) {
        Terminal::Digital(n) => n > 1,
        Terminal::Analog(_) => true,
        _ => false,
    };
    let done = assembly.steps().iter().take(at);
    // A leg goes straight to a pin of a board that stands on the breadboard.
    let mut ends = done.flat_map(|step| match step.what {
        What::Wire(n) => {
            let wire = project.wires.get(n);
            wire.map_or_else(Vec::new, |wire| vec![wire.from, wire.to])
        }
        What::Part(n) => project.parts.get(n).map_or_else(Vec::new, Part::holes),
        _ => Vec::new(),
    });
    ends.any(is_felt)
}

/// Where a step puts something: which leg goes there, if it matters, and the
/// place. The legs of a button that the project does not name are there too.
pub(super) fn places(assembly: &Assembly, step: Step) -> Vec<(Option<String>, Terminal)> {
    let spots = assembly.words(step).spots.into_iter();
    let mut places: Vec<_> = spots
        .map(|spot| (spot.leg.map(text::of), spot.at))
        .collect();
    if let What::Part(n) = step.what {
        let is_button = assembly.project().parts[n]
            .kind
            .package()
            .is_the_same_around();
        let more = assembly.spare(n).iter().filter(|_| is_button);
        places.extend(more.map(|at| (None, *at)));
        if is_button {
            places.sort_by_key(|(_, at)| *at);
        }
    }
    places
}

/// A place in the letters there is room for on the bench.
fn short(assembly: &Assembly, at: Terminal) -> String {
    match at {
        // By the pin of its part that it is.
        Terminal::Loose(_) => {
            let mut parts = assembly.project().parts.iter();
            let own = parts.find_map(|part| {
                let leg = part.legs.iter().position(|leg| *leg == at)?;
                let name = part.kind.legs().get(leg).copied().unwrap_or_default();
                Some(match name {
                    "" => (leg + 1).to_string(),
                    "-" => "−".to_owned(),
                    name => name.to_owned(),
                })
            });
            own.unwrap_or_default()
        }
        Terminal::Digital(n) => format!("{} {n}", tr("pin", "pino")),
        Terminal::Rail { plus, .. } => if plus { "+" } else { "−" }.to_owned(),
        at => pin_name(at),
    }
}

impl App {
    /// What of the bench is not to be seen, for it is not built yet.
    pub(crate) fn not_built_yet(&self) -> &[Thing] {
        &self.states.get::<Guide>().hidden
    }

    /// The room a step takes on the desk, with the bench that is being built in
    /// the place of the person's. With no step, that of all of it.
    fn room_of(&self, step: Option<Step>) -> Body {
        let scene = &self.sim.scene;
        let Some(step) = step else {
            return scene.extent();
        };
        let mut points: Vec<glam::Vec3> = Vec::new();
        if let Some(body) = scene.body(thing(step)) {
            points.extend([body.min, body.max]);
        }
        if let What::Wire(n) = step.what {
            points.extend(scene.wire_path(n).unwrap_or_default());
        }
        if step.what == What::Breadboard && !self.sim.opened.project.board.is_on_breadboard() {
            // It goes beside the board, which is seen with it.
            let board = scene.body(Thing::Board);
            points.extend(board.into_iter().flat_map(|body| [body.min, body.max]));
        }
        let around = glam::Vec3::new(AROUND, 0.0, AROUND);
        let low = points.iter().copied().reduce(glam::Vec3::min);
        let high = points.iter().copied().reduce(glam::Vec3::max);
        match (low, high) {
            (Some(low), Some(high)) => Body {
                min: low - around,
                max: high + around,
            },
            _ => scene.extent(),
        }
    }

    /// A step from near, in what the panel leaves free, at the angle the bench
    /// is seen from.
    pub(super) fn view_of_step(&self, step: Option<Step>) -> Camera {
        let whole = self.whole_rect;
        let (tall, taken) = (whole.height().max(1.0), room(whole) + vec2(EDGE, EDGE));
        let body = self.room_of(step);
        let now = self.flight.or(self.camera);
        let now = now.unwrap_or_else(|| Camera::whole(1.0));
        let near = Camera {
            target: (body.min + body.max) / 2.0,
            distance: NEAR,
            ..now
        };
        if whole.width() < NARROW {
            let free = (tall - taken.y).max(1.0);
            let mut camera = near.holding(&body, whole.width() / free);
            camera.distance *= tall / free;
            camera.pan(glam::Vec2::new(0.0, -taken.y / 2.0), tall);
            camera
        } else {
            let mut camera = near.holding(&body, (whole.width() - taken.x) / tall);
            camera.pan(glam::Vec2::new(-taken.x / 2.0, 0.0), tall);
            camera
        }
    }

    /// Marks what goes in now, and where.
    pub(super) fn mark_step(&self, ui: &Ui, assembly: &Assembly, step: Step) {
        let t = theme::of(ui);
        let whole = ui.max_rect();
        let project = self.projection(whole);
        let scene = &self.sim.scene;
        let painter = ui.painter();
        if let What::Wire(n) = step.what {
            // Around it, for its own color to be seen.
            let path = scene.wire_path(n).unwrap_or_default().iter();
            let seen: Vec<(Pos2, f32)> = path.filter_map(|at| project(*at)).collect();
            let scale = seen.iter().map(|(_, scale)| *scale).fold(0.0, f32::max);
            let line: Vec<Pos2> = seen.into_iter().map(|(at, _)| at).collect();
            let wide = (scale * 4.2).clamp(9.0, 26.0);
            let glow = t.accent.gamma_multiply(0.26);
            painter.add(Shape::line(line.clone(), Stroke::new(wide, glow)));
            // And its color again over that, or a black one would look blue.
            if let Some(wire) = assembly.project().wires.get(n)
                && let Ok(own) = Color32::from_hex(&wire.color)
            {
                let wide = (scale * WIRE).clamp(2.0, 14.0);
                painter.add(Shape::line(
                    line,
                    Stroke::new(wide, own.gamma_multiply(0.8)),
                ));
            }
        }
        let places = places(assembly, step);
        // With a ring on each hole it goes in there is no need of more, and
        // the bands of a resistor are seen.
        if places.is_empty() && step.what != What::Board {
            self.outline(ui, thing(step), Stroke::new(1.8, t.accent));
        }

        let mut names: Vec<Named> = Vec::new();
        let mut around: Option<Body> = scene.body(thing(step));
        for (leg, at) in places {
            let point = scene.place(at);
            if let Some((at, scale)) = project(point) {
                ring(ui, at, (scale * 1.5).clamp(4.5, 13.0), t.accent, t.surface);
            }
            let here = Body {
                min: point,
                max: point,
            };
            around = Some(around.map_or(here, |body| Body {
                min: body.min.min(point),
                max: body.max.max(point),
            }));
            // In a narrow window what is long is only in the panel.
            let leg = leg.filter(|_| whole.width() >= NARROW);
            // What is in brackets after the name of a leg is in the panel.
            let leg = leg.map(|leg| leg.split(" (").next().unwrap_or(&leg).to_owned());
            names.push((short(assembly, at), leg, point));
        }
        if let Some(body) = around {
            self.names_beside(ui, names, body);
        }
    }

    /// The room of the panel, for the names not to go under it.
    pub(super) fn beside_the_panel(&mut self, panel: Rect) {
        self.panels.clear();
        if panel.is_positive() {
            self.panels.push(panel);
        }
    }
}

/// A ring around a hole, to be seen over whatever is there.
fn ring(ui: &Ui, at: Pos2, radius: f32, ink: Color32, back: Color32) {
    let painter = ui.painter();
    painter.circle_stroke(at, radius, Stroke::new(4.4, back.gamma_multiply(0.85)));
    painter.circle_stroke(at, radius, Stroke::new(2.2, ink));
}
