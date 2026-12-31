//! Since when something does not work: what a run that is recorded has of the
//! last time it did. It is looked for only when it is asked for, back from the
//! instant that is looked at, and the bench is taken there.

use std::time::Duration;

use eframe::egui::{Color32, Label, Painter, Pos2, RichText, Stroke, Ui, vec2};
use protobench_contracts::Time;
use protobench_core::BenchError;
use protobench_project::{Answer, Built, Check, Look, Search, Sought};
use web_time::Instant;

use super::Asking;
use crate::{
    app::App,
    text::tr,
    theme::{self, FINGER, Tokens},
};

/// For how long it is looked for at one click: the window stands still
/// meanwhile. The next click goes on from where that one got to.
const AT_ONCE: Duration = Duration::from_millis(1_500);

/// What came of it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Since {
    /// It worked until then.
    Worked(Time),
    /// The pin last changed then, which is all that is known.
    Changed(Time),
    /// The pin was the same all along, back to there, and there is more to
    /// look at before it.
    Further(Time),
    /// It was the same in all of what is recorded, which begins there.
    Never(Time),
}

impl Since {
    /// Goes on with a search in what the bench remembers. The bench is left
    /// anywhere.
    fn find(
        built: &mut Built,
        answer: &Answer,
        search: &mut Search,
        at_once: Duration,
    ) -> Result<Self, BenchError> {
        let began = Instant::now();
        let first = built.past().map_or(Time::ZERO, |past| past.from);
        loop {
            match built.look(search)? {
                Look::Found(found) => {
                    let until = answer.worked_until(&found);
                    return Ok(until.map_or(Self::Changed(found.at()), Self::Worked));
                }
                Look::Further(at) if began.elapsed() >= at_once => return Ok(Self::Further(at)),
                Look::Further(_) => {}
                Look::Nowhere => return Ok(Self::Never(first)),
            }
        }
    }

    /// It in words, of the pin it is about.
    fn words(self, pin: &str) -> String {
        let (before, after, at) = match self {
            Self::Worked(at) => (
                tr("It worked until here.", "Funcionava até aqui."),
                tr("changed at", "mudou em"),
                at,
            ),
            Self::Changed(at) => (
                tr("It last changed here.", "A última mudança foi aqui."),
                tr("changed at", "mudou em"),
                at,
            ),
            Self::Further(at) => (
                tr(
                    "Not found yet. Ask again to look further back.",
                    "Ainda não achei. Peça de novo pra olhar mais pra trás.",
                ),
                tr("did not change since", "não mudou desde"),
                at,
            ),
            Self::Never(at) => (
                tr(
                    "It never worked in what is recorded.",
                    "Nunca funcionou no que está gravado.",
                ),
                tr("did not change since", "não mudou desde"),
                at,
            ),
        };
        let seconds = (at - Time::ZERO).as_secs_f64();
        format!("{before} {pin} {after} {seconds:.3} s.")
    }
}

/// What the button of it is called.
fn asks(answer: &Answer) -> &'static str {
    match answer.stop().map(|step| step.check) {
        Some(Check::High | Check::Low) => tr("When did it stop?", "Quando parou?"),
        _ => tr("When did it last change?", "Quando mudou pela última vez?"),
    }
}

/// A clock that is turned back.
fn back(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    painter.circle_stroke(middle, 6.5, stroke);
    painter.line_segment([middle, middle + vec2(0.0, -4.0)], stroke);
    painter.line_segment([middle, middle + vec2(-3.0, 0.0)], stroke);
}

/// The button, where there is something to look for and a recording to look
/// in; or that a recording would tell. Answers whether it was clicked.
pub(super) fn button(ui: &mut Ui, t: Tokens, answer: &Answer, is_recorded: bool) -> bool {
    if answer.sought().is_none() {
        return false;
    }
    if is_recorded {
        return theme::button_as_tall(ui, FINGER, asks(answer), t.accent, back).clicked();
    }
    let hint = tr(
        "While the run is recorded, this also finds when it stopped.",
        "Com a execução sendo gravada, aqui também se acha quando parou.",
    );
    let hint = RichText::new(hint).font(theme::regular(11.0));
    ui.add(Label::new(hint.color(t.ink_faint)).wrap());
    false
}

impl App {
    /// Takes the bench to when it stopped, and says what is there.
    pub(super) fn go_to_since(&mut self, answer: &Answer) {
        let Some(sought) = answer.sought() else {
            return;
        };
        let Sought::Pins(pins) = &sought else { return };
        let Some(pin) = pins.first().map(ToString::to_string) else {
            return;
        };
        let now = self.sim.built.bench.now();
        let begun = self.states.get_mut::<Asking>().search.take();
        // One that was begun here, for the same, is gone on with.
        let begun = begun.filter(|(wish, search)| *wish == answer.wish && search.from() == now);
        let mut search = begun.map_or_else(|| self.sim.built.search(sought), |(_, search)| search);
        match Since::find(&mut self.sim.built, answer, &mut search, AT_ONCE) {
            Ok(since) => {
                // Where the bench was left, and what the window shows of it,
                // are one again from here.
                self.go_to(match since {
                    Since::Worked(at) | Since::Changed(at) => at,
                    Since::Further(_) | Since::Never(_) => now,
                });
                if matches!(since, Since::Further(_)) {
                    self.states.get_mut::<Asking>().search = Some((answer.wish, search));
                }
                self.tell(&since.words(&pin));
            }
            Err(error) => self.sim.error = Some(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests;
