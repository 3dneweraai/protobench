//! A run in a file: the project as it was when the power came, its program,
//! and all that was done to it since, for anybody to have the very same run on
//! another computer, and to go back in it. The file is a
//! [`Bundle`](crate::Bundle), which any Protobench opens.
//!
//! It is opened by doing it all again, apart from the bench there is, which
//! stays as it is until the other is ready. More is in `docs/timeline.md`.

use eframe::egui::{
    self, Color32, Context, Id, Margin, Modal, Painter, Pos2, ProgressBar, RichText, Stroke, vec2,
};

use protobench_project::Project;

use crate::{
    App, Bundle,
    feature::{Action, Feature, Section, Sheet, Sign},
    sim::{Again, Went},
    text::tr,
    theme::{self, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("again")
    .actions(ACTIONS)
    .sheet(Sheet::to_answer(|app| {
        app.states.get::<Coming>().run.is_some()
    }))
    .each_frame(App::again_frame);

const ACTIONS: &[Action] = &[Action::new(
    "save run",
    Section::Run,
    ["Save the run in a file", "Salvar a execução em um arquivo"],
    "keep export replay share repeat guardar exportar repetir \
     compartilhar",
    Sign::Drawn(save),
    |app, _| app.save_run(),
)
.unless(|app| app.sim.replay().is_none().then(too_long))
.at(35)];

/// How long a picture of the window may take of it, in seconds.
const BUDGET: f64 = 0.03;

/// The run that is being done again, to be opened.
#[derive(Default)]
struct Coming {
    run: Option<Run>,
}

struct Run {
    again: Again,
    /// What its program was made from.
    code: Option<String>,
}

fn too_long() -> &'static str {
    tr(
        "Too much was done in this run to keep it all: start it over",
        "Foi feita coisa demais nesta execução para guardar tudo: recomece",
    )
}

/// An arrow into a tray.
pub(crate) fn save(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.5, ink);
    painter.line_segment([at(0.0, -6.5), at(0.0, 2.0)], stroke);
    painter.line_segment([at(-3.5, -1.5), at(0.0, 2.0)], stroke);
    painter.line_segment([at(3.5, -1.5), at(0.0, 2.0)], stroke);
    painter.line_segment([at(-6.0, 2.5), at(-6.0, 6.0)], stroke);
    painter.line_segment([at(-6.0, 6.0), at(6.0, 6.0)], stroke);
    painter.line_segment([at(6.0, 6.0), at(6.0, 2.5)], stroke);
}

/// Shows how far it is. Whether the person still waits.
fn is_waited_for(ctx: &Context, again: &Again) -> bool {
    let t = theme::tokens(ctx.global_style().visuals.dark_mode);
    let (at, to) = again.seconds();
    let frame = egui::Frame::new()
        .fill(t.surface)
        .stroke(Stroke::new(1.0, t.rule_strong))
        .corner_radius(16)
        .inner_margin(Margin::same(20));
    let shown = Modal::new(Id::unique("a run done again"))
        .backdrop_color(Color32::from_black_alpha(90))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 72.0).min(340.0));
            ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
            let title = tr("Doing the run again", "Refazendo a execução");
            ui.label(RichText::new(title).font(theme::bold(16.0)).color(t.ink));
            #[allow(clippy::cast_possible_truncation)]
            let share = if to > 0.0 { (at / to) as f32 } else { 1.0 };
            ui.add(ProgressBar::new(share).desired_height(6.0).fill(t.accent));
            let of = tr("of", "de");
            let far = format!("{at:.1} s {of} {to:.1} s");
            ui.label(theme::figure(far, 12.0, t.ink_dim));
            let stop = tr(
                "Stop, and keep my bench",
                "Parar, e ficar com a minha bancada",
            );
            theme::button(ui, icon::CLOSE, stop, t.ink).clicked()
        });
    !(shown.inner || shown.should_close())
}

