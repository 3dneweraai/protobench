//! The notes a person leaves on the bench and on its parts: papers over it,
//! that are moved by hand and written right there.
//!
//! What a note is and where it is kept is the project's, in
//! [`protobench_project::Note`]. One of a part goes where the part goes.

pub(crate) mod margin;

use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Galley, Id, Key, Modifiers, Painter, Pos2, Rect, Response,
    Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use protobench_project::{NOTE_LIMIT, Note, Paper, Part, Terminal};
use protobench_view::Thing;

use crate::{
    app::{App, BAR, EDGE, NARROW},
    carry::at_height,
    feature::{Action, Feature, Section, Sign},
    keys::hands_free,
    text::tr,
    theme::{self, Glass, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("notes")
    .actions(ACTIONS)
    .places(&[(EDITOR, "the note being written")])
    .shows(&[("a note being written", |app| app.notes.writing.is_some())]);

const ACTIONS: &[Action] = &[Action::new(
    "note",
    Section::Bench,
    ["Write a note", "Escrever uma nota"],
    "sticky paper comment annotation label text arrow write remind papel comentario anotacao \
     lembrete recado texto seta anotar",
    Sign::Drawn(paper),
    |app, _| app.start_note(),
)
.key(Modifiers::NONE, Key::M)
.when(hands_free)
.at(66)];

/// The area a note is written in.
const EDITOR: &str = "note";
/// The room its editor takes, a little more than it is tall.
const TALL: f32 = 220.0;
/// How many lines of a note show, until it is asked for.
const LINES: usize = 4;
/// From here on a hand that shakes does not lose a note off the desk, in
/// millimeters: to the right, and to the front.
const DESK: ([f32; 2], [f32; 2]) = ([-60.0, 240.0], [-60.0, 170.0]);

/// The `id` of the part a note is on, or none for one of the bench.
type On = Option<String>;

/// A note being written.
#[derive(Debug, Clone)]
pub(crate) struct Writing {
    /// The one that was there, and on what.
    was: Option<(On, Note)>,
    on: On,
    note: Note,
    /// It was only just asked for: the field takes the keyboard.
    fresh: bool,
    /// The next thing clicked is what its arrow goes to.
    aims: bool,
}

/// A note that follows a hand.
#[derive(Debug, Clone)]
struct Moving {
    on: On,
    was: Note,
    /// From the pointer to its middle.
    by: Vec2,
    middle: Pos2,
}

/// What the window keeps about them.
#[derive(Debug, Default)]
pub(crate) struct Notes {
    pub(crate) writing: Option<Writing>,
    moving: Option<Moving>,
    /// Where the one being written is.
    card: Option<Rect>,
}

/// One that is drawn: what it says, where, and what its arrow goes to.
struct Card {
    on: On,
    note: Note,
    text: Arc<Galley>,
    rect: Rect,
    points: Option<Pos2>,
    /// It is the one being written.
    is_open: bool,
}

/// A paper with a corner folded, and two lines on it.
fn paper(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.4, ink);
    let edge = [
        (-6.0, -6.0),
        (6.0, -6.0),
        (6.0, 2.0),
        (2.0, 6.0),
        (-6.0, 6.0),
    ];
    let edge = edge.map(|(x, y)| at(x, y)).to_vec();
    painter.add(egui::Shape::closed_line(edge, stroke));
    let fold = vec![at(6.0, 2.0), at(2.0, 2.0), at(2.0, 6.0)];
    painter.add(egui::Shape::line(fold, stroke));
    painter.line_segment([at(-3.0, -2.5), at(3.0, -2.5)], stroke);
    painter.line_segment([at(-3.0, 0.8), at(0.0, 0.8)], stroke);
}

/// An arrow, from one end to the other.
fn arrow(painter: &Painter, from: Pos2, to: Pos2, stroke: Stroke) {
    painter.line_segment([from, to], stroke);
    let back = (from - to).normalized() * 9.0;
    for turn in [-0.45_f32, 0.45] {
        let (sin, cos) = turn.sin_cos();
        let side = vec2(back.x * cos - back.y * sin, back.x * sin + back.y * cos);
        painter.line_segment([to, to + side], stroke);
    }
}

fn arrow_sign(painter: &Painter, middle: Pos2, ink: Color32) {
    let by = vec2(5.5, -5.5);
    arrow(painter, middle - by, middle + by, Stroke::new(1.5, ink));
}

fn color_name(color: Paper) -> &'static str {
    match color {
        Paper::Yellow => tr("Yellow", "Amarelo"),
        Paper::Blue => tr("Blue", "Azul"),
        Paper::Green => tr("Green", "Verde"),
        Paper::Pink => tr("Pink", "Rosa"),
    }
}

