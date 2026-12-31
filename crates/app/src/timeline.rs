//! The run as a line under the bench: dragging along it takes the bench back
//! to any instant, with everything as it was then, and the run goes on from
//! there. It is there once the run is recorded, which is asked for: what it
//! takes in memory is said beside it.
//!
//! How the bench goes back is in `sim/travel.rs`, and what it remembers is a
//! [`Built::remember`](protobench_project::Built::remember). More is in
//! `docs/timeline.md`.

use eframe::egui::{
    Align, Color32, Context, CursorIcon, Id, Label, Layout, Margin, Painter, Pos2, Rect, RichText,
    Role, Sense, Slider, Stroke, Ui, WidgetInfo, style::HandleShape, vec2,
};
use protobench_contracts::{Span, Time};
use protobench_project::{Part, Past};

use crate::{
    app::{App, NARROW},
    bars::{Bar, OnBar, TALL},
    feature::{Action, Feature, Section, Sign, on_desk},
    text::tr,
    theme::{self, Glass, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("timeline")
    .actions(ACTIONS)
    .places(&[("timeline", "the line of the run")])
    .shows(&[("the line of the run", |app| app.sim.remembers().is_some())])
    .tools(on_desk!(crate::mcp::rewind::TOOLS))
    // Among the first to leave: in the window of a laptop the bar is full,
    // and it is in the panel beside the bench.
    .bar(&[
        OnBar::new("timeline", Bar::Run, 45)
            .when_wide()
            .leaves_to_another(7),
        OnBar::new("timeline", Bar::Run, 45).when_narrow().leaves(7),
    ])
    .each_frame(App::timeline_frame);

const ACTIONS: &[Action] = &[
    Action::new(
        "timeline",
        Section::Run,
        [
            "Record the run, to go back in it",
            "Gravar a execução, para voltar no tempo",
        ],
        "timeline time travel rewind record recording replay back past history linha do tempo \
         gravacao rebobinar voltar passado historico",
        Sign::Drawn(record),
        |app, _| app.toggle_recording(),
    )
    .on(|app| app.sim.remembers().is_some())
    .at(32),
    Action::new(
        "end of the run",
        Section::Run,
        [
            "Back to the end of the run",
            "Voltar para o fim da execução",
        ],
        "timeline now present latest last linha do tempo agora presente ultimo",
        Sign::Drawn(to_the_end),
        |app, _| app.go_to_the_end(),
    )
    .unless(|app| {
        (!app.sim.is_back()).then(|| {
            tr(
                "No earlier instant is being looked at",
                "Nenhum instante anterior está sendo visto",
            )
        })
    })
    .at(34),
    Action::new(
        "first problem",
        Section::Run,
        [
            "Go to where the problem began",
            "Ir para onde o problema começou",
        ],
        "timeline danger burned first mark why linha do tempo perigo queimou primeiro marca",
        Sign::Drawn(to_the_mark),
        |app, _| app.go_to_the_problem(),
    )
    .unless(|app| {
        app.sim.marks().next().is_none().then(|| {
            tr(
                "Nothing went wrong in what is recorded",
                "Nada deu errado no que está gravado",
            )
        })
    })
    .at(36),
];

/// What a recording may take, in bytes: past it, the oldest is let go. A page
/// shares its memory with the rest of the browser.
pub(crate) const MOST: usize = if cfg!(target_arch = "wasm32") {
    16_000_000
} else {
    64_000_000
};

/// How tall the line is, for a finger too, and all there is with what is under
/// it.
const LINE: f32 = 24.0;
/// What the handle of the line is as wide as, of its height.
const HANDLE: f32 = 0.4;
/// How wide a mark is to a hand. It is drawn thinner.
const MARK: f32 = 14.0;
const TALLEST: f32 = LINE + TALL + 14.0;

/// What the window last knew of the recording.
#[derive(Debug, Default)]
struct Timeline {
    /// How many times the run had gone on from an earlier instant.
    dropped: Option<u32>,
}

/// The dot of what is being recorded, in its ring.
fn record(painter: &Painter, middle: Pos2, ink: Color32) {
    painter.circle_stroke(middle, 6.5, Stroke::new(1.5, ink));
    painter.circle_filled(middle, 3.0, ink);
}

/// An arrow that ends at a wall.
fn to_the_end(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.5, ink);
    painter.line_segment([at(-6.0, 0.0), at(3.0, 0.0)], stroke);
    painter.line_segment([at(-0.5, -3.5), at(3.0, 0.0)], stroke);
    painter.line_segment([at(-0.5, 3.5), at(3.0, 0.0)], stroke);
    painter.line_segment([at(6.0, -5.5), at(6.0, 5.5)], stroke);
}

/// A mark on a line.
fn to_the_mark(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.5, ink);
    painter.line_segment([at(-6.5, 3.0), at(6.5, 3.0)], stroke);
    painter.line_segment([at(0.0, -5.5), at(0.0, 5.5)], stroke);
}

