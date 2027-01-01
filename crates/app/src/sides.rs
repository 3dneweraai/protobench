//! Turning a part, by hand or to the side it reads best from: what the keys,
//! the hand and the inspector do with what [`facing`](crate::facing) answers.

use eframe::egui::{Color32, Key, Modifiers, Painter, Pos2, Stroke, Ui, vec2};
use protobench_project::{Kind, Part, Terminal};
use protobench_view::{Body, Ray, turned_at};

use crate::{
    app::App,
    carry::turned,
    facing::{Bench, Over, Way, best, flipped, is_the_same_around},
    feature::{Action, Feature, Section, Sign},
    keys::hands_free,
    select::no_turn,
    text::tr,
    theme::{self, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("sides").actions(ACTIONS);

const ACTIONS: &[Action] = &[
    Action::new(
        "turn",
        Section::Selected,
        ["Turn the part", "Girar o componente"],
        "rotate spin rotacionar virar rodar selected selecionado",
        Sign::Icon(icon::TURN),
        |app, _| {
            if let [part] = app.selection()[..] {
                app.turn(part);
            }
        },
    )
    .key(Modifiers::NONE, Key::R)
    .unless(no_turn)
    .at(30)
    .when(hands_free)
    .suggested(20),
    Action::new(
        "flip",
        Section::Selected,
        [
            "Flip the part end for end",
            "Virar o componente ao contrário",
        ],
        "reverse invert swap legs polarity inverter trocar pernas polaridade selected selecionado",
        Sign::Drawn(two_arrows),
        |app, _| {
            if let [part] = app.selection()[..] {
                app.flip(part);
            }
        },
    )
    .key(Modifiers::NONE, Key::V)
    .unless(no_turn)
    .at(40)
    .when(hands_free),
    Action::new(
        "best side",
        Section::Selected,
        ["Best side of the part", "Melhor lado do componente"],
        "auto automatic face turn automatico frente virar girar selected selecionado",
        Sign::Word("Auto"),
        |app, _| {
            if let [part] = app.selection()[..] {
                app.best_side(part);
            }
        },
    )
    .unless(no_turn)
    .at(50),
];

/// A side something in hand has: its quarters, and whether its cable goes in
/// end for end.
pub(crate) type Side = (u8, bool);

/// Why a part has no other side to turn to where it is, if it has none.
pub(crate) fn fixed(part: &Part) -> Option<&'static str> {
    (!part.is_loose() && is_the_same_around(part.kind)).then(|| {
        tr(
            "It only goes across the gap, and is the same both ways around.",
            "Ele só encaixa atravessando o vão, e é igual dos dois lados.",
        )
    })
}

pub(crate) fn no_room() -> &'static str {
    tr(
        "There is no room to turn it here.",
        "Não tem espaço pra girar aqui.",
    )
}

/// How the legs of something on that side go in: what is on a cable turns on
/// the desk, and only the end of its cable turns in the holes.
pub(crate) fn of_legs(kind: Kind, (turn, flip): Side) -> u8 {
    match (kind.stands_apart(), flip) {
        (false, _) => turn,
        (true, false) => 0,
        (true, true) => 2,
    }
}

/// The side end for end from this one. `is_in` says whether it is held over
/// holes: on the desk no leg is in any, and it is the whole part that turns.
pub(crate) fn other_end(kind: Kind, is_in: bool, (turn, flip): Side) -> Side {
    if kind.stands_apart() && is_in {
        (turn, !flip)
    } else {
        ((turn + 2) % 4, flip)
    }
}

impl App {
    /// The side a part reads best from there, on the bench as it is.
    fn best(
        &self,
        kind: Kind,
        over: Over<'_>,
        moving: Option<usize>,
        last: Option<Side>,
    ) -> Option<Way> {
        let bodies = self.sim.scene.bodies.iter().copied();
        let bodies: Vec<Option<Body>> = bodies.map(Some).collect();
        let bench = Bench {
            project: &self.sim.opened.project,
            bodies: &bodies,
            yaw: self.camera.map_or(0.0, |camera| camera.yaw),
            moving,
        };
        best(&bench, kind, over, last)
    }

    /// The side a new part is shown on under the pointer, and its holes, until
    /// the person turns it. `holes` tells where its legs go when it is turned
    /// by so many quarters, and `was` is where it was shown before: it is chosen
    /// again only when that changes.
    pub(crate) fn chosen_side(
        &self,
        kind: Kind,
        holes: &dyn Fn(u8) -> Option<Vec<Terminal>>,
        side: Side,
        was: Option<Over<'_>>,
    ) -> (Side, Option<Vec<Terminal>>) {
        let here = holes(of_legs(kind, side));
        let is_there = match (&here, was) {
            (Some(here), Some(Over::Holes(was))) => here == was,
            (None, Some(Over::Desk)) => true,
            _ => false,
        };
        if is_there {
            return (side, here);
        }
        let straight = holes(0);
        let over = straight.as_deref().map_or(Over::Desk, Over::Holes);
        match self.best(kind, over, None, was.map(|_| side)) {
            Some(way) => {
                let legs = (!way.legs.is_empty()).then_some(way.legs);
                ((way.turn, way.flip), legs)
            }
            // It fits no way: shown as it was, with why.
            None => (side, here),
        }
    }

