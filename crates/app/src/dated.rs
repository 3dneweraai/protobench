//! The field where a date and a time are typed, such as what a clock is set
//! to.

use eframe::egui::{self, FontId, Key, TextEdit, Ui};
use protobench_project::date;

use crate::{text::tr, theme};

/// The longest one there is, and a little to type in.
const LONGEST: usize = 24;

/// A date to be typed over, called `name`, as wide as there is room for. Enter
/// takes it, and so does a click anywhere else; Escape gives up, and what is
/// no date is not taken. Answers what it was set to, in seconds since 2000,
/// when that is another and within `ends`.
pub(crate) fn field(ui: &mut Ui, name: &str, at: f64, ends: [f64; 2]) -> Option<f64> {
    let t = theme::of(ui);
    let id = ui.make_persistent_id(name);
    let typed: Option<String> = ui.data(|data| data.get_temp(id));
    let mut text = typed.unwrap_or_else(|| date::told(at));
    let read = |text: &str| date::typed(text).filter(|at| (ends[0]..=ends[1]).contains(at));
    let ink = if read(&text).is_some() { t.ink } else { t.warn };
    let field = TextEdit::singleline(&mut text)
        .id(id.with("field"))
        .char_limit(LONGEST)
        .font(FontId::monospace(12.5))
        .text_color(ink)
        .desired_width(f32::INFINITY)
        .margin(egui::Margin::symmetric(8, 5));
    let field = ui.add(field);
    field.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
    if read(&text).is_none() {
        let hint = tr(
            "Year-month-day hour:minute:second",
            "Ano-mês-dia hora:minuto:segundo",
        );
        ui.label(egui::RichText::new(hint).small().color(t.warn));
    }
    if field.has_focus() {
        ui.data_mut(|data| data.insert_temp(id, text));
        return None;
    }
    if !field.lost_focus() {
        return None;
    }
    ui.data_mut(|data| data.remove::<String>(id));
    let gives_up = ui.input(|i| i.key_pressed(Key::Escape));
    read(&text).filter(|to| !gives_up && date::told(*to) != date::told(at))
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, accesskit::Role, vec2};
    use egui_kittest::{Harness, kittest::Queryable as _};

    use super::*;

    /// Types over the date in the field, and presses that key. Answers what it
    /// was then set to.
    fn typed(text: &str, then: Key) -> Option<String> {
        let first = date::read(date::DATE).unwrap();
        let ends = ["2000-01-01T00:00:00", "2099-12-31T23:59:59"];
        let ends = ends.map(|end| date::read(end).unwrap());
        let mut harness = Harness::builder()
            .with_size(vec2(300.0, 120.0))
            .build_ui_state(
                |ui, set: &mut Option<f64>| {
                    let to = field(ui, "Date", set.unwrap_or(first), ends);
                    *set = to.or(*set);
                },
                None,
            );
        harness.run_steps(2);
        let there = harness.get_by_role(Role::TextInput);
        assert_eq!(there.value().unwrap(), "2027-01-01 08:30:00");
        there.click();
        harness.run_steps(2);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
        harness.run_steps(1);
        harness.event(Event::Text(text.to_owned()));
        harness.run_steps(2);
        assert_eq!(*harness.state(), None, "set before it was all typed");
        harness.key_press(then);
        harness.run_steps(3);
        harness.state().map(date::written)
    }

    #[test]
    fn a_date_is_typed_over_and_taken_when_it_is_one() {
        let taken = Some("2027-03-14T15:09:00".to_owned());
        assert_eq!(typed("2027-03-14 15:09", Key::Enter), taken);
        for (text, then) in [
            ("2027-03-14 15:09", Key::Escape),
            ("2027-02-30 15:09", Key::Enter),
            ("1999-12-31 23:59", Key::Enter),
            ("tomorrow", Key::Enter),
        ] {
            assert_eq!(typed(text, then), None, "{text}");
        }
    }
}
