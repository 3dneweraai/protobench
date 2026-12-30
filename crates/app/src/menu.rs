//! Rows of a menu, picked with the pointer, a finger or the keyboard.

use eframe::egui::{Align2, EventFilter, Key, Response, Role, Sense, Ui, WidgetInfo, vec2};

use crate::theme;

/// A row of a menu: what it is called and, under that, what it is.
pub(crate) fn row(ui: &mut Ui, tall: f32, name: &str, about: &str) -> Response {
    let t = theme::of(ui);
    let size = vec2(ui.available_width(), tall);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 9.0, t.raised);
    }
    let painter = ui.painter();
    let at = rect.min + vec2(10.0, 8.0);
    painter.text(at, Align2::LEFT_TOP, name, theme::medium(13.0), t.ink);
    let small = theme::regular(11.0);
    let about = painter.layout(about.to_owned(), small, t.ink_dim, size.x - 20.0);
    painter.galley(rect.min + vec2(10.0, 26.0), about, t.ink_dim);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    response
}

/// Lets the arrows go from row to row, and the one that has the keyboard be
/// seen wherever the menu is scrolled to. The first one has it when the menu
/// `starts` by a key.
pub(crate) fn walk(ui: &Ui, rows: &[Response], starts: bool) {
    let at = rows.iter().position(Response::has_focus);
    let (up, down, moves) = ui.input(|i| {
        let hit = |key| i.key_pressed(key);
        (
            hit(Key::ArrowUp),
            hit(Key::ArrowDown),
            i.pointer.is_moving(),
        )
    });
    let last = rows.len().saturating_sub(1);
    // One row at a time is lit: a pointer that moves takes it along.
    let under = rows.iter().position(|row| moves && row.hovered());
    let to = match at {
        Some(at) if down => Some((at + 1).min(last)),
        Some(at) if up => Some(at.saturating_sub(1)),
        Some(_) => under,
        None if starts || down => Some(0),
        None if up => Some(last),
        None => None,
    };
    if let Some(row) = to.and_then(|to| rows.get(to)) {
        row.request_focus();
    }
    // Left to themselves, the arrows would go to what is behind the menu.
    let arrows = EventFilter {
        vertical_arrows: true,
        ..EventFilter::default()
    };
    for row in rows {
        ui.memory_mut(|memory| memory.set_focus_lock_filter(row.id, arrows));
        if row.gained_focus() && under.is_none() {
            // Clear of the edge that fades.
            ui.scroll_to_rect(row.rect.expand2(vec2(0.0, 14.0)), None);
        }
    }
}
