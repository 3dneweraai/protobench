//! Building by hand: picking parts up, putting them down, and taking it back.

use eframe::egui::{self, CursorIcon, Key, Modifiers, Pos2, Rect, Shape, Stroke, Ui, Vec2, vec2};
use protobench_project::{Board, Kind, Part, Project, Range, Refusal, Terminal};
use protobench_view::{Ghost, Ray, Scene, Thing, legs, pins, place_on};

use crate::{
    Opened,
    app::App,
    bars::{Bar, OnBar},
    copies::Copies,
    facing::Over,
    feature::{Action, Feature, Section, Sign},
    keys::hands_free,
    library, panels, sides,
    sim::Sim,
    store,
    text::tr,
    theme::{self, icon},
    together::Load,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("carry").actions(ACTIONS).bar(&[
    OnBar::new("undo", Bar::Views, 20).after_a_line(),
    OnBar::new("redo", Bar::Views, 21),
]);

const ACTIONS: &[Action] = &[
    Action::new(
        "undo",
        Section::Bench,
        ["Undo", "Desfazer"],
        "back take voltar reverter ctrl z",
        Sign::Icon(icon::UNDO),
        |app, _| app.undo(),
    )
    .key(Modifiers::COMMAND, Key::Z)
    .unless(|app| {
        let none = || tr("There is nothing to undo", "Não tem nada pra desfazer");
        app.past.is_empty().then(none)
    })
    .at(10)
    .when(hands_free),
    Action::new(
        "redo",
        Section::Bench,
        ["Redo", "Refazer"],
        "again forward repetir ctrl y",
        Sign::Icon(icon::REDO),
        |app, _| app.redo(),
    )
    .key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z)
    .unless(|app| {
        let none = || tr("There is nothing to redo", "Não tem nada pra refazer");
        app.future.is_empty().then(none)
    })
    .at(20)
    .or_key(Modifiers::COMMAND, Key::Y)
    .when(hands_free),
    Action::new(
        "remove",
        Section::Selected,
        ["Remove what is selected", "Apagar o que está selecionado"],
        "delete erase trash part wire excluir deletar remover tirar componente fio",
        Sign::Icon(icon::TRASH),
        |app, _| app.remove(),
    )
    .key(Modifiers::NONE, Key::Delete)
    .unless(|app| {
        let parts = app.selection();
        if matches!(app.asked, Some(Thing::Wire(_))) {
            None
        } else if parts.is_empty() {
            Some(tr(
                "Select a part or a wire first",
                "Selecione um componente ou um fio antes",
            ))
        } else {
            let locked = parts.iter().all(|part| app.is_locked(*part));
            locked.then(|| App::kept_there(parts.len()))
        }
    })
    .at(70)
    .or_key(Modifiers::NONE, Key::Backspace)
    .when(hands_free)
    .suggested(40),
];

/// How many changes can be taken back.
const MEMORY: usize = 100;
/// The top of the breadboard, where parts are held.
pub(crate) const TOP: f32 = 8.5;
/// The top of the pins of the board.
pub(crate) const PINS: f32 = 13.5;

/// What is in the person's hand.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Carry {
    /// A part, new or already on the bench.
    Part {
        kind: Kind,
        /// In quarters: of its legs, or on the desk for what is on a cable.
        turn: u8,
        /// Whether a cable goes in end for end.
        flip: bool,
        /// Whether the person chose the side. Until they do, it is chosen for
        /// a new part, wherever it is held.
        by_hand: bool,
        /// The one being moved, by index.
        moving: Option<usize>,
        /// It follows the pointer until a click, instead of until it is let go.
        follows: bool,
        /// Where it would go now.
        legs: Option<Vec<Terminal>>,
        /// Or where on the desk, with its legs loose: to the right and to the
        /// front.
        desk: Option<glam::Vec2>,
        /// Why it cannot, if it cannot.
        refused: Option<&'static str>,
    },
    /// A wire, by its loose end.
    Wire {
        from: Terminal,
        to: Option<Terminal>,
    },
    /// Several parts of the bench at once.
    Several(Box<Load>),
    /// Copies of parts, that follow the pointer until a click.
    Copies(Box<Copies>),
}

