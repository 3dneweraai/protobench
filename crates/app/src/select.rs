//! What is selected when it is more than one part, what a part is called, and
//! which parts are locked where they are.

use eframe::egui::{
    self, Align, Key, Label, Layout, Modifiers, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, Vec2, text::CCursorRange, vec2,
};
use protobench_project::{NAME_LIMIT, Part, Project};
use protobench_view::Thing;

use crate::{
    app::{App, NARROW},
    feature::{Action, Feature, Heard, Section, Sign},
    files::one_line,
    keys::hands_free,
    library, panels, sides,
    text::{describe, tr},
    theme::{self, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("select").actions(ACTIONS);

const ACTIONS: &[Action] = &[
    Action::new(
        "rename",
        Section::Selected,
        ["Rename the part", "Renomear o componente"],
        "name call label nome nomear apelido selected selecionado",
        Sign::Drawn(pencil),
        |app, _| {
            app.clear_the_bench();
            if let [part] = app.selection()[..] {
                app.start_naming(part);
            }
        },
    )
    .key(Modifiers::NONE, Key::F2)
    .unless(|app| one_part(app).err())
    .at(20)
    .when(hands_free)
    .suggested(10),
    Action::new(
        "lock",
        Section::Selected,
        ["Lock in place", "Travar no lugar"],
        "unlock padlock fix destravar cadeado prender fixar selected selecionado",
        Sign::Drawn(|painter, at, ink| theme::padlock(painter, at, ink, 14.0, true)),
        |app, _| app.toggle_lock(),
    )
    .key(Modifiers::SHIFT, Key::L)
    .on(|app| {
        let parts = app.selection();
        !parts.is_empty() && parts.iter().all(|part| app.is_locked(*part))
    })
    .unless(|app| app.selection().is_empty().then(select_a_part))
    .at(60)
    .when(hands_free)
    .suggested(30),
    Action::new(
        "select nothing",
        Section::Selected,
        ["Select nothing", "Não selecionar nada"],
        "deselect clear unselect desmarcar limpar selecao",
        Sign::Icon(icon::CLOSE),
        |app, _| app.asked = None,
    )
    .key(Modifiers::NONE, Key::Escape)
    .unless(|app| {
        let none = || tr("Nothing is selected", "Não tem nada selecionado");
        app.asked.is_none().then(none)
    })
    .at(150)
    .heard(Heard::By("put away")),
];

pub(crate) fn select_a_part() -> &'static str {
    tr("Select a part first", "Selecione um componente antes")
}

/// The only part that is selected, or why there is none.
pub(crate) fn one_part(app: &App) -> Result<usize, &'static str> {
    match app.selection()[..] {
        [part] => Ok(part),
        [] => Err(select_a_part()),
        _ => Err(tr(
            "One part at a time: select only one",
            "Um componente por vez: selecione só um",
        )),
    }
}

/// Why what is selected cannot be turned.
pub(crate) fn no_turn(app: &App) -> Option<&'static str> {
    let part = match one_part(app) {
        Ok(part) => part,
        Err(why) => return Some(why),
    };
    if app.is_locked(part) {
        return Some(stays_there());
    }
    let parts = &app.sim.opened.project.parts;
    parts.get(part).and_then(sides::fixed)
}

/// Why no part of what is selected can leave its place.
pub(crate) fn no_move(app: &App) -> Option<&'static str> {
    let parts = app.selection();
    if parts.is_empty() {
        return Some(select_a_part());
    }
    let locked = parts.iter().all(|part| app.is_locked(*part));
    locked.then(|| App::kept_there(parts.len()))
}

/// How far the pointer goes before it is not a click any more.
pub(crate) const SHAKE: f32 = 7.0;

/// The parts selected together.
#[derive(Debug, Default)]
pub(crate) struct Group {
    /// In the order they were taken. The last one is also what is asked
    /// about: when it is not, they are together no more.
    pub(crate) parts: Vec<usize>,
    /// Where the pointer went down to draw a rectangle around some.
    pub(crate) frame: Option<Pos2>,
    /// Whether a tap adds a part or takes it out, and a finger on the empty
    /// bench draws that rectangle.
    pub(crate) choosing: bool,
    /// Since when a finger has been resting on a part.
    pub(crate) rests: Option<f64>,
    /// Whether that finger, still down, is the one that started choosing.
    pub(crate) began: bool,
}

/// A name being typed for a part.
#[derive(Debug)]
pub(crate) struct Naming {
    pub(crate) part: usize,
    text: String,
    /// It was only just asked for: the field takes the keyboard.
    fresh: bool,
}

