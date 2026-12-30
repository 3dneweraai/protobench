//! Selecting several parts with a finger: one that rests on a part starts it,
//! and a bar says how many are selected and what can be done to them.

use eframe::egui::{
    Align, Align2, Color32, Context, InputOptions, InputState, Label, Layout, Margin, Painter,
    Pos2, Rect, RichText, Shape, Stroke, StrokeKind, Ui, vec2,
};
use protobench_view::Thing;

use crate::{
    app::{App, NARROW},
    select::SHAKE,
    text::tr,
    theme::{self, Glass, icon},
};

/// How long a finger rests on a part to start selecting, in seconds.
const REST: f64 = 0.5;
/// How tall the bar is.
pub(crate) const TALL: f32 = 46.0;
/// How tall what is in it is: as much as a finger needs.
pub(crate) const TOUCH: f32 = 38.0;

/// How many are selected, in words.
fn count(parts: usize) -> String {
    match parts {
        0 => tr("None selected", "Nenhum").to_owned(),
        1 => tr("1 selected", "1 selecionado").to_owned(),
        n => format!("{n} {}", tr("selected", "selecionados")),
    }
}

impl App {
    /// Whether something is one of the parts that are selected.
    pub(crate) fn is_selected(&self, thing: Thing) -> bool {
        matches!(thing, Thing::Part(n) if self.selection().contains(&n))
    }

    /// Starts selecting by taps, with this part.
    pub(crate) fn start_choosing(&mut self, part: usize) {
        if !self.is_selected(Thing::Part(part)) {
            self.select(vec![part]);
        }
        self.group.choosing = true;
        if self.whole_rect.width() < NARROW {
            // On a phone they would be where the bar is.
            self.listed = false;
            self.clear_column();
        }
    }

    /// Leaves it, with nothing selected.
    pub(crate) fn stop_choosing(&mut self) {
        self.group.choosing = false;
        self.group.frame = None;
        self.group.parts.clear();
        self.asked = None;
    }

    /// A finger that stays where it came down, on a part, starts selecting.
    /// On what is pressed, such as a push button, it goes on pressing it.
    pub(crate) fn finger_rests(&mut self, ui: &Ui, pressed: bool) {
        let (touches, shook) = ui.input(|i| {
            let from = i.pointer.press_origin();
            let far = from.zip(i.pointer.latest_pos());
            let shook = far.is_some_and(|(from, to)| from.distance(to) > SHAKE);
            (i.any_touches(), shook)
        });
        if pressed {
            self.group.began = false;
            let is_free = self.held.is_none() && self.carry.is_none();
            let is_free = is_free && self.scope.picking.is_none() && !self.group.choosing;
            self.group.rests = (is_free && touches).then_some(self.now);
        }
        let Some(since) = self.group.rests else {
            return;
        };
        let Some(Thing::Part(part)) = self.grabbed.filter(|_| touches && !shook) else {
            self.group.rests = None;
            return;
        };
        let left = since + REST - self.now;
        if left > 0.0 {
            let left = std::time::Duration::from_secs_f64(left);
            ui.ctx().request_repaint_after(left);
            return;
        }
        self.group.rests = None;
        self.group.began = true;
        // It is not a tap any more when it lifts.
        self.put = true;
        self.start_choosing(part);
    }

    /// A finger may stay on a part for as long as it likes. A window takes
    /// one that does for a click with the other button, and lets go of what
    /// is under it: a push button would come up by itself.
    pub(crate) fn finger_stays(&self, ctx: &Context) {
        let usual = InputOptions::default().max_click_duration;
        let is_held = self.held.is_some() || self.grabbed.is_some();
        let longest = if is_held { f64::INFINITY } else { usual };
        ctx.options_mut(|options| options.input_options.max_click_duration = longest);
    }

    /// What it rested on is dragged away: it was to move it.
    pub(crate) fn finger_leaves(&mut self) {
        if std::mem::take(&mut self.group.began) {
            self.group.choosing = false;
        }
    }

    /// The bar over the bench while parts are selected by taps.
    pub(crate) fn choosing_bar(&mut self, ui: &mut Ui, glass: Glass) {
        let t = theme::of(ui);
        let parts = self.selection();
        let locked = parts.iter().filter(|n| self.is_locked(**n)).count();
        let all = locked == parts.len();
        glass.panel(ui, 14, Margin::symmetric(10, 4), |ui| {
            ui.horizontal(|ui| {
                ui.set_height(TOUCH);
                ui.spacing_mut().item_spacing.x = 5.0;
                // As wide for any number: what is beside it does not move
                // away from under the finger.
                let size = vec2(106.0, TOUCH);
                ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                    ui.set_width(size.x);
                    let text = RichText::new(count(parts.len())).font(theme::bold(12.5));
                    ui.add(Label::new(text.color(t.ink)).selectable(false));
                });
                ui.add_enabled_ui(!parts.is_empty(), |ui| {
                    let is_locked = all && !parts.is_empty();
                    let name = if is_locked {
                        tr("Unlock", "Destravar")
                    } else {
                        tr("Lock", "Travar")
                    };
                    let draw = |painter: &Painter, middle, ink| {
                        theme::padlock(painter, middle, ink, 16.0, is_locked);
                    };
                    let button = theme::drawn_button_of(ui, TOUCH, name, is_locked, draw);
                    let key = tr("Keys Shift+L", "Teclas Shift+L");
                    if button.on_hover_text(key).clicked() {
                        self.toggle_lock();
                    }
                    self.duplicate_button(ui);
                });
                ui.add_enabled_ui(!all, |ui| {
                    let draw = |painter: &Painter, middle: Pos2, ink: Color32| {
                        let center = Align2::CENTER_CENTER;
                        painter.text(middle, center, icon::TRASH, theme::icons(20.0), ink);
                    };
                    let name = tr("Remove", "Apagar");
                    let button = theme::drawn_button_of(ui, TOUCH, name, false, draw);
                    let key = tr("Key Delete", "Tecla Delete");
                    if button.on_hover_text(key).clicked() {
                        self.remove_selected();
                    }
                });
                ui.add_space(3.0);
                if theme::main_word(ui, tr("Done", "Concluir")).clicked() {
                    self.stop_choosing();
                }
            });
        });
    }

    /// The button of the inspector that starts selecting by taps, where there
    /// are fingers to tap with.
    pub(crate) fn choose_button(&mut self, ui: &mut Ui) {
        let Some(Thing::Part(part)) = self.asked else {
            return;
        };
        if !ui.input(InputState::has_touch_screen) || self.group.choosing {
            return;
        }
        ui.add_space(5.0);
        let t = theme::of(ui);
        let name = tr("Select several", "Selecionar vários");
        let button = theme::button_as_tall(ui, theme::FINGER, name, t.ink, two_with_a_tick);
        if button.clicked() {
            self.start_choosing(part);
        }
    }
}

/// Two squares, one behind the other, and a tick in the one in front.
fn two_with_a_tick(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.4, ink);
    let behind = vec![at(-3.0, -6.0), at(6.0, -6.0), at(6.0, 3.0)];
    painter.add(Shape::line(behind, stroke));
    let front = Rect::from_min_max(at(-6.0, -3.0), at(3.0, 6.0));
    let inside = StrokeKind::Middle;
    painter.rect_stroke(front, 1.5, stroke, inside);
    let tick = vec![at(-3.8, 1.6), at(-2.0, 3.4), at(1.0, -0.4)];
    painter.add(Shape::line(tick, stroke));
}

#[cfg(test)]
pub(crate) mod tests;
