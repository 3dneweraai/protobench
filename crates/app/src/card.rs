//! The guide of a part as it shows in the window: what it is, how it is
//! wired, a sketch to try, and the parts it goes with, a page for each. The
//! card beside the list and the inspector show the same pages.

use eframe::egui::{
    self, Align, Align2, CursorIcon, Rect, Response, Sense, Stroke, StrokeKind, TextureId, Ui,
    Vec2, pos2, text::LayoutJob, vec2,
};
use protobench_project::{Kind, guide::Tie};

use crate::{
    Example, files,
    guide::{self, Related, say},
    library,
    shelf::{held, plate, words},
    text::tr,
    theme::{self, Tokens, icon},
    wiring,
};

/// How tall the row of the pages is.
const TABS: f32 = 30.0;
/// How tall a chip with a picture is.
const CHIP: f32 = 30.0;
/// The most lines a reason takes.
const REASON: usize = 3;
/// How many of the parts that go with one show on its first page.
const FEW: usize = 4;

/// What of a part is being read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Page {
    /// What it is and how it works.
    #[default]
    About,
    /// How to wire it.
    Wiring,
    /// A sketch that uses it.
    Example,
    /// The parts it goes with.
    Related,
}

impl Page {
    pub(crate) const ALL: [Self; 4] = [Self::About, Self::Wiring, Self::Example, Self::Related];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::About => tr("What it is", "O que é"),
            Self::Wiring => tr("Wiring", "Ligação"),
            Self::Example => tr("Example", "Exemplo"),
            Self::Related => tr("Related", "Relacionados"),
        }
    }
}

/// What was asked for in a guide, for the window to do.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Wish {
    /// To read about another part.
    Go(Kind),
    /// To put an example on the bench.
    Open(&'static Example),
    /// Nothing more: the sketch was copied, and it is to be said.
    Copied,
}

/// Words that wrap, in that ink.
fn paragraph(ui: &mut Ui, text: &str, ink: egui::Color32) {
    let text = egui::RichText::new(held(text)).color(ink);
    ui.add(egui::Label::new(text).wrap());
}

fn heading(ui: &mut Ui, t: Tokens, text: &str) {
    ui.add_space(6.0);
    ui.label(theme::section(t, text));
}

/// The pages there are, the one that shows marked.
pub(crate) fn tabs(ui: &mut Ui, page: &mut Page) {
    let t = theme::of(ui);
    let (track, _) = ui.allocate_exact_size(vec2(ui.available_width(), TABS), Sense::hover());
    ui.painter().rect_filled(track, 9.0, t.inset);
    let track = track.shrink(2.0);
    let laid = |size: f32| {
        Page::ALL.map(|page| {
            let title = page.title().to_owned();
            let font = theme::medium(size);
            ui.painter().layout_no_wrap(title, font, t.ink)
        })
    };
    // Smaller where the four do not fit, with some room around each.
    let full = 12.0;
    let wide = |names: &[std::sync::Arc<egui::Galley>; 4]| -> f32 {
        names.iter().map(|name| name.size().x).sum()
    };
    let mut names = laid(full);
    let room = track.width() - 4.0 * 10.0;
    if wide(&names) > room {
        names = laid(full * room / wide(&names));
    }
    let spare = (track.width() - wide(&names)) / 4.0;
    let mut left = track.left();
    for (choice, name) in Page::ALL.into_iter().zip(names) {
        let size = vec2(name.size().x + spare, track.height());
        let place = Rect::from_min_size(pos2(left, track.top()), size);
        left += size.x;
        let id = ui.scope_id().with(("page of a guide", choice.title()));
        let response = ui.interact(place, id, Sense::click());
        let on = *page == choice;
        if on {
            ui.painter().rect_filled(place, 7.0, t.accent_soft);
        }
        if response.has_focus() {
            let ring = Stroke::new(2.0, t.accent);
            ui.painter()
                .rect_stroke(place, 7.0, ring, StrokeKind::Inside);
        }
        let ink = match (on, response.hovered()) {
            (true, _) => t.accent,
            (false, true) => t.ink,
            (false, false) => t.ink_dim,
        };
        let at = place.center() - name.size() / 2.0;
        ui.painter().galley_with_override_text_color(at, name, ink);
        let title = choice.title();
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, title));
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            *page = choice;
        }
    }
}