pub(crate) fn reason(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::Taken(_) => tr(
            "That one is taken. On the breadboard, any other hole of the same column is the same \
             point.",
            "Esse já está ocupado. Na protoboard, qualquer outro furo da mesma coluna é o mesmo \
             ponto.",
        ),
        Refusal::AlreadyJoined => tr(
            "Those are already the same point: they are joined inside.",
            "Esses já são o mesmo ponto: são ligados por dentro.",
        ),
        Refusal::NoHole(_) => tr(
            "One of their wires finds no free hole there.",
            "Um dos fios deles não acha furo livre ali.",
        ),
        Refusal::UnderBoard(_) => tr(
            "The board is in the way there. The free holes of the same column are joined to its \
             pin.",
            "A placa está no caminho ali. Os furos livres da mesma coluna são ligados ao pino \
             dela.",
        ),
        Refusal::Library => tr(
            "One of them is of a library that does not fit in this project: it is here at \
             another version, without that part, or there are too many.",
            "Um deles é de uma biblioteca que não cabe neste projeto: ela está aqui em outra \
             versão, sem essa peça, ou já são bibliotecas demais.",
        ),
    }
}

/// Where a ray meets a height over the desk.
pub(crate) fn at_height(ray: &Ray, height: f32) -> Option<glam::Vec3> {
    let along = (height - ray.origin.y) / ray.direction.y;
    (along > 0.0 && along.is_finite()).then(|| ray.origin + ray.direction * along)
}

/// Whether a point of the desk is where parts can lie.
fn on_desk(point: &glam::Vec3) -> bool {
    (-60.0..240.0).contains(&point.x) && (-60.0..170.0).contains(&point.z)
}

/// The middle of the legs of a part, where it is held, on the bench of this
/// board.
pub(crate) fn middle(on: Board, legs: &[Terminal]) -> glam::Vec3 {
    let places = legs.iter().map(|leg| place_on(on, *leg));
    let (low, high) = places.fold(
        (glam::Vec3::INFINITY, glam::Vec3::NEG_INFINITY),
        |(low, high), at| (low.min(at), high.max(at)),
    );
    (low + high) / 2.0
}

/// Quarters a part is turned by, from its legs.
pub(crate) fn turned(on: Board, kind: Kind, legs: &[Terminal]) -> u8 {
    let middle = middle(on, legs);
    let same = |turn: &u8| protobench_view::legs(kind, middle, *turn).as_deref() == Some(legs);
    (0..4).find(same).unwrap_or_else(|| {
        // Put there by hand, its legs farther apart than usual.
        let way = place_on(on, legs[1]) - place_on(on, legs[0]);
        let across = way.x.abs() > way.z.abs();
        match (across, way.x > 0.0, way.z < 0.0) {
            (true, true, _) => 0,
            (true, false, _) => 2,
            (false, _, true) => 1,
            (false, _, false) => 3,
        }
    })
}

/// What shows over the bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shown {
    /// Names of pins and wires, and what sensors feel.
    pub(crate) labels: bool,
    /// Current moving, and the joints under the breadboard.
    pub(crate) current: bool,
}

impl App {
    pub(crate) fn tell(&mut self, text: &str) {
        self.said = Some((text.to_owned(), self.now + 4.5));
    }

    /// Changes what shows over the bench, and keeps it so for the next time.
    pub(crate) fn show(&mut self, change: impl FnOnce(&mut Shown)) {
        change(&mut self.shown);
        store::save_shown(self.shown);
    }

    /// Changes the project, in a way that can be taken back.
    pub(crate) fn change(&mut self, change: impl FnOnce(&mut Project)) {
        let mut project = self.sim.opened.project.clone();
        change(&mut project);
        self.swap(project);
    }

