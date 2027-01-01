//! Copies of parts: put on the clipboard, held over the bench until they are
//! put down, or laid right beside the parts they are of.

use std::collections::HashSet;

use eframe::egui::{
    self, Color32, Context, CursorIcon, Event, InputState, Key, Label, Margin, Modifiers, Painter,
    Pos2, Rect, RichText, Stroke, StrokeKind, Ui, text_selection::LabelSelectionState, vec2,
};
use glam::Vec3;
use protobench_project::{Board, Copied, Kind, Part, Pasted, Paths, Project, Terminal};
use protobench_view::{
    Foot, Ghost, Ray, Scene, Shift, is_over_breadboard, shift_to, shifts, shown_color, slide,
    stand_near,
};

use crate::{
    app::{App, NARROW},
    carry::{Carry, PINS, TOP, at_height, in_the_way, middle, reason},
    choose::TOUCH,
    feature::{Action, Feature, Heard, Section, Sign, on_desk},
    keys::hands_free,
    select::{no_move, select_a_part},
    text::tr,
    theme::{self, Glass},
    together::{PULL, no_room_there, point, stand_of},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("copies")
    .actions(ACTIONS)
    .tools(on_desk!(crate::mcp::copy::TOOLS));

const ACTIONS: &[Action] = &[
    Action::new(
        "duplicate",
        Section::Selected,
        ["Duplicate", "Duplicar"],
        "copy again another clone twin copiar repetir outro igual clonar selected selecionado",
        Sign::Drawn(one_more),
        |app, _| {
            app.clear_the_bench();
            app.duplicate_parts();
        },
    )
    .key(Modifiers::COMMAND, Key::D)
    .unless(|app| app.selection().is_empty().then(select_a_part))
    .at(80)
    .untold()
    .when(hands_free),
    Action::new(
        "copy",
        Section::Selected,
        ["Copy", "Copiar"],
        "clipboard area transferencia selected selecionado",
        Sign::Drawn(sheets),
        App::copy_parts,
    )
    .key(Modifiers::COMMAND, Key::C)
    .unless(|app| app.selection().is_empty().then(select_a_part))
    .at(90)
    .untold()
    .heard(Heard::Itself),
    Action::new(
        "cut",
        Section::Selected,
        ["Cut", "Recortar"],
        "clipboard scissors area transferencia tesoura selected selecionado",
        Sign::Drawn(scissors),
        App::cut_parts,
    )
    .key(Modifiers::COMMAND, Key::X)
    .unless(no_move)
    .at(100)
    .untold()
    .heard(Heard::Itself),
    Action::new(
        "paste",
        Section::Bench,
        ["Paste", "Colar"],
        "clipboard put copy area transferencia copia componentes",
        Sign::Drawn(clipboard),
        |app, _| {
            app.clear_the_bench();
            app.paste_parts();
        },
    )
    .key(Modifiers::COMMAND, Key::V)
    .unless(|app| {
        let none = || tr("Nothing was copied yet", "Nada foi copiado ainda");
        app.copied.is_none().then(none)
    })
    .at(80)
    .heard(Heard::Itself),
];

/// Copies of parts that are not on the bench yet.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Copies {
    copied: Copied,
    /// Where each one that stands on the desk was, by the order they are in.
    stands: Vec<Option<Vec3>>,
    /// The room those take.
    feet: Vec<Foot>,
    /// The middle of them all, where the hand has them.
    from: Vec3,
    /// How far from there it has them now. `None` where there is no bench
    /// under it.
    by: Option<Vec3>,
    /// Where they would go now.
    laid: Option<Laid>,
    /// Whether the press that puts them down has begun.
    pressed: bool,
}