fn seconds(at: Time) -> f64 {
    (at - Time::ZERO).as_secs_f64()
}

/// Bytes as people read them.
fn megabytes(bytes: usize) -> String {
    if bytes < 1_000_000 {
        return format!("{} kB", bytes.div_ceil(1_000));
    }
    #[allow(clippy::cast_precision_loss)]
    let millions = bytes as f64 / 1e6;
    format!("{millions:.1} MB")
}

/// The instant a place of the line is: a whole millisecond, which is where the
/// steps of the run end, or the very end of it.
fn instant(value: f64, past: &Past) -> Time {
    if value >= seconds(past.to) - 0.0005 {
        return past.to;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let at = (value.max(0.0) * 1e3).round() as u64;
    Time::ZERO + Span::from_ms(at)
}

impl App {
    /// Records the run from now on, or no longer.
    fn toggle_recording(&mut self) {
        if self.sim.remembers().is_some() {
            self.sim.remember(None);
        } else {
            self.record();
        }
    }

    /// Records the run from now on.
    pub(crate) fn record(&mut self) {
        if self.sim.remembers().is_none() {
            self.sim.remember(Some(MOST));
        }
    }

    fn go_to_the_end(&mut self) {
        if let Some(past) = self.sim.past() {
            self.go_to(past.to);
        }
    }

    /// Goes to when the first thing that is dangerous in the run began.
    fn go_to_the_problem(&mut self) {
        let first = self.sim.marks().next().map(|(at, _)| at);
        if let Some(at) = first {
            self.go_to(at);
        }
    }

    /// The button that records, in the panel beside the bench, when it has no
    /// room on its bar. What stops it is with the line of the run.
    pub(crate) fn record_button(&mut self, ui: &mut Ui) {
        if !self.has_left("timeline") || self.sim.remembers().is_some() {
            return;
        }
        let ink = theme::of(ui).ink;
        let name = tr("Record the run", "Gravar a execução");
        let hint = tr(
            "To go back in it, and see what happened before",
            "Para voltar nela, e ver o que aconteceu antes",
        );
        ui.add_space(5.0);
        let button = theme::button_as_tall(ui, theme::FINGER, name, ink, record);
        if button.on_hover_text(hint).clicked() {
            self.toggle_recording();
        }
    }

    /// Shows the bench as it was at an instant of the run.
    pub(crate) fn go_to(&mut self, to: Time) {
        if self.sim.go_to(to) {
            self.renderer.set_scene(&self.gpu.device, &self.sim.scene);
            self.history.was_drawn();
        }
    }

    /// Says it when the run goes on from an earlier instant, whatever made it.
    fn timeline_frame(&mut self, _: &Context) {
        let dropped = self.sim.built.dropped();
        let known = &mut self.states.get_mut::<Timeline>().dropped;
        let before = std::mem::replace(known, dropped);
        if before.zip(dropped).is_some_and(|(was, now)| now > was) {
            self.tell(tr(
                "The run goes on from here: what came after is gone.",
                "A execução segue daqui: o que vinha depois se foi.",
            ));
        }
    }

    /// How much of the bottom of the window it takes. In a narrow one it makes
    /// way for what covers the bench.
    pub(crate) fn timeline_lane(&self, whole: Rect) -> f32 {
        let is_covered = self.files.open || self.listed || self.carry.is_some();
        let is_there = self.sim.remembers().is_some() && !(whole.width() < NARROW && is_covered);
        if is_there { TALLEST + 8.0 } else { 0.0 }
    }

    /// The line, and under it the instant that is looked at, what it all takes
    /// and what there is to do.
    pub(crate) fn timeline_bar(&mut self, ui: &mut Ui, glass: Glass, wide: f32) {
        let past = self.sim.past();
        let is_back = self.sim.is_back();
        glass.panel(ui, 14, Margin::symmetric(12, 6), |ui| {
            let wide = wide - 24.0;
            ui.set_width(wide);
            ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
            self.timeline_line(ui, past.as_ref(), wide);
            ui.horizontal(|ui| {
                ui.set_height(TALL);
                timeline_words(ui, past.as_ref(), is_back, wide);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let name = tr(
                        "Stop recording, and forget it",
                        "Parar de gravar, e esquecer a gravação",
                    );
                    if theme::icon_button(ui, icon::CLOSE, name, false).clicked() {
                        self.sim.remember(None);
                    }
                    let name = tr("Save the run in a file", "Salvar a execução em um arquivo");
                    if theme::drawn_button(ui, name, false, crate::again::save).clicked() {
                        self.save_run();
                    }
                    // Always there, for the rest to stay where it is.
                    ui.add_enabled_ui(is_back, |ui| {
                        let name = tr(
                            "Back to the end of the run",
                            "Voltar para o fim da execução",
                        );
                        if theme::drawn_button(ui, name, false, to_the_end).clicked() {
                            self.go_to_the_end();
                        }
                        let name = tr("Go on from here", "Seguir daqui");
                        let hint = tr(
                            "Runs from this instant. What came after it is gone.",
                            "Roda a partir deste instante. O que vinha depois se perde.",
                        );
                        if theme::main_word(ui, name).on_hover_text(hint).clicked() {
                            self.sim.run_or_pause();
                        }
                    });
                });
            });
        });
    }

    fn timeline_line(&mut self, ui: &mut Ui, past: Option<&Past>, wide: f32) {
        let (from, to) = past.map_or((0.0, 0.0), |past| (seconds(past.from), seconds(past.to)));
        let now = past.map_or(0.0, |past| seconds(past.now));
        let mut value = now.clamp(from, to);
        ui.spacing_mut().slider_width = wide;
        ui.spacing_mut().interact_size.y = LINE;
        let slider = Slider::new(&mut value, from..=to.max(from + 0.001))
            .show_value(false)
            .smart_aim(false)
            .step_by(0.001)
            .handle_shape(HandleShape::Rect {
                aspect_ratio: HANDLE,
            })
            .trailing_fill(true);
        let line = ui.add_enabled(past.is_some(), slider);
        let name = tr("Instant of the run", "Instante da execução");
        line.widget_info(|| WidgetInfo::slider(past.is_some(), value, name));
        let by_hand = line.dragged() || line.drag_stopped() || line.clicked() || line.has_focus();
        if let Some(past) = past.filter(|_| line.changed() && by_hand) {
            let to = instant(value, past);
            if to != past.now {
                self.go_to(to);
            }
        }
        if let Some(at) = self.timeline_marks(ui, line.rect, from, to) {
            self.go_to(at);
        }
    }

    /// Where on the line each problem began. One that is pressed is gone to.
    fn timeline_marks(&self, ui: &mut Ui, line: Rect, from: f64, to: f64) -> Option<Time> {
        // The middle of the handle goes this far to each side.
        let way = line.x_range().shrink(line.height() / 2.5 * HANDLE);
        let ink = theme::of(ui).danger;
        let mut asked = None;
        for (n, (at, finding)) in self.sim.marks().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            let share = ((seconds(at) - from) / (to - from).max(0.001)) as f32;
            let x = way.min + way.span() * share.clamp(0.0, 1.0);
            let middle = Pos2::new(x, line.center().y);
            let rect = Rect::from_center_size(middle, vec2(MARK, LINE));
            // Only a press is its own: a drag that begins on it is the line's.
            let mark = ui.interact(rect, Id::unique(("mark", n)), Sense::click());
            let words = finding.words(&self.sim.opened.project, tr, Part::called);
            let told = format!("{:.3} s: {}", seconds(at), words.what);
            mark.widget_info(|| WidgetInfo::labeled(Role::Button, true, &told));
            let thick = if mark.hovered() || mark.has_focus() {
                4.0
            } else {
                2.5
            };
            let tick = Rect::from_center_size(middle, vec2(thick, LINE - 8.0));
            ui.painter().rect_filled(tick, 1.0, ink);
            let mark = mark.on_hover_cursor(CursorIcon::PointingHand);
            if mark.on_hover_text(told).clicked() {
                asked = Some(at);
            }
        }
        asked
    }
}