/// Where an arrow leaves a card, to go to a point: from its edge.
fn leaves(card: Rect, to: Pos2) -> Pos2 {
    let from = card.center();
    let (by, half) = (to - from, card.size() / 2.0);
    let part = (half.x / by.x.abs().max(0.01)).min(half.y / by.y.abs().max(0.01));
    from + by * part.min(1.0)
}

/// Where a card that nobody put anywhere goes, not to cover the others: where
/// it would be, or the nearest place beside one of them.
fn clear_of(card: Rect, others: &[Rect]) -> Rect {
    let is_clear = |card: &Rect| !others.iter().any(|other| other.intersects(*card));
    if is_clear(&card) {
        return card;
    }
    let beside = others.iter().flat_map(|other| {
        let by = (other.size() + card.size()) / 2.0 + Vec2::splat(4.0);
        let (at, middle) = (card.center(), other.center());
        [
            pos2(at.x, middle.y - by.y),
            pos2(at.x, middle.y + by.y),
            pos2(middle.x - by.x, at.y),
            pos2(middle.x + by.x, at.y),
        ]
    });
    let beside = beside.map(|at| Rect::from_center_size(at, card.size()));
    let far = |place: &Rect| place.center().distance(card.center());
    let nearest = beside.filter(is_clear);
    let nearest = nearest.min_by(|a, b| far(a).total_cmp(&far(b)));
    nearest.unwrap_or(card)
}

/// A place on the desk, as the project keeps it: to a tenth of a millimeter.
fn kept(x: f32, z: f32) -> [f64; 2] {
    [x, z].map(|at| (f64::from(at) * 10.0).round() / 10.0)
}

impl App {
    /// The part of that `id`, and which one it is.
    fn part_called(&self, id: &str) -> Option<(usize, &Part)> {
        let mut parts = self.sim.opened.project.parts.iter().enumerate();
        parts.find(|(_, part)| part.id == id)
    }

    /// Where a note is on the bench. One that does not say is the `nth` like
    /// it, and takes a place beside its part, or at the front of the desk.
    fn note_place(&self, on: Option<&str>, note: &Note, nth: f32) -> Option<glam::Vec3> {
        #[allow(clippy::cast_possible_truncation)]
        let at = note.at.map(|at| at.map(|at| at as f32));
        let scene = &self.sim.scene;
        if let Some(id) = on {
            let (part, _) = self.part_called(id)?;
            let body = scene.body(Thing::Part(part))?;
            let middle = ((body.min + body.max) / 2.0).with_y(body.max.y);
            let half = (body.max - body.min) / 2.0;
            let [x, z] = at.unwrap_or([half.x + 16.0 + nth * 5.0, -half.z - 12.0 - nth * 14.0]);
            return Some(middle + glam::Vec3::new(x, 0.0, z));
        }
        let front = scene.extent().max.z + 14.0;
        let [x, z] = at.unwrap_or([20.0 + nth * 46.0, front]);
        Some(glam::Vec3::new(x, 0.0, z))
    }

    /// Every note there is to draw, with the one being written as it is now.
    fn notes_now(&self) -> Vec<(On, Note, bool)> {
        let writing = self.notes.writing.as_ref();
        let mut open = writing.and_then(|writing| writing.was.clone());
        let mut all = Vec::new();
        for (on, note) in self.sim.opened.project.all_notes() {
            let on = on.map(|part| part.id.clone());
            let is_open = open
                .as_ref()
                .is_some_and(|was| was.0 == on && was.1 == *note);
            if is_open {
                open = None;
                continue;
            }
            all.push((on, note.clone(), false));
        }
        all.extend(writing.map(|writing| (writing.on.clone(), writing.note.clone(), true)));
        all
    }