/// Its numbers, a small chip for each.
pub(crate) fn facts(ui: &mut Ui, kind: Kind) {
    let t = theme::of(ui);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for fact in guide::facts(kind) {
            let fact = say(fact);
            let font = theme::medium(11.0);
            let room = ui.max_rect().width() - 14.0;
            let text = words(ui, fact, font, t.ink, (room, 1));
            let size = vec2(text.size().x + 14.0, 22.0);
            let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(rect, 7.0, t.inset);
            let at = rect.center() - text.size() / 2.0;
            ui.painter().galley(at, text, t.ink);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, fact));
        }
    });
}

/// What it has to have around it to work.
pub(crate) fn needs(ui: &mut Ui, kind: Kind) {
    let t = theme::of(ui);
    heading(ui, t, tr("What it needs", "Do que precisa"));
    for need in library::needs(kind) {
        let text = egui::RichText::new(held(need)).font(theme::regular(12.5));
        let left = ui.cursor().left_top();
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add(egui::Label::new(text.color(t.ink)).wrap());
        });
        ui.painter()
            .circle_filled(left + vec2(4.0, 10.0), 2.5, t.accent);
    }
}

/// A part that goes with another, small: its picture and a word for it. The
/// reason comes with the pointer. `label` is what it is told as.
pub(crate) fn chip(ui: &mut Ui, picture: TextureId, related: Related, label: &str) -> Response {
    let t = theme::of(ui);
    let short = library::short(related.kind);
    let text = words(ui, &short, theme::medium(11.5), t.ink, (90.0, 1));
    let size = vec2(text.size().x + CHIP + 10.0, CHIP);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if response.hovered() {
        t.rule_strong
    } else {
        t.raised
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(1.5, t.accent);
        ui.painter()
            .rect_stroke(rect, 8.0, ring, StrokeKind::Inside);
    }
    let middle = rect.left_center() + vec2(CHIP / 2.0, 0.0);
    let at = Rect::from_center_size(middle, Vec2::splat(CHIP - 6.0));
    plate(ui, t, at, picture);
    let at = pos2(
        rect.left() + CHIP + 2.0,
        rect.center().y - text.size().y / 2.0,
    );
    ui.painter().galley(at, text, t.ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let name = library::called(related.kind);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!("{name}: {}", say(related.why)))
}

/// A few of the parts it goes with, and the way to the rest.
fn strip(ui: &mut Ui, kind: Kind, portraits: &[TextureId], page: &mut Page) -> Option<Wish> {
    let t = theme::of(ui);
    let all = guide::related(kind);
    if all.is_empty() {
        return None;
    }
    let mut wish = None;
    heading(ui, t, tr("Goes with", "Vai junto com"));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for related in all.iter().take(FEW) {
            let picture = portraits[library::picture_of(related.kind)];
            if chip(ui, picture, *related, &label(related.kind)).clicked() {
                wish = Some(Wish::Go(related.kind));
            }
        }
        if all.len() > FEW {
            let more = format!("+{}", all.len() - FEW);
            let text = egui::RichText::new(more).font(theme::medium(11.5));
            let button = egui::Button::new(text.color(t.accent)).fill(t.accent_soft);
            let button = ui.add(button.min_size(vec2(CHIP, CHIP)));
            let tip = tr("See them all", "Ver todos");
            button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
            if button.on_hover_text(tip).clicked() {
                *page = Page::Related;
            }
        }
    });
    wish
}

/// What the button that goes to a part is told as.
fn label(kind: Kind) -> String {
    let name = library::called(kind);
    format!("{} {name}", tr("Related:", "Relacionado:"))
}

/// What it is, how it works, and its numbers. On the bench there is more to
/// see beside it, so how it works waits to be asked for.
fn about(
    ui: &mut Ui,
    kind: Kind,
    portraits: &[TextureId],
    placed: bool,
    page: &mut Page,
) -> Option<Wish> {
    let t = theme::of(ui);
    if !placed {
        paragraph(ui, say(guide::what(kind)), t.ink);
        facts(ui, kind);
        heading(ui, t, tr("How it works", "Como funciona"));
        paragraph(ui, say(guide::how(kind)), t.ink_dim);
        return strip(ui, kind, portraits, page);
    }
    paragraph(ui, &guide::here(kind), t.ink_dim);
    let id = ui.scope_id().with("how it works");
    let mut open = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
    let name = if open {
        tr("Show less", "Mostrar menos")
    } else {
        tr("How it works", "Como funciona")
    };
    let text = egui::RichText::new(name).font(theme::medium(12.0));
    let more = egui::Label::new(text.color(t.accent)).sense(Sense::click());
    let more = ui.add(more).on_hover_cursor(CursorIcon::PointingHand);
    more.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    if more.clicked() {
        open = !open;
        ui.data_mut(|data| data.insert_temp(id, open));
    }
    if open {
        paragraph(ui, say(guide::how(kind)), t.ink_dim);
        facts(ui, kind);
    }
    None
}

