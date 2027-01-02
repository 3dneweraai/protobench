//! What stands at the right of the bench, in the place of the inspector, or
//! comes from below in a narrow window: one thing at a time. A feature says
//! what it has to show there, and opening it puts the others away, here.

use eframe::egui::{Rect, Ui, Vec2, vec2};

use crate::{
    app::{App, BAR, EDGE},
    theme::Glass,
};

/// Something that shows there.
#[derive(Debug)]
pub(crate) struct Column {
    /// What the area it is in is called, for a report, in a narrow window.
    pub(crate) name: &'static str,
    /// How much of a narrow window it takes, from below.
    share: f32,
    pub(crate) draw: fn(&mut App, &mut Ui, Glass, Vec2),
    /// Whether it stays with something asked about, that would come over it.
    stays: fn(&App) -> bool,
    /// Whether there is such a thing with the bench as it is.
    there: fn(&App) -> bool,
}

impl Column {
    /// Drawn by this, in a room of the size it is given.
    pub(crate) const fn new(name: &'static str, draw: fn(&mut App, &mut Ui, Glass, Vec2)) -> Self {
        Self {
            name,
            share: 0.56,
            draw,
            stays: |_| false,
            there: |_| true,
        }
    }

    /// How much of a narrow window it takes, when it is less than most do.
    pub(crate) const fn share(mut self, share: f32) -> Self {
        self.share = share;
        self
    }

    /// What is asked about does not come over it while this is so.
    pub(crate) const fn stays(mut self, stays: fn(&App) -> bool) -> Self {
        self.stays = stays;
        self
    }

    /// It is there only on a bench of which this is so, as its action is. On
    /// another it is as closed, and comes back with the bench it was for.
    pub(crate) const fn only(mut self, there: fn(&App) -> bool) -> Self {
        self.there = there;
        self
    }

    /// How large it is when it comes from below: up to the tools, in a window
    /// that is not tall.
    pub(crate) fn low(&self, whole: Rect) -> Vec2 {
        let most = whole.height() - 3.0 * (BAR + 8.0) - 2.0 * EDGE;
        let tall = (whole.height() * self.share).min(most).max(180.0);
        vec2(whole.width() - 2.0 * EDGE, tall)
    }
}

impl App {
    /// Shows this where the inspector is, or from below in a narrow window,
    /// in the place of whatever else was there.
    pub(crate) fn open_in_column(&mut self, column: &'static Column) {
        self.stop_choosing();
        self.column = Some(column);
        if self.is_narrow() {
            // They share the bottom of a narrow window.
            self.listed = false;
            self.talk.open = false;
            if self.scope.open {
                self.toggle_scope();
            }
        }
    }

    /// Whether this was opened there, though what is asked about may be over
    /// it.
    pub(crate) fn is_in_column(&self, column: &Column) -> bool {
        let open = self.column.filter(|open| (open.there)(self));
        open.is_some_and(|open| open.name == column.name)
    }

    /// Whether this is what shows: something that is asked about comes over
    /// it, until that is closed.
    pub(crate) fn shows_in_column(&self, column: &Column) -> bool {
        // With the inspector put away there is nothing to come over it.
        let is_alone = !self.inspecting && !self.is_narrow();
        let is_clear = self.asked.is_none() || is_alone || (column.stays)(self);
        self.is_in_column(column) && is_clear
    }

    /// What shows there, with nothing over it.
    pub(crate) fn column_shown(&self) -> Option<&'static Column> {
        self.column.filter(|column| self.shows_in_column(column))
    }

    /// Shows this, or puts it away when it is what shows.
    pub(crate) fn toggle_column(&mut self, column: &'static Column) {
        if self.shows_in_column(column) {
            self.clear_column();
        } else {
            self.open_in_column(column);
        }
    }

    /// Puts away whatever stands in the place of the inspector.
    pub(crate) fn clear_column(&mut self) {
        self.column = None;
    }
}