    /// The cards of the notes, where they are in the window.
    fn note_cards(&self, ui: &Ui) -> Vec<Card> {
        let whole = ui.max_rect();
        let is_narrow = whole.width() < NARROW;
        let project = self.projection(whole);
        let away = self.away();
        let (large, wide) = if is_narrow {
            (11.0, 104.0)
        } else {
            (12.5, 150.0)
        };
        let mut cards: Vec<Card> = Vec::new();
        for (on, note, is_open) in self.notes_now() {
            let part = on.as_deref().and_then(|id| self.part_called(id));
            let part = part.map(|(n, _)| Thing::Part(n));
            if part.is_some_and(|part| away.contains(&part)) {
                continue;
            }
            let like = cards
                .iter()
                .filter(|card| card.on == on && card.note.at.is_none());
            let nth = like.fold(0.0, |count, _| count + 1.0);
            let Some(place) = self.note_place(on.as_deref(), &note, nth) else {
                continue;
            };
            let moving = self.notes.moving.as_ref();
            let moving = moving.filter(|moving| moving.on == on && moving.was == note);
            let middle = moving.map(|moving| moving.middle);
            let Some(middle) = middle.or_else(|| Some(project(place)?.0)) else {
                continue;
            };
            // A leg that is gone is nowhere to point at.
            let has_leg = |to: &Terminal| {
                let mut parts = self.sim.opened.project.parts.iter();
                !matches!(to, Terminal::Loose(_)) || parts.any(|part| part.legs.contains(to))
            };
            let target = match (part, note.to.filter(has_leg)) {
                (Some(part), _) => self.sim.scene.top(part),
                (None, Some(to)) => Some(self.sim.scene.place(to)),
                (None, None) => None,
            };
            let ink = theme::paper(ui.visuals().dark_mode, note.color).1;
            let said = if note.text.is_empty() {
                tr("A new note", "Uma nota nova")
            } else {
                &note.text
            };
            let mut job =
                egui::text::LayoutJob::simple(said.to_owned(), theme::medium(large), ink, wide);
            job.wrap.max_rows = if is_open { usize::MAX } else { LINES };
            let text = ui.painter().layout_job(job);
            let rect = Rect::from_center_size(middle, text.size() + vec2(18.0, 14.0));
            let points = target.and_then(|at| Some(project(at)?.0));
            cards.push(Card {
                on,
                note,
                text,
                rect,
                points,
                is_open,
            });
        }
        // The ones somebody put somewhere are there, and the others around.
        let moving = self.notes.moving.as_ref();
        let in_hand =
            |card: &Card| moving.is_some_and(|it| it.on == card.on && it.was == card.note);
        let there = cards.iter().filter(|card| card.note.at.is_some());
        let there = there.filter(|card| !in_hand(card));
        let mut taken: Vec<Rect> = there.map(|card| card.rect).collect();
        for card in &mut cards {
            if card.note.at.is_none() && !in_hand(card) {
                card.rect = clear_of(card.rect, &taken);
                taken.push(card.rect);
            }
            let around = card.rect.expand(4.0);
            card.points = card.points.filter(|at| !around.contains(*at));
        }
        cards
    }