/// The instant that is looked at, and what the recording takes.
fn timeline_words(ui: &mut Ui, past: Option<&Past>, is_back: bool, wide: f32) {
    let t = theme::of(ui);
    let mut say = |text: RichText| ui.add(Label::new(text).selectable(false));
    let Some(past) = past else {
        let text = tr(
            "It starts when the bench runs",
            "Começa quando a bancada roda",
        );
        say(RichText::new(text)
            .font(theme::regular(12.0))
            .color(t.ink_dim));
        return;
    };
    let (now, to) = (seconds(past.now), seconds(past.to));
    let ink = if is_back { t.accent } else { t.ink };
    say(theme::figure(format!("{now:.3} s"), 12.5, ink));
    if is_back && wide > 480.0 {
        let text = format!("{:.3} s {}", to - now, tr("before the end", "antes do fim"));
        say(RichText::new(text)
            .font(theme::regular(12.0))
            .color(t.ink_dim));
    }
    let taken = say(theme::figure(megabytes(past.bytes), 11.5, t.ink_dim));
    taken.on_hover_text(format!(
        "{} {} {} {}.",
        tr(
            "The memory this recording takes. It keeps the run from",
            "A memória que esta gravação ocupa. Ela guarda a execução desde",
        ),
        format_args!("{:.1} s;", seconds(past.from)),
        tr(
            "the oldest is let go once it takes",
            "o mais antigo sai quando ela chega a",
        ),
        megabytes(past.most),
    ));
}

#[cfg(test)]
mod tests;