/// How it is wired, drawn, and what it needs in words.
fn wired(ui: &mut Ui, kind: Kind, portraits: &[TextureId]) {
    let t = theme::of(ui);
    wiring::draw(ui, kind, portraits[library::picture_of(kind)]);
    if let Some(note) = wiring::note(kind) {
        paragraph(ui, say(note), t.ink_dim);
    }
    let free = wiring::free(kind);
    if !free.is_empty() {
        let text = format!(
            "{} {}.",
            tr("Not connected here:", "Fica sem ligar aqui:"),
            free.join(", ")
        );
        paragraph(ui, &text, t.ink_faint);
    }
    needs(ui, kind);
}

/// A sketch to try, to copy, and the example that goes further.
fn practice(ui: &mut Ui, kind: Kind) -> Option<Wish> {
    let t = theme::of(ui);
    let practice = guide::practice(kind);
    let mut wish = None;
    paragraph(ui, say(practice.does), t.ink);
    let code = practice.code.trim_end();
    let laid = |size: f32| -> LayoutJob {
        let font = egui::FontId::monospace(size);
        files::painted(code, files::Language::C, &font, t)
    };
    let room = ui.available_width() - 20.0;
    let mut text = ui.painter().layout_job(laid(11.5));
    if text.size().x > room {
        // Written smaller, and no line broken in two.
        text = ui
            .painter()
            .layout_job(laid(11.5 * (room - 1.0) / text.size().x));
    }
    let size = vec2(ui.available_width(), text.size().y + 20.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 10.0, t.inset);
    ui.painter()
        .galley(rect.min + Vec2::splat(10.0), text, t.ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, code));
    ui.horizontal(|ui| {
        let wide = ui.available_width() - 38.0;
        let tip = tr(
            "Wired as the Wiring page shows it.",
            "Ligado como mostra a página Ligação.",
        );
        let tip = words(ui, tip, theme::regular(11.5), t.ink_faint, (wide, 2));
        let (rect, _) = ui.allocate_exact_size(vec2(wide, 30.0), Sense::hover());
        let at = rect.left_center() - vec2(0.0, tip.size().y / 2.0);
        ui.painter().galley(at, tip, t.ink_faint);
        if files::copy(ui, tr("Copy the sketch", "Copiar o sketch")).clicked() {
            ui.ctx().copy_text(practice.code.to_owned());
            wish = Some(Wish::Copied);
        }
    });
    if let Some(example) = practice.example() {
        heading(ui, t, tr("A whole project", "Um projeto inteiro"));
        paragraph(ui, tr(example.about[0], example.about[1]), t.ink_dim);
        if open_button(ui, t, example).clicked() {
            wish = Some(Wish::Open(example));
        }
    }
    wish
}