    /// The notes over the bench, moved and opened by a hand when it may.
    /// Answers the room they take.
    pub(crate) fn notes_on_bench(&mut self, ui: &Ui, is_only_seen: bool) -> Vec<Rect> {
        if !self.shown.labels && self.notes.writing.is_none() {
            return Vec::new();
        }
        let cards = self.note_cards(ui);
        let t = theme::of(ui);
        for card in &cards {
            let Some(to) = card.points else { continue };
            let from = leaves(card.rect, to);
            let (fill, ink) = theme::paper(t.dark, card.note.color);
            arrow(ui.painter(), from, to, Stroke::new(3.6, fill));
            arrow(
                ui.painter(),
                from,
                to,
                Stroke::new(1.5, ink.gamma_multiply(0.8)),
            );
        }
        let still = is_only_seen || self.carry.is_some();
        let sense = if still {
            Sense::hover()
        } else {
            Sense::click_and_drag()
        };
        let mut done = None;
        for (n, card) in cards.iter().enumerate() {
            let id = ui.scope_id().with(("a note", n));
            let response = ui.interact(card.rect, id, sense);
            paint(ui, card, response.hovered() && !still);
            let said = format!("{}: {}", tr("Note", "Nota"), card.note.text);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, !still, &said));
            if response.hovered() && !still {
                ui.set_cursor_icon(CursorIcon::Grab);
            }
            if response.clicked() || response.dragged() || response.drag_stopped() {
                done = Some((response, n));
            }
        }
        if self.notes.writing.is_some() {
            let card = cards.iter().find(|card| card.is_open);
            let middle = Rect::from_pos(ui.max_rect().center());
            self.notes.card = Some(card.map_or(middle, |card| card.rect));
        }
        if let Some((response, card)) = done
            && let Some(card) = cards.get(card)
        {
            self.note_touched(ui, &response, card);
        } else {
            self.notes.moving = None;
        }
        cards.iter().map(|card| card.rect).collect()
    }

    /// What a hand does to a note that is there.
    fn note_touched(&mut self, ui: &Ui, response: &Response, card: &Card) {
        if response.clicked() && !card.is_open {
            self.keep_note();
            self.open_note(Writing {
                was: Some((card.on.clone(), card.note.clone())),
                on: card.on.clone(),
                note: card.note.clone(),
                fresh: true,
                aims: false,
            });
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            return;
        };
        if response.drag_started() {
            let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
            self.notes.moving = Some(Moving {
                on: card.on.clone(),
                was: card.note.clone(),
                by: card.rect.center() - from,
                middle: card.rect.center(),
            });
        }
        let Some(moving) = &mut self.notes.moving else {
            return;
        };
        moving.middle = pointer + moving.by;
        ui.set_cursor_icon(CursorIcon::Grabbing);
        if !response.drag_stopped() {
            return;
        }
        let Some(moving) = self.notes.moving.take() else {
            return;
        };
        let Some(at) = self.note_under(ui.max_rect(), moving.on.as_deref(), moving.middle) else {
            return;
        };
        if let Some(writing) = self.notes.writing.as_mut().filter(|_| card.is_open) {
            writing.note.at = Some(at);
            return;
        }
        let note = Note {
            at: Some(at),
            ..moving.was.clone()
        };
        let on = moving.on.as_deref();
        self.mark(|project| {
            project.put_note(Some((on, &moving.was)), Some((on, note)));
        });
    }

    /// The place of a note whose middle is seen there.
    fn note_under(&self, rect: Rect, on: Option<&str>, middle: Pos2) -> Option<[f64; 2]> {
        let at = (middle - rect.min) / rect.size();
        let aspect = rect.width() / rect.height().max(1.0);
        let ray = self.camera?.ray(glam::Vec2::new(at.x, at.y), aspect);
        let none = Note {
            at: Some([0.0; 2]),
            ..Note::default()
        };
        let from = self.note_place(on, &none, 0.0)?;
        let there = at_height(&ray, from.y)?;
        let ([left, right], [back, front]) = DESK;
        let x = there.x.clamp(left, right) - from.x;
        let z = there.z.clamp(back, front) - from.z;
        Some(kept(x, z))
    }

    /// Starts writing one: on the part that is selected, with an arrow to the
    /// hole or the pin that is, or on the bench.
    pub(crate) fn start_note(&mut self) {
        self.keep_note();
        let parts = &self.sim.opened.project.parts;
        let on = match self.asked.filter(|_| self.several().is_empty()) {
            Some(Thing::Part(n)) => parts.get(n).map(|part| part.id.clone()),
            _ => None,
        };
        let to = self.asked.and_then(|thing| self.end_of(thing));
        let at = on.is_none().then(|| self.free_place(to));
        self.open_note(Writing {
            was: None,
            on,
            note: Note {
                at,
                to,
                ..Note::default()
            },
            fresh: true,
            aims: false,
        });
    }

    fn open_note(&mut self, writing: Writing) {
        self.notes.writing = Some(writing);
        self.notes.card = None;
        if !self.shown.labels {
            self.show(|shown| shown.labels = true);
        }
        if self.whole_rect.width() < NARROW {
            // There the panel would leave nothing of the bench to be seen.
            self.asked = None;
            self.listed = false;
        }
    }

    /// The end a wire would have there.
    fn end_of(&self, thing: Thing) -> Option<Terminal> {
        match thing {
            Thing::Pin(at) | Thing::Hole(at) => Some(at),
            Thing::Leg { part, leg } => {
                let part = self.sim.opened.project.parts.get(part)?;
                part.legs.get(leg).copied()
            }
            _ => None,
        }
    }

    /// Where a new note goes: at the front of the desk, by what it points at
    /// or in the middle, and beside the ones that are there.
    fn free_place(&self, to: Option<Terminal>) -> [f64; 2] {
        let scene = &self.sim.scene;
        let extent = scene.extent();
        let ([left, right], [_, front]) = DESK;
        let middle = f32::midpoint(extent.min.x, extent.max.x);
        let mut x = to.map_or(middle, |to| scene.place(to).x + 16.0);
        let z = (extent.max.z + 14.0).min(front);
        let notes = &self.sim.opened.project.notes;
        let is_taken = |x: f32| {
            let mut places = notes.iter().filter_map(|note| note.at);
            places.any(|[a, b]| (a - f64::from(x)).abs() < 34.0 && (b - f64::from(z)).abs() < 18.0)
        };
        while is_taken(x) && x < right {
            x += 36.0;
        }
        kept(x.clamp(left, right), z)
    }

    /// Keeps the note that is being written, as it is. With nothing on it,
    /// there is none.
    pub(crate) fn keep_note(&mut self) {
        let Some(writing) = self.notes.writing.take() else {
            return;
        };
        let text = Note::text_from(&writing.note.text);
        let now = text.map(|text| Note {
            text,
            ..writing.note
        });
        let now = now.map(|note| (writing.on, note));
        self.write_note(writing.was.as_ref(), now.as_ref());
    }

    /// Puts a note in the place of another one, or of none.
    fn write_note(&mut self, was: Option<&(On, Note)>, now: Option<&(On, Note)>) {
        if was == now {
            return;
        }
        let mut fits = true;
        self.mark(|project| {
            let was = was.map(|(on, note)| (on.as_deref(), note));
            let now = now.map(|(on, note)| (on.as_deref(), note.clone()));
            fits = project.put_note(was, now);
        });
        if !fits {
            self.tell(tr(
                "There are as many notes here as there can be",
                "Já há aqui tantas notas quantas cabem",
            ));
        }
    }

    /// A click on the bench, for the note being written: what its arrow goes
    /// to, when that is what is asked for. Any other click keeps the note.
    pub(crate) fn note_aimed(&mut self, thing: Option<Thing>) -> bool {
        let Some(writing) = &self.notes.writing else {
            return false;
        };
        if !writing.aims {
            self.keep_note();
            return false;
        }
        let to = thing.and_then(|thing| self.end_of(thing));
        let part = match thing {
            Some(Thing::Part(n)) => self.sim.opened.project.parts.get(n),
            _ => None,
        };
        let on = part.map(|part| part.id.clone());
        if to.is_none() && on.is_none() {
            return true;
        }
        let place = self.free_place(to);
        if let Some(writing) = &mut self.notes.writing {
            if writing.on != on {
                // Beside what it is on now.
                writing.note.at = on.is_none().then_some(place);
            }
            (writing.on, writing.note.to, writing.aims) = (on, to, false);
        }
        true
    }

    /// The note being written: its words, its paper, and what it points at.
    pub(crate) fn note_editor(&mut self, ctx: &egui::Context, glass: Glass) {
        let on = self
            .notes
            .writing
            .as_ref()
            .map(|writing| writing.on.clone());
        let Some(on) = on else { return };
        if on.is_some_and(|id| self.part_called(&id).is_none()) {
            // The part it was for is gone.
            self.notes.writing = None;
            return;
        }
        let Some(card) = self.notes.card else {
            // It has no place yet: it was asked for in this frame.
            ctx.request_repaint();
            return;
        };
        let whole = self.whole_rect;
        let (place, corner, wide) = if whole.width() < NARROW {
            // Under the bars, and over where a keyboard comes up.
            let top = vec2(EDGE, EDGE + 2.0 * (BAR + 8.0));
            (
                whole.min + top,
                Align2::LEFT_TOP,
                whole.width() - 2.0 * EDGE,
            )
        } else if card.bottom() + TALL < whole.bottom() {
            let under = card.left_bottom() + vec2(0.0, 10.0);
            (under, Align2::LEFT_TOP, 300.0)
        } else {
            let over = card.left_top() - vec2(0.0, 10.0);
            (over, Align2::LEFT_BOTTOM, 300.0)
        };
        let area = egui::Area::new(Id::unique(EDITOR))
            .order(egui::Order::Foreground)
            .pivot(corner)
            .fixed_pos(place)
            .constrain_to(whole.shrink(EDGE));
        let asks = area.show(ctx, |ui| {
            glass.panel(ui, 14, 12, |ui| {
                ui.set_width(wide - 24.0);
                self.note_fields(ui)
            })
        });
        match asks.inner {
            Some(Ask::Keep) => self.keep_note(),
            Some(Ask::GiveUp) => self.notes.writing = None,
            Some(Ask::Remove) => {
                let was = self.notes.writing.take().and_then(|writing| writing.was);
                self.write_note(was.as_ref(), None);
            }
            None => {}
        }
    }

    fn note_fields(&mut self, ui: &mut Ui) -> Option<Ask> {
        let writing = self.notes.writing.as_mut()?;
        let t = theme::of(ui);
        let mut ask = None;
        let field = egui::TextEdit::multiline(&mut writing.note.text)
            .id(Id::unique("the words of a note"))
            .char_limit(NOTE_LIMIT)
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .hint_text(tr(
                "What do you want to remember?",
                "O que você quer lembrar?",
            ))
            .margin(egui::Margin::symmetric(8, 6));
        let field = ui.add(field);
        let label = tr("The words of the note", "O texto da nota");
        field.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, label));
        if std::mem::take(&mut writing.fresh) {
            field.request_focus();
        }
        let (gives_up, keeps) = ui.input(|i| {
            let enter = i.modifiers.command && i.key_pressed(Key::Enter);
            (i.key_pressed(Key::Escape), enter)
        });
        if gives_up && (field.lost_focus() || field.has_focus()) {
            ask = Some(Ask::GiveUp);
        } else if keeps {
            ask = Some(Ask::Keep);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for color in Paper::ALL {
                if swatch(ui, color, writing.note.color == color).clicked() {
                    writing.note.color = color;
                    field.request_focus();
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::main_word(ui, tr("Done", "Concluir")).clicked() {
                    ask = Some(Ask::Keep);
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let name = if writing.aims {
                tr("Click what it points at", "Clique no que ela aponta")
            } else {
                tr("Point at something", "Apontar para algo")
            };
            let ink = if writing.aims { t.accent } else { t.ink };
            if theme::button_as_tall(ui, theme::FINGER, name, ink, arrow_sign).clicked() {
                writing.aims ^= true;
            }
            let name = tr("Remove", "Apagar");
            if writing.was.is_some() {
                let draw = |painter: &Painter, middle, ink| {
                    let font = theme::icons(15.0);
                    let center = Align2::CENTER_CENTER;
                    painter.text(middle, center, icon::TRASH, font, ink);
                };
                if theme::button_as_tall(ui, theme::FINGER, name, t.danger, draw).clicked() {
                    ask = Some(Ask::Remove);
                }
            }
        });
        ask
    }

    /// The button of the inspector that writes one on the part that is
    /// selected.
    pub(crate) fn note_button(&mut self, ui: &mut Ui, side: f32) {
        let name = tr("Write a note (M)", "Escrever uma nota (M)");
        if theme::drawn_button_of(ui, side, name, false, paper).clicked() {
            self.start_note();
        }
    }

    /// The one that writes it on the bench, when nothing is selected.
    pub(crate) fn new_note_button(&mut self, ui: &mut Ui) {
        let is_touched = ui.input(egui::InputState::has_touch_screen);
        let tall = if is_touched { theme::FINGER } else { 28.0 };
        let name = tr("New note", "Nova nota");
        let button = theme::button_as_tall(ui, tall, name, theme::of(ui).ink, paper);
        if button.on_hover_text(tr("Key M", "Tecla M")).clicked() {
            self.start_note();
        }
    }
}