    /// The next side of what is in hand: the next quarter that is not the same
    /// holes again.
    pub(crate) fn next_side(&self, kind: Kind, under: Option<&Ray>, (turn, flip): Side) -> Side {
        let next = (turn + 1) % 4;
        if kind.stands_apart() {
            return (next, flip);
        }
        let there = |turn: u8| under.and_then(|ray| self.holes(kind, ray, turn));
        let now = there(turn);
        let other = |turn: &u8| now.is_some() && there(*turn).is_some_and(|to| Some(to) != now);
        let other = (1..4).map(|by| (turn + by) % 4).find(other);
        (other.unwrap_or(next), flip)
    }

    /// Turns what lies on the desk, or stands there on a cable, to so many
    /// quarters, with its cable in these holes when it goes somewhere else.
    pub(crate) fn stand_turned(&mut self, part: usize, turn: u8, legs: Option<Vec<Terminal>>) {
        let Some(what) = self.sim.opened.project.parts.get(part) else {
            return;
        };
        let turn = turn % 4;
        let mut stand = what.stand;
        if !what.is_loose()
            && let Some(stood) = self.sim.scene.stand(part)
        {
            let beside = self.sim.scene.standing(Some(part));
            stand = turned_at(what.kind, stood, turn, &beside);
            if stand.is_none() {
                self.tell(no_room());
                return;
            }
        }
        self.change(|project| {
            let part = &mut project.parts[part];
            (part.turn, part.stand) = (turn, stand);
            if let Some(legs) = legs {
                part.legs = legs;
            }
        });
    }

    /// Turns a part end for end where it is: which leg is in which hole.
    pub(crate) fn flip(&mut self, part: usize) {
        let Some(what) = self.sim.opened.project.parts.get(part).cloned() else {
            return;
        };
        if what.locked {
            self.stays(part);
            return;
        }
        if what.is_loose() {
            self.stand_turned(part, what.turn % 4 + 2, None);
            return;
        }
        if let Some(why) = fixed(&what) {
            self.tell(why);
            return;
        }
        let legs = flipped(self.sim.opened.project.board, what.kind, &what.legs);
        match self.refusal(what.kind, &legs, Some(part)) {
            Some(why) => self.tell(why),
            None => self.change(|project| project.parts[part].legs = legs),
        }
    }

    /// Turns a part to the side it reads best from, where it is.
    pub(crate) fn best_side(&mut self, part: usize) {
        let Some(what) = self.sim.opened.project.parts.get(part).cloned() else {
            return;
        };
        if what.locked {
            self.stays(part);
            return;
        }
        if let Some(why) = fixed(&what) {
            self.tell(why);
            return;
        }
        let is_apart = what.kind.stands_apart();
        let now = if what.is_loose() {
            (what.turn % 4, false)
        } else {
            let of_legs = turned(self.sim.opened.project.board, what.kind, &what.legs);
            if is_apart {
                (what.turn % 4, of_legs >= 2)
            } else {
                (of_legs, false)
            }
        };
        let over = if what.is_loose() {
            Over::Desk
        } else {
            Over::Holes(&what.legs)
        };
        match self.best(what.kind, over, Some(part), Some(now)) {
            None => self.tell(no_room()),
            Some(way) if (way.turn, way.flip) == now => self.tell(tr(
                "This is its best side already.",
                "Esse já é o melhor lado dele.",
            )),
            Some(way) if what.is_loose() => self.stand_turned(part, way.turn, None),
            Some(way) if is_apart => self.stand_turned(part, way.turn, Some(way.legs)),
            Some(way) => self.change(|project| project.parts[part].legs = way.legs),
        }
    }

    /// The buttons that turn a part, in the inspector.
    pub(crate) fn side_buttons(&mut self, ui: &mut Ui, part: usize) {
        let Some(what) = self.sim.opened.project.parts.get(part) else {
            return;
        };
        // One that is locked does not turn either, and says so.
        let why = if what.locked {
            Some(crate::select::stays_there())
        } else {
            fixed(what)
        };
        ui.add_enabled_ui(why.is_none(), |ui| {
            let why = why.unwrap_or_default();
            let turn = theme::icon_button(ui, icon::TURN, turn_name(), false);
            if turn.on_disabled_hover_text(why).clicked() {
                self.turn(part);
            }
            let flip = theme::drawn_button(ui, flip_name(), false, two_arrows);
            if flip.on_disabled_hover_text(why).clicked() {
                self.flip(part);
            }
            let auto = |painter: &Painter, middle: Pos2, ink: Color32| {
                let center = eframe::egui::Align2::CENTER_CENTER;
                painter.text(middle, center, "Auto", theme::bold(11.0), ink);
            };
            let best = theme::drawn_button(ui, best_name(), false, auto);
            if best.on_disabled_hover_text(why).clicked() {
                self.best_side(part);
            }
        });
    }
}

fn turn_name() -> &'static str {
    tr("Turn (key R)", "Girar (tecla R)")
}

fn flip_name() -> &'static str {
    tr("Flip end for end (key V)", "Virar ao contrário (tecla V)")
}

fn best_name() -> &'static str {
    tr(
        "Best side: facing you, with + and − where they go",
        "Melhor lado: de frente pra você, com + e − onde devem ir",
    )
}

/// Two arrows, each to where the other one comes from.
pub(crate) fn two_arrows(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.6, ink);
    for way in [-1.0, 1.0] {
        let tip = middle + vec2(6.5, 3.5) * way;
        painter.line_segment([tip - vec2(13.0, 0.0) * way, tip], stroke);
        for side in [-3.0, 3.0] {
            painter.line_segment([tip - vec2(3.0 * way, side), tip], stroke);
        }
    }
}

#[cfg(test)]
mod tests;