/// What tells a locked part from the others, for whoever cannot see the
/// padlock.
pub(crate) fn locked_word() -> &'static str {
    tr("Locked", "Travado")
}

/// Why a locked part is not moved.
pub(crate) fn stays_there() -> &'static str {
    tr(
        "This part is locked. Unlock it to move it.",
        "Este componente está travado. Destrave pra mover.",
    )
}

impl App {
    /// The parts that are selected, when they are more than one.
    pub(crate) fn several(&self) -> &[usize] {
        let parts = &self.group.parts;
        match self.asked {
            Some(Thing::Part(last)) if parts.len() > 1 && parts.last() == Some(&last) => parts,
            _ => &[],
        }
    }

    /// The parts that are selected, be they one or more.
    pub(crate) fn selection(&self) -> Vec<usize> {
        match self.asked {
            Some(Thing::Part(one)) if self.several().is_empty() => vec![one],
            _ => self.several().to_vec(),
        }
    }

    /// Selects these parts and nothing else.
    pub(crate) fn select(&mut self, parts: Vec<usize>) {
        self.asked = parts.last().copied().map(Thing::Part);
        self.chosen = parts.last().copied().unwrap_or(self.chosen);
        self.fresh = false;
        self.group.parts = if parts.len() > 1 { parts } else { Vec::new() };
    }

    /// Adds a part to what is selected, or takes it out.
    pub(crate) fn toggle_selected(&mut self, part: usize) {
        let mut parts = self.selection();
        let before = parts.len();
        parts.retain(|other| *other != part);
        if parts.len() == before {
            parts.push(part);
        }
        self.select(parts);
    }

    /// The rectangle that is drawn over the bench with Ctrl held, or Command
    /// on a Mac: the parts whose middle is in it join what is selected.
    pub(crate) fn framing(&mut self, ui: &Ui) {
        let Some(from) = self.group.frame else {
            return;
        };
        let (at, down, leaves) = ui.input(|i| {
            let pointer = &i.pointer;
            let at = pointer.latest_pos().or(pointer.interact_pos());
            (at, pointer.primary_down(), i.key_pressed(Key::Escape))
        });
        let Some(at) = at.filter(|_| !leaves) else {
            self.group.frame = None;
            return;
        };
        let frame = Rect::from_two_pos(from, at);
        let is_drawn = from.distance(at) > SHAKE;
        if is_drawn {
            let t = theme::of(ui);
            let edge = Stroke::new(1.4, t.accent);
            let fill = t.accent.gamma_multiply(0.14);
            ui.painter()
                .rect(frame, 4.0, fill, edge, StrokeKind::Inside);
        }
        if down {
            return;
        }
        self.group.frame = None;
        if !is_drawn {
            return;
        }
        let project = self.projection(ui.max_rect());
        let mut parts = self.selection();
        for (n, body) in self.sim.scene.bodies.iter().enumerate() {
            let middle = project((body.min + body.max) / 2.0);
            let is_in = middle.is_some_and(|(at, _)| frame.contains(at));
            if is_in && !parts.contains(&n) {
                parts.push(n);
            }
        }
        if !parts.is_empty() {
            self.select(parts);
        }
    }

    /// Whether a part stays where it is.
    pub(crate) fn is_locked(&self, part: usize) -> bool {
        let part = self.sim.opened.project.parts.get(part);
        part.is_some_and(|part| part.locked)
    }

    /// Changes what a part is called, whether it is locked, or a note. All goes on
    /// from where it is, and what is in hand stays there.
    pub(crate) fn mark(&mut self, change: impl FnOnce(&mut Project)) {
        let hand = (self.held, self.grabbed, self.carry.clone());
        self.change(change);
        (self.held, self.grabbed, self.carry) = hand;
    }

    /// Locks parts where they are, or unlocks them, in one step to take back.
    pub(crate) fn lock(&mut self, parts: &[usize], locked: bool) {
        // One that found a place by itself has it for good from here on:
        // another one that comes near does not take it.
        let stands: Vec<_> = parts.iter().map(|n| self.sim.scene.stand(*n)).collect();
        self.mark(|project| {
            for (n, stand) in parts.iter().zip(stands) {
                let Some(part) = project.parts.get_mut(*n) else {
                    continue;
                };
                part.locked = locked;
                if locked {
                    part.stand = part.stand.or(stand);
                }
            }
        });
    }

    /// Locks what is selected, or unlocks it when all of it is locked.
    pub(crate) fn toggle_lock(&mut self) {
        let parts = self.selection();
        let all = parts.iter().all(|n| self.is_locked(*n));
        if !parts.is_empty() {
            self.lock(&parts, !all);
        }
    }