    /// Puts this project, changed, in place of what is on the bench. It runs
    /// the program that was running.
    pub(crate) fn swap(&mut self, project: Project) {
        let program = self.sim.opened.program.clone();
        self.exchange(Opened { project, program });
    }

    /// Puts a project and its program in place of what is on the bench, in a
    /// way that can be taken back.
    pub(crate) fn exchange(&mut self, opened: Opened) {
        let before = self.sim.opened.clone();
        if opened != before && self.put(opened) {
            self.remember(before);
        }
    }

    /// Puts on the bench a project that is another one, not this one
    /// changed: an example, an empty bench, one that came from GitHub. It
    /// runs its own program, whatever the one that leaves was called.
    pub(crate) fn turn_to(&mut self, project: Project) {
        self.leave_for(&project);
        match self.program_of(&project) {
            Ok(program) => self.exchange(Opened { project, program }),
            Err(error) => self.tell(&error),
        }
    }

    /// What there is to do before a project that is another one comes.
    pub(crate) fn leave_for(&mut self, coming: &Project) {
        self.leave_version();
        self.versions_turn();
        #[cfg(not(target_arch = "wasm32"))]
        self.leave_file(coming);
        #[cfg(target_arch = "wasm32")]
        let _ = coming;
        self.group.choosing = false;
    }

    /// Keeps what was on the bench, to be taken back.
    pub(crate) fn remember(&mut self, before: Opened) {
        self.past.push(before);
        if self.past.len() > MEMORY {
            self.past.remove(0);
        }
        self.future.clear();
    }

    fn put(&mut self, opened: Opened) -> bool {
        self.trail_change(&opened.project);
        let board = self.sim.opened.project.board;
        if let Err(error) = self.sim.open(opened) {
            self.tell(&error);
            return false;
        }
        self.settle();
        if self.sim.opened.project.board != board {
            // It is another bench, and not where the eye was.
            self.see_all();
        }
        true
    }

    /// Another project is on the bench: the picture and what was selected
    /// follow it.
    pub(crate) fn settle(&mut self) {
        // What was in hand, or about to be, was of the bench as it was.
        self.grabbed = None;
        self.carry = None;
        self.typed_for = None;
        self.typed.clear();
        self.naming = None;
        self.notes = crate::notes::Notes::default();
        self.group.frame = None;
        self.renderer.set_ghost(&self.gpu.device, None);
        self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
        self.history.was_drawn();
        self.keep();
        #[cfg(not(target_arch = "wasm32"))]
        self.file_put();
        let project = &self.sim.opened.project;
        let is_there = |thing: &Thing| match *thing {
            Thing::Part(n) => n < project.parts.len(),
            Thing::Wire(n) => n < project.wires.len(),
            Thing::Leg { part, .. } => project.parts.get(part).is_some_and(Part::is_loose),
            _ => true,
        };
        self.asked = self.asked.filter(is_there);
        self.group.parts.retain(|n| *n < project.parts.len());
        self.pointed = None;
        self.held = None;
        self.chosen = self.chosen.min(project.parts.len().saturating_sub(1));
    }