/// A bench with copies on it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Laid {
    pub(crate) project: Project,
    /// Which parts and which wires are the ones that came.
    pub(crate) parts: Vec<usize>,
    pub(crate) wires: Vec<usize>,
    /// Why they cannot stay there, if they cannot.
    refused: Option<&'static str>,
    /// How far from where `project` has them they are shown: where they fit
    /// nowhere, they stay under the hand.
    off: Vec3,
}

/// So many parts, in words.
fn parts_told(count: usize) -> String {
    match count {
        1 => tr("1 part", "1 componente").to_owned(),
        n => format!("{n} {}", tr("parts", "componentes")),
    }
}

fn needs_a_breadboard() -> &'static str {
    tr(
        "They were plugged in a breadboard, and there is none here. Put it on the desk first.",
        "Eles estavam numa protoboard, e aqui não tem. Ponha a protoboard na mesa antes.",
    )
}

fn they_go_in_holes() -> &'static str {
    tr(
        "They go where all of them can be plugged in.",
        "Eles vão onde todos puderem ser encaixados.",
    )
}

fn not_parts() -> &'static str {
    tr(
        "What was copied is not parts of a bench.",
        "O que foi copiado não são componentes de uma bancada.",
    )
}

fn nothing_beside() -> &'static str {
    tr(
        "There is no free place beside them. Choose where they go.",
        "Não tem lugar livre ao lado. Escolha onde eles vão.",
    )
}

impl Copies {
    /// What was copied, to be put on the bench of this board.
    pub(crate) fn new(copied: Copied, on: Board) -> Self {
        // On a bench of their own, to know where each of them stands. One that
        // stands on the breadboard would only be in the way there.
        let alone = Some(on).filter(|on| !on.is_on_breadboard());
        let legs: Vec<_> = copied.parts().iter().map(|p| p.legs.clone()).collect();
        let empty = Project::empty("", "").on(alone.unwrap_or_default());
        let mut alone = empty.paste(&copied, &legs).project;
        alone.breadboard = alone.uses_breadboard();
        let scene = Scene::new(&alone);
        let all = 0..alone.parts.len();
        let stands = all.clone().map(|n| scene.stand(n).map(point)).collect();
        let feet = all.filter_map(|n| {
            Some(Foot {
                body: scene.foot(n)?,
                is_loose: alone.parts.get(n)?.is_loose(),
            })
        });
        let feet: Vec<Foot> = feet.collect();
        let plugged: Vec<Terminal> = plugged(&copied).concat();
        let from = if plugged.is_empty() {
            let low = feet.iter().map(|foot| foot.body.min);
            let high = feet.iter().map(|foot| foot.body.max);
            let (low, high) = (low.reduce(Vec3::min), high.reduce(Vec3::max));
            let both = low.zip(high).map(|(low, high)| (low + high) / 2.0);
            both.unwrap_or(Vec3::ZERO).with_y(0.0)
        } else {
            let on_board = plugged.iter().all(|leg| leg.is_on_board());
            middle(on, &plugged).with_y(if on_board { PINS } else { TOP })
        };
        Self {
            copied,
            stands,
            feet,
            from,
            by: None,
            laid: None,
            pressed: false,
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.copied.parts().len()
    }

    /// The first of them, to be shown while they are over no bench.
    fn first(&self) -> Option<Kind> {
        self.copied.parts().first().map(|part| part.kind)
    }

    /// Whether there is no bench under the hand.
    pub(crate) fn is_away(&self) -> bool {
        self.laid.is_none()
    }

    /// Why they cannot be put down where they are held.
    pub(crate) fn refused(&self) -> Option<&'static str> {
        self.laid.as_ref()?.refused
    }

