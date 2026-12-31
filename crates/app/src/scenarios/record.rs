//! A scenario made by using the bench: it is turned on again, and what a person
//! presses, turns and types from then on is written with its times. What must
//! be true after each thing is theirs to say.

use eframe::egui::{
    self, Align2, Color32, Context, CornerRadius, Frame, Id, Margin, Painter, Pos2, RichText,
    Stroke, vec2,
};
use protobench_project::{Kind, Project};
use protobench_scenario::Recorder;

use super::Texts;
use crate::{
    app::{App, BAR, EDGE, NARROW},
    text::tr,
    theme,
};

/// What is being recorded, and what was with no folder to be kept in.
#[derive(Debug, Default)]
pub(super) struct Tape {
    /// The project as it was when the board was turned on.
    of: Option<Project>,
    pub(super) made: Texts,
}

/// What records, as it is drawn everywhere.
pub(super) fn dot(painter: &Painter, middle: Pos2, ink: Color32) {
    painter.circle_stroke(middle, 6.0, Stroke::new(1.5, ink));
    painter.circle_filled(middle, 3.0, ink);
}

/// How what must be true is said, at the top of the file, about a light of the
/// project when it has one.
fn hint(project: &Project) -> String {
    let mut parts = project.parts.iter();
    let Some(light) = parts.find(|part| matches!(part.kind, Kind::Led { .. })) else {
        return String::new();
    };
    let say = tr(
        "Say what must be true after each thing, such as",
        "Diga o que tem de ser verdade depois de cada coisa, como",
    );
    format!(
        "# {say}:\n#   - expect: {{ {}: lit }}\n#     within: 100 ms\n",
        light.id
    )
}

impl App {
    /// Whether what is done on the bench is being recorded.
    pub(super) fn is_recording(&self) -> bool {
        self.states.get::<Tape>().of.is_some()
    }

    /// Turns the board on again, and takes note of what is done from then on.
    pub(super) fn record_scenario(&mut self) {
        self.clear_the_bench();
        (self.carry, self.grabbed, self.held) = (None, None, None);
        self.said = None;
        // What was held down is let go of before it is turned on.
        self.sim.hold(None);
        self.sim.restart();
        self.sim.running = true;
        self.sim.recorder = Some(Recorder::default());
        self.states.get_mut::<Tape>().of = Some(self.sim.opened.project.clone());
    }

    /// Says that it is being recorded, and how to stop, over the bench.
    pub(super) fn recording_frame(&mut self, ctx: &Context) {
        if !self.is_recording() {
            return;
        }
        if self.sim.recorder.is_none() {
            // The board was turned on again, or has another circuit: what was
            // done is of a bench that is not there.
            self.states.get_mut::<Tape>().of = None;
            self.tell(tr(
                "The bench began again, so the recording was left.",
                "A bancada recomeçou, então a gravação foi deixada.",
            ));
            return;
        }
        if self.github.account.is_none() {
            self.sim.recorder = None;
            self.states.get_mut::<Tape>().of = None;
            return;
        }
        let t = theme::tokens(ctx.global_style().visuals.dark_mode);
        // Under the bars: there are two rows of them in a narrow window.
        let rows = if self.whole_rect.width() < NARROW {
            2.0
        } else {
            1.0
        };
        #[allow(unused_mut)] // There are no assistants in the browser.
        let mut down = EDGE + rows * (BAR + 8.0);
        #[cfg(not(target_arch = "wasm32"))]
        if self.has_company() {
            // And under who else is at work.
            down += 42.0;
        }
        let area =
            egui::Area::new(Id::unique("recording")).anchor(Align2::CENTER_TOP, vec2(0.0, down));
        let stop = area.show(ctx, |ui| {
            let frame = Frame::new()
                .fill(t.surface)
                .stroke(Stroke::new(1.0, t.rule_strong))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::symmetric(12, 6));
            let shown = frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(14.0, theme::FINGER), egui::Sense::hover());
                    dot(ui.painter(), rect.center(), t.danger);
                    let use_it = tr("Recording: use the bench", "Gravando: use a bancada");
                    let words = RichText::new(use_it).font(theme::medium(13.0));
                    ui.label(words.color(t.ink));
                    theme::main_word(ui, tr("Stop", "Parar")).clicked()
                })
            });
            shown.inner.inner
        });
        if stop.inner {
            self.stop_recording(ctx);
        }
    }

    /// Writes what was done: beside the project where it is a file, and else
    /// for the person to paste where they want it.
    fn stop_recording(&mut self, ctx: &Context) {
        let until = self.sim.steps();
        let recorder = self.sim.recorder.take();
        let project = self.states.get_mut::<Tape>().of.take();
        let (Some(recorder), Some(project)) = (recorder, project) else {
            return;
        };
        if recorder.is_empty() {
            self.tell(tr(
                "Nothing was pressed, turned or typed, so there is nothing to keep.",
                "Nada foi apertado, girado ou digitado, então não há o que guardar.",
            ));
            return;
        }
        let name = tr("What was recorded", "O que foi gravado");
        let text = hint(&project) + &recorder.write(name, &project, until);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = self.file.as_ref().and_then(crate::follow::File::path) {
            match crate::trials::keep(path, &text) {
                Ok(file) => {
                    let kept = tr(
                        "It is kept. Say in this file what must be true after each thing:",
                        "Está guardado. Diga neste arquivo o que tem de ser verdade depois de cada \
                         coisa:",
                    );
                    self.open_scenarios_with(format!("{kept} {file}"));
                }
                Err(why) => self.tell(&why),
            }
            return;
        }
        let made = &mut self.states.get_mut::<Tape>().made;
        let file = super::recorded(made.len() + 1);
        made.push((file.clone(), text.clone()));
        ctx.copy_text(text);
        let copied = tr(
            "It is here until this window closes, and it was copied. Paste it beside your project, \
             in",
            "Ele fica aqui até esta janela fechar, e foi copiado. Cole ao lado do seu projeto, em",
        );
        self.open_scenarios_with(format!("{copied} {file}"));
    }
}

#[cfg(test)]
mod tests;