    /// The project on the bench changed under the person's hand: what is
    /// selected, held, carried or being typed is still that, by its name,
    /// wherever it is in the lists now.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn settle_as(&mut self, before: &Project) {
        let now = self.sim.opened.project.clone();
        let part = |n: usize| {
            let id = &before.parts.get(n)?.id;
            now.parts.iter().position(|part| part.id == *id)
        };
        let thing = |thing: Thing| match thing {
            Thing::Part(n) => part(n).map(Thing::Part),
            Thing::Wire(n) => {
                let was = before.wires.get(n)?;
                let ends = [was.from, was.to];
                let at = now.wires.iter().position(|wire| wire.is_along(ends));
                at.map(Thing::Wire)
            }
            Thing::Leg { part: n, leg } => part(n).map(|part| Thing::Leg { part, leg }),
            other => Some(other),
        };
        let carry = self.carry.take().and_then(|carry| match carry {
            Carry::Part {
                kind,
                turn,
                flip,
                by_hand,
                moving,
                follows,
                ..
            } => {
                let still = moving.map(part);
                // Locked meanwhile, it stays where it was.
                let locked = still.flatten().is_some_and(|n| now.parts[n].locked);
                (still != Some(None) && !locked).then(|| Carry::Part {
                    kind,
                    turn,
                    flip,
                    by_hand,
                    moving: still.flatten(),
                    follows,
                    // Where it goes is looked for again, among what is there.
                    legs: None,
                    desk: None,
                    refused: None,
                })
            }
            wire @ Carry::Wire { .. } => Some(wire),
            Carry::Several(load) => {
                let is_free = |n: &usize| now.parts.get(*n).is_some_and(|part| !part.locked);
                let still = load.parts.iter().copied().filter_map(part);
                let still: Vec<usize> = still.filter(is_free).collect();
                load.with(still).map(Carry::Several)
            }
            Carry::Copies(copies) => Some(Carry::Copies(copies.again())),
        });
        let (asked, grabbed) = (self.asked.and_then(thing), self.grabbed.and_then(thing));
        let (held, chosen) = (self.held.and_then(part), part(self.chosen));
        let typed_for = self.typed_for.and_then(part);
        let typed = std::mem::take(&mut self.typed);
        let (group, frame) = (self.group.parts.clone(), self.group.frame);
        let naming = self.naming.take().and_then(|mut naming| {
            naming.part = part(naming.part)?;
            Some(naming)
        });
        let writing = self.notes.writing.take();
        self.settle();
        self.notes.writing = writing;
        self.group.parts = group.into_iter().filter_map(part).collect();
        self.group.frame = frame;
        self.naming = naming;
        self.carry = carry;
        self.asked = asked;
        self.grabbed = grabbed;
        self.held = held;
        self.chosen = chosen.unwrap_or(self.chosen);
        self.typed_for = typed_for;
        if typed_for.is_some() {
            self.typed = typed;
        }
    }

    pub(crate) fn undo(&mut self) {
        if let Some(before) = self.past.pop() {
            let now = self.sim.opened.clone();
            if self.put(before) {
                self.future.push(now);
            }
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(after) = self.future.pop() {
            let now = self.sim.opened.clone();
            if self.put(after) {
                self.past.push(now);
            }
        }
    }

    /// Sets a switch or a light sensor. Nothing restarts, and there is nothing
    /// to take back.
    pub(crate) fn set(&mut self, part: usize, kind: Kind) {
        if self.sim.set(part, kind) {
            self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
            self.history.was_drawn();
        }
        // Playing with a project that is only visited does not make it the
        // one that is kept, and nor does playing with an older version.
        if !self.visit.here && !self.history.is_in_place() {
            store::save(&self.sim.opened.project);
        }
    }

    /// Takes away what is selected: a wire, or the parts that are not locked.
    pub(crate) fn remove(&mut self) {
        match self.asked {
            Some(Thing::Part(_)) => self.remove_selected(),
            Some(Thing::Wire(n)) => {
                self.asked = None;
                self.change(|project| drop(project.wires.remove(n)));
            }
            _ => {}
        }
    }

    /// Turns a part where it is, to the next way it fits. One that is locked
    /// stays as it is.
    pub(crate) fn turn(&mut self, part: usize) {
        let Some(what) = self.sim.opened.project.parts.get(part).cloned() else {
            return;
        };
        if what.locked {
            self.stays(part);
            return;
        }
        if what.is_loose() || what.kind.stands_apart() {
            self.stand_turned(part, what.turn % 4 + 1, None);
            return;
        }
        if let Some(why) = sides::fixed(&what) {
            self.tell(why);
            return;
        }
        let on = self.sim.opened.project.board;
        let middle = middle(on, &what.legs);
        let now = turned(on, what.kind, &what.legs);
        let next = (1..4)
            .filter_map(|quarters| {
                let turn = now + quarters;
                legs(what.kind, middle, turn).or_else(|| pins(on, what.kind, middle, turn))
            })
            .find(|legs| *legs != what.legs && self.refusal(what.kind, legs, Some(part)).is_none());
        match next {
            Some(legs) => self.change(|project| project.parts[part].legs = legs),
            None => self.tell(sides::no_room()),
        }
    }

    pub(crate) fn pick_up(&mut self, kind: Kind, follows: bool) {
        self.asked = None;
        self.said = None;
        self.carry = Some(Carry::Part {
            kind,
            turn: 0,
            flip: false,
            by_hand: false,
            moving: None,
            follows,
            legs: None,
            desk: None,
            refused: None,
        });
    }

    /// Takes in hand something of the bench: a part to move it, a hole or a
    /// pin to start a wire. Answers whether there was anything to take.
    pub(crate) fn grab(&mut self, thing: Thing) -> bool {
        self.carry = match thing {
            Thing::Part(n) => {
                let Some(part) = self.sim.opened.project.parts.get(n) else {
                    return false;
                };
                let is_loose = part.is_loose();
                let of_legs = if is_loose {
                    0
                } else {
                    turned(self.sim.opened.project.board, part.kind, &part.legs)
                };
                let is_apart = part.kind.stands_apart();
                Some(Carry::Part {
                    kind: part.kind,
                    turn: if is_loose || is_apart {
                        part.turn % 4
                    } else {
                        of_legs
                    },
                    flip: is_apart && of_legs >= 2,
                    // It keeps the side it is on.
                    by_hand: true,
                    moving: Some(n),
                    follows: false,
                    legs: None,
                    desk: None,
                    refused: None,
                })
            }
            Thing::Pin(at) | Thing::Hole(at) => Some(Carry::Wire {
                from: self.wire_start(at),
                to: None,
            }),
            Thing::Leg { part, leg } => {
                let parts = &self.sim.opened.project.parts;
                let Some(from) = parts.get(part).and_then(|part| part.legs.get(leg)) else {
                    return false;
                };
                Some(Carry::Wire {
                    from: *from,
                    to: None,
                })
            }
            _ => return false,
        };
        self.said = None;
        self.asked = None;
        true
    }

    pub(crate) fn refusal(
        &self,
        kind: Kind,
        legs: &[Terminal],
        moving: Option<usize>,
    ) -> Option<&'static str> {
        if let Err(refusal) = self.sim.opened.project.takes(kind, legs, moving) {
            return Some(reason(refusal));
        }
        if kind.stands_apart() {
            // It finds a place of its own on the desk.
            return None;
        }
        self.in_the_way(kind, legs, moving.as_slice())
    }

    /// Why a part cannot be in the breadboard with its legs there, when
    /// another one, that is not among those `moving`, takes the room.
    pub(crate) fn in_the_way(
        &self,
        kind: Kind,
        legs: &[Terminal],
        moving: &[usize],
    ) -> Option<&'static str> {
        let project = &self.sim.opened.project;
        in_the_way(project, &self.sim.scene, kind, legs, moving)
    }

    /// Follows the pointer with what is in hand, and puts it down.
    pub(crate) fn carrying(&mut self, ui: &Ui, ray: impl Fn(Pos2) -> Ray) {
        let mut carry = match self.carry.take() {
            Some(Carry::Several(load)) => return self.carrying_several(ui, load, ray),
            Some(Carry::Copies(copies)) => return self.carrying_copies(ui, copies, ray),
            Some(carry) => carry,
            None => return,
        };
        let (pointer, down, released, pressed) = ui.input(|i| {
            let pointer = &i.pointer;
            let pressed = pointer.primary_pressed();
            (
                // A finger that lifts is nowhere any more: where it was.
                pointer.latest_pos().or(pointer.interact_pos()),
                pointer.any_down(),
                pointer.any_released(),
                pressed,
            )
        });
        let (cancel, turn, end_for_end) = ui.input(|i| {
            let away = i.pointer.secondary_pressed();
            (
                away || i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::R),
                i.key_pressed(egui::Key::V),
            )
        });
        if cancel {
            self.renderer.set_ghost(&self.gpu.device, None);
            return;
        }
        let over = pointer.filter(|at| !self.is_covered(*at));
        let under = over.map(&ray);
        let before = carry.clone();
        let done = match &mut carry {
            Carry::Part {
                kind,
                turn: quarters,
                flip,
                by_hand,
                moving,
                follows,
                legs: place,
                desk,
                refused,
            } => {
                let mut side = (*quarters, *flip);
                if turn {
                    side = self.next_side(*kind, under.as_ref(), side);
                }
                if end_for_end {
                    side = sides::other_end(*kind, place.is_some(), side);
                }
                *by_hand |= turn || end_for_end;
                let was = place.as_deref().map(Over::Holes);
                let was = was.or(desk.map(|_| Over::Desk));
                let snap = self.snap(ui);
                // Where it fits, there or near there.
                let lands = |turn: u8| {
                    let landing = snap.part(*kind, under.as_ref()?, turn, *moving)?;
                    Some(landing.legs)
                };
                (side, *place) = if under.is_none() {
                    (side, None)
                } else if *by_hand {
                    (side, lands(sides::of_legs(*kind, side)))
                } else {
                    // Chosen for them, until they choose.
                    self.chosen_side(*kind, &lands, side, was)
                };
                (*quarters, *flip) = side;
                let below = under.as_ref().and_then(|ray| at_height(ray, 0.0));
                let below = below.filter(|at| place.is_none() && on_desk(at));
                *desk = below.map(|at| glam::Vec2::new(at.x, at.z));
                let beside = self.sim.scene.standing(*moving);
                let on = self.sim.opened.project.board;
                let now = Carry::Part {
                    kind: *kind,
                    turn: *quarters,
                    flip: *flip,
                    by_hand: *by_hand,
                    moving: *moving,
                    follows: *follows,
                    legs: place.clone(),
                    desk: *desk,
                    refused: *refused,
                };
                if before != now {
                    *refused = place
                        .as_ref()
                        .and_then(|legs| self.refusal(*kind, legs, *moving));
                    let ghost = place.as_ref().map(|legs| {
                        Ghost::turned(on, *kind, legs, side.0, refused.is_none(), &beside)
                    });
                    let ghost = ghost.or_else(|| {
                        let at = desk.map(|at| glam::Vec3::new(at.x, 0.0, at.y))?;
                        Some(Ghost::loose(*kind, at, *quarters, &beside))
                    });
                    self.renderer.set_ghost(&self.gpu.device, ghost.as_ref());
                }
                if *follows {
                    pressed && over.is_some()
                } else {
                    released || !down
                }
            }
            Carry::Wire { from, to } => {
                let (snap, reach) = (self.snap(ui), Self::wire_reach(ui));
                let end = under.as_ref().and_then(|ray| snap.end(ray, *from, reach));
                *to = end.map(|end| end.at);
                released || !down
            }
            Carry::Several(_) | Carry::Copies(_) => return,
        };
        if done {
            self.renderer.set_ghost(&self.gpu.device, None);
            self.put = true;
            self.put_down(&carry);
        } else {
            self.carry = Some(carry);
        }
    }

    /// The holes, or the pins of the board, a part would go in.
    pub(crate) fn holes(&self, kind: Kind, ray: &Ray, turn: u8) -> Option<Vec<Terminal>> {
        let board = at_height(ray, TOP).filter(|_| self.sim.scene.has_breadboard());
        let holes = board.and_then(|at| legs(kind, at, turn));
        let on = self.sim.opened.project.board;
        holes.or_else(|| pins(on, kind, at_height(ray, PINS)?, turn))
    }

    /// Puts the breadboard on the desk, or takes it away.
    pub(crate) fn toggle_breadboard(&mut self) {
        let project = &self.sim.opened.project;
        if project.board.is_on_breadboard() {
            self.tell(tr(
                "The board of this project stands on it.",
                "A placa deste projeto fica em pé nela.",
            ));
            return;
        }
        if project.breadboard && project.uses_breadboard() {
            self.tell(tr(
                "There are things plugged in it. Drag them to the desk or remove them first.",
                "Tem coisa encaixada nela. Arraste pra mesa ou apague antes.",
            ));
            return;
        }
        let mut changed = project.clone();
        changed.breadboard ^= true;
        // What lies where it goes makes room for it, and a locked part does
        // not.
        let scene = Scene::new(&changed);
        let mut parts = 0..changed.parts.len();
        if parts.any(|n| self.is_locked(n) && scene.stand(n) != self.sim.scene.stand(n)) {
            self.tell(tr(
                "A locked part is where the breadboard goes. Unlock it to move it.",
                "Tem um componente travado onde a protoboard vai. Destrave pra mover.",
            ));
            return;
        }
        self.swap(changed);
    }

    fn put_down(&mut self, carry: &Carry) {
        match carry.clone() {
            Carry::Part {
                kind,
                turn,
                moving,
                legs: None,
                desk: Some(at),
                ..
            } => {
                let index = moving.unwrap_or(self.sim.opened.project.parts.len());
                let beside = self.sim.scene.standing(moving);
                let near = glam::Vec3::new(at.x, 0.0, at.y);
                let stand = Ghost::loose(kind, near, turn, &beside).stand();
                self.change(|project| {
                    let legs = project.loose(kind.legs().len());
                    let part = match moving {
                        // Already loose, it keeps its legs, and their wires.
                        Some(part) if project.parts[part].is_loose() => part,
                        Some(part) => {
                            project.move_part(part, legs);
                            part
                        }
                        None => project.add_part(kind, legs),
                    };
                    project.parts[part].stand = stand;
                    project.parts[part].turn = turn;
                });
                if moving.is_none() {
                    self.used(kind);
                }
                self.chosen = index;
                self.fresh = true;
                self.asked = Some(Thing::Part(index));
            }
            Carry::Part {
                kind,
                turn,
                moving,
                legs: Some(legs),
                refused,
                ..
            } => {
                if let Some(why) = refused {
                    self.tell(why);
                    return;
                }
                let index = moving.unwrap_or(self.sim.opened.project.parts.len());
                // It stays where it was shown, and nothing else moves for it.
                let beside = self.sim.scene.standing(moving);
                let on = self.sim.opened.project.board;
                let stand = Ghost::turned(on, kind, &legs, turn, true, &beside).stand();
                self.change(|project| {
                    let part = match moving {
                        Some(part) => {
                            project.move_part(part, legs);
                            part
                        }
                        None => project.add_part(kind, legs),
                    };
                    project.parts[part].stand = stand;
                    // What goes in the holes is turned by its legs alone.
                    project.parts[part].turn = if kind.stands_apart() { turn } else { 0 };
                });
                if moving.is_none() {
                    self.used(kind);
                }
                self.chosen = index;
                self.fresh = true;
                self.asked = Some(Thing::Part(index));
            }
            Carry::Wire { from, to: Some(to) } => {
                if let Err(refusal) = self.sim.opened.project.allows(&[from, to], None) {
                    self.tell(reason(refusal));
                    return;
                }
                let index = self.sim.opened.project.wires.len();
                self.change(|project| {
                    project.add_wire(from, to);
                });
                self.fresh = true;
                self.asked = Some(Thing::Wire(index));
            }
            _ => {}
        }
    }

    /// Draws what is in hand and is not on the bench itself.
    pub(crate) fn in_hand(&self, ui: &Ui, rect: Rect) {
        let t = theme::of(ui);
        let Some(pointer) = ui.ctx().pointer_latest_pos() else {
            return;
        };
        // Over the panels, too.
        let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("in hand"));
        let painter = ui.ctx().layer_painter(layer);
        match &self.carry {
            Some(Carry::Part {
                kind, legs, desk, ..
            }) => {
                ui.set_cursor_icon(CursorIcon::Grabbing);
                if legs.is_none() && desk.is_none() {
                    let picture = library::picture_of(*kind);
                    let at = Rect::from_center_size(pointer - vec2(0.0, 6.0), Vec2::splat(76.0));
                    let tint = egui::Color32::from_white_alpha(225);
                    panels::portrait(&painter, self.portraits[picture], at, tint);
                }
            }
            Some(Carry::Wire { from, to }) => {
                ui.set_cursor_icon(CursorIcon::Crosshair);
                let project = self.projection(rect);
                let Some((start, scale)) = project(self.sim.scene.place(*from)) else {
                    return;
                };
                let fits = to.map(|to| self.sim.opened.project.allows(&[*from, to], None).is_ok());
                let ink = if fits == Some(false) {
                    t.danger
                } else {
                    t.accent
                };
                let end = to.and_then(|to| project(self.sim.scene.place(to)));
                let end = end.map_or(pointer, |(at, _)| at);
                // It hangs up in an arc, so what is under it can be seen.
                let lift = vec2(0.0, (start.distance(end) * 0.28).min(70.0));
                let curve = [start, start - lift, end - lift, end];
                let wide = (scale * 1.3).clamp(3.0, 12.0);
                let bezier = |width, color| {
                    let none = egui::Color32::TRANSPARENT;
                    let stroke = Stroke::new(width, color);
                    egui::epaint::CubicBezierShape::from_points_stroke(curve, false, none, stroke)
                };
                let under = egui::Color32::from_black_alpha(110);
                painter.add(Shape::CubicBezier(bezier(wide + 3.0, under)));
                painter.add(Shape::CubicBezier(bezier(wide, ink)));
                for at in [Some(start), to.map(|_| end)].into_iter().flatten() {
                    let ring = Stroke::new(2.5, ink);
                    painter.circle_stroke(at, (scale * 1.7).clamp(6.0, 18.0), ring);
                }
            }
            Some(Carry::Several(load)) => self.several_in_hand(ui, &painter, pointer, load),
            Some(Carry::Copies(copies)) => self.copies_in_hand(ui, &painter, pointer, copies),
            None => {}
        }
        self.landing_in_hand(ui, &painter, rect, pointer);
    }
}