    /// The same in hand, with the place they go looked for again.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn again(mut self: Box<Self>) -> Box<Self> {
        (self.by, self.laid) = (None, None);
        self
    }

    /// Puts them on the bench with the legs of what was plugged in these
    /// holes, `by` that far from where it was. What stands on the desk goes
    /// as far, or to the nearest free place.
    fn lay(&self, project: &Project, scene: &Scene, to: Shift) -> Laid {
        let mut holes = to.legs.into_iter();
        let legs = self.copied.parts().iter().map(|part| {
            // What lies on the desk is given legs of its own.
            let is_plugged = !part.is_loose();
            is_plugged.then(|| holes.next()).flatten()
        });
        let legs: Vec<Vec<Terminal>> = legs.map(Option::unwrap_or_default).collect();
        let pasted = project.paste(&self.copied, &legs);
        let refused = pasted.refused.map(reason).or_else(|| {
            let mut own = pasted.parts.iter();
            own.find_map(|n| {
                let part = pasted.project.parts.get(*n)?;
                if part.is_loose() || part.kind.stands_apart() {
                    return None;
                }
                in_the_way(project, scene, part.kind, &part.legs, &[])
            })
        });
        let mut laid = Laid::of(pasted, refused);
        let mut beside = scene.standing(None);
        for (n, stood) in laid.parts.iter().zip(&self.stands) {
            let (Some(part), Some(stood)) = (laid.project.parts.get_mut(*n), stood) else {
                continue;
            };
            let want = *stood + to.by;
            let found = stand_near(part.kind, part.is_loose(), part.turn, want, &beside);
            if let Some((at, body)) = found {
                part.stand = Some(stand_of(at));
                beside.push(body);
            }
        }
        laid
    }

    /// Lays them on the desk, when nothing of them is plugged in: as near as
    /// there is room to `want` from where they were.
    fn lie(&self, project: &Project, scene: &Scene, want: Vec3) -> Laid {
        let by = slide(&self.feet, want, &scene.standing(None));
        let refused = by.is_none().then(no_room_there);
        let mut laid = Laid::of(project.paste(&self.copied, &[]), refused);
        for (n, stood) in laid.parts.iter().zip(&self.stands) {
            if let (Some(part), Some(stood)) = (laid.project.parts.get_mut(*n), stood) {
                part.stand = Some(stand_of(*stood + by.unwrap_or(want)));
            }
        }
        laid
    }

    /// The bench with them where a hand has them, that far from where they
    /// were.
    fn held(&self, project: &Project, scene: &Scene, want: Vec3) -> Laid {
        let legs = plugged(&self.copied);
        if legs.is_empty() {
            return self.lie(project, scene, want);
        }
        let has_breadboard = project.breadboard;
        let is_over =
            has_breadboard && is_over_breadboard(middle(project.board, &legs.concat()) + want);
        let shift = shift_to(&legs, want, project);
        let shift = shift.filter(|shift| is_over || shift.by.distance(want) < PULL);
        if let Some(shift) = shift {
            return self.lay(project, scene, shift);
        }
        let mut holes = legs.iter().flatten().filter(|leg| !leg.is_on_board());
        let why = if !has_breadboard && holes.next().is_some() {
            needs_a_breadboard()
        } else {
            they_go_in_holes()
        };
        let all = self.copied.parts().iter().map(|part| part.legs.clone());
        let all: Vec<_> = all.collect();
        let mut laid = Laid::of(project.paste(&self.copied, &all), Some(why));
        for (n, stood) in laid.parts.iter().zip(&self.stands) {
            if let Some(part) = laid.project.parts.get_mut(*n) {
                part.stand = stood.map(stand_of);
            }
        }
        laid.off = want;
        laid
    }

    /// The bench with them beside the parts they are of, in the nearest place
    /// where all of them fit and join nothing that is there but the rails.
    /// `None` when there is no such place.
    pub(crate) fn beside(&self, project: &Project, scene: &Scene) -> Option<Laid> {
        let legs = plugged(&self.copied);
        let stays = |laid: &Laid| laid.refused.is_none();
        if legs.is_empty() {
            return Some(self.lie(project, scene, Vec3::ZERO)).filter(stays);
        }
        let ends = project.wires.iter().flat_map(|wire| [wire.from, wire.to]);
        let used = project.parts.iter().flat_map(Part::holes);
        let used: HashSet<Terminal> = used.chain(ends).collect();
        let is_free = |leg: &Terminal| {
            let is_rail = matches!(leg, Terminal::Rail { .. });
            is_rail || !used.iter().any(|end| end.is_joined_to(*leg))
        };
        shifts(&legs, project)
            .into_iter()
            .filter(|shift| {
                let parts = self.copied.parts().iter().filter(|part| !part.is_loose());
                let mut parts = parts.zip(&shift.legs);
                parts.all(|(part, legs)| part.kind.holes(legs).iter().all(is_free))
            })
            .map(|shift| self.lay(project, scene, shift))
            .find(stays)
    }
}

