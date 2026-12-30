//! Working with an assistant at the same time: the window says who is
//! connected, tells what was just done, marks it on the bench, and lets it be
//! taken back. What each `protobench mcp` tells comes by [`crate::live`].

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};
use protobench_project::{Last, Project, Terminal};
use protobench_view::Thing;

use crate::{
    App, Opened,
    feature::Feature,
    files::one_line,
    follow,
    live::{self, Act, Present},
    text::tr,
    theme::{self, Glass, Tokens, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature =
    Feature::new("company").places(&[("company", "the assistants")]);

/// How often it is asked who is there, in seconds.
const LOOK: f64 = 0.4;
/// How far apart a file is written and an assistant is at something, at most,
/// for the one to be of the other's doing, in milliseconds.
const FRESH: u64 = 10_000;
/// How long what it changed stays marked on the bench, in seconds.
const MARKED: f64 = 6.0;
/// How long what it did is told with nobody asking, in milliseconds.
/// A test draws in as long as it takes, on whatever computer it is.
const TOLD: u64 = if cfg!(test) { 600_000 } else { 12_000 };
/// How long until it is said for how long it has been quiet, in milliseconds.
const QUIET: u64 = 8_000;
/// How many of the last things show when asked for, and with nobody asking.
const LINES: usize = 7;
const BRIEF: usize = 3;
/// How many are kept.
const FEED: usize = 40;
/// How many changes of an assistant can be taken back.
const MEMORY: usize = 20;
/// How wide the panel is, and how tall a line of it.
const WIDE: f32 = 296.0;
const LINE: f32 = 20.0;

/// Something an assistant did, and who that was.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    id: String,
    who: String,
    act: Act,
}

/// What is marked on the bench: a part by its name, a wire by its ends.
#[derive(Debug, Clone, PartialEq)]
enum Marked {
    Part(String),
    Wire([Terminal; 2]),
}

/// Who else is at work, and what they did.
#[derive(Debug, Default)]
pub(crate) struct Company {
    /// When to ask again, in seconds of the window.
    next: f64,
    present: Vec<Present>,
    feed: Vec<Line>,
    /// Whether all that was done is to be shown.
    open: bool,
    marks: Vec<(Marked, f64)>,
    /// What an assistant changed, as it was and as it left it.
    done: Vec<(Opened, Opened)>,
}

impl Company {
    /// Asks who is there and what they did.
    fn look(&mut self, folder: &Path) {
        self.present = live::present(folder);
        for there in &self.present {
            let who = live::called(&there.state.client);
            for act in &there.state.acts {
                let known = |line: &Line| line.id == there.id && line.act.n >= act.n;
                if self.feed.iter().any(known) {
                    continue;
                }
                let again = |line: &Line| {
                    let last = &line.act;
                    line.id == there.id
                        && (&*last.tool, &*act.tool) == ("read", "read")
                        && last.project == act.project
                };
                if self.feed.last().is_some_and(again) {
                    self.feed.pop();
                }
                self.feed.push(Line {
                    id: there.id.clone(),
                    who: who.clone(),
                    act: act.clone(),
                });
            }
        }
        self.feed.sort_by_key(|line| line.act.at);
        let over = self.feed.len().saturating_sub(FEED);
        self.feed.drain(..over);
    }

    /// Those on this project, and whether it is them: when there is none,
    /// all that are connected.
    fn at(&self, key: Option<&str>) -> (Vec<&Present>, bool) {
        let is_here = |there: &&Present| key.is_some() && there.state.project.as_deref() == key;
        let here: Vec<&Present> = self.present.iter().filter(is_here).collect();
        if here.is_empty() {
            (self.present.iter().collect(), false)
        } else {
            (here, true)
        }
    }
}

/// For how long, in the fewest letters.
fn lasting(milliseconds: u64) -> String {
    match milliseconds / 1_000 {
        0 | 1 => tr("now", "agora").to_owned(),
        s @ 2..60 => format!("{s} s"),
        s @ 60..3_600 => format!("{} min", s / 60),
        s => format!("{} h", s / 3_600),
    }
}

/// The name of a file, without the folders it is in.
fn file_name(path: &str) -> String {
    let name = Path::new(path).file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// What an assistant is at right now.
fn doing(tool: &str) -> &'static str {
    match tool {
        "build" => tr("building…", "montando…"),
        "check" => tr("looking for problems…", "procurando problemas…"),
        "fix" => tr("fixing it…", "consertando…"),
        "duplicate" => tr("copying parts…", "copiando componentes…"),
        "restore" => tr("going back to a version…", "voltando a uma versão…"),
        "run" => tr("trying it…", "testando…"),
        "show" => tr("opening the window…", "abrindo a janela…"),
        "send" => tr("sending it to the board…", "enviando para a placa…"),
        "report" => tr("writing a report…", "escrevendo um relato…"),
        _ => tr("reading…", "lendo…"),
    }
}

/// What was done, in a line, and whether something is wrong with it.
fn told(act: &Act) -> (String, bool) {
    if let Some(why) = &act.refused {
        let what = match act.tool.as_str() {
            "build" => tr("build refused:", "montagem recusada:"),
            _ => tr("not done:", "não feito:"),
        };
        return (format!("{what} {why}"), true);
    }
    let text = match act.tool.as_str() {
        "build" | "fix" | "duplicate" | "restore" => {
            let changes = &act.changes;
            let mut all = Vec::new();
            for (names, what) in [
                (&changes.added, tr("added", "pôs")),
                (&changes.removed, tr("took away", "tirou")),
                (&changes.changed, tr("changed", "mudou")),
            ] {
                if !names.is_empty() {
                    all.push(format!("{what} {}", names.join(", ")));
                }
            }
            let wires = |count: usize| match count {
                1 => tr("1 wire", "1 fio").to_owned(),
                _ => format!("{count} {}", tr("wires", "fios")),
            };
            match (changes.wired.len(), changes.unwired.len()) {
                (0, 0) => {}
                (new, 0) => all.push(format!("{} {}", tr("laid", "ligou"), wires(new))),
                (0, old) => all.push(format!("{} {}", tr("took away", "tirou"), wires(old))),
                (new, old) => {
                    let most = new.max(old);
                    all.push(format!("{} {}", tr("laid again", "religou"), wires(most)));
                }
            }
            if let Some(bytes) = act.program {
                let program = tr("new program,", "programa novo,");
                all.push(format!("{program} {bytes} bytes"));
            }
            if all.is_empty() {
                tr("built it again, the same", "montou de novo, igual").to_owned()
            } else {
                all.join(" · ")
            }
        }
        "run" => {
            let ran = act.ran.unwrap_or(0);
            // Two minutes at most: a float holds it.
            #[allow(clippy::cast_precision_loss)]
            let seconds = ran as f64 / 1e3;
            let ran = format!("{} {seconds:.1} s", tr("tried it for", "testou por"));
            if act.danger {
                let burns = tr("something would burn", "algo queimaria");
                return (format!("{ran}: {burns}"), true);
            }
            ran
        }
        "check" if act.danger => {
            let burns = tr(
                "found something that would burn",
                "achou algo que queimaria",
            );
            return (burns.to_owned(), true);
        }
        "check" => tr("looked for problems", "procurou problemas").to_owned(),
        "show" => tr("opened it in the window", "abriu na janela").to_owned(),
        "send" => tr(
            "sent it to the real board",
            "enviou para a placa de verdade",
        )
        .to_owned(),
        _ => tr("read the project", "leu o projeto").to_owned(),
    };
    (text, false)
}

/// The dot that says somebody is there: full on this project, and hollow
/// elsewhere. It breathes while something is being done.
fn dot(ui: &Ui, middle: Pos2, t: Tokens, is_here: bool, is_busy: bool) {
    if !is_here {
        let ring = Stroke::new(1.6, t.ok);
        ui.painter().circle_stroke(middle, 3.6, ring);
        return;
    }
    if is_busy {
        #[allow(clippy::cast_possible_truncation)]
        let breath = (ui.input(|i| i.time) * 4.0).sin().mul_add(0.5, 0.5) as f32;
        let halo = t.ok.gamma_multiply(0.18 + 0.25 * breath);
        ui.painter().circle_filled(middle, 5.5 + 2.5 * breath, halo);
    }
    ui.painter().circle_filled(middle, 4.2, t.ok);
}

/// What there is to say of who is connected, for the panel to draw.
struct Said {
    name: String,
    state: String,
    is_here: bool,
    is_busy: bool,
    /// Another project they are on, when it is not this one.
    elsewhere: Option<String>,
    lines: Vec<Line>,
}

impl App {
    /// Whether an assistant is connected, on this project or not.
    pub(crate) fn has_company(&self) -> bool {
        !self.company.present.is_empty()
    }

    /// The name of the project file by which an assistant says it is on it,
    /// while that project is on the bench.
    fn key(&self) -> Option<&str> {
        let file = self.file.as_ref()?;
        file.names().map(|_| file.key.as_str())
    }

    /// Keeps up with who is there, between two pictures.
    pub(crate) fn meet(&mut self, ctx: &egui::Context) {
        if self.now >= self.company.next {
            self.company.next = self.now + LOOK;
            if let Some(folder) = live::folder() {
                self.company.look(&folder);
            }
        }
        // Somebody may arrive with nothing moving in the window.
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(LOOK));
        let now = self.now;
        self.company.marks.retain(|(_, until)| *until > now);
        if !self.company.marks.is_empty() {
            ctx.request_repaint();
        }
    }

    /// Whether a file that was written then, in milliseconds since 1970, was
    /// written by an assistant.
    pub(crate) fn is_of_assistant(&mut self, written: u64) -> bool {
        if let Some(folder) = live::folder() {
            self.company.look(&folder);
        }
        let Some(key) = self.key() else {
            return false;
        };
        let is_then = |at: u64| written.abs_diff(at) < FRESH;
        let present = self.company.present.iter();
        let mut here = present.filter(|there| there.state.project.as_deref() == Some(key));
        let mut feed = self.company.feed.iter();
        here.any(|there| is_then(there.state.seen))
            || feed.any(|line| {
                let act = &line.act;
                let is_written = matches!(&*act.tool, "build" | "fix" | "duplicate" | "restore");
                act.project == key && is_written && is_then(act.at)
            })
    }

    /// An assistant changed the project from `was` to `now`, and the bench
    /// has it: it is marked, and goes in every version undo would bring
    /// back, so that undo takes back only what the person did.
    pub(crate) fn assistant_did(&mut self, was: &Opened, now: &Opened, before: &Opened) {
        let changes = before.project.changes(&self.sim.opened.project);
        let parts = changes.added.into_iter().chain(changes.changed);
        let marks = parts
            .map(Marked::Part)
            .chain(changes.wired.into_iter().map(Marked::Wire));
        let until = self.now + MARKED;
        for mark in marks {
            self.company.marks.retain(|(known, _)| *known != mark);
            self.company.marks.push((mark, until));
        }
        self.company.done.push((was.clone(), now.clone()));
        if self.company.done.len() > MEMORY {
            self.company.done.remove(0);
        }
        let of = |step: &&mut Opened| {
            step.project.name == before.project.name
                && step.project.repository == before.project.repository
        };
        let bench = &self.sim.opened;
        for steps in [&mut self.past, &mut self.future] {
            for step in steps.iter_mut().rev().take_while(of) {
                *step = Opened::weave(was, step, now, Last::Theirs).0;
            }
            steps.dedup();
            // What the assistant did over is nothing to take back.
            while steps.last() == Some(bench) {
                steps.pop();
            }
        }
    }

    /// Takes back the last thing an assistant changed, and nothing of what
    /// was done since: that is a change of the person's, which undo takes
    /// back in turn.
    fn take_back(&mut self) {
        let Some((was, now)) = self.company.done.pop() else {
            return;
        };
        let bench = self.sim.opened.clone();
        let (whole, _) = Opened::weave(&now, &bench, &was, Last::Theirs);
        self.exchange(whole);
        self.tell(tr(
            "Taken back. Undo brings it again.",
            "Desfeito. Desfazer traz de volta.",
        ));
    }

    /// Goes to the project an assistant is on, and follows its file. What is
    /// on the bench can be had back with undo.
    fn join(&mut self, path: PathBuf) {
        let opened = match follow::read(&path) {
            Ok(opened) => opened,
            Err(error) => return self.tell(&error),
        };
        self.leave_file(&opened.project);
        let before = self.sim.opened.project.clone();
        self.asked = None;
        self.exchange(opened.clone());
        if self.sim.opened != opened {
            // The bench did not take it, and said why.
            return;
        }
        self.follow(path);
        if let Some(file) = &mut self.file {
            file.beside(before);
        }
        self.company.done.clear();
        self.see_all();
    }

    fn company_said(&self) -> Option<Said> {
        let (there, is_here) = self.company.at(self.key());
        let first = there.first()?;
        let mut name = live::called(&first.state.client);
        if there.len() > 1 {
            name = format!("{name} +{}", there.len() - 1);
        }
        let now = live::now();
        let quiet = now.saturating_sub(first.state.seen);
        let is_busy = is_here && first.state.doing.is_some();
        let elsewhere = first.state.project.clone().filter(|_| !is_here);
        let state = match (&first.state.doing, &elsewhere) {
            (Some(tool), _) if is_here => doing(tool).to_owned(),
            (_, Some(other)) => format!(
                "{} {}",
                tr("connected, on", "conectado, em"),
                file_name(other)
            ),
            _ if !is_here => tr("connected, on no project", "conectado, sem projeto").to_owned(),
            _ if quiet > QUIET => {
                format!(
                    "{} {}",
                    tr("connected, quiet for", "conectado, quieto há"),
                    lasting(quiet)
                )
            }
            _ => tr("connected", "conectado").to_owned(),
        };
        let key = self.key();
        let of_this = |line: &&Line| Some(line.act.project.as_str()) == key;
        let is_told = |line: &&Line| self.company.open || now.saturating_sub(line.act.at) < TOLD;
        let most = if self.company.open { LINES } else { BRIEF };
        let lines = self.company.feed.iter().rev();
        let lines = lines.filter(of_this).filter(is_told).take(most).cloned();
        Some(Said {
            name,
            state,
            is_here,
            is_busy,
            elsewhere,
            lines: lines.collect(),
        })
    }

    /// Who is connected, beside the title, and under it what they just did.
    pub(crate) fn company(&mut self, ui: &mut Ui, glass: Glass, room: f32) {
        let Some(said) = self.company_said() else {
            return;
        };
        let t = theme::of(ui);
        let open = self.company.open;
        let wide = WIDE.min(room) - 20.0;
        glass.panel(ui, 12, egui::Margin::symmetric(10, 5), |ui| {
            ui.set_width(wide);
            ui.spacing_mut().item_spacing.y = 0.0;
            // All of the line is what opens the rest.
            let (row, response) = ui.allocate_exact_size(vec2(wide, 24.0), Sense::click());
            dot(
                ui,
                row.left_center() + vec2(6.0, 0.0),
                t,
                said.is_here,
                said.is_busy,
            );
            let left = row.left() + 18.0;
            let end = row.right() - 16.0;
            let name = one_line(
                ui,
                &said.name,
                theme::bold(12.5),
                t.ink,
                (end - left) * 0.55,
            );
            let after = left + name.size().x + 7.0;
            let at = pos2(left, row.center().y - name.size().y / 2.0);
            ui.painter().galley(at, name, t.ink);
            let ink = if said.is_busy { t.ok } else { t.ink_dim };
            let state = one_line(ui, &said.state, theme::regular(11.5), ink, end - after);
            let at = pos2(after, row.center().y - state.size().y / 2.0 + 0.5);
            ui.painter().galley(at, state, ink);
            let turn = if open { -1.0 } else { 1.0 };
            let tip = pos2(row.right() - 6.0, row.center().y);
            let way = [-4.0, 0.0, 4.0].map(|x: f32| tip + vec2(x, (2.0 - x.abs()) * turn));
            ui.painter()
                .add(Shape::line(way.to_vec(), Stroke::new(1.5, t.ink_dim)));
            if response.has_focus() {
                let ring = Stroke::new(1.5, t.accent);
                ui.painter()
                    .rect_stroke(row.expand(2.0), 6.0, ring, StrokeKind::Outside);
            }
            let whole = format!("{} · {}", said.name, said.state);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &whole));
            let hint = if said.is_here {
                tr(
                    "This assistant is on this project with you, by MCP. You can both change it \
                     at once: of the same thing, the last change stays.",
                    "Este assistente está neste projeto com você, pelo MCP. Os dois podem mexer \
                     ao mesmo tempo: na mesma coisa, vale a última mudança.",
                )
            } else {
                tr(
                    "This assistant is connected to Protobench by MCP, and is not on the project \
                     of this window.",
                    "Este assistente está conectado ao Protobench pelo MCP, e não está no \
                     projeto desta janela.",
                )
            };
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            if response.on_hover_text(hint).clicked() {
                self.company.open = !open;
            }
            self.company_did(ui, &said, wide);
        });
    }

    /// What they did, and what can be done of it.
    fn company_did(&mut self, ui: &mut Ui, said: &Said, wide: f32) {
        let t = theme::of(ui);
        let open = self.company.open;
        if !said.lines.is_empty() {
            theme::rule(ui);
        }
        let many = said.lines.iter().any(|line| line.who != said.lines[0].who);
        let now = live::now();
        for line in &said.lines {
            let (text, is_wrong) = told(&line.act);
            let text = if many {
                format!("{}: {text}", line.who)
            } else {
                text
            };
            let (row, response) = ui.allocate_exact_size(vec2(wide, LINE), Sense::hover());
            let when = lasting(now.saturating_sub(line.act.at));
            let font = theme::regular(10.5);
            ui.painter().text(
                row.right_center(),
                Align2::RIGHT_CENTER,
                when,
                font,
                t.ink_faint,
            );
            let ink = if is_wrong { t.warn } else { t.ink };
            let words = one_line(ui, &text, theme::regular(11.5), ink, wide - 48.0);
            let at = pos2(row.left(), row.center().y - words.size().y / 2.0);
            ui.painter().galley(at, words, ink);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
            response.on_hover_text(text);
        }
        if open && said.is_here && said.lines.is_empty() {
            let none = tr("Nothing done here yet.", "Nada feito aqui ainda.");
            ui.label(
                egui::RichText::new(none)
                    .font(theme::regular(11.5))
                    .color(t.ink_dim),
            );
        }
        if open && said.is_here && !self.company.done.is_empty() {
            ui.add_space(6.0);
            let name = tr(
                "Take back its last change",
                "Desfazer a última mudança dele",
            );
            let hint = tr(
                "Undo takes back only what you did. This takes back what the assistant did last, \
                 and keeps what you did since.",
                "Desfazer só desfaz o que você fez. Isto desfaz a última coisa que o assistente \
                 fez, e mantém o que você fez depois.",
            );
            let button = theme::button(ui, icon::UNDO, name, t.ink);
            if button.on_hover_text(hint).clicked() {
                self.take_back();
            }
            ui.add_space(4.0);
        }
        if let Some(path) = said.elsewhere.as_ref().filter(|_| open) {
            ui.add_space(4.0);
            let name = tr("Go to its project", "Ir para o projeto dele");
            let button = theme::button(ui, icon::NEXT, name, t.ink);
            if button.on_hover_text(path).clicked() {
                self.join(PathBuf::from(path));
            }
            ui.add_space(4.0);
        }
    }

    /// Draws around what an assistant just changed, fading as it gets old.
    pub(crate) fn marked(&self, ui: &Ui) {
        let t = theme::of(ui);
        let project: &Project = &self.sim.opened.project;
        let place = self.projection(ui.max_rect());
        for (mark, until) in &self.company.marks {
            #[allow(clippy::cast_possible_truncation)]
            let left = ((until - self.now) / MARKED).clamp(0.0, 1.0) as f32;
            // Plain to see for most of it, and then gone.
            let light = (left * 2.5).min(1.0);
            let ink = t.ok.gamma_multiply(light);
            let thing = match mark {
                Marked::Part(id) => {
                    let at = project.parts.iter().position(|part| part.id == *id);
                    at.map(Thing::Part)
                }
                Marked::Wire(ends) => {
                    let at = project.wires.iter().position(|wire| wire.is_along(*ends));
                    at.map(Thing::Wire)
                }
            };
            let Some(thing) = thing else { continue };
            self.outline(ui, thing, Stroke::new(2.2, ink));
            let (Marked::Part(id), Some(top)) = (mark, self.sim.scene.top(thing)) else {
                continue;
            };
            let Some((at, _)) = place(top + glam::Vec3::Y * 2.0) else {
                continue;
            };
            let paper = if t.dark {
                Color32::BLACK
            } else {
                Color32::WHITE
            };
            let paper = paper.gamma_multiply(light);
            let name = ui
                .painter()
                .layout_no_wrap(id.clone(), theme::bold(11.0), paper);
            let size = name.size() + vec2(10.0, 4.0);
            let tag = Rect::from_center_size(at - vec2(0.0, size.y / 2.0 + 3.0), size);
            ui.painter().rect_filled(tag, 5.0, ink);
            ui.painter().galley(tag.min + vec2(5.0, 2.0), name, paper);
        }
    }
}

#[cfg(test)]
mod tests;