    /// Takes away the parts that are selected, and leaves the locked ones.
    pub(crate) fn remove_selected(&mut self) {
        let (locked, mut open): (Vec<usize>, Vec<usize>) = self
            .selection()
            .into_iter()
            .partition(|n| self.is_locked(*n));
        if open.is_empty() {
            if !locked.is_empty() {
                self.tell(Self::kept_there(locked.len()));
            }
            return;
        }
        // From the last one, so that the others are still where they were.
        open.sort_unstable();
        let gone = open.clone();
        self.change(|project| {
            for n in open.into_iter().rev() {
                project.remove_part(n);
            }
        });
        let left = |n: usize| n - gone.iter().filter(|other| **other < n).count();
        self.select(locked.iter().copied().map(left).collect());
        if !locked.is_empty() {
            self.tell(tr(
                "What is locked stays. Unlock it to remove it.",
                "O que está travado fica. Destrave pra apagar.",
            ));
        }
    }

    /// Why this many parts, all of them locked, are not taken away.
    pub(crate) fn kept_there(count: usize) -> &'static str {
        if count == 1 {
            tr(
                "This part is locked. Unlock it to remove it.",
                "Este componente está travado. Destrave pra apagar.",
            )
        } else {
            tr(
                "These parts are locked. Unlock them to remove them.",
                "Estes componentes estão travados. Destrave pra apagar.",
            )
        }
    }

    /// Says that a part stays where it is, and selects it: what unlocks it is
    /// in the inspector.
    pub(crate) fn stays(&mut self, part: usize) {
        self.tell(stays_there());
        if !self.selection().contains(&part) {
            self.select(vec![part]);
            self.fresh = true;
        }
    }

    /// Starts typing what a part is called, in the place of its name in the
    /// inspector.
    pub(crate) fn start_naming(&mut self, part: usize) {
        let narrow = self.whole_rect.width() < NARROW;
        if narrow && self.files.open {
            // The files take the window: there is nowhere to type it.
            return;
        }
        let Some(what) = self.sim.opened.project.parts.get(part) else {
            return;
        };
        self.naming = Some(Naming {
            part,
            text: what.name.clone().unwrap_or_default(),
            fresh: true,
        });
        self.inspecting = true;
        // On a phone the list would be over it.
        self.listed &= !narrow;
    }

    /// Gives a part the name that was typed: none when it is empty, or when
    /// it is only its `id` again.
    pub(crate) fn name_part(&mut self, part: usize, typed: &str) {
        let short: String = typed.chars().take(NAME_LIMIT).collect();
        let name = Part::name_from(&short);
        self.mark(|project| {
            if let Some(part) = project.parts.get_mut(part) {
                part.name = name.filter(|name| *name != part.id);
            }
        });
    }

    /// A name that was being typed when something else was asked about is
    /// taken as it is.
    pub(crate) fn keep_naming(&mut self) {
        let part = self.naming.as_ref().map(|naming| naming.part);
        let still = self.several().is_empty() && self.asked == part.map(Thing::Part);
        if !still && let Some(naming) = self.naming.take() {
            self.name_part(naming.part, &naming.text);
        }
    }

    /// The field where the name of a part is typed. Enter keeps it, and so
    /// does a click anywhere else; Escape gives up.
    fn naming_field(&mut self, ui: &mut Ui, id: &str) {
        let t = theme::of(ui);
        let Some(naming) = &mut self.naming else {
            return;
        };
        let at = egui::Id::unique("the name of a part");
        let field = egui::TextEdit::singleline(&mut naming.text)
            .id(at)
            .char_limit(NAME_LIMIT)
            .hint_text(RichText::new(id).color(t.ink_faint))
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(8, 5));
        let field = ui.add(field);
        let label = tr("Name of the part", "Nome do componente");
        field.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, label));
        if std::mem::take(&mut naming.fresh) {
            field.request_focus();
            field.scroll_to_me(None);
            // What is typed takes the place of what is there.
            let mut state = egui::TextEdit::load_state(ui.ctx(), at).unwrap_or_default();
            let all = CCursorRange::select_all_str(&naming.text);
            state.cursor.set_char_range(Some(all));
            egui::TextEdit::store_state(ui.ctx(), at, state);
            return;
        }
        if !field.lost_focus() {
            return;
        }
        let gives_up = ui.input(|i| i.key_pressed(Key::Escape));
        if let Some(naming) = self.naming.take().filter(|_| !gives_up) {
            self.name_part(naming.part, &naming.text);
        }
    }

    /// What a part is called, at the top of the inspector: a double click on
    /// it, or F2, and it is typed right there. `whole` is what is said of one
    /// with no name of its own.
    pub(crate) fn part_heading(&mut self, ui: &mut Ui, part: usize, whole: &str) {
        let t = theme::of(ui);
        let Some(what) = self.sim.opened.project.parts.get(part) else {
            return;
        };
        let (id, name, locked) = (what.id.clone(), what.name.clone(), what.locked);
        let under = format!("{id} · {}", describe(what.kind));
        let is_naming = self.naming.as_ref().is_some_and(|n| n.part == part);
        let title = |text: &str| {
            let text = RichText::new(text).font(theme::bold(14.0)).color(t.ink);
            let label = Label::new(text).selectable(false);
            label.sense(Sense::click())
        };
        let small = |text: String| {
            let text = RichText::new(text).font(theme::regular(11.5));
            Label::new(text.color(t.ink_dim)).truncate()
        };
        let size = vec2(ui.available_width(), 44.0);
        let mut starts = false;
        ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
            ui.set_width(size.x);
            ui.spacing_mut().item_spacing.y = 2.0;
            if is_naming {
                self.naming_field(ui, &id);
                ui.add(small(under));
            } else if let Some(name) = &name {
                starts = ui.add(title(name).truncate()).double_clicked();
                ui.add(small(under));
            } else {
                starts = ui.add(title(whole).wrap()).double_clicked();
            }
            if locked {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let (at, _) = ui.allocate_exact_size(vec2(9.0, 13.0), Sense::hover());
                    theme::padlock(ui.painter(), at.center(), t.accent, 11.0, true);
                    let text = RichText::new(locked_word()).font(theme::medium(11.5));
                    ui.add(Label::new(text.color(t.ink_dim)));
                });
            }
        });
        if starts {
            self.start_naming(part);
        }
    }

    /// The button that locks what is selected, or unlocks it.
    pub(crate) fn lock_button(&mut self, ui: &mut Ui, locked: bool) {
        let name = if locked {
            tr("Unlock (Shift+L)", "Destravar (Shift+L)")
        } else {
            tr("Lock in place (Shift+L)", "Travar no lugar (Shift+L)")
        };
        let draw = |painter: &egui::Painter, middle, ink| {
            theme::padlock(painter, middle, ink, 14.0, locked);
        };
        if theme::drawn_button(ui, name, locked, draw).clicked() {
            self.toggle_lock();
        }
    }

    /// The button that starts typing a name.
    pub(crate) fn name_button(&mut self, ui: &mut Ui, part: usize) {
        let name = tr("Rename (F2)", "Renomear (F2)");
        if theme::drawn_button(ui, name, false, pencil).clicked() {
            self.start_naming(part);
        }
    }

    /// The inspector when several parts are selected: which ones they are,
    /// and what can be done to all of them.
    pub(crate) fn selected_together(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let parts = self.several().to_vec();
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false).clicked() {
                    self.asked = None;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let title = format!(
                        "{} {}",
                        parts.len(),
                        tr("parts selected", "componentes selecionados")
                    );
                    let title = RichText::new(title).font(theme::bold(14.0));
                    ui.add(Label::new(title.color(t.ink)).wrap());
                });
            });
        });
        ui.add_space(4.0);
        let mut only = None;
        egui::ScrollArea::vertical()
            .id_salt("selected parts")
            .max_height(5.5 * 38.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for n in &parts {
                    if self.together_row(ui, *n).clicked() {
                        only = Some(*n);
                    }
                }
            });
        theme::rule(ui);
        let locked = parts.iter().filter(|n| self.is_locked(**n)).count();
        let all = locked == parts.len();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let name = if all {
                tr("Unlock", "Destravar")
            } else {
                tr("Lock", "Travar")
            };
            let button = theme::button_with(ui, name, t.ink, |painter, middle, ink| {
                theme::padlock(painter, middle, ink, 13.0, !all);
            });
            let key = tr("Keys Shift+L", "Teclas Shift+L");
            if button.on_hover_text(key).clicked() {
                self.toggle_lock();
            }
            ui.add_enabled_ui(!all, |ui| {
                let remove = theme::button(ui, icon::TRASH, tr("Remove", "Apagar"), t.danger);
                let remove = remove
                    .on_hover_text(tr("Key Delete", "Tecla Delete"))
                    .on_disabled_hover_text(Self::kept_there(parts.len()));
                if remove.clicked() {
                    self.remove_selected();
                }
            });
        });
        self.copy_buttons(ui);
        ui.add_space(6.0);
        let hint = tr(
            "Drag one of them, or use the arrow keys, and all of them move. Shift+click adds a \
             part or takes it out.",
            "Arraste um deles, ou use as setas, e todos se movem. Shift+clique põe ou tira um \
             componente.",
        );
        // Who has a finger on the bench has the bar, and no Shift.
        if !self.group.choosing {
            ui.label(RichText::new(hint).small().color(t.ink_dim));
        }
        if let Some(only) = only {
            self.select(vec![only]);
        }
    }

    /// One of the parts selected together.
    fn together_row(&self, ui: &mut Ui, n: usize) -> egui::Response {
        let t = theme::of(ui);
        let size = vec2(ui.available_width(), 36.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let Some(part) = self.sim.opened.project.parts.get(n) else {
            return response;
        };
        if response.hovered() {
            ui.painter().rect_filled(rect, 9.0, t.raised);
        }
        let picture = self.portraits[library::picture_of(part.kind)];
        let at = Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), Vec2::splat(30.0));
        panels::portrait(ui.painter(), picture, at, egui::Color32::WHITE);
        let left = rect.left() + 40.0;
        let right = rect.right() - if part.locked { 26.0 } else { 8.0 };
        let wide = right - left;
        let title = one_line(ui, part.called(), theme::medium(13.0), t.ink, wide);
        let about = if part.name.is_some() {
            format!("{} · {}", part.id, describe(part.kind))
        } else {
            describe(part.kind)
        };
        let about = one_line(ui, &about, theme::regular(11.0), t.ink_dim, wide);
        let middle = rect.center().y;
        let high = title.size().y;
        let painter = ui.painter();
        painter.galley(Pos2::new(left, middle - high), title, t.ink);
        painter.galley(Pos2::new(left, middle + 1.0), about, t.ink_dim);
        if part.locked {
            let at = rect.right_center() - vec2(14.0, 0.0);
            theme::padlock(painter, at, t.ink_dim, 12.0, true);
        }
        let name = row_name(part);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        response
    }
}