/// The legs of each part of a copy that is plugged in something.
fn plugged(copied: &Copied) -> Vec<Vec<Terminal>> {
    let parts = copied.parts().iter().filter(|part| !part.is_loose());
    parts.map(|part| part.legs.clone()).collect()
}

impl Laid {
    fn of(pasted: Pasted, refused: Option<&'static str>) -> Self {
        Self {
            project: pasted.project,
            parts: pasted.parts,
            wires: pasted.wires,
            refused,
            off: Vec3::ZERO,
        }
    }

    /// The copies, as they show over the bench.
    fn ghost(&self, paths: &Paths) -> Ghost {
        let parts = self.parts.iter();
        let held = parts.filter_map(|n| self.project.parts.get(*n).cloned());
        let held: Vec<Part> = held.collect();
        let wires = self.wires.iter().filter_map(|n| {
            let wire = self.project.wires.get(*n)?;
            Some(([wire.from, wire.to], shown_color(wire, paths)))
        });
        let wires: Vec<_> = wires.collect();
        let fits = self.refused.is_none();
        Ghost::together(&held, &wires, self.off, fits, &self.project)
    }
}

impl App {
    /// These parts of the bench as a copy, with the wires among them.
    fn copied_from(&self, parts: &[usize]) -> Option<Copied> {
        let scene = &self.sim.scene;
        self.sim
            .opened
            .project
            .copied(parts, |part| scene.stand(part))
    }

    /// Puts these parts on the clipboard, and keeps them for the button that
    /// pastes. Answers how many they are.
    fn put_on_clipboard(&mut self, ctx: &Context, parts: &[usize]) -> Option<usize> {
        let copied = self.copied_from(parts)?;
        let text = copied.write().ok()?;
        ctx.copy_text(text);
        let count = copied.parts().len();
        self.copied = Some(copied);
        Some(count)
    }

    pub(crate) fn copy_parts(&mut self, ctx: &Context) {
        let parts = self.selection();
        if let Some(count) = self.put_on_clipboard(ctx, &parts) {
            let done = if count == 1 {
                tr("copied", "copiado")
            } else {
                tr("copied", "copiados")
            };
            self.tell_where_to_paste(count, done);
        }
    }

    /// Copies what is selected and takes it off the bench, all but what is
    /// locked.
    pub(crate) fn cut_parts(&mut self, ctx: &Context) {
        let selected = self.selection();
        let open = selected.iter().copied().filter(|n| !self.is_locked(*n));
        let open: Vec<usize> = open.collect();
        let count = self.put_on_clipboard(ctx, &open);
        // It says so itself when something stays.
        self.remove_selected();
        if let Some(count) = count.filter(|count| *count == selected.len()) {
            let done = if count == 1 {
                tr("cut", "recortado")
            } else {
                tr("cut", "recortados")
            };
            self.tell_where_to_paste(count, done);
        }
    }

    fn tell_where_to_paste(&mut self, count: usize, done: &str) {
        let place = tr(
            "Paste here or in another project.",
            "Cole aqui ou em outro projeto.",
        );
        self.tell(&format!("{} {done}. {place}", parts_told(count)));
    }