/// The button that opens an example, as wide as the card.
fn open_button(ui: &mut Ui, t: Tokens, example: &Example) -> Response {
    let name = tr(example.name[0], example.name[1]);
    let name = format!("{} {name}", tr("Open the example", "Abrir o exemplo"));
    let size = vec2(ui.available_width(), 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if response.hovered() {
        t.rule_strong
    } else {
        t.raised
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(2.0, t.accent);
        ui.painter()
            .rect_stroke(rect, 8.0, ring, StrokeKind::Inside);
    }
    let left = rect.left_center() + vec2(18.0, 0.0);
    let (center, font) = (Align2::CENTER_CENTER, theme::icons(15.0));
    ui.painter()
        .text(left, center, icon::EXAMPLE, font, t.accent);
    let room = (rect.width() - 40.0, 1);
    let text = words(ui, &name, theme::medium(12.5), t.accent, room);
    let elided = text.elided;
    let at = pos2(rect.left() + 32.0, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, t.accent);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if elided {
        response.on_hover_text(name)
    } else {
        response
    }
}

/// The parts it goes with, by how they do, each with the reason.
fn relatives(ui: &mut Ui, kind: Kind, portraits: &[TextureId]) -> Option<Wish> {
    let t = theme::of(ui);
    let all = guide::related(kind);
    let mut wish = None;
    for tie in Tie::ALL {
        let mut those = all.iter().filter(|related| related.tie == tie).peekable();
        if those.peek().is_none() {
            continue;
        }
        heading(ui, t, guide::title(tie));
        for related in those {
            if relative(ui, t, *related, portraits).clicked() {
                wish = Some(Wish::Go(related.kind));
            }
        }
    }
    wish
}

/// One of them, as a row.
fn relative(ui: &mut Ui, t: Tokens, related: Related, portraits: &[TextureId]) -> Response {
    const LEFT: f32 = 50.0;
    let width = ui.available_width();
    let room = width - LEFT - 26.0;
    let name = library::called(related.kind);
    let title = words(ui, &name, theme::medium(12.5), t.ink, (room, 2));
    let why = held(say(related.why));
    let why = words(ui, &why, theme::regular(11.5), t.ink_dim, (room, REASON));
    let tall = title.size().y + 1.0 + why.size().y;
    let size = vec2(width, (tall + 12.0).max(48.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 9.0, t.raised);
    }
    if response.has_focus() {
        let ring = Stroke::new(1.5, t.accent);
        ui.painter()
            .rect_stroke(rect, 9.0, ring, StrokeKind::Inside);
    }
    let middle = rect.left_center() + vec2(22.0, 0.0);
    let picture = portraits[library::picture_of(related.kind)];
    let at = Rect::from_center_size(middle, Vec2::splat(38.0));
    plate(ui, t, at, picture);
    let at = pos2(rect.left() + LEFT, rect.center().y - tall / 2.0);
    let under = at + vec2(0.0, title.size().y + 1.0);
    ui.painter().galley(at, title, t.ink);
    ui.painter().galley(under, why, t.ink_dim);
    let right = rect.right_center() - vec2(12.0, 0.0);
    let (center, font) = (Align2::CENTER_CENTER, theme::icons(12.0));
    ui.painter()
        .text(right, center, icon::NEXT, font, t.ink_faint);
    let label = label(related.kind);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// The page of the guide that is open. `placed` is whether the part is on the
/// bench, and not only in the list.
pub(crate) fn show(
    ui: &mut Ui,
    kind: Kind,
    portraits: &[TextureId],
    placed: bool,
    page: &mut Page,
) -> Option<Wish> {
    ui.with_layout(egui::Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        match *page {
            Page::About => about(ui, kind, portraits, placed, page),
            Page::Wiring => {
                wired(ui, kind, portraits);
                None
            }
            Page::Example => practice(ui, kind),
            Page::Related => relatives(ui, kind, portraits),
        }
    })
    .inner
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Shape, UiBuilder};
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::text::{self, Language};

    /// A guide by itself, and what was asked for in it.
    struct Alone {
        kind: Kind,
        page: Page,
        placed: bool,
        wide: f32,
        wish: Option<Wish>,
    }

    /// Where the guide starts in the window of a test.
    const CORNER: egui::Pos2 = pos2(30.0, 10.0);

    fn alone(kind: Kind, page: Page) -> Harness<'static, Alone> {
        let alone = Alone {
            kind,
            page,
            placed: false,
            wide: 310.0,
            wish: None,
        };
        let portraits = vec![TextureId::default(); library::kinds().len()];
        Harness::builder()
            .with_size(vec2(420.0, 1600.0))
            .with_max_steps(2)
            .with_context_setup(theme::apply)
            .build_ui_state(
                move |ui, alone: &mut Alone| {
                    let inside = Rect::from_min_size(CORNER, vec2(alone.wide, 1580.0));
                    ui.scope_builder(UiBuilder::new().max_rect(inside), |ui| {
                        tabs(ui, &mut alone.page);
                        let (kind, placed) = (alone.kind, alone.placed);
                        let wish = show(ui, kind, &portraits, placed, &mut alone.page);
                        alone.wish = wish.or(alone.wish);
                    });
                },
                alone,
            )
    }

    /// Every text that was drawn: what it says, and where.
    fn texts(shape: &Shape, all: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Text(text) => {
                let says = text.galley.text().to_owned();
                all.push((says, text.visual_bounding_rect()));
            }
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| texts(shape, all)),
            _ => {}
        }
    }

    #[test]
    #[ignore = "speaks another language, which the tests beside it would hear"]
    fn no_text_leaves_a_guide_at_any_width_in_either_language() {
        let system = text::language();
        let mut harness = alone(Kind::ours("servo"), Page::About);
        for language in Language::ALL {
            text::speak(language);
            for kind in library::kinds() {
                for page in Page::ALL {
                    for (wide, placed) in [(250.0, true), (310.0, false), (340.0, false)] {
                        let alone = harness.state_mut();
                        (alone.kind, alone.page) = (kind, page);
                        (alone.wide, alone.placed) = (wide, placed);
                        harness.run_steps(2);
                        let mut all = Vec::new();
                        for clipped in &harness.output().shapes {
                            texts(&clipped.shape, &mut all);
                        }
                        assert!(all.len() > 4, "{kind:?}, {page:?}");
                        for (says, at) in all {
                            // A text that says nothing is nowhere.
                            if says.trim().is_empty() {
                                continue;
                            }
                            // The ink of a letter may hang a pixel past where it is set.
                            let (left, right) = (CORNER.x - 1.5, CORNER.x + wide + 1.5);
                            let told = format!("{kind:?}, {page:?} at {wide}: “{says}” at {at:?}");
                            assert!(at.left() >= left && at.right() <= right, "{told}");
                        }
                    }
                }
            }
        }
        text::speak(system);
    }

    #[test]
    fn a_click_on_a_page_turns_to_it() {
        let mut harness = alone(Kind::ours("servo"), Page::About);
        for page in [Page::Wiring, Page::Example, Page::Related, Page::About] {
            harness.get_by_label(page.title()).click();
            harness.run_steps(2);
            assert_eq!(harness.state().page, page);
        }
    }

    #[test]
    fn a_click_on_a_related_part_asks_for_its_guide() {
        for page in [Page::About, Page::Related] {
            let mut harness = alone(Kind::ours("relay"), page);
            harness.run_steps(1);
            harness
                .get_by_label(&label(Kind::ours("transistor")))
                .click();
            harness.run_steps(2);
            let wish = harness.state().wish;
            assert!(
                matches!(&wish, Some(Wish::Go(kind)) if kind.is("transistor")),
                "{wish:?}"
            );
        }
    }

    #[test]
    fn the_sketch_is_copied_whole() {
        let mut harness = alone(Kind::ours("servo"), Page::Example);
        harness.run_steps(1);
        let copy = tr("Copy the sketch", "Copiar o sketch");
        harness.get_by_label(copy).click();
        harness.step();
        let code = guide::practice(Kind::ours("servo")).code.to_owned();
        let commands = &harness.output().platform_output.commands;
        let copied = egui::OutputCommand::CopyText(code);
        assert!(commands.contains(&copied), "{commands:?}");
        assert!(matches!(harness.state().wish, Some(Wish::Copied)));
    }

    #[test]
    fn the_example_of_a_part_is_asked_for_by_its_button() {
        let mut harness = alone(Kind::ours("servo"), Page::Example);
        harness.run_steps(1);
        let example = guide::practice(Kind::ours("servo")).example().unwrap();
        let name = tr(example.name[0], example.name[1]);
        let open = format!("{} {name}", tr("Open the example", "Abrir o exemplo"));
        harness.get_by_label(&open).click();
        harness.run_steps(2);
        let Some(Wish::Open(asked)) = harness.state().wish else {
            panic!("nothing was asked for");
        };
        assert_eq!(asked.name, example.name);
    }

    #[test]
    fn the_drawing_is_told_in_words_and_how_it_works_waits_on_the_bench() {
        let mut harness = alone(Kind::ours("servo"), Page::Wiring);
        harness.run_steps(1);
        harness.get_by_label(&wiring::told(Kind::ours("servo")));
        let alone = harness.state_mut();
        (alone.page, alone.placed) = (Page::About, true);
        harness.run_steps(2);
        let how = held(say(guide::how(Kind::ours("servo"))));
        assert!(harness.query_all_by_label(&how).next().is_none());
        let more = tr("How it works", "Como funciona");
        harness.get_by_label(more).click();
        harness.run_steps(2);
        assert!(harness.query_all_by_label(&how).next().is_some());
    }
}
