//! Where on the bench the real board is not as the project says: a sign over
//! each place, which stays when the panel is put away, for who looks from the
//! bench to the table and back.

use eframe::egui::{
    Align2, CursorIcon, Frame, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2,
};
use protobench_project::{Project, Terminal};
use protobench_selftest::Fault;
use protobench_view::Thing;

use super::{name, panel::Selftest};
use crate::{
    app::App,
    board,
    problems::draw_mark,
    text::tr,
    theme::{self, Tokens, icon},
};

/// How large the sign is: the one of USB has more to it than an exclamation.
const RADIUS: f32 = 11.5;
/// What the sign at the end of a row takes of it.
const END: f32 = 18.0;

/// Something of the project, by its index there, or a point of the circuit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Spot {
    Part(usize),
    Wire(usize),
    At(Terminal),
}

/// Where that is on the bench: what it is about, and then where it seems to
/// be on the table.
pub(super) fn spots(fault: &Fault) -> Vec<Spot> {
    let part = fault.part().map(Spot::Part);
    let about = part.or(fault.wire().map(Spot::Wire));
    let at = match *fault {
        Fault::Leg { to, .. } | Fault::End { to, .. } => vec![to],
        Fault::Bridge { one, other } => vec![one, other],
        _ => Vec::new(),
    };
    about
        .into_iter()
        .chain(at.into_iter().map(Spot::At))
        .collect()
}

/// The same places in the `whole` of it: what is built only in part has fewer
/// parts and wires before them.
pub(super) fn among(spots: &[Spot], built: &Project, whole: &Project) -> Vec<Spot> {
    let there = |spot: &Spot| match *spot {
        Spot::Part(n) => {
            let part = built.parts.get(n)?;
            let there = whole.parts.iter().position(|one| one.id == part.id);
            there.map(Spot::Part)
        }
        Spot::Wire(n) => {
            let wire = built.wires.get(n)?;
            let there = whole.wires.iter().position(|one| one == wire);
            there.map(Spot::Wire)
        }
        Spot::At(at) => Some(Spot::At(at)),
    };
    spots.iter().filter_map(there).collect()
}

/// What the first of these is called.
pub(super) fn named(spots: &[Spot], project: &Project) -> String {
    match spots.first() {
        Some(Spot::Part(n)) => {
            let part = project.parts.get(*n);
            part.map(|part| name(part).to_owned()).unwrap_or_default()
        }
        Some(Spot::Wire(n)) => {
            let wire = project.wires.get(*n);
            wire.map(|wire| format!("{} – {}", wire.from, wire.to))
                .unwrap_or_default()
        }
        Some(Spot::At(at)) => at.to_string(),
        None => String::new(),
    }
}

/// One thing the board told, that a click shows on the bench. Answers whether
/// it was clicked.
pub(super) fn row(ui: &mut Ui, t: Tokens, called: &str, add: impl FnOnce(&mut Ui)) -> bool {
    let frame = Frame::new().fill(t.inset).corner_radius(8).inner_margin(10);
    let mut inside = frame.begin(ui);
    let content = &mut inside.content_ui;
    let wide = content.available_width();
    content.spacing_mut().item_spacing.y = 3.0;
    content.scope(|ui| {
        ui.set_width((wide - END).max(40.0));
        add(ui);
    });
    // As wide as the others, with room for the sign at its end.
    content.set_width(wide);
    let response = inside.allocate_space(ui).interact(Sense::click());
    if response.hovered() {
        inside.frame.fill = t.raised;
        ui.set_cursor_icon(CursorIcon::PointingHand);
    }
    if response.has_focus() {
        inside.frame.stroke = Stroke::new(1.5, t.accent);
    }
    inside.paint(ui);
    let end = response.rect.right_center() - vec2(14.0, 0.0);
    let next = theme::icons(13.0);
    ui.painter()
        .text(end, Align2::CENTER_CENTER, icon::NEXT, next, t.ink_faint);
    let words = tr("See {it} on the bench", "Ver {it} na bancada").replace("{it}", called);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &words));
    response.on_hover_text(words).clicked()
}

impl App {
    /// What of the bench these are.
    fn selftest_things(&self, spots: &[Spot]) -> Vec<Thing> {
        let thing = |spot: &Spot| match *spot {
            Spot::Part(n) => Some(Thing::Part(n)),
            Spot::Wire(n) => Some(Thing::Wire(n)),
            Spot::At(at) => self.thing_at(at),
        };
        spots.iter().filter_map(thing).collect()
    }

    /// Takes the bench to where these are.
    pub(super) fn selftest_go_to(&mut self, spots: &[Spot]) {
        let things = self.selftest_things(spots);
        self.frame_places(&things);
    }