    /// Takes in hand the parts that a text from the clipboard has. Any other
    /// text does nothing.
    fn paste_text(&mut self, text: &str) {
        let Some(copied) = Copied::read(text) else {
            self.tell(not_parts());
            return;
        };
        self.copied = Some(copied.clone());
        self.hold_copies(Copies::new(copied, self.sim.opened.project.board));
    }

    /// Takes in hand what was copied last, with no clipboard to ask.
    pub(crate) fn paste_parts(&mut self) {
        if let Some(copied) = self.copied.clone() {
            self.hold_copies(Copies::new(copied, self.sim.opened.project.board));
        }
    }

    fn hold_copies(&mut self, copies: Copies) {
        self.asked = None;
        self.group.parts.clear();
        self.said = None;
        self.carry = Some(Carry::Copies(Box::new(copies)));
    }

    /// Puts a copy of what is selected beside it, or in hand when there is no
    /// room there.
    pub(crate) fn duplicate_parts(&mut self) {
        let Some(copied) = self.copied_from(&self.selection()) else {
            return;
        };
        let copies = Copies::new(copied, self.sim.opened.project.board);
        let laid = copies.beside(&self.sim.opened.project, &self.sim.scene);
        if let Some(laid) = laid {
            self.put_copies(laid);
        } else {
            self.hold_copies(copies);
            self.tell(nothing_beside());
        }
    }

    /// Leaves copies on the bench, in one step to take back, and selects
    /// them.
    fn put_copies(&mut self, laid: Laid) {
        let count = laid.project.parts.len();
        self.swap(laid.project);
        if self.sim.opened.project.parts.len() == count {
            self.select(laid.parts);
            self.fresh = true;
        }
    }

    /// What the keys of the clipboard do. A browser and a desktop each tell of
    /// them in their own way, and not as keys.
    pub(crate) fn clipboard_keys(&mut self, ctx: &Context) {
        let (mut copies, mut cuts, mut pasted) = (false, false, None);
        ctx.input(|i| {
            for event in &i.events {
                match event {
                    Event::Copy => copies = true,
                    Event::Cut => cuts = true,
                    Event::Paste(text) => pasted = Some(text.clone()),
                    _ => {}
                }
            }
        });
        // Words that are selected in a panel are what is copied then.
        let words = ctx.plugin_opt::<LabelSelectionState>();
        let has_words = words.is_some_and(|words| words.lock().has_selection());
        if let Some(text) = pasted {
            self.paste_text(&text);
        } else if cuts && !has_words {
            self.cut_parts(ctx);
        } else if copies && !has_words {
            self.copy_parts(ctx);
        }
    }

    /// Follows the pointer with copies, until a click or a tap puts them down
    /// where they fit.
    pub(crate) fn carrying_copies(
        &mut self,
        ui: &Ui,
        mut copies: Box<Copies>,
        ray: impl Fn(Pos2) -> Ray,
    ) {
        let (pointer, pressed, released) = ui.input(|i| {
            let pointer = &i.pointer;
            (
                // A finger that lifts is nowhere any more: where it was.
                pointer.latest_pos().or(pointer.interact_pos()),
                pointer.primary_pressed(),
                pointer.primary_released(),
            )
        });
        let (two, gives_up) = ui.input(|i| {
            let away = i.pointer.secondary_pressed() || i.key_pressed(Key::Escape);
            (i.multi_touch().is_some(), away)
        });
        if gives_up {
            self.renderer.set_ghost(&self.gpu.device, None);
            return;
        }
        let over = pointer.filter(|at| !self.is_covered(*at));
        let there = over.and_then(|at| at_height(&ray(at), copies.from.y));
        let by = there.map(|at| (at - copies.from).with_y(0.0));
        // With no pointer at all they stay where a finger left them.
        if pointer.is_some() && by != copies.by {
            copies.by = by;
            let opened = &self.sim.opened;
            let laid = by.map(|by| copies.held(&opened.project, &self.sim.scene, by));
            if laid != copies.laid {
                let ghost = laid.as_ref().map(|laid| laid.ghost(&self.sim.paths));
                self.renderer.set_ghost(&self.gpu.device, ghost.as_ref());
                copies.laid = laid;
            }
        }
        // Two fingers move the bench under them.
        copies.pressed = (copies.pressed || pressed && over.is_some()) && !two;
        let lands = released && std::mem::take(&mut copies.pressed) && over.is_some();
        if lands && copies.refused().is_none() && copies.laid.is_some() {
            self.renderer.set_ghost(&self.gpu.device, None);
            self.put = true;
            if let Some(laid) = copies.laid {
                self.put_copies(laid);
            }
            return;
        }
        // Where they do not fit they stay in hand, for another place.
        self.carry = Some(Carry::Copies(copies));
    }

