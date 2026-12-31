//! The logic analyzer: what some points of the circuit did, change by change,
//! and what was said on them. Its traces are over the bench, and it goes on
//! recording while they are put away, for the person to press what is on the
//! bench meanwhile.

use eframe::egui::{
    self, Align, Color32, Context, FontId, Id, Key, Layout, Modal, Modifiers, Painter, Pos2, Rect,
    RichText, Sense, Shape, Stroke, Ui, UiBuilder, pos2, vec2,
};
use protobench_instruments::{Level, hertz, time};

use crate::{
    app::App,
    bars::{Bar, OnBar},
    feature::{Action, Feature, Section, Sheet, Sign, on_desk},
    text::tr,
    theme::{self, Glass, icon},
};

mod screen;
mod setup;
mod table;
mod tape;
#[cfg(not(target_arch = "wasm32"))]
mod tools;

pub(crate) use tape::number;
use tape::{Analyzer, Stage};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use tools::{ms, run, too_long};

/// What the analyzer adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("analyzer")
    .actions(ACTIONS)
    .shows(&[("the logic analyzer", |app| {
        app.states.get::<Analyzer>().open
    })])
    .sheet(Sheet::new(
        |app| app.states.get::<Analyzer>().open,
        |app| app.states.get_mut::<Analyzer>().open = false,
        App::analyzer,
    ))
    .each_frame(App::analyzer_frame)
    .bar(&[
        // It goes on with the traces put away: the button says so.
        OnBar::new("analyzer", Bar::Instruments, 10)
            .lit(|app| app.states.get::<Analyzer>().stage != Stage::Stopped),
    ])
    .tools(on_desk!(tools::TOOLS));

const ACTIONS: &[Action] = &[Action::new(
    "analyzer",
    Section::Panels,
    ["Logic analyzer", "Analisador lógico"],
    "signals decoder protocol i2c spi uart capture trigger vcd edges sinais decodificador \
     protocolo captura gatilho bordas logica",
    Sign::Drawn(sign),
    |app, _| app.toggle_analyzer(),
)
.key(Modifiers::NONE, Key::C)
.on(|app| app.states.get::<Analyzer>().open)
.at(45)];

/// Narrower than this, the sheet is all of the window.
const WHOLE: f32 = 700.0;

/// Three lines of high and low.
fn sign(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.4, ink);
    let lines: [&[f32]; 3] = [&[-2.5, 2.0], &[-5.0, 0.0, 5.0], &[1.0]];
    for (turns, top) in lines.into_iter().zip([-6.5, -1.5, 3.5]) {
        let y = |up: bool| middle.y + top + if up { 0.0 } else { 3.2 };
        let mut up = false;
        let mut points = vec![pos2(middle.x - 7.5, y(up))];
        for turn in turns {
            points.push(pos2(middle.x + turn, y(up)));
            up = !up;
            points.push(pos2(middle.x + turn, y(up)));
        }
        points.push(pos2(middle.x + 7.5, y(up)));
        painter.add(Shape::line(points, stroke));
    }
}

impl App {
    fn toggle_analyzer(&mut self) {
        let analyzer = self.states.get_mut::<Analyzer>();
        analyzer.open = !analyzer.open;
        if analyzer.open {
            analyzer.wake(&mut self.sim);
        }
    }

    /// Goes on recording, with the traces in sight or not.
    fn analyzer_frame(&mut self, _ctx: &Context) {
        let analyzer = self.states.get_mut::<Analyzer>();
        if !analyzer.open && analyzer.stage == Stage::Stopped {
            return;
        }
        let before = analyzer.found;
        analyzer.follow(&mut self.sim, self.now);
        let Some(found) = analyzer
            .found
            .filter(|_| before.is_none() && !analyzer.open)
        else {
            return;
        };
        let what = analyzer.waits_for(&self.sim);
        let caught = tr("The logic analyzer caught", "O analisador lógico pegou");
        self.tell(&format!("{caught} {what}: {}", time(found)));
    }

