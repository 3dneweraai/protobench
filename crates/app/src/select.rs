//! What is selected when it is more than one part, what a part is called, and
//! which parts are locked where they are.

use eframe::egui::{
    self, Align, Key, Label, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
    text::CCursorRange, vec2,
};
use protobench_project::{NAME_LIMIT, Part, Project};
use protobench_view::Thing;

use crate::{
    app::{App, NARROW},
    files::one_line,
    library, panels,
    text::{describe, tr},
    theme::{self, icon},
};

/// How far the pointer goes before it is not a click any more.
const SHAKE: f32 = 7.0;

/// The parts selected together.
#[derive(Debug, Default)]
pub(crate) struct Group {
    /// In the order they were taken. The last one is also what is asked
    /// about: when it is not, they are together no more.
    pub(crate) parts: Vec<usize>,
    /// Where the pointer went down to draw a rectangle around some.
    pub(crate) frame: Option<Pos2>,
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
    fn selection(&self) -> Vec<usize> {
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
    pub(crate) fn toggle(&mut self, part: usize) {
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

    /// Changes what a part is called or whether it is locked. All goes on
    /// from where it is, and what is in hand stays there.
    fn mark(&mut self, change: impl FnOnce(&mut Project)) {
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
    fn name_part(&mut self, part: usize, typed: &str) {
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
    pub(crate) fn heading(&mut self, ui: &mut Ui, part: usize, whole: &str) {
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
        ui.add_space(6.0);
        let hint = tr(
            "Shift+click adds a part or takes it out. Each one is moved by itself.",
            "Shift+clique põe ou tira um componente. Cada um é movido sozinho.",
        );
        ui.label(RichText::new(hint).small().color(t.ink_dim));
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
fn pencil(painter: &egui::Painter, middle: Pos2, ink: egui::Color32) {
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
