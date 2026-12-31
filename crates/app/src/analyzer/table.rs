//! Everything that was said, a row each, to look through, search and copy.

use std::fmt::Write as _;

use eframe::egui::{
    self, Align, Align2, FontId, Id, Layout, RichText, ScrollArea, Sense, TextEdit, Ui, Vec2, vec2,
};
use protobench_instruments::Fault;

use super::tape::{Analyzer, Heard, Kind};
use crate::{
    files::{copy, one_line},
    text::{language, tr},
    theme,
};

/// How tall a row is.
const ROW: f32 = 21.0;
/// How wide the time is, and which bus it was on.
const TIME: f32 = 122.0;
const BUS: f32 = 58.0;

/// What was wrong, in the language being spoken.
fn wrong(faults: &[Fault], heard: &Heard) -> String {
    let faults = faults.iter().map(|fault| {
        let told = fault.said(&heard.names);
        match language() {
            crate::text::Language::English => told.en,
            crate::text::Language::Portuguese => told.pt,
        }
    });
    faults.collect::<Vec<_>>().join("; ")
}

/// An instant in seconds, to the nanosecond.
fn instant(at: u64) -> String {
    const SECOND: u64 = 1_000_000_000_000;
    format!("{}.{:09} s", at / SECOND, at % SECOND / 1_000)
}

impl Analyzer {
    /// What a bus is called in the table, and which way a row of it went.
    fn way(&self, bus: usize, lane: usize) -> &'static str {
        let kind = self.buses[bus].kind;
        let has_ways =
            kind == Kind::Spi && self.buses[bus].lines.get(2).copied().flatten().is_some();
        match lane {
            _ if !has_ways => kind.name(),
            0 => "MOSI",
            _ => "MISO",
        }
    }

    /// The rows that are searched for, as text: a line each, with tabs.
    pub(super) fn as_text(&self) -> String {
        let mut text = String::new();
        for (bus, row) in &self.table {
            let heard = &self.heard[*bus];
            let row = &heard.rows[*row];
            let way = self.way(*bus, row.lane);
            let _ = write!(text, "{}\t{way}\t{}", instant(row.from), row.text);
            if !row.faults.is_empty() {
                let _ = write!(text, "\t{}", wrong(&row.faults, heard));
            }
            text.push('\n');
        }
        text
    }

    /// The table, in the room that is left.
    pub(super) fn talk(&mut self, ui: &mut Ui, size: Vec2) {
        let t = theme::of(ui);
        ui.set_min_size(size);
        ui.horizontal(|ui| {
            ui.set_height(28.0);
            let name = tr("Search what was said", "Buscar no que foi dito");
            let field = TextEdit::singleline(&mut self.search)
                .id(Id::unique("search what was said"))
                .hint_text(RichText::new(name).color(t.ink_faint))
                .margin(egui::Margin::symmetric(8, 5))
                .desired_width((size.x * 0.4).clamp(130.0, 260.0));
            let field = ui.add(field);
            field.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
            let count = self.table.len();
            let told = match count {
                1 => tr("1 row", "1 linha").to_owned(),
                _ => format!("{count} {}", tr("rows", "linhas")),
            };
            ui.label(
                RichText::new(told)
                    .font(theme::regular(12.0))
                    .color(t.ink_dim),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let name = tr("Copy the table", "Copiar a tabela");
                if copy(ui, name).on_hover_text(name).clicked() {
                    ui.ctx().copy_text(self.as_text());
                }
            });
        });
        if self.search != self.searched {
            self.sift();
        }
        let mut clicked = None;
        // Before the list: it reckons with it how tall all the rows are.
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical()
            .id_salt("what was said")
            .auto_shrink([false, false])
            .stick_to_bottom(self.follows)
            .show_rows(ui, ROW, self.table.len().max(1), |ui, shown| {
                if self.table.is_empty() {
                    let nothing = if self.search.is_empty() {
                        tr("Nothing was said yet.", "Ainda não foi dito nada.")
                    } else {
                        tr(
                            "Nothing that was said has that.",
                            "Nada do que foi dito tem isso.",
                        )
                    };
                    ui.label(RichText::new(nothing).color(t.ink_faint));
                    return;
                }
                for (bus, row) in &self.table[shown] {
                    let heard = &self.heard[*bus];
                    let row = &heard.rows[*row];
                    let size = vec2(ui.available_width(), ROW);
                    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                    let is_chosen = self.chosen == Some((*bus, row.from));
                    if is_chosen || response.hovered() {
                        let fill = if is_chosen { t.accent_soft } else { t.raised };
                        ui.painter().rect_filled(rect, 5.0, fill);
                    }
                    let painter = ui.painter_at(rect);
                    let left = Align2::LEFT_CENTER;
                    let mut at = rect.left_center() + vec2(6.0, 0.0);
                    let when = instant(row.from);
                    painter.text(at, left, when, FontId::monospace(10.5), t.ink_faint);
                    at.x += TIME;
                    let way = self.way(*bus, row.lane);
                    painter.text(at, left, way, theme::medium(10.5), t.ink_dim);
                    at.x += BUS;
                    let room = rect.right() - 6.0 - at.x;
                    let faults = wrong(&row.faults, heard);
                    // What is wrong is what a person looks for: what was said
                    // leaves it room.
                    let most = if faults.is_empty() { room } else { room * 0.5 };
                    let font = FontId::monospace(11.5);
                    let said = one_line(ui, &row.text, font, t.ink, most);
                    let wide = said.size().x;
                    let up = vec2(0.0, said.size().y / 2.0);
                    painter.galley(at - up, said, t.ink);
                    if !faults.is_empty() {
                        let from = at + vec2(wide + 12.0, 0.0);
                        let font = theme::medium(11.5);
                        let wrong = one_line(ui, &faults, font, t.danger, room - wide - 12.0);
                        let up = vec2(0.0, wrong.size().y / 2.0);
                        painter.galley(from - up, wrong, t.danger);
                    }
                    let whole = if faults.is_empty() {
                        row.text.clone()
                    } else {
                        format!("{} · {faults}", row.text)
                    };
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, &whole)
                    });
                    if response.on_hover_text(&whole).clicked() {
                        clicked = Some((*bus, row.from, row.to));
                    }
                }
            });
        if let Some((bus, from, to)) = clicked {
            self.chosen = Some((bus, from));
            self.show(from, to);
        }
    }
}