    /// Copies under a pointer that is over a panel: how many they are. The bar
    /// of who touches says it already, and nothing is to be over its button.
    pub(crate) fn copies_in_hand(&self, ui: &Ui, painter: &Painter, at: Pos2, copies: &Copies) {
        ui.set_cursor_icon(CursorIcon::Grabbing);
        if copies.is_away()
            && !self.has_copies_by_touch(ui)
            && let Some(kind) = copies.first()
        {
            self.held_badge(ui, painter, at, kind, copies.count());
        }
    }

    /// Whether copies are in the hand of who has no Escape to press.
    pub(crate) fn has_copies_by_touch(&self, ui: &Ui) -> bool {
        matches!(self.carry, Some(Carry::Copies(_))) && ui.input(InputState::has_touch_screen)
    }

    /// The bar over the bench while a finger is to say where copies go.
    pub(crate) fn copies_bar(&mut self, ui: &mut Ui, glass: Glass) {
        let Some(Carry::Copies(copies)) = &self.carry else {
            return;
        };
        let t = theme::of(ui);
        let text = parts_told(copies.count());
        glass.panel(ui, 14, Margin::symmetric(10, 4), |ui| {
            ui.horizontal(|ui| {
                ui.set_height(TOUCH);
                ui.spacing_mut().item_spacing.x = 14.0;
                let text = RichText::new(text).font(theme::bold(12.5)).color(t.ink);
                ui.add(Label::new(text).selectable(false));
                if theme::main_word(ui, tr("Cancel", "Cancelar")).clicked() {
                    self.carry = None;
                    self.renderer.set_ghost(&self.gpu.device, None);
                }
            });
        });
    }