/// What a row that stands for a part is called: by its name and its `id`.
pub(crate) fn row_name(part: &Part) -> String {
    match &part.name {
        Some(name) => format!("{name} · {}", part.id),
        None => part.id.clone(),
    }
}

/// A pencil, around a point.
pub(crate) fn pencil(painter: &egui::Painter, middle: Pos2, ink: egui::Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.5, ink);
    let body = vec![
        at(-6.0, 6.0),
        at(-5.2, 2.4),
        at(3.0, -5.8),
        at(5.8, -3.0),
        at(-2.4, 5.2),
    ];
    painter.add(egui::Shape::closed_line(body, stroke));
    painter.line_segment([at(0.8, -3.6), at(3.6, -0.8)], stroke);
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, Modifiers, PointerButton, Theme};
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::app::tests::{at, drag, picture, place, window};

    const WIDE: Vec2 = vec2(1360.0, 860.0);
    /// The resistor, the light and the button of the first project.
    const RESISTOR: usize = 0;
    const LIGHT: usize = 1;
    const BUTTON: usize = 2;

    type Window = Harness<'static, App>;

    fn part(harness: &Window, n: usize) -> &Part {
        &harness.state().sim.opened.project.parts[n]
    }

    /// Clicks once, with those keys held, and waits for it not to be the
    /// first half of a double click.
    fn click(harness: &mut Window, at: Pos2, modifiers: Modifiers) {
        press(harness, at, modifiers);
        harness.event(button(at, false, modifiers));
        harness.run_steps(1);
        harness.event(Event::ModifiersChanged(Modifiers::NONE));
        harness.run_steps(24);
    }

    fn button(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        }
    }

    fn press(harness: &mut Window, at: Pos2, modifiers: Modifiers) {
        harness.event(Event::ModifiersChanged(modifiers));
        harness.event(Event::PointerMoved(at));
        harness.run_steps(1);
        harness.event(button(at, true, modifiers));
        harness.run_steps(1);
    }

    fn click_part(harness: &mut Window, n: usize, modifiers: Modifiers) {
        let at = place(harness, Thing::Part(n), WIDE);
        click(harness, at, modifiers);
    }

    fn undo(harness: &mut Window) {
        harness.get_by_label(tr("Undo", "Desfazer")).click();
        harness.run_steps(3);
    }

    fn shows(harness: &Window, label: &str) -> usize {
        harness.query_all_by_label(label).count()
    }

    /// Types in the field that has the keyboard, and presses that key.
    fn types(harness: &mut Window, text: &str, then: Key) {
        harness.event(Event::Text(text.to_owned()));
        harness.run_steps(2);
        harness.key_press(then);
        harness.run_steps(3);
    }

    #[test]
    fn what_is_done_to_a_part_is_found_by_its_words() {
        use crate::palette::tests::finds;
        finds(&[
            ("cadeado", "lock"),
            ("destravar", "lock"),
            ("unlock", "lock"),
            ("renomear", "rename"),
        ]);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_part_is_given_a_name_and_it_leads_everywhere() {
        let mut harness = window(WIDE, Theme::Light);
        harness.run_steps(6);
        click_part(&mut harness, LIGHT, Modifiers::NONE);
        let seconds = harness.state().sim.seconds();
        harness.key_press(Key::F2);
        harness.run_steps(3);
        assert_eq!(
            shows(&harness, tr("Name of the part", "Nome do componente")),
            1
        );
        types(&mut harness, "  Porch   light ", Key::Enter);
        assert_eq!(part(&harness, LIGHT).name.as_deref(), Some("Porch light"));
        assert_eq!(part(&harness, LIGHT).id, "D1");
        // It is only called something else: it did not start over.
        assert!(harness.state().sim.seconds() > seconds);
        // At the top of the inspector, and on its tag over the bench.
        assert_eq!(harness.state().asked, Some(Thing::Part(LIGHT)));
        assert_eq!(shows(&harness, "Porch light"), 2);
        picture(&mut harness, "name-inspector-day.png");

        // Escape gives up what was typed, and leaves it selected.
        harness.key_press(Key::F2);
        harness.run_steps(3);
        types(&mut harness, "Nope", Key::Escape);
        assert_eq!(part(&harness, LIGHT).name.as_deref(), Some("Porch light"));
        assert_eq!(harness.state().asked, Some(Thing::Part(LIGHT)));
        assert!(harness.state().naming.is_none());

        // Among the measurements, before what it is known by.
        harness.key_press(Key::Escape);
        harness.run_steps(3);
        assert_eq!(harness.state().asked, None);
        assert_eq!(shows(&harness, "Porch light · D1"), 1);
        assert_eq!(shows(&harness, "R1"), 1);
        assert_eq!(shows(&harness, "Porch light"), 1);

        // With nothing typed it has none again, and undo brings it back.
        click_part(&mut harness, LIGHT, Modifiers::NONE);
        harness.key_press(Key::F2);
        harness.run_steps(3);
        harness.key_press(Key::Backspace);
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(3);
        assert_eq!(part(&harness, LIGHT).name, None);
        undo(&mut harness);
        assert_eq!(part(&harness, LIGHT).name.as_deref(), Some("Porch light"));
        undo(&mut harness);
        assert_eq!(part(&harness, LIGHT).name, None);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_double_click_on_the_name_starts_typing_it_and_a_click_elsewhere_keeps_it() {
        let mut harness = window(WIDE, Theme::Dark);
        harness.run_steps(6);
        click_part(&mut harness, RESISTOR, Modifiers::NONE);
        let called = crate::explain::name(Thing::Part(RESISTOR), &harness.state().sim);
        let title = harness.get_by_label(&called).rect().left_center() + vec2(20.0, 0.0);
        for _ in 0..2 {
            press(&mut harness, title, Modifiers::NONE);
            harness.event(button(title, false, Modifiers::NONE));
            harness.run_steps(1);
        }
        harness.run_steps(3);
        assert!(harness.state().naming.is_some());
        harness.event(Event::Text("Limits the light".to_owned()));
        harness.run_steps(2);
        // On another part, which is then the one that is selected.
        click_part(&mut harness, LIGHT, Modifiers::NONE);
        assert_eq!(
            part(&harness, RESISTOR).name.as_deref(),
            Some("Limits the light")
        );
        assert_eq!(harness.state().asked, Some(Thing::Part(LIGHT)));
        assert_eq!(part(&harness, LIGHT).name, None);
        harness.key_press(Key::Escape);
        harness.run_steps(3);
        picture(&mut harness, "name-tag-night.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_long_name_leaves_no_panel() {
        let long = "W".repeat(NAME_LIMIT);
        for size in [WIDE, vec2(1000.0, 700.0), vec2(390.0, 760.0)] {
            let mut harness = window(size, Theme::Light);
            harness.run_steps(6);
            harness.state_mut().lock(&[LIGHT], true);
            harness.state_mut().name_part(LIGHT, &long);
            assert_eq!(part(&harness, LIGHT).name.as_deref(), Some(long.as_str()));
            for asked in [None, Some(Thing::Part(LIGHT))] {
                harness.state_mut().asked = asked;
                harness.run_steps(4);
                let row = format!("{long} · D1");
                let tag = format!("{long} · {}", locked_word());
                let mut seen = 0;
                for label in [long.as_str(), &row, &tag] {
                    for node in harness.query_all_by_label(label) {
                        let rect = node.rect();
                        assert!(rect.left() >= 0.0 && rect.right() <= size.x, "{rect:?}");
                        let panels = &harness.state().panels;
                        // The tag is on the bench, and the others in a panel.
                        let is_in = panels.iter().any(|panel| panel.contains_rect(rect));
                        assert!(is_in || label == tag, "{label}: {rect:?} in {panels:?}");
                        seen += 1;
                    }
                }
                assert!(seen > 0, "{size:?} {asked:?}");
                if size == WIDE && asked.is_some() {
                    picture(&mut harness, "name-long.png");
                }
            }
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn shift_and_a_click_select_two_and_one_click_locks_both() {
        let mut harness = window(WIDE, Theme::Dark);
        harness.run_steps(6);
        click_part(&mut harness, LIGHT, Modifiers::NONE);
        assert_eq!(harness.state().several(), [] as [usize; 0]);
        click_part(&mut harness, RESISTOR, Modifiers::SHIFT);
        assert_eq!(harness.state().several(), [LIGHT, RESISTOR]);
        let title = tr("2 parts selected", "2 componentes selecionados");
        assert_eq!(shows(&harness, title), 1);
        picture(&mut harness, "several-selected.png");

        let is_locked = |harness: &Window| [0, 1, 2].map(|n| part(harness, n).locked);
        harness.get_by_label(tr("Lock", "Travar")).click();
        harness.run_steps(3);
        assert_eq!(is_locked(&harness), [true, true, false]);
        assert_eq!(harness.state().several(), [LIGHT, RESISTOR]);
        // One step to take back, for both.
        undo(&mut harness);
        assert_eq!(is_locked(&harness), [false; 3]);
        harness.key_press_modifiers(Modifiers::SHIFT, Key::L);
        harness.run_steps(3);
        assert_eq!(is_locked(&harness), [true, true, false]);
        assert!(harness.state().shown.labels);

        // Another one is added with Command as well, without being pressed,
        // and Delete takes away only what is not locked.
        click_part(&mut harness, BUTTON, Modifiers::COMMAND);
        assert_eq!(harness.state().several(), [LIGHT, RESISTOR, BUTTON]);
        harness.key_press(Key::Delete);
        harness.run_steps(3);
        let parts = &harness.state().sim.opened.project.parts;
        let ids: Vec<&str> = parts.iter().map(|part| part.id.as_str()).collect();
        assert_eq!(ids, ["R1", "D1"]);
        assert_eq!(harness.state().several(), [LIGHT, RESISTOR]);
        assert!(harness.state().said.is_some());
        undo(&mut harness);
        assert_eq!(harness.state().sim.opened.project.parts.len(), 3);

        // Taken out again, one is left; and Escape leaves none.
        click_part(&mut harness, RESISTOR, Modifiers::NONE);
        click_part(&mut harness, LIGHT, Modifiers::SHIFT);
        click_part(&mut harness, RESISTOR, Modifiers::SHIFT);
        assert_eq!(harness.state().several(), [] as [usize; 0]);
        assert_eq!(harness.state().asked, Some(Thing::Part(LIGHT)));
        click_part(&mut harness, RESISTOR, Modifiers::SHIFT);
        harness.key_press(Key::Escape);
        harness.run_steps(2);
        assert_eq!(harness.state().asked, None);
        assert_eq!(harness.state().several(), [] as [usize; 0]);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_rectangle_selects_what_is_in_it_and_the_view_stays() {
        let mut harness = window(WIDE, Theme::Light);
        harness.run_steps(6);
        let places = [RESISTOR, LIGHT].map(|n| place(&harness, Thing::Part(n), WIDE));
        let around = Rect::from_two_pos(places[0], places[1]).expand2(vec2(30.0, 45.0));
        let view = harness.state().camera;
        press(&mut harness, around.min, Modifiers::COMMAND);
        harness.event(Event::PointerMoved(around.center()));
        harness.run_steps(1);
        harness.event(Event::PointerMoved(around.max));
        harness.run_steps(2);
        picture(&mut harness, "several-frame.png");
        assert_eq!(harness.state().carry, None);
        harness.event(button(around.max, false, Modifiers::COMMAND));
        harness.run_steps(1);
        harness.event(Event::ModifiersChanged(Modifiers::NONE));
        harness.run_steps(3);
        assert_eq!(harness.state().several(), [RESISTOR, LIGHT]);
        assert_eq!(harness.state().camera, view);
        assert!(harness.state().group.frame.is_none());
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_locked_part_stays_until_it_is_unlocked() {
        let mut harness = window(WIDE, Theme::Light);
        harness.run_steps(6);
        click_part(&mut harness, RESISTOR, Modifiers::NONE);
        let lock = tr("Lock in place (Shift+L)", "Travar no lugar (Shift+L)");
        harness.get_by_label(lock).click();
        harness.run_steps(3);
        assert!(part(&harness, RESISTOR).locked);
        let tag = format!("R1 · {}", locked_word());
        assert_eq!(shows(&harness, &tag), 1);
        picture(&mut harness, "locked-tag.png");

        // Dragged, neither it nor the view moves, and it says why.
        let whole = harness.state().sim.opened.project.clone();
        let (from, view) = (
            place(&harness, Thing::Part(RESISTOR), WIDE),
            harness.state().camera,
        );
        let to = at(&harness, "b25", WIDE);
        drag(&mut harness, from, to);
        assert_eq!(harness.state().carry, None);
        assert!(shows(&harness, stays_there()) > 0);
        picture(&mut harness, "locked-refused.png");
        harness.drop_at(to);
        harness.run_steps(3);
        assert_eq!(harness.state().camera, view);
        // Nor is it turned or taken away.
        assert_eq!(harness.state().asked, Some(Thing::Part(RESISTOR)));
        harness.key_press(Key::R);
        harness.run_steps(2);
        harness.key_press(Key::Delete);
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened.project, whole);
        assert!(shows(&harness, App::kept_there(1)) > 0);

        // Unlocked, it moves again.
        harness.key_press_modifiers(Modifiers::SHIFT, Key::L);
        harness.run_steps(3);
        assert!(!part(&harness, RESISTOR).locked);
        drag(&mut harness, from, to);
        harness.drop_at(to);
        harness.run_steps(3);
        let legs = whole.parts[RESISTOR].legs.clone();
        assert_ne!(part(&harness, RESISTOR).legs, legs);

        // And undo takes back each: the move, the unlocking, the locking.
        undo(&mut harness);
        assert_eq!(part(&harness, RESISTOR).legs, legs);
        assert!(!part(&harness, RESISTOR).locked);
        undo(&mut harness);
        assert!(part(&harness, RESISTOR).locked);
        undo(&mut harness);
        assert!(!part(&harness, RESISTOR).locked);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_locked_button_is_pressed_all_the_same() {
        let mut harness = window(WIDE, Theme::Dark);
        harness.run_steps(6);
        harness.state_mut().lock(&[BUTTON], true);
        harness.run_steps(2);
        let at = place(&harness, Thing::Part(BUTTON), WIDE);
        press(&mut harness, at, Modifiers::NONE);
        harness.run_steps(3);
        assert_eq!(harness.state().held, Some(BUTTON));
        assert!(harness.state().sim.lamps[0] > 0.3);
        harness.drop_at(at);
        harness.run_steps(3);
        assert_eq!(harness.state().held, None);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_locked_part_with_a_name_fits_a_phone() {
        let size = vec2(390.0, 760.0);
        let mut harness = window(size, Theme::Dark);
        harness.run_steps(6);
        harness.state_mut().lock(&[LIGHT], true);
        harness
            .state_mut()
            .name_part(LIGHT, "Red light of the roof");
        harness.state_mut().asked = Some(Thing::Part(LIGHT));
        harness.run_steps(4);
        for name in [
            tr("Unlock (Shift+L)", "Destravar (Shift+L)"),
            tr("Rename (F2)", "Renomear (F2)"),
        ] {
            let rect = harness.get_by_label(name).rect();
            assert!(rect.left() >= 0.0 && rect.right() <= size.x, "{rect:?}");
        }
        assert!(shows(&harness, locked_word()) > 0);
        picture(&mut harness, "locked-phone.png");
    }

    #[test]
    fn a_row_says_the_name_and_then_the_id() {
        let mut part = crate::Opened::blink().unwrap().project.parts[0].clone();
        assert_eq!(row_name(&part), "R1");
        part.name = Some("Limits the light".to_owned());
        assert_eq!(row_name(&part), "Limits the light · R1");
        assert_eq!(crate::text::short(part.called(), 20), "Limits the light");
        assert_eq!(crate::text::short(part.called(), 8), "Limits…");
    }
}