    /// The sheet, while it is open.
    fn analyzer(&mut self, ctx: &Context, glass: Glass) {
        if !self.states.get::<Analyzer>().open {
            return;
        }
        let whole = ctx.content_rect();
        let is_whole = whole.width() < WHOLE;
        let size = if is_whole {
            whole.size()
        } else {
            let room = whole.size() - vec2(48.0, 48.0);
            vec2(room.x.min(1_600.0), room.y.min(1_100.0))
        };
        let shown = Modal::new(Id::unique("analyzer"))
            .backdrop_color(Color32::from_black_alpha(130))
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let (sheet, _) = ui.allocate_exact_size(size, Sense::hover());
                glass.sheet(ui, sheet, if is_whole { 0 } else { 20 });
                let pad = if is_whole { 12.0 } else { 20.0 };
                let inside = UiBuilder::new().max_rect(sheet.shrink(pad));
                ui.scope_builder(inside, |ui| self.analyzer_sheet(ui, glass, is_whole))
                    .inner
            });
        if shown.inner || shown.should_close() {
            self.states.get_mut::<Analyzer>().open = false;
        }
    }

    /// All that is on the sheet. Answers whether it is to be put away.
    fn analyzer_sheet(&mut self, ui: &mut Ui, glass: Glass, is_small: bool) -> bool {
        let t = theme::of(ui);
        ui.spacing_mut().item_spacing.y = 8.0;
        let mut is_done = false;
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            let title = tr("Logic analyzer", "Analisador lógico");
            ui.label(RichText::new(title).font(theme::bold(18.0)).color(t.ink));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let name = tr("Close", "Fechar");
                is_done = theme::icon_button(ui, icon::CLOSE, name, false).clicked();
                if !is_small {
                    let exact = tr(
                        "Every change at the picosecond it happened: nothing is sampled, so no \
                         glitch is missed",
                        "Cada mudança no picossegundo em que aconteceu: nada é amostrado, então \
                         nenhum glitch escapa",
                    );
                    ui.label(
                        RichText::new(exact)
                            .font(theme::regular(12.0))
                            .color(t.ink_dim),
                    );
                }
            });
        });
        self.analyzer_tools(ui, glass);

        let left = ui.available_size();
        let analyzer = self.states.get_mut::<Analyzer>();
        if analyzer.lines.is_empty() {
            let nothing = tr(
                "Nothing is wired on this bench yet. Choose what to record in Points.",
                "Nada está ligado nesta bancada ainda. Escolha o que gravar em Pontos.",
            );
            ui.add_space(left.y * 0.3);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(nothing)
                        .font(theme::regular(14.0))
                        .color(t.ink_dim),
                );
            });
            return is_done;
        }
        // The names have a place of their own beside the traces.
        let names = if is_small { 76.0 } else { 112.0 };
        let has_talk = !analyzer.buses.is_empty();
        let status = 22.0;
        let tall = if has_talk {
            (left.y - status) * 0.6
        } else {
            left.y - status - 8.0
        };
        let under = analyzer.screen(ui, vec2(left.x, tall), names);
        self.analyzer_status(ui, under, status);
        if has_talk {
            let size = ui.available_size();
            let analyzer = self.states.get_mut::<Analyzer>();
            ui.scope(|ui| analyzer.talk(ui, size));
        }
        is_done
    }

    /// A line under the traces: what is under the hand, or between the
    /// cursors, and where the recording is at.
    fn analyzer_status(&self, ui: &mut Ui, under: Option<(usize, u64)>, tall: f32) {
        let t = theme::of(ui);
        let analyzer = self.states.get::<Analyzer>();
        let apart = analyzer.cursors.map(|[one, other]| {
            let apart = one.abs_diff(other);
            #[allow(clippy::cast_precision_loss)]
            let pace = (apart > 0).then(|| format!(" · {}", hertz(1e12 / apart as f64)));
            format!("A → B: {}{}", time(apart), pace.unwrap_or_default())
        });
        let pulse = under.and_then(|(line, at)| {
            let (level, long) = analyzer.pulse_at(line, at)?;
            let is = match level {
                Level::High => tr("high for", "alto por"),
                Level::Low => tr("low for", "baixo por"),
                Level::Open => tr("held by nothing for", "sem nada que segure por"),
            };
            let name = analyzer.tape.capture()?.names().get(line)?;
            Some(format!("{name}: {is} {}", time(long)))
        });
        let stage = match analyzer.stage {
            _ if !self.sim.running => {
                tr("The bench is paused", "A bancada está pausada").to_owned()
            }
            Stage::Rolling => tr("Recording", "Gravando").to_owned(),
            Stage::Waiting(_) => tr("Waiting", "Esperando").to_owned(),
            Stage::Found(at) => format!("{} {}", tr("Caught at", "Pego em"), time(at)),
            Stage::Stopped => tr("Stopped", "Parado").to_owned(),
        };
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), tall), Sense::hover());
        let font = FontId::monospace(11.5);
        let stage_text = ui
            .painter()
            .layout_no_wrap(stage, theme::medium(12.0), t.ink_dim);
        let right = row.right() - stage_text.size().x;
        let at = pos2(right, row.center().y - stage_text.size().y / 2.0);
        ui.painter().galley(at, stage_text, t.ink_dim);
        let told: Vec<String> = [apart, pulse].into_iter().flatten().collect();
        let told = told.join("   ");
        let room = Rect::from_min_max(row.min, pos2(right - 10.0, row.bottom()));
        let text = crate::files::one_line(ui, &told, font, t.ink, room.width());
        let at = pos2(room.left(), room.center().y - text.size().y / 2.0);
        ui.painter().galley(at, text, t.ink);
    }
}

#[cfg(test)]
mod tests;