/// Why a part cannot be in the breadboard of a project with its legs there,
/// when another one, that is not among those `moving`, takes the room.
pub(crate) fn in_the_way(
    project: &Project,
    scene: &Scene,
    kind: Kind,
    legs: &[Terminal],
    moving: &[usize],
) -> Option<&'static str> {
    let parts = project.parts.iter().enumerate();
    let others = parts
        .filter(|(n, part)| !moving.contains(n) && !part.kind.stands_apart() && !part.is_loose())
        .filter_map(|(n, _)| scene.bodies.get(n));
    let ghost = Ghost::on(project.board, kind, legs, true, &[]);
    if ghost.is_inside(protobench_view::standing(project.board)) {
        return Some(tr("The board is in the way.", "A placa está no caminho."));
    }
    ghost.is_inside(others).then(|| {
        tr(
            "There is another part in the way.",
            "Tem outro componente no caminho.",
        )
    })
}

/// Whether a part is one a click flips.
pub(crate) fn flips(sim: &Sim, thing: Thing) -> Option<(usize, Kind)> {
    let Thing::Part(n) = thing else {
        return None;
    };
    let kind = sim.opened.project.parts.get(n)?.kind;
    let mut settings = kind.package().settings.iter().zip(kind.settings());
    let is_flipped = |range: &Range| range.hand.as_ref().is_some_and(|hand| hand.by_click);
    let (range, (_, at)) = settings.find(|(range, _)| is_flipped(range))?;
    let to = f64::from(u8::from(at == 0.0));
    Some((n, kind.with(&range.name, to)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn taking_back_is_found_by_its_words() {
        use crate::palette::tests::finds;
        finds(&[("desfazer", "undo"), ("undo", "undo")]);
    }
}