/// What the source of a project that came in a file is called. Anybody writes
/// one: a name that leads to another folder is no name.
fn called(project: &Project, code: &str) -> String {
    let is_plain = |name: &&String| !name.contains(['/', '\\', ':']) && *name != "..";
    if let Some(name) = project.source.as_ref().filter(is_plain) {
        return name.clone();
    }
    let name = crate::code::source_name(&project.firmware);
    // A page compiles nothing, and calls them all the same.
    #[cfg(target_arch = "wasm32")]
    let _ = code;
    #[cfg(not(target_arch = "wasm32"))]
    let name = {
        let ending = crate::firmware::Written::of(code).ending();
        let name = std::path::Path::new(&name).with_extension(ending);
        name.to_string_lossy().into_owned()
    };
    name
}

impl App {
    /// The text of the run so far, from when the power came to its end. One
    /// that is `for_others` says nothing of where the project is published,
    /// which has the name of an account in it.
    pub(crate) fn run_in_text(&self, for_others: bool) -> Option<String> {
        let (mut first, replay) = self.sim.replay()?;
        let source = self.github.source_of(&first.project, &first.program);
        let code = source.as_ref().map(|(_, text)| text.as_str());
        if for_others {
            first.project.repository = None;
        }
        Bundle::write_run(&first.project, &first.program, code, &replay).ok()
    }

    /// Saves it among what the person downloads, and says where.
    pub(crate) fn save_run(&mut self) {
        let Some(text) = self.run_in_text(false) else {
            return self.tell(too_long());
        };
        let slug = protobench_publish::slug(&self.sim.opened.project.name);
        let name = format!("{slug}-{}", tr("run", "execucao"));
        let folder = self.folder_to_keep_in();
        self.save_file(&name, "json", text.as_bytes(), folder.as_deref());
    }

    /// Opens the text of a run, or of a project with its program and no run.
    pub(crate) fn open_run(&mut self, name: &str, text: &str) {
        let bundle = match Bundle::read(text) {
            Ok(bundle) => bundle,
            Err(error) => return self.tell(&format!("{name}: {error}.")),
        };
        self.open_bundle(name, bundle);
    }

    pub(crate) fn open_bundle(&mut self, name: &str, bundle: Bundle) {
        let Bundle { opened, code, run } = bundle;
        let (replay, wrong) = match run {
            Ok(replay) => (replay.unwrap_or_default(), None),
            // The project is good all the same.
            Err(error) => (protobench_project::Replay::default(), Some(error)),
        };
        let watched: Vec<_> = self.sim.channels.iter().map(|channel| channel.at).collect();
        match Again::new(opened, replay, crate::timeline::MOST, &watched) {
            Ok(again) => {
                self.states.get_mut::<Coming>().run = Some(Run { again, code });
                if let Some(error) = wrong {
                    self.tell(&format!("{name}: {error}."));
                }
            }
            Err(error) => self.tell(&format!("{name}: {error}.")),
        }
    }

    /// Goes on with the one that is coming, and shows how far it is.
    fn again_frame(&mut self, ctx: &Context) {
        let Some(mut run) = self.states.get_mut::<Coming>().run.take() else {
            return;
        };
        match run.again.go(BUDGET) {
            Went::On if is_waited_for(ctx, &run.again) => {
                self.states.get_mut::<Coming>().run = Some(run);
                ctx.request_repaint();
            }
            // The person did not want to wait.
            Went::On => {}
            Went::Through(is_same) => {
                self.take_run(run);
                if is_same == Some(false) {
                    self.tell(tr(
                        "This run did not go as it had gone when it was saved: another version \
                         of Protobench made it.",
                        "Esta execução não foi como tinha sido quando foi salva: ela é de outra \
                         versão do Protobench.",
                    ));
                }
            }
            Went::Wrong(error) => {
                let what = tr(
                    "The run could not be done again:",
                    "Não deu para refazer a execução:",
                );
                self.tell(&format!("{what} {error}."));
            }
        }
    }

    /// It takes the place of what is on the bench, which can be taken back.
    fn take_run(&mut self, run: Run) {
        let mut sim = run.again.sim();
        sim.follows(&self.sim);
        let before = self.sim.opened.clone();
        let project = sim.opened.project.clone();
        self.leave_for(&project);
        let source = run.code.map(|code| (called(&project, &code), code));
        self.github.came_with(&sim.opened.program, source);
        self.trail_change(&project);
        self.sim = sim;
        self.settle();
        self.remember(before);
    }
}

#[cfg(test)]
pub(crate) mod tests;