    /// A sign over each place where the real board is not as the project says,
    /// clear of what is `taken`. A click tells what the board said. Answers
    /// what is taken then. With only a part of the project `built`, it is that
    /// part that the board was asked about.
    pub(crate) fn selftest_marks(
        &mut self,
        ui: &Ui,
        mut taken: Vec<Rect>,
        built: Option<&Project>,
    ) -> Vec<Rect> {
        let state = self.states.get::<Selftest>();
        // What moved since is not where it was told to be.
        let project = &self.sim.opened.project;
        let came = state.came.as_ref().filter(|_| state.job.is_none());
        let Some(came) = came.filter(|came| came.project == *built.unwrap_or(project)) else {
            return taken;
        };
        // One sign over one thing, whatever is told of it.
        let mut told: Vec<(Thing, String, String)> = Vec::new();
        let t = theme::of(ui);
        for (spots, words) in came.places() {
            let spots = among(&spots, &came.project, project);
            let things = self.selftest_things(&spots);
            for thing in &things {
                self.outline(ui, *thing, Stroke::new(2.0, t.warn));
            }
            let Some(first) = things.first() else {
                continue;
            };
            if let Some(same) = told.iter_mut().find(|(thing, ..)| thing == first) {
                same.2 = format!("{}\n{words}", same.2);
            } else {
                told.push((*first, named(&spots, project), words));
            }
        }
        let mut is_asked = false;
        for (n, (thing, called, words)) in told.into_iter().enumerate() {
            let Some((at, place)) = self.sign_place(ui, thing, RADIUS, &mut taken) else {
                continue;
            };
            draw_mark(ui, t, at, place, t.warn, board::trident);
            if self.carry.is_some() {
                continue;
            }
            let id = ui.scope_id().with(("a mark of the real board", n));
            let mark = ui.interact(place.expand(4.5), id, Sense::click());
            let says = tr(
                "What the real board says of {it}",
                "O que a placa de verdade diz de {it}",
            );
            let says = says.replace("{it}", &called);
            mark.widget_info(|| WidgetInfo::labeled(Role::Button, true, &says));
            if mark.has_focus() {
                let ring = Stroke::new(1.5, t.accent);
                let around = place.expand(3.0);
                ui.painter()
                    .rect_stroke(around, RADIUS + 3.0, ring, StrokeKind::Outside);
            }
            is_asked |= mark.on_hover_text(words).clicked();
        }
        if is_asked {
            if built.is_none() {
                self.open_in_column(&board::COLUMN);
            }
            self.states.get_mut::<Selftest>().is_fresh = true;
        }
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fault_is_at_what_it_is_about_and_where_it_seems_to_be() {
        let at = |name: &str| Terminal::parse(name).unwrap();
        let (one, other) = (at("c7"), at("D8"));
        for (fault, all) in [
            (Fault::Backwards { part: 1 }, vec![Spot::Part(1)]),
            (Fault::Missing { part: 2 }, vec![Spot::Part(2)]),
            (Fault::NoWire { wire: 3 }, vec![Spot::Wire(3)]),
            (
                Fault::Leg {
                    part: 0,
                    leg: 1,
                    to: one,
                },
                vec![Spot::Part(0), Spot::At(one)],
            ),
            (
                Fault::End {
                    wire: 4,
                    is_to: true,
                    to: other,
                },
                vec![Spot::Wire(4), Spot::At(other)],
            ),
            (
                Fault::Bridge { one, other },
                vec![Spot::At(one), Spot::At(other)],
            ),
        ] {
            assert_eq!(spots(&fault), all);
        }
    }

    #[test]
    fn what_is_built_in_part_is_told_at_its_place_in_the_whole() {
        let blink = include_str!("../../../../examples/blink/blink.json");
        let whole = Project::read(blink).unwrap();
        let mut built = whole.clone();
        built.parts.remove(0);
        built.wires.remove(0);
        let at = Spot::At(whole.wires[0].from);
        let told = [Spot::Part(0), Spot::Wire(1), at, Spot::Wire(999)];
        let there = [Spot::Part(1), Spot::Wire(2), at];
        assert_eq!(among(&told, &built, &whole), there);
        assert_eq!(among(&there, &whole, &whole), there);
    }

    #[test]
    fn what_is_not_in_the_project_has_no_name_and_no_panic() {
        let blink = include_str!("../../../../examples/blink/blink.json");
        let project = Project::read(blink).unwrap();
        for spot in [Spot::Part(999), Spot::Wire(999)] {
            assert_eq!(named(&[spot], &project), "");
        }
        assert_eq!(named(&[], &project), "");
        assert_eq!(named(&[Spot::Part(1)], &project), "D1");
    }
}