    /// The buttons of the inspector for what is selected: a copy beside it,
    /// and the clipboard.
    pub(crate) fn copy_buttons(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let is_touched = ui.input(InputState::has_touch_screen);
        let (tall, side) = if is_touched {
            (theme::FINGER, theme::FINGER)
        } else {
            (28.0, 28.0)
        };
        ui.add_space(5.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let name = tr("Duplicate", "Duplicar");
            let key = tr("Keys Ctrl+D", "Teclas Ctrl+D");
            let button = theme::button_as_tall(ui, tall, name, t.ink, one_more);
            if button.on_hover_text(key).clicked() {
                self.duplicate_parts();
            }
            let name = tr("Copy (Ctrl+C)", "Copiar (Ctrl+C)");
            if theme::drawn_button_of(ui, side, name, false, sheets).clicked() {
                self.copy_parts(ui.ctx());
            }
            // On a phone nothing shows once they are gone, not even what
            // pastes them.
            if self.whole_rect.width() >= NARROW {
                let selected = self.selection();
                let all_locked = selected.iter().all(|n| self.is_locked(*n));
                ui.add_enabled_ui(!all_locked, |ui| {
                    let name = tr("Cut (Ctrl+X)", "Recortar (Ctrl+X)");
                    if theme::drawn_button_of(ui, side, name, false, scissors).clicked() {
                        self.cut_parts(ui.ctx());
                    }
                });
            }
            ui.add_enabled_ui(self.copied.is_some(), |ui| {
                let name = tr("Paste (Ctrl+V)", "Colar (Ctrl+V)");
                if theme::drawn_button_of(ui, side, name, false, clipboard).clicked() {
                    self.paste_parts();
                }
            });
            // Of one part, and in this row: under it they would be out of
            // sight on a phone.
            if self.several().is_empty() {
                self.names_button(ui, side);
                self.note_button(ui, side);
            }
        });
    }

    /// The same for the bar of who selects with a finger.
    pub(crate) fn duplicate_button(&mut self, ui: &mut Ui) {
        let name = tr("Duplicate", "Duplicar");
        let button = theme::drawn_button_of(ui, TOUCH, name, false, one_more);
        let key = tr("Keys Ctrl+D", "Teclas Ctrl+D");
        if button.on_hover_text(key).clicked() {
            self.duplicate_parts();
        }
    }

    /// What pastes when nothing is selected, under the measurements.
    pub(crate) fn paste_button(&mut self, ui: &mut Ui) {
        let Some(count) = self.copied.as_ref().map(|copied| copied.parts().len()) else {
            return;
        };
        let t = theme::of(ui);
        ui.add_space(8.0);
        let name = format!("{} {}", tr("Paste", "Colar"), parts_told(count));
        let button = theme::button_with(ui, &name, t.ink, clipboard);
        let key = tr("Keys Ctrl+V", "Teclas Ctrl+V");
        if button.on_hover_text(key).clicked() {
            self.paste_parts();
        }
    }

    #[cfg(test)]
    pub(crate) fn copies(&self) -> Option<&Copies> {
        match &self.carry {
            Some(Carry::Copies(copies)) => Some(copies),
            _ => None,
        }
    }
}

/// The corner of a sheet that shows behind another one.
fn behind(painter: &Painter, middle: Pos2, stroke: Stroke) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let line = vec![at(-3.0, -6.0), at(6.0, -6.0), at(6.0, 3.0)];
    painter.add(egui::Shape::line(line, stroke));
}

/// Two sheets, one behind the other.
pub(crate) fn sheets(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.4, ink);
    behind(painter, middle, stroke);
    let front = Rect::from_min_max(middle + vec2(-6.0, -3.0), middle + vec2(3.0, 6.0));
    painter.rect_stroke(front, 1.5, stroke, StrokeKind::Middle);
}

/// The same, with a plus on the one in front.
pub(crate) fn one_more(painter: &Painter, middle: Pos2, ink: Color32) {
    sheets(painter, middle, ink);
    let stroke = Stroke::new(1.4, ink);
    let cross = middle + vec2(-1.5, 1.5);
    for arm in [vec2(2.4, 0.0), vec2(0.0, 2.4)] {
        painter.line_segment([cross - arm, cross + arm], stroke);
    }
}

pub(crate) fn scissors(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.4, ink);
    for side in [-1.0, 1.0] {
        painter.circle_stroke(at(3.6 * side, 4.6), 2.2, stroke);
        painter.line_segment([at(2.4 * side, 2.8), at(-3.4 * side, -6.6)], stroke);
    }
}

pub(crate) fn clipboard(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.4, ink);
    let board = Rect::from_min_max(at(-5.0, -5.4), at(5.0, 6.6));
    painter.rect_stroke(board, 1.5, stroke, StrokeKind::Middle);
    let clip = Rect::from_min_max(at(-2.6, -7.0), at(2.6, -3.8));
    painter.rect_filled(clip, 1.0, ink);
    for down in [0.0, 3.0] {
        painter.line_segment([at(-2.4, down), at(2.4, down)], stroke);
    }
}

#[cfg(test)]
pub(crate) mod tests;
