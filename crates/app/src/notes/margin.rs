//! The notes in the margin of the schematic, each as high as what it is about.

use eframe::egui::{
    Align2, Painter, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, text::LayoutJob,
    vec2,
};
use protobench_project::Note;

use crate::{app::App, callouts::apart, text::tr, theme};

/// How wide the margin is: a part of the page, and from this to this.
const PART: f32 = 0.24;
const WIDTH: (f32, f32) = (88.0, 170.0);
/// How many lines of each show, when there is room for all.
const LINES: usize = 3;

/// How much of a page is for the notes of a project that has some.
pub(crate) fn margin(has_notes: bool, page: Rect) -> f32 {
    if has_notes {
        (page.width() * PART).clamp(WIDTH.0, WIDTH.1)
    } else {
        0.0
    }
}

impl App {
    /// Draws them down the right of the page. `beside` tells the room on the
    /// page of the symbol of a part, by its index, or of the board.
    pub(crate) fn notes_in_margin(
        &self,
        ui: &Ui,
        painter: &Painter,
        page: Rect,
        beside: &dyn Fn(Option<usize>) -> Option<Rect>,
    ) {
        let project = &self.sim.opened.project;
        let wide = margin(project.all_notes().next().is_some(), page);
        if wide <= 0.0 {
            return;
        }
        let t = theme::of(ui);
        let left = page.right() - wide + 4.0;
        let inside = wide - 12.0 - 14.0;
        let place = |note: &Note, part: Option<&str>| match part {
            Some(id) => {
                let part = project.parts.iter().position(|part| part.id == id);
                part.and_then(|part| beside(Some(part)))
            }
            // Those that point at a pin are beside the board it is on.
            None => note
                .to
                .filter(|to| to.is_on_board())
                .and_then(|_| beside(None)),
        };
        let mut notes: Vec<(&Note, Option<Rect>)> = project
            .all_notes()
            .map(|(part, note)| (note, place(note, part.map(|part| part.id.as_str()))))
            .collect();
        // From the top down by what each is about, and then those of nothing.
        let high = |at: Option<Rect>| at.map_or(f32::INFINITY, |at| at.center().y);
        notes.sort_by(|a, b| high(a.1).total_cmp(&high(b.1)));
        let texts = |lines: usize| {
            let texts = notes.iter().map(|(note, _)| {
                let ink = theme::paper(t.dark, note.color).1;
                let font = theme::medium(11.0);
                let mut job = LayoutJob::simple(note.text.clone(), font, ink, inside);
                job.wrap.max_rows = lines;
                painter.layout_job(job)
            });
            texts.collect::<Vec<_>>()
        };
        let (first, last) = (page.top() + 8.0, page.bottom() - 8.0);
        let mut said = texts(LINES);
        let tall = |said: &[std::sync::Arc<eframe::egui::Galley>]| {
            said.iter().map(|text| text.size().y + 13.0).sum::<f32>()
        };
        if tall(&said) > last - first {
            said = texts(1);
        }
        let wanted: Vec<(f32, f32)> = notes
            .iter()
            .zip(&said)
            .map(|((_, at), text)| (high(*at).min(last).max(first), text.size().y + 10.0))
            .collect();
        let tops = apart(&wanted, first, last);
        for (n, (((note, at), text), top)) in notes.iter().zip(said).zip(tops).enumerate() {
            let size = vec2(wide - 12.0, text.size().y + 10.0);
            let card = Rect::from_min_size(pos2(left, top), size);
            if card.bottom() > page.bottom() {
                // How many there is no room for is said, and not half of one.
                let more = format!("+{}", notes.len() - n);
                let at = page.right_bottom() - vec2(10.0, 8.0);
                painter.text(at, Align2::RIGHT_BOTTOM, more, theme::bold(12.0), t.ink);
                break;
            }
            let (fill, ink) = theme::paper(t.dark, note.color);
            if let Some(at) = at.filter(|at| at.right() < left) {
                let line = [at.right_center() + vec2(3.0, 0.0), card.left_center()];
                painter.line_segment(line, Stroke::new(1.2, fill));
            }
            let edge = Stroke::new(1.0, ink.gamma_multiply(0.35));
            painter.rect(card, 4.0, fill, edge, StrokeKind::Inside);
            painter.galley(card.min + vec2(7.0, 5.0), text, ink);
            let id = ui.scope_id().with(("a note in the margin", n));
            let response = ui.interact(card, id, Sense::hover());
            let whole = format!("{}: {}", tr("Note", "Nota"), note.text);
            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &whole));
            response.on_hover_text(&note.text);
        }
    }
}