/// What is asked for about the note being written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    Keep,
    GiveUp,
    Remove,
}

/// One of the papers there are, to choose.
fn swatch(ui: &mut Ui, color: Paper, is_on: bool) -> Response {
    let t = theme::of(ui);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(theme::FINGER), Sense::click());
    let (fill, _) = theme::paper(t.dark, color);
    let middle = rect.center();
    ui.painter().circle_filled(middle, 9.0, fill);
    ui.painter()
        .circle_stroke(middle, 9.0, Stroke::new(1.0, t.rule_strong));
    if is_on || response.has_focus() {
        ui.painter()
            .circle_stroke(middle, 12.5, Stroke::new(2.0, t.accent));
    }
    let name = color_name(color);
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_on, name));
    response.on_hover_text(name)
}

fn paint(ui: &Ui, card: &Card, is_near: bool) {
    let t = theme::of(ui);
    let (fill, ink) = theme::paper(t.dark, card.note.color);
    let edge = if card.is_open {
        Stroke::new(2.0, t.accent)
    } else if is_near {
        Stroke::new(1.5, ink)
    } else {
        Stroke::new(1.0, ink.gamma_multiply(0.35))
    };
    let painter = ui.painter();
    let shadow = card.rect.translate(vec2(0.0, 1.5));
    painter.rect_filled(shadow, 5.0, Color32::from_black_alpha(60));
    painter.rect(card.rect, 4.0, fill, edge, StrokeKind::Inside);
    painter.galley(card.rect.min + vec2(9.0, 7.0), card.text.clone(), ink);
}

#[cfg(test)]
mod tests;
