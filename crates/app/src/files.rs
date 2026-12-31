//! The files of the project, beside the bench: what it is made of as a tree,
//! by the names the files have, and the text of the one chosen.
//!
//! In a wide window they stand to the left and the bench keeps running in
//! what is left, as an editor does with its preview; in a narrow one they
//! take the window. The project file is typed in, and what is typed goes on
//! the bench by the way every other change goes (see [`draft`]). The rest is
//! read: the program, what it was made from, and what publishing adds.

mod draft;
mod scenario;
mod view;

use std::rc::Rc;

use eframe::egui::{
    self, Align, Align2, Color32, Id, Key, Layout, Modifiers, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, TextEdit, Ui, Vec2, pos2,
    text::{CCursor, CCursorRange},
    vec2,
};
use protobench_project::Project;
use protobench_publish::{PROJECT, Repository, slug, write_hex};

use self::{
    draft::{Draft, QUIET, moved},
    scenario::Writing,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("files")
    .actions(ACTIONS)
    .places(&[("files", "the files")])
    .shows(&[("the files", |app| app.files.open)])
    .bar(&[OnBar::new("files", Bar::Project, 10).called(|_| tr("Files (F)", "Arquivos (F)"))]);

const ACTIONS: &[Action] = &[Action::new(
    "files",
    Section::Panels,
    ["Code and files", "Código e arquivos"],
    "editor program sketch source json readme programa fonte escrever write \
         breakpoint",
    Sign::Drawn(written_sheet),
    |app, _| app.toggle_files(),
)
.key(Modifiers::NONE, Key::F)
.on(|app| app.files.open)
.at(110)
.suggested(90)];
pub(crate) use self::view::{Language, Text, View, painted, text_view};
use crate::{
    app::{App, BAR, EDGE, NARROW},
    bars::{Bar, OnBar},
    feature::{Action, Feature, Section, Sign},
    github::Github,
    keys,
    text::tr,
    theme::{self, Glass, Tokens, icon},
};

/// How many bytes of program an Uno takes: its 32 KB of flash, less the 512
/// of the bootloader.
const FLASH: usize = 32_256;
/// How wide the tree is, beside the text.
const TREE: f32 = 184.0;
/// With less room than this, the tree and the text show one at a time.
const SLIM: f32 = 480.0;
/// How tall a row of the tree is.
const ROW: f32 = 38.0;
/// How long a list of files is good for, in seconds: what a program was made
/// from may be written again with nothing else changing.
const FRESH: f64 = 0.5;
/// Who a project would be published by, while no account is connected.
const SOMEONE: &str = "your-account";

/// How a file stands with what is done here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    /// It is typed in here.
    Edited,
    /// It is made from the others, or from the project.
    Made,
    /// It is only read.
    Read,
}

/// What a file is to the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum What {
    /// The parts and the wires.
    Project,
    /// What the program was made from.
    Source,
    /// The program, compiled.
    Program,
    /// What is done on the bench and what must then be true.
    Scenario,
    /// The README a new repository gets.
    Readme,
    /// The license, which GitHub writes.
    License,
    /// Anything else that publishing writes.
    Published,
}

/// A file of the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// The name it has where it is.
    pub(crate) name: String,
    pub(crate) what: What,
    pub(crate) mark: Mark,
    /// What is in it. The project file has none here: its text is the one
    /// that is typed in.
    pub(crate) text: String,
}

/// The files of a project, as a tree of two branches.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Listing {
    /// Where the project is: the folder it is followed from, the repository
    /// it came from, or only its name.
    pub(crate) place: String,
    /// Whether that is a folder of this computer.
    pub(crate) is_folder: bool,
    /// What it is made of: the project file, what the program was made
    /// from, and the program.
    pub(crate) own: Vec<Entry>,
    /// The repository it is published in, or would be.
    pub(crate) at: String,
    /// What publishing adds, made from the project.
    pub(crate) published: Vec<Entry>,
}

impl Listing {
    fn all(&self) -> impl Iterator<Item = &Entry> {
        self.own.iter().chain(&self.published)
    }

    /// The file of that name. When there is none it is the code, which is
    /// what the files are opened for most, or the project file while nobody
    /// knows what the program was made from.
    pub(crate) fn chosen(&self, name: Option<&str>) -> Option<&Entry> {
        let named = self.all().find(|entry| Some(entry.name.as_str()) == name);
        let code = || {
            let name = self.source()?;
            self.own.iter().find(|entry| entry.name == name)
        };
        named.or_else(code).or_else(|| self.own.first())
    }

    /// The name of what the program was made from, when that is known.
    fn source(&self) -> Option<&str> {
        let is_known = |entry: &&Entry| entry.what == What::Source && !entry.text.is_empty();
        let source = self.own.iter().find(is_known);
        source.map(|entry| entry.name.as_str())
    }
}

/// The repository a project is published in, or would be by that account.
fn address(project: &Project, login: Option<&str>) -> Option<Repository> {
    let kept = project.repository.as_deref();
    let kept = kept.and_then(|at| Repository::parse(at).ok());
    kept.or_else(|| {
        let owner = login.unwrap_or(SOMEONE);
        Repository::parse(&format!("{owner}/{}", slug(&project.name))).ok()
    })
}

/// What stands for the license: GitHub writes the file, and its text is not
/// kept here.
fn license(project: &Project) -> String {
    let spdx = project.license.spdx();
    format!("{spdx}\n\nhttps://spdx.org/licenses/{spdx}.html\n")
}

/// The files of a project. `file` names the folder and the file it is
/// followed from, when it is the one of a file of this computer.
pub(crate) fn list(
    project: &Project,
    program: &[u16],
    github: &Github,
    file: Option<(String, String)>,
) -> Listing {
    let (work, source) = github.work(project, program);
    let login = github
        .account
        .as_ref()
        .map(|account| account.login.as_str());
    let at = address(project, login);
    let is_folder = file.is_some();
    let (place, name) = file.unwrap_or_else(|| {
        let place = project.repository.clone();
        (
            place.unwrap_or_else(|| project.name.clone()),
            PROJECT.into(),
        )
    });
    let mut own = vec![Entry {
        name,
        what: What::Project,
        mark: Mark::Edited,
        text: String::new(),
    }];
    let is_made = source.is_some();
    // What the program is made from is written here, on a desktop: there is
    // a file for it even before anything is known of it. A browser has no
    // compiler, and reads it.
    let (name, text) =
        source.unwrap_or_else(|| (crate::code::source_name(&project.firmware), String::new()));
    own.push(Entry {
        name,
        what: What::Source,
        mark: if cfg!(target_arch = "wasm32") {
            Mark::Read
        } else {
            Mark::Edited
        },
        text,
    });
    own.push(Entry {
        name: project.firmware.clone(),
        what: What::Program,
        mark: if is_made { Mark::Made } else { Mark::Read },
        text: write_hex(program),
    });
    // All that publishing writes, whatever that comes to be, less what is
    // listed already.
    let files = at.as_ref().and_then(|at| work.files(at, true).ok());
    let (written, files) = files.unzip();
    let written = written.unwrap_or(work.project);
    let is_own = |path: &str| {
        path == PROJECT || path == written.firmware || written.source.as_deref() == Some(path)
    };
    let files = files.into_iter().flatten();
    let files = files.filter(|file| !is_own(&file.path));
    let mut published: Vec<Entry> = files
        .map(|file| Entry {
            what: if file.path == "README.md" {
                What::Readme
            } else {
                What::Published
            },
            name: file.path,
            mark: Mark::Made,
            text: file.text,
        })
        .collect();
    if at.is_some() && published.iter().all(|entry| entry.name != "LICENSE") {
        published.push(Entry {
            name: "LICENSE".to_owned(),
            what: What::License,
            mark: Mark::Made,
            text: license(project),
        });
    }
    published.sort_by(|a, b| a.name.cmp(&b.name));
    Listing {
        place,
        is_folder,
        own,
        at: at.map(|at| at.to_string()).unwrap_or_default(),
        published,
    }
}

/// A list of files, and what it was made from.
#[derive(Debug)]
struct Listed {
    project: Project,
    program: Vec<u16>,
    login: Option<String>,
    file: Option<(String, String)>,
    /// Until when it is good, in seconds of the window.
    until: f64,
    listing: Rc<Listing>,
}

/// The files in the window: whether they show, and which one.
#[derive(Debug, Default)]
pub(crate) struct Files {
    /// Whether the files show.
    pub(crate) open: bool,
    /// The name of the file that shows: the project file, when it is none of
    /// them.
    pub(crate) chosen: Option<String>,
    /// Where there is no room for both, whether the tree shows in place of
    /// the text.
    pub(crate) listing: bool,
    /// Which branches of the tree are closed.
    closed: [bool; 2],
    /// The project file, as text.
    pub(crate) draft: Draft,
    /// The scenario that is typed in.
    writing: Writing,
    view: View,
    /// The field the project file is typed in.
    field: Option<Id>,
    listed: Option<Listed>,
}

/// How wide the files are beside the bench, in a window that wide.
fn beside(wide: f32) -> f32 {
    (wide * 0.5).clamp(520.0, 860.0)
}

/// Where the files go in a window, and how large they are: beside the bench
/// in a wide one, over it in a narrow one. Behind the glass there are no
/// bars but the one of the switch.
pub(crate) fn place(whole: Rect, is_gated: bool) -> (Align2, Vec2, Vec2) {
    let bar = BAR + 8.0;
    if whole.width() >= NARROW {
        let size = vec2(beside(whole.width()), whole.height() - 2.0 * EDGE - bar);
        return (Align2::LEFT_TOP, vec2(EDGE, EDGE + bar), size);
    }
    // The tools are under the title, and the clock at the bottom.
    let (top, bottom) = if is_gated {
        (EDGE + bar, EDGE)
    } else {
        (EDGE + 2.0 * bar, EDGE + bar)
    };
    let size = vec2(whole.width() - 2.0 * EDGE, whole.height() - top - bottom);
    (Align2::CENTER_TOP, vec2(0.0, top), size)
}

impl Files {
    /// What of a window is left to the bench: all of it, but in a wide one
    /// with the files beside.
    pub(crate) fn free(&self, whole: Rect) -> Rect {
        if self.open { rest(whole) } else { whole }
    }
}

/// What is left to the bench with something in the place of the files: all of
/// a narrow window, for what comes over it.
pub(crate) fn rest(whole: Rect) -> Rect {
    let mut free = whole;
    if whole.width() >= NARROW {
        free.min.x += EDGE + beside(whole.width());
    }
    free
}

/// A sheet of paper with a corner folded, around a point.
fn sheet(painter: &egui::Painter, middle: Pos2, tall: f32, ink: Color32) {
    let half = vec2(tall * 0.39, tall * 0.5);
    let (min, max) = (middle - half, middle + half);
    let fold = tall * 0.3;
    let stroke = Stroke::new(1.3, ink);
    let edge = vec![
        min,
        pos2(max.x - fold, min.y),
        pos2(max.x, min.y + fold),
        max,
        pos2(min.x, max.y),
    ];
    painter.add(Shape::closed_line(edge, stroke));
    let corner = pos2(max.x - fold, min.y + fold);
    painter.line_segment([pos2(max.x - fold, min.y), corner], stroke);
    painter.line_segment([corner, pos2(max.x, min.y + fold)], stroke);
}

/// A sheet with something written on it, around a point.
pub(crate) fn written_sheet(painter: &egui::Painter, middle: Pos2, ink: Color32) {
    sheet(painter, middle, 16.0, ink);
    let stroke = Stroke::new(1.3, ink);
    for down in [1.5, 4.5] {
        let line = [vec2(-3.5, down), vec2(3.5, down)].map(|by| middle + by);
        painter.line_segment(line, stroke);
    }
}

/// The button that shows the files, or the bench alone again.
fn switch(ui: &mut Ui, on: bool) -> egui::Response {
    let name = tr("Files (F)", "Arquivos (F)");
    theme::drawn_button(ui, name, on, written_sheet)
}

/// A button to go back to what was there before.
pub(crate) fn back(ui: &mut Ui, name: &str) -> egui::Response {
    theme::drawn_button(ui, name, false, |painter, middle, ink| {
        let stroke = Stroke::new(1.6, ink);
        for side in [-5.0, 5.0] {
            let from = middle + vec2(2.5, side);
            painter.line_segment([from, middle - vec2(2.5, 0.0)], stroke);
        }
    })
}

/// A button to copy a whole text.
pub(crate) fn copy(ui: &mut Ui, name: &str) -> egui::Response {
    theme::drawn_button(ui, name, false, copy_sign)
}

/// Two sheets, one over the other, around a point.
pub(crate) fn copy_sign(painter: &egui::Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.3, ink);
    let size = vec2(9.0, 10.0);
    let behind = Rect::from_center_size(middle + vec2(2.0, -2.0), size);
    let front = Rect::from_center_size(middle + vec2(-2.0, 2.0), size);
    // What is behind shows only past the one in front.
    let (right, top) = (behind.right(), behind.top());
    let shows = [
        pos2(front.left() + 2.0, top),
        pos2(right, top),
        pos2(right, front.bottom() - 2.0),
    ];
    painter.add(Shape::line(shows.to_vec(), stroke));
    painter.rect_stroke(front, 2.0, stroke, StrokeKind::Middle);
}

/// One line of text, cut short where the room for it ends.
pub(crate) fn one_line(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    ink: Color32,
    wide: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(wide);
    ui.painter().layout_job(job)
}

/// A row of the tree: a name, and under it what there is to say of it.
/// `sign` draws what stands before the name, around the point it is given.
fn row(
    ui: &mut Ui,
    name: &str,
    hint: &str,
    indent: f32,
    on: bool,
    sign: impl FnOnce(&egui::Painter, Pos2, Tokens),
) -> egui::Response {
    let t = theme::of(ui);
    let size = vec2(ui.available_width(), ROW);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = match (on, response.hovered()) {
        (true, _) => t.accent_soft,
        (false, true) => t.raised,
        (false, false) => Color32::TRANSPARENT,
    };
    ui.painter().rect_filled(rect, 9.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(2.0, t.accent);
        ui.painter()
            .rect_stroke(rect, 9.0, ring, StrokeKind::Inside);
    }
    let left = rect.left() + indent;
    sign(ui.painter(), pos2(left + 10.0, rect.center().y), t);
    let wide = rect.right() - left - 30.0;
    let ink = if on { t.accent } else { t.ink };
    let line = one_line(ui, name, theme::medium(12.5), ink, wide);
    let at = pos2(left + 24.0, rect.top() + 4.0);
    ui.painter().galley(at, line, ink);
    let line = one_line(ui, hint, theme::regular(11.0), t.ink_dim, wide);
    ui.painter().galley(at + vec2(0.0, 16.0), line, t.ink_dim);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    response.on_hover_text(format!("{name}\n{hint}"))
}

/// What is said of a file in the tree.
fn hint(entry: &Entry, listing: &Listing, may_type: bool) -> String {
    match (entry.what, entry.mark) {
        (What::License, _) => tr("Written by GitHub", "Escrito pelo GitHub").to_owned(),
        (What::Readme | What::Published, _) => {
            tr("Made from the project", "Gerado do projeto").to_owned()
        }
        (_, Mark::Edited) if may_type => tr("Edited here", "Editado aqui").to_owned(),
        (_, Mark::Made) => {
            let from = listing.source().unwrap_or_default();
            format!("{} {from}", tr("Made from", "Gerado de"))
        }
        (_, Mark::Edited | Mark::Read) => tr("Only read", "Só leitura").to_owned(),
    }
}

/// What is said of a file over its text.
fn note(entry: &Entry, listing: &Listing, may_type: bool) -> String {
    match entry.what {
        What::Project => {
            let typed = if may_type {
                tr(
                    "The parts and the wires. What is typed here goes on the bench when it is a \
                     project the bench can build, and is taken back like any other change.",
                    "As peças e os fios. O que é digitado aqui vai para a bancada quando é um \
                     projeto que ela consegue montar, e se desfaz como qualquer outra mudança.",
                )
            } else {
                tr(
                    "The parts and the wires. Only read until a GitHub account is connected.",
                    "As peças e os fios. Só leitura até uma conta do GitHub ser conectada.",
                )
            };
            if entry.name == PROJECT {
                typed.to_owned()
            } else {
                let called = tr("On GitHub it is called", "No GitHub ele se chama");
                format!("{typed} {called} {PROJECT}.")
            }
        }
        What::Source => tr(
            "What the program was made from. Only read here.",
            "Do que o programa foi feito. Aqui, só leitura.",
        )
        .to_owned(),
        What::Program => match listing.source() {
            Some(source) => format!(
                "{} {source}: {}",
                tr("Made from", "Gerado de"),
                tr("compiled, and only read.", "compilado, e só leitura."),
            ),
            None => tr(
                "The program, compiled. Only read.",
                "O programa, compilado. Só leitura.",
            )
            .to_owned(),
        },
        What::Scenario => {
            let said = tr(
                "What is done on the bench, and what must then be true.",
                "O que é feito na bancada, e o que tem de ser verdade depois.",
            );
            let more = match entry.mark {
                Mark::Edited if may_type => tr(
                    "What is typed here goes in the file.",
                    "O que é digitado aqui vai para o arquivo.",
                ),
                Mark::Edited => tr(
                    "Only read until a GitHub account is connected.",
                    "Só leitura até uma conta do GitHub ser conectada.",
                ),
                _ => tr(
                    "Only read: it is typed in when the project is a file of this computer.",
                    "Só leitura: dá pra digitar quando o projeto é um arquivo deste computador.",
                ),
            };
            format!("{said} {more}")
        }
        What::Readme => format!(
            "{} {}. {}",
            tr(
                "Made from the project, as it would be published at",
                "Gerado do projeto, como seria publicado em",
            ),
            listing.at,
            tr(
                "Only read. It is written once, when the repository is made: after that it is \
                 its owner's to change on GitHub.",
                "Só leitura. É escrito uma vez, quando o repositório é criado: depois é de quem \
                 é dono dele para mudar no GitHub.",
            ),
        ),
        What::License => tr(
            "GitHub writes this file when the repository is made, from the license the project \
             names. Its text is not kept here, and this stands for it.",
            "O GitHub escreve este arquivo quando o repositório é criado, a partir da licença \
             que o projeto indica. O texto não fica guardado aqui, e isto está no lugar dele.",
        )
        .to_owned(),
        What::Published => format!(
            "{} {}. {}",
            tr(
                "Made from the project, as it would be published at",
                "Gerado do projeto, como seria publicado em",
            ),
            listing.at,
            tr("Only read.", "Só leitura."),
        ),
    }
}

/// How much of what an Uno takes a program fills: in words, and as a part
/// of one.
fn filled(text: &str) -> (String, f32) {
    // Each record says how many bytes it has, in its first two digits.
    let bytes: usize = text
        .lines()
        .filter(|line| line.get(7..9) == Some("00"))
        .filter_map(|line| usize::from_str_radix(line.get(1..3)?, 16).ok())
        .sum();
    // A program is a few thousand bytes.
    #[allow(clippy::cast_precision_loss)]
    let part = bytes as f32 / FLASH as f32;
    let of = tr("of", "de");
    let takes = tr("bytes of an Uno", "bytes de um Uno");
    let said = format!("{bytes} {of} {FLASH} {takes} ({:.1} %)", part * 100.0);
    (said, part)
}

impl App {
    /// Shows the files, or the bench alone again. The bench is seen whole in
    /// the room it has now.
    pub(crate) fn toggle_files(&mut self) {
        self.files.open = !self.files.open;
        self.files.listing = false;
        self.see_all();
    }

    /// Keeps the project file and the bench together: what changed on the
    /// bench is written in the text, and what was typed goes on the bench
    /// once the typing stopped.
    pub(crate) fn files_frame(&mut self, ctx: &egui::Context) {
        self.keep_scenario(ctx);
        if !self.files.open && !self.files.draft.is_typed() {
            // Nobody reads it: it is brought up to the bench when it shows.
            return;
        }
        let bench = &self.sim.opened.project;
        if let Some(old) = self.files.draft.follow(bench) {
            self.keep_place(ctx, &old);
        }
        // Nothing changes under a hand that holds something.
        let is_busy = self.carry.is_some() || self.grabbed.is_some();
        let may_type = self.github.account.is_some();
        if may_type
            && !is_busy
            && let Some(project) = self.files.draft.due(self.now, &self.sim.opened.project)
        {
            self.put_typed(ctx, &project);
        }
        if self.files.draft.is_waiting() {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(QUIET));
        }
    }

    /// Puts on the bench what was typed, as one change that can be taken
    /// back, and tells the text how it went.
    fn put_typed(&mut self, ctx: &egui::Context, project: &Project) {
        // The bench says why when it does not take a project: here that is
        // said beside the text, and what was being said stays.
        let said = self.said.take();
        self.swap(project.clone());
        let is_there = self.sim.opened.project == *project;
        let refused = self.said.take().filter(|_| !is_there);
        self.said = said;
        let refused = refused.map(|(text, _)| text);
        let bench = &self.sim.opened.project;
        if let Some(old) = self.files.draft.applied(project, bench, refused) {
            self.keep_place(ctx, &old);
        }
    }

    /// The text of the project file was written again: the cursor stays by
    /// what it was beside, and what was typed before is not brought back
    /// over it.
    fn keep_place(&self, ctx: &egui::Context, old: &str) {
        let Some(id) = self.files.field else {
            return;
        };
        let Some(mut state) = TextEdit::load_state(ctx, id) else {
            return;
        };
        if let Some(range) = state.cursor.char_range() {
            let new = &self.files.draft.text;
            let place = |cursor: CCursor| CCursor::new(moved(old, new, cursor.index.0));
            let range = CCursorRange::two(place(range.secondary), place(range.primary));
            state.cursor.set_char_range(Some(range));
        }
        state.clear_undoer();
        state.store(ctx, id);
    }

    /// The files of what is on the bench.
    fn listing(&mut self) -> Rc<Listing> {
        let (project, program) = (&self.sim.opened.project, &self.sim.opened.program);
        #[cfg(not(target_arch = "wasm32"))]
        let file = self.file.as_ref().and_then(crate::follow::File::names);
        // A page has no file of the person's: what it keeps is the bench.
        #[cfg(target_arch = "wasm32")]
        let file: Option<(String, String)> = None;
        let login = self.github.account.as_ref().map(|a| a.login.clone());
        if let Some(listed) = &self.files.listed
            && self.now < listed.until
            && listed.project == *project
            && listed.program == *program
            && listed.login == login
            && listed.file == file
        {
            return listed.listing.clone();
        }
        let mut listing = list(project, program, &self.github, file.clone());
        listing.own.extend(self.scenario_files());
        let listing = Rc::new(listing);
        self.files.listed = Some(Listed {
            project: project.clone(),
            program: program.clone(),
            login,
            file,
            until: self.now + FRESH,
            listing: listing.clone(),
        });
        listing
    }

    /// The files of the project: the tree, and the text of the one chosen.
    pub(crate) fn browse(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        let listing = self.listing();
        if let Some(old) = self.files.draft.follow(&self.sim.opened.project) {
            self.keep_place(ui.ctx(), &old);
        }
        ui.set_max_height(size.y);
        glass.panel(ui, 16, 12, |ui| {
            let inside = size - Vec2::splat(24.0);
            ui.set_width(inside.x);
            ui.set_height(inside.y);
            if inside.x < SLIM {
                if self.files.listing {
                    self.tree(ui, &listing);
                } else {
                    self.file_page(ui, &listing, inside.x, true);
                }
                return;
            }
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let down = Layout::top_down(Align::Min);
                ui.allocate_ui_with_layout(vec2(TREE, inside.y), down, |ui| {
                    self.tree(ui, &listing);
                });
                let wide = inside.x - TREE - 10.0;
                ui.allocate_ui_with_layout(vec2(wide, inside.y), down, |ui| {
                    self.file_page(ui, &listing, wide, false);
                });
            });
        });
    }

    /// What the project is made of, by the names the files have.
    fn tree(&mut self, ui: &mut Ui, listing: &Listing) {
        let t = theme::of(ui);
        let may_type = self.github.account.is_some();
        ui.set_width(ui.available_width());
        ui.add_space(6.0);
        ui.label(theme::section(t, tr("FILES", "ARQUIVOS")));
        ui.add_space(2.0);
        let chosen = listing.chosen(self.files.chosen.as_deref());
        let chosen = chosen.map(|entry| entry.name.clone());
        let where_it_is = if listing.is_folder {
            tr("On this computer", "Neste computador")
        } else if listing.place == listing.at {
            tr("On GitHub", "No GitHub")
        } else {
            tr("On the bench", "Na bancada")
        };
        let with_it = tr("Published with it", "Publicado junto");
        let branches = [
            (listing.place.as_str(), where_it_is, &listing.own),
            (with_it, listing.at.as_str(), &listing.published),
        ];
        egui::ScrollArea::vertical()
            .id_salt("tree")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for (n, (name, said, entries)) in branches.into_iter().enumerate() {
                    if entries.is_empty() {
                        continue;
                    }
                    let is_closed = self.files.closed[n];
                    let branch = row(ui, name, said, 0.0, false, |painter, at, t| {
                        // It points down at what it holds, or away from it.
                        let (along, across) = if is_closed {
                            (vec2(3.0, 0.0), vec2(0.0, 4.0))
                        } else {
                            (vec2(0.0, 3.0), vec2(4.0, 0.0))
                        };
                        let points = vec![at + along, at - along + across, at - along - across];
                        painter.add(Shape::convex_polygon(points, t.ink_dim, Stroke::NONE));
                    });
                    if branch.clicked() {
                        self.files.closed[n] = !is_closed;
                    }
                    if is_closed {
                        continue;
                    }
                    for entry in entries {
                        let on = chosen.as_deref() == Some(entry.name.as_str());
                        let said = hint(entry, listing, may_type);
                        let mark = entry.mark;
                        let file = row(ui, &entry.name, &said, 14.0, on, |painter, at, t| {
                            let ink = match (on, mark) {
                                (true, _) | (_, Mark::Edited) => t.accent,
                                (_, Mark::Made) => t.ink_dim,
                                (_, Mark::Read) => t.ink_faint,
                            };
                            sheet(painter, at, 13.0, ink);
                        });
                        if file.clicked() {
                            self.files.chosen = Some(entry.name.clone());
                            self.files.listing = false;
                        }
                    }
                }
            });
    }

    /// The file that is chosen: what it is, and its text.
    fn file_page(&mut self, ui: &mut Ui, listing: &Listing, wide: f32, is_alone: bool) {
        let t = theme::of(ui);
        let Some(entry) = listing.chosen(self.files.chosen.as_deref()) else {
            return;
        };
        let may_type = self.github.account.is_some();
        ui.set_width(wide);
        if entry.what == What::Source && may_type {
            // The code has its own bar: its name, and what builds it.
            if is_alone && back(ui, tr("All the files", "Todos os arquivos")).clicked() {
                self.files.listing = true;
            }
            self.code_editor(ui, vec2(wide, ui.available_height()));
            return;
        }
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            if is_alone && back(ui, tr("All the files", "Todos os arquivos")).clicked() {
                self.files.listing = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if copy(ui, tr("Copy the whole file", "Copiar o arquivo inteiro")).clicked() {
                    let text = match entry.what {
                        What::Project => self.files.draft.text.clone(),
                        _ => entry.text.clone(),
                    };
                    ui.ctx().copy_text(text);
                    self.tell(tr("Copied.", "Copiado."));
                }
                let name = tr("Search in the file (Ctrl+F)", "Buscar no arquivo (Ctrl+F)");
                let on = self.files.view.is_searching();
                if theme::icon_button(ui, icon::SEARCH, name, on).clicked() {
                    self.files.view.look_for();
                }
                let play = tr("Play the scenarios", "Tocar os cenários");
                if entry.what == What::Scenario
                    && may_type
                    && theme::icon_button(ui, icon::PLAY, play, false).clicked()
                {
                    self.play_scenarios();
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(4.0);
                    let name = egui::RichText::new(&entry.name).font(theme::bold(13.0));
                    ui.add(egui::Label::new(name.color(t.ink)).truncate());
                    let said = hint(entry, listing, may_type);
                    let said = egui::RichText::new(said).font(theme::regular(11.0));
                    ui.add(egui::Label::new(said.color(t.ink_dim)).truncate());
                });
            });
        });
        let said = egui::RichText::new(note(entry, listing, may_type)).small();
        ui.add(egui::Label::new(said.color(t.ink_dim)).wrap());
        if entry.what == What::Program {
            meter(ui, &entry.text);
        }
        ui.add_space(2.0);
        if entry.what == What::Project {
            self.project_file(ui, entry, wide);
        } else if entry.what == What::Scenario {
            self.scenario_page(ui, entry, wide);
        } else {
            let size = vec2(wide, ui.available_height());
            read(ui, &mut self.files.view, entry, size);
        }
    }

    /// The project file, typed in, and under it how the text stands with
    /// the bench.
    fn project_file(&mut self, ui: &mut Ui, entry: &Entry, wide: f32) {
        let may_type = self.github.account.is_some();
        let is_split = self.files.draft.is_split(&self.sim.opened.project);
        // What is wrong may take two lines to say.
        let is_wrong = self.files.draft.flaw().is_some();
        let foot = match (is_split, wide < 400.0) {
            (false, _) if is_wrong => 44.0,
            (false, _) => 30.0,
            (true, false) => 76.0,
            (true, true) => 112.0,
        };
        let gap = ui.spacing().item_spacing.y;
        let size = vec2(wide, (ui.available_height() - foot - gap).max(60.0));
        let flaw = self.files.draft.flaw().and_then(|flaw| flaw.line);
        let flaw = flaw.map(|line| line.saturating_sub(1));
        let Files { draft, view, .. } = &mut self.files;
        let text = if may_type {
            Text::Edit(&mut draft.text)
        } else {
            Text::Read(&draft.text)
        };
        let shown = ui.push_id(&entry.name, |ui| {
            text_view(ui, view, text, Language::Json, size, flaw)
        });
        self.files.field = self.files.view.field();
        if shown.inner.changed {
            self.files.draft.typed(self.now);
        }
        if is_split {
            self.both_changed(ui);
        } else {
            self.standing_of_text(ui, may_type);
        }
    }

    /// Both changed, the text and the bench: which of them stays is asked.
    fn both_changed(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let said = tr(
            "The bench changed while this text had something typed that was not on it. Which of \
             the two stays?",
            "A bancada mudou enquanto este texto tinha algo digitado que não estava nela. Qual \
             dos dois fica?",
        );
        ui.add(egui::Label::new(egui::RichText::new(said).color(t.warn)).wrap());
        ui.horizontal_wrapped(|ui| {
            let bench = tr("Keep the bench", "Ficar com a bancada");
            if theme::button(ui, icon::RESTART, bench, t.ink).clicked() {
                let old = self.files.draft.take_bench(&self.sim.opened.project);
                self.keep_place(ui.ctx(), &old);
            }
            // Text that is not a project has nowhere to go.
            let mine = tr("Keep my text", "Ficar com o meu texto");
            let can = self.files.draft.is_waiting();
            let ink = if can { t.ink } else { t.ink_faint };
            let mine = ui.add_enabled_ui(can, |ui| theme::button(ui, icon::NEXT, mine, ink));
            if mine.inner.clicked()
                && let Some(project) = self.files.draft.mine(&self.sim.opened.project)
            {
                self.put_typed(ui.ctx(), &project);
            }
        });
    }

    /// One line under the text: what is wrong with it, or that it is what
    /// is on the bench.
    fn standing_of_text(&mut self, ui: &mut Ui, may_type: bool) {
        let t = theme::of(ui);
        let flaw = self.files.draft.flaw().cloned();
        let (sign, ink, text) = match &flaw {
            Some(flaw) => {
                let line = flaw
                    .line
                    .map(|line| format!("{} {line}: ", tr("Line", "Linha")));
                let kept = tr(
                    "Nothing of it is on the bench.",
                    "Nada disto está na bancada.",
                );
                let said = flaw.text.trim_end_matches('.');
                let text = format!("{}{said}. {kept}", line.unwrap_or_default());
                (icon::WARNING, t.danger, text)
            }
            None if !may_type => {
                let text = tr(
                    "Connect a GitHub account to change it.",
                    "Conecte uma conta do GitHub para mudar.",
                );
                (icon::INFO, t.ink_dim, text.to_owned())
            }
            None if self.files.draft.is_typed() => {
                let text = tr("Going on the bench…", "Indo para a bancada…");
                (icon::INFO, t.ink_dim, text.to_owned())
            }
            None => {
                let text = tr(
                    "This is what is on the bench.",
                    "É isto que está na bancada.",
                );
                (icon::INFO, t.ok, text.to_owned())
            }
        };
        let line = ui.horizontal_top(|ui| {
            ui.set_min_height(24.0);
            ui.label(
                egui::RichText::new(sign)
                    .font(theme::icons(15.0))
                    .color(ink),
            );
            let said = egui::RichText::new(&text).font(theme::medium(12.0));
            let label = egui::Label::new(said.color(t.ink));
            let label = if flaw.is_some() {
                label.wrap()
            } else {
                label.truncate()
            };
            ui.add(label.sense(Sense::click())).on_hover_text(&text)
        });
        // The line that is wrong comes into sight when asked for.
        if line.inner.clicked()
            && let Some(line) = flaw.and_then(|flaw| flaw.line)
        {
            self.files.view.go_to(line.saturating_sub(1));
        }
    }

    /// With no account the bench is behind glass, and so are the files: the
    /// switch shows, and they are read and not typed in.
    pub(crate) fn files_behind_glass(&mut self, ui: &mut Ui, glass: Glass) {
        let whole = glass.whole;
        let was_open = self.files.open;
        let ctx = ui.ctx().clone();
        self.typing = ctx.egui_wants_keyboard_input();
        if !self.typing && keys::is_pressed(self, &ctx, "files") {
            self.toggle_files();
        }
        egui::Area::new(Id::unique("files switch"))
            .anchor(Align2::LEFT_TOP, vec2(EDGE, EDGE))
            .show(&ctx, |ui| {
                glass.panel(ui, 14, egui::Margin::symmetric(8, 6), |ui| {
                    if switch(ui, self.files.open).clicked() {
                        self.toggle_files();
                    }
                });
            });
        if self.files.open != was_open {
            // Nothing flies behind the glass: the bench is where it shows
            // whole at once.
            self.whole_rect = whole;
            self.camera = Some(self.view_of_all(whole));
        }
        if !self.files.open {
            return;
        }
        self.files_frame(&ctx);
        let (corner, offset, mut size) = place(whole, true);
        if whole.width() < NARROW
            && let Some(gate) = ctx.memory(|memory| memory.area_rect(Id::unique("gate")))
        {
            // The way to connect is below, and stays in sight.
            size.y = (gate.top() - offset.y - EDGE).clamp(160.0, size.y);
        }
        egui::Area::new(Id::unique("files"))
            .anchor(corner, offset)
            .show(&ctx, |ui| self.browse(ui, glass, size));
    }
}

/// A file that is only read.
fn read(ui: &mut Ui, view: &mut View, entry: &Entry, size: Vec2) {
    let language = Language::of(&entry.name);
    ui.push_id(&entry.name, |ui| {
        text_view(ui, view, Text::Read(&entry.text), language, size, None)
    });
}

/// How much of what an Uno takes a program fills.
fn meter(ui: &mut Ui, text: &str) {
    let t = theme::of(ui);
    let (said, part) = filled(text);
    let fits = part <= 1.0;
    let ink = if fits { t.ink } else { t.danger };
    ui.add(egui::Label::new(theme::figure(said, 11.5, ink)).truncate());
    let (track, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
    ui.painter().rect_filled(track, 2.0, t.inset);
    let mut full = track;
    full.set_width((track.width() * part.min(1.0)).max(3.0));
    let fill = if fits { t.accent } else { t.danger };
    ui.painter().rect_filled(full, 2.0, fill);
}

#[cfg(test)]
mod tests {
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_project::Kind;
    use protobench_publish::Account;

    use super::*;
    use crate::{
        EXAMPLES, Opened,
        app::tests::{picture, window},
        net::pretend::Pretend,
    };

    /// A GitHub that nothing is sent to, with an account connected or not.
    fn github(login: Option<&str>) -> Github {
        let account = login.map(|login| Account {
            login: login.to_owned(),
            token: "token".to_owned(),
            refresh: None,
            expires: None,
        });
        Github::new(Box::new(Pretend::default()), account, None, |_| {})
    }

    fn names(entries: &[Entry]) -> Vec<(&str, What, Mark)> {
        let entries = entries.iter();
        let named = entries.map(|entry| (entry.name.as_str(), entry.what, entry.mark));
        named.collect()
    }

    fn text<'a>(listing: &'a Listing, name: &str) -> &'a str {
        &listing.chosen(Some(name)).unwrap().text
    }

    #[test]
    fn an_example_has_its_project_its_source_its_program_and_what_publishing_adds() {
        let opened = Opened::blink().unwrap();
        let github = github(Some("ada"));
        let listing = list(&opened.project, &opened.program, &github, None);
        assert_eq!(listing.place, "Blink with a button");
        assert!(!listing.is_folder);
        assert_eq!(
            names(&listing.own),
            [
                (PROJECT, What::Project, Mark::Edited),
                ("blink.c", What::Source, Mark::Edited),
                ("blink.hex", What::Program, Mark::Made),
            ]
        );
        assert_eq!(listing.at, "ada/blink-with-a-button");
        assert_eq!(
            names(&listing.published),
            [
                ("LICENSE", What::License, Mark::Made),
                ("README.md", What::Readme, Mark::Made),
                ("schematic.svg", What::Published, Mark::Made),
            ]
        );
        // Each holds what it would hold there.
        let [.., blink] = &EXAMPLES;
        assert!(text(&listing, "blink.c").contains("int main(void)"));
        let program = protobench_engine_avr::parse_hex(text(&listing, "blink.hex"));
        assert_eq!(program.unwrap(), opened.program);
        assert_eq!(
            text(&listing, "blink.hex").lines().next(),
            blink.hex.lines().next()
        );
        let readme = text(&listing, "README.md");
        assert!(readme.starts_with("# Blink with a button\n"), "{readme}");
        assert!(
            readme.contains("open `ada/blink-with-a-button`"),
            "{readme}"
        );
        assert!(readme.contains("`blink.c`"), "{readme}");
        assert!(text(&listing, "LICENSE").starts_with("CERN-OHL-P-2.0\n"));
        // What is not there is the code, which the files open on.
        assert_eq!(listing.chosen(None).unwrap().what, What::Source);
        assert_eq!(listing.chosen(Some("gone.c")).unwrap().name, "blink.c");
        assert_eq!(listing.source(), Some("blink.c"));
    }

    #[test]
    fn a_followed_file_keeps_its_names_and_those_of_what_is_beside_it() {
        let opened = Opened::blink().unwrap();
        let mut github = github(Some("ada"));
        let file = || Some(("bench".to_owned(), "lamp.json".to_owned()));
        let source = ("lamp.c".to_owned(), "int main(void) {}".to_owned());
        github.came_with(&opened.program, Some(source));
        let listing = list(&opened.project, &opened.program, &github, file());
        assert_eq!((listing.place.as_str(), listing.is_folder), ("bench", true));
        assert_eq!(
            names(&listing.own),
            [
                ("lamp.json", What::Project, Mark::Edited),
                ("lamp.c", What::Source, Mark::Edited),
                ("blink.hex", What::Program, Mark::Made),
            ]
        );
        assert_eq!(text(&listing, "lamp.c"), "int main(void) {}");
        // The project file is published under the name every one has, and
        // is not listed twice.
        let published = names(&listing.published);
        let published: Vec<&str> = published.iter().map(|(name, ..)| *name).collect();
        assert_eq!(published, ["LICENSE", "README.md", "schematic.svg"]);
        assert!(text(&listing, "README.md").contains("`lamp.c`"));
        assert!(note(&listing.own[0], &listing, true).contains(PROJECT));

        // A program with nothing beside it that it was made from is only
        // read: nobody knows what it is made of.
        let mut program = opened.program.clone();
        program.push(0);
        let listing = list(&opened.project, &program, &github, file());
        assert_eq!(
            names(&listing.own),
            [
                ("lamp.json", What::Project, Mark::Edited),
                // Nobody knows what it was made from: there is a file to
                // write it in, and the files open on the project.
                ("blink.c", What::Source, Mark::Edited),
                ("blink.hex", What::Program, Mark::Read),
            ]
        );
        assert_eq!(listing.source(), None);
        assert_eq!(listing.chosen(None).unwrap().what, What::Project);
    }

    #[test]
    fn a_project_from_github_has_the_files_it_came_with() {
        let mut opened = Opened::blink().unwrap();
        opened.project.repository = Some("grace/lamp".to_owned());
        opened.project.source = Some("main.c".to_owned());
        let mut github = github(Some("ada"));
        let source = ("main.c".to_owned(), "// hers".to_owned());
        github.remember("grace/lamp", &opened.program, Some(source));
        let listing = list(&opened.project, &opened.program, &github, None);
        // It is where it came from, not where the account would put it.
        assert_eq!(
            (listing.place.as_str(), listing.at.as_str()),
            ("grace/lamp", "grace/lamp")
        );
        assert_eq!(
            names(&listing.own),
            [
                (PROJECT, What::Project, Mark::Edited),
                ("main.c", What::Source, Mark::Edited),
                ("blink.hex", What::Program, Mark::Made),
            ]
        );
        assert_eq!(text(&listing, "main.c"), "// hers");
        assert!(text(&listing, "README.md").contains("open `grace/lamp`"));

        // One that came with no source has none to show: only where to
        // write one, and a program nothing here made.
        let mut github = self::github(Some("ada"));
        let hers = [0xcfff_u16];
        github.remember("grace/lamp", &hers, None);
        let listing = list(&opened.project, &hers, &github, None);
        assert_eq!(listing.source(), None);
        assert_eq!(listing.own.len(), 3);
        assert_eq!(
            (listing.own[1].what, listing.own[1].text.as_str()),
            (What::Source, "")
        );
        assert_eq!(listing.own[2].mark, Mark::Read);
    }

    #[test]
    fn a_new_project_has_its_files_before_anything_is_on_it() {
        let project = Project::empty("Luz da sala", "blink.hex");
        let program = Opened::program_called("blink.hex").unwrap();
        let listing = list(&project, &program, &github(Some("ada")), None);
        assert_eq!(listing.place, "Luz da sala");
        assert_eq!(listing.at, "ada/luz-da-sala");
        let own: Vec<&str> = listing
            .own
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(own, [PROJECT, "blink.c", "blink.hex"]);
        assert!(text(&listing, "README.md").starts_with("# Luz da sala\n"));

        // With no account, it is nobody's yet.
        let listing = list(&project, &program, &github(None), None);
        assert_eq!(listing.at, format!("{SOMEONE}/luz-da-sala"));
        assert_eq!(listing.published.len(), 2);

        // A program whose name cannot be a file of a repository is still
        // listed, and nothing is said to be published with it.
        let mut odd = project.clone();
        odd.firmware = "../blink.hex".to_owned();
        let listing = list(&odd, &program, &github(Some("ada")), None);
        assert_eq!(listing.own.last().unwrap().name, "../blink.hex");
        assert_eq!(
            names(&listing.published),
            [("LICENSE", What::License, Mark::Made)]
        );
    }

    #[test]
    fn a_program_says_how_much_of_the_chip_it_fills() {
        let opened = Opened::blink().unwrap();
        let hex = write_hex(&opened.program);
        let (said, part) = filled(&hex);
        let bytes = opened.program.len() * 2;
        assert!(said.starts_with(&format!("{bytes} ")), "{said}");
        assert!(said.contains("32256"), "{said}");
        #[allow(clippy::cast_precision_loss)]
        let expected = bytes as f32 / 32_256.0;
        assert!((part - expected).abs() < 1e-6);
        // One too large is more than the whole of it.
        let (_, part) = filled(&write_hex(&vec![0x0000; 16_200]));
        assert!(part > 1.0);
    }

    #[test]
    fn the_files_leave_the_bench_what_is_beside_them() {
        let whole = Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 860.0));
        let mut files = Files::default();
        assert_eq!(files.free(whole), whole);
        files.open = true;
        let (corner, offset, size) = place(whole, false);
        assert_eq!(corner, Align2::LEFT_TOP);
        let free = files.free(whole);
        assert!((free.left() - (offset.x + size.x)).abs() < 1e-3);
        assert!(free.width() > 600.0 && size.x > 600.0, "{free:?} {size:?}");
        // Barely wide, both still have room.
        let whole = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 760.0));
        let (_, _, size) = place(whole, false);
        assert!(files.free(whole).width() > 400.0 && size.x >= 520.0);
        // Narrow, the files take the window, between the bars.
        let whole = Rect::from_min_size(Pos2::ZERO, vec2(390.0, 760.0));
        assert_eq!(files.free(whole), whole);
        let (corner, offset, size) = place(whole, false);
        assert_eq!(corner, Align2::CENTER_TOP);
        assert!((size.x - 370.0).abs() < 1e-3 && offset.y + size.y < 760.0 - BAR);
        let (_, gated, tall) = place(whole, true);
        assert!(gated.y < offset.y && tall.y > size.y);
    }

    const SIZE: Vec2 = vec2(1360.0, 860.0);
    const FIELD: egui::accesskit::Role = egui::accesskit::Role::MultilineTextInput;

    fn shows(harness: &Harness<'static, App>, label: &str) -> bool {
        harness.query_all_by_label_contains(label).next().is_some()
    }

    /// Whether what is called so is all in the window.
    fn is_in_sight(harness: &Harness<'static, App>, size: Vec2, label: &str) -> bool {
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        screen.contains_rect(harness.get_by_label(label).rect())
    }

    /// Shows the project file, as a person does who picks it in the tree:
    /// the files open on the code.
    fn project_file(harness: &mut Harness<'static, App>) {
        harness.run_steps(2);
        let listed = harness.state().files.listed.as_ref();
        let name = listed.map(|listed| listed.listing.own[0].name.clone());
        harness.state_mut().files.chosen = name;
        harness.run_steps(2);
    }

    fn file<'a>(harness: &'a Harness<'static, App>, name: &'a str) -> egui_kittest::Node<'a> {
        harness.get_by_role_and_label(egui::accesskit::Role::Button, name)
    }

    fn ohms(harness: &Harness<'static, App>) -> f64 {
        match harness.state().sim.opened.project.parts[0].kind {
            Kind::Resistor { ohms } => ohms,
            other => panic!("{other:?}"),
        }
    }

    /// Types over the whole of the project file.
    fn retype(harness: &mut Harness<'static, App>, from: &str, to: &str) {
        let text = harness.state().files.draft.text.clone();
        assert!(text.contains(from), "{text}");
        harness.get_by_role(FIELD).focus();
        harness.run_steps(2);
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        harness.run_steps(1);
        harness
            .get_by_role(FIELD)
            .type_text(&text.replacen(from, to, 1));
        harness.run_steps(2);
    }

    // A test runner on a pull request may have no GPU, so these wait to be
    // asked for, like the others that open a window.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_files_show_beside_the_bench_and_each_can_be_read() {
        for (theme, name) in [(egui::Theme::Dark, "night"), (egui::Theme::Light, "day")] {
            let mut harness = window(SIZE, theme);
            harness.run_steps(6);
            let switch = tr("Files (F)", "Arquivos (F)");
            assert!(!harness.state().files.open);
            harness.get_by_label(switch).click();
            harness.run_steps(30);
            project_file(&mut harness);
            assert!(harness.state().files.open);
            picture(&mut harness, &format!("files-{name}.png"));

            // The files stand to the left, and the bench is whole in what
            // is left: every part of it is to their right.
            let app = harness.state();
            let (_, offset, size) = place(app.whole_rect, false);
            let right = offset.x + size.x;
            let camera = app.camera.unwrap();
            for body in &app.sim.scene.bodies {
                let middle = (body.min + body.max) / 2.0;
                let at = camera.project(middle, SIZE.x / SIZE.y).unwrap();
                assert!(at.x * SIZE.x > right && at.x < 1.0, "{at:?}");
            }
            assert!(app.is_covered(pos2(right - 20.0, 400.0)));
            assert!(!app.is_covered(pos2(right + 20.0, 400.0)));
            // It keeps running.
            let seconds = app.sim.seconds();
            harness.run_steps(4);
            assert!(harness.state().sim.seconds() > seconds);

            // The project file is the one that shows, and each of the others
            // shows when picked.
            assert_eq!(
                harness.get_by_role(FIELD).value().unwrap(),
                harness.state().files.draft.text
            );
            let called = tr("On GitHub it is called", "No GitHub ele se chama");
            assert!(!shows(&harness, called));
            for (file_name, said) in [
                // The code is written here, and has what builds it.
                ("blink.c", tr("Build", "Compilar")),
                ("blink.hex", "32256"),
                ("README.md", tr("It is written once", "É escrito uma vez")),
                (
                    "LICENSE",
                    tr("GitHub writes this file", "O GitHub escreve este arquivo"),
                ),
                (PROJECT, tr("The parts and the wires", "As peças e os fios")),
            ] {
                file(&harness, file_name).click();
                harness.run_steps(3);
                assert_eq!(harness.state().files.chosen.as_deref(), Some(file_name));
                assert!(shows(&harness, said), "{file_name}: {said}");
                picture(&mut harness, &format!("files-{name}-{file_name}.png"));
            }
            let listing = harness.state_mut().listing();
            let hex = listing.chosen(Some("blink.hex")).unwrap().text.clone();
            file(&harness, "blink.hex").click();
            harness.run_steps(3);
            assert_eq!(harness.get_by_role(FIELD).value().unwrap(), hex);

            // The search finds what is typed in it, and says how many.
            let search = tr("Search in the file (Ctrl+F)", "Buscar no arquivo (Ctrl+F)");
            harness.get_by_label(search).click();
            harness.run_steps(3);
            let field = tr("Search in this file", "Buscar neste arquivo");
            harness.get_by_label(field).type_text("0c94");
            harness.run_steps(3);
            let found = hex.to_ascii_lowercase().matches("0c94").count();
            assert!(found > 3);
            assert!(shows(&harness, &format!("1/{found}")));
            picture(&mut harness, &format!("files-{name}-search.png"));
            harness.key_press(Key::Enter);
            harness.run_steps(3);
            assert!(shows(&harness, &format!("2/{found}")));
            harness.key_press(Key::Escape);
            harness.run_steps(3);
            assert!(!shows(&harness, &format!("2/{found}")));

            // The key puts them away, and what was chosen is remembered.
            harness.key_press(Key::F);
            harness.run_steps(30);
            assert!(!harness.state().files.open);
            assert!(harness.query_by_role(FIELD).is_none());
            harness.key_press(Key::F);
            harness.run_steps(3);
            assert!(harness.state().files.open);
            assert_eq!(harness.state().files.chosen.as_deref(), Some("blink.hex"));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_is_typed_in_the_project_file_goes_on_the_bench_and_comes_back() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        harness.key_press(Key::F);
        harness.run_steps(4);
        project_file(&mut harness);
        let before = harness.state().sim.opened.project.clone();
        let written = before.write().unwrap();
        assert_eq!(harness.state().files.draft.text, written);

        // A resistor of another value: the bench follows, as one change.
        retype(&mut harness, "\"ohms\": 220.0", "\"ohms\": 4700");
        assert!((ohms(&harness) - 220.0).abs() < 1e-9);
        harness.run_steps(40);
        assert!((ohms(&harness) - 4_700.0).abs() < 1e-9);
        let past: Vec<_> = harness
            .state()
            .past
            .iter()
            .map(|step| &step.project)
            .collect();
        assert_eq!(past, [&before]);
        assert_eq!(harness.state().sim.error, None);
        assert!(shows(
            &harness,
            tr(
                "This is what is on the bench.",
                "É isto que está na bancada."
            )
        ));
        // It was said beside the text, not over the bench.
        assert_eq!(harness.state().said, None);
        picture(&mut harness, "files-typed.png");
        let typed = harness.state().sim.opened.project.clone();

        // Broken, it is said with its line, and the bench stays as it was.
        retype(&mut harness, "\"ohms\": 4700,", "\"ohms\": 4700,,");
        harness.run_steps(40);
        let flaw = harness.state().files.draft.flaw().unwrap().clone();
        let line = written.lines().position(|line| line.contains("\"ohms\""));
        assert_eq!(flaw.line, line.map(|line| line + 1));
        let said = format!("{} {}:", tr("Line", "Linha"), flaw.line.unwrap());
        assert!(shows(&harness, &said), "{said}");
        assert_eq!(harness.state().sim.opened.project, typed);
        assert_eq!(harness.state().past.len(), 1);
        picture(&mut harness, "files-broken.png");

        // Undo takes the bench back to what it was: the text has something
        // typed that never went on it, so neither is written over, and it
        // is asked which stays.
        harness.get_by_label(tr("Undo", "Desfazer")).click();
        harness.run_steps(4);
        assert_eq!(harness.state().sim.opened.project, before);
        assert!(harness.state().files.draft.text.contains("4700,,"));
        let bench = tr("Keep the bench", "Ficar com a bancada");
        assert!(shows(&harness, bench));
        picture(&mut harness, "files-both.png");
        harness.run_steps(40);
        assert_eq!(harness.state().sim.opened.project, before);
        harness.get_by_label(bench).click();
        harness.run_steps(4);
        assert_eq!(harness.state().files.draft.text, written);
        assert!(!shows(&harness, bench));

        // And the other way: what a hand changes on the bench shows in the
        // text at once.
        harness.get_by_label(tr("Redo", "Refazer")).click();
        harness.run_steps(3);
        assert_eq!(harness.state().sim.opened.project, typed);
        assert_eq!(harness.state().files.draft.text, typed.write().unwrap());
        harness.state_mut().change(|project| project.remove_part(2));
        harness.run_steps(3);
        let bench = harness.state().sim.opened.project.clone();
        assert_eq!(harness.state().files.draft.text, bench.write().unwrap());
        assert!(!harness.state().files.draft.text.contains("\"S1\""));

        // What the bench cannot build is said too, and is not put on it.
        retype(&mut harness, "\"c8\",", "");
        harness.run_steps(40);
        assert_eq!(harness.state().sim.opened.project, bench);
        let flaw = harness.state().files.draft.flaw().unwrap().clone();
        assert!(flaw.text.contains("R1"), "{flaw:?}");
        assert_eq!(harness.state().said, None);
        picture(&mut harness, "files-refused.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_files_fit_a_window_barely_wide_and_a_phone() {
        // Barely wide: still beside the bench, and nothing of the bars is
        // under them.
        let size = vec2(1000.0, 760.0);
        let mut harness = window(size, egui::Theme::Dark);
        harness.run_steps(4);
        harness.key_press(Key::F);
        harness.run_steps(30);
        project_file(&mut harness);
        picture(&mut harness, "files-1000.png");
        assert!(harness.query_by_role(FIELD).is_some());
        file(&harness, "blink.hex").click();
        harness.run_steps(3);
        picture(&mut harness, "files-1000-hex.png");
        let monitor = tr("Serial monitor", "Monitor serial");
        harness.get_by_label(monitor).click();
        harness.run_steps(3);
        picture(&mut harness, "files-1000-monitor.png");

        // A phone: the text takes the window, and the tree is a tap away.
        let size = vec2(390.0, 760.0);
        let mut harness = window(size, egui::Theme::Dark);
        harness.run_steps(4);
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        harness
            .get_by_label(tr("Files (F)", "Arquivos (F)"))
            .click();
        harness.run_steps(4);
        project_file(&mut harness);
        picture(&mut harness, "files-phone.png");
        // From its first line to its last, the page is in the window.
        let whole = tr("Copy the whole file", "Copiar o arquivo inteiro");
        let stands = tr(
            "This is what is on the bench.",
            "É isto que está na bancada.",
        );
        assert!(harness.query_by_role(FIELD).is_some());
        assert!(is_in_sight(&harness, size, whole) && is_in_sight(&harness, size, stands));
        let all = tr("All the files", "Todos os arquivos");
        harness.get_by_label(all).click();
        harness.run_steps(3);
        picture(&mut harness, "files-phone-tree.png");
        assert!(harness.query_by_role(FIELD).is_none());
        assert!(screen.contains_rect(file(&harness, "README.md").rect()));
        file(&harness, "blink.c").click();
        harness.run_steps(3);
        picture(&mut harness, "files-phone-source.png");
        assert_eq!(harness.state().files.chosen.as_deref(), Some("blink.c"));
        assert!(harness.query_by_role(FIELD).is_some());
        assert!(is_in_sight(&harness, size, tr("Build", "Compilar")));
        let mut harness = window(size, egui::Theme::Light);
        harness.run_steps(4);
        harness
            .get_by_label(tr("Files (F)", "Arquivos (F)"))
            .click();
        harness.run_steps(4);
        project_file(&mut harness);
        picture(&mut harness, "files-phone-day.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn with_no_account_the_files_are_read_and_not_typed_in() {
        for (size, name) in [(SIZE, "gate"), (vec2(390.0, 760.0), "phone-gate")] {
            let mut harness = window(size, egui::Theme::Dark);
            harness.run_steps(4);
            harness.state_mut().github.disconnect();
            harness.run_steps(4);
            let connect = tr("Connect your GitHub", "Conecte seu GitHub");
            assert!(shows(&harness, connect));
            harness
                .get_by_label(tr("Files (F)", "Arquivos (F)"))
                .click();
            harness.run_steps(4);
            project_file(&mut harness);
            picture(&mut harness, &format!("files-{name}.png"));
            // The gate is still there, and nothing of it is under the files:
            // their last line ends before it starts, beside it or over it.
            assert!(shows(&harness, connect));
            let gate = harness.get_by_label(connect).rect();
            let last = tr(
                "Connect a GitHub account to change it.",
                "Conecte uma conta do GitHub para mudar.",
            );
            assert!(is_in_sight(&harness, size, last) && is_in_sight(&harness, size, connect));
            let last = harness.get_by_label(last).rect();
            assert!(
                last.right() < gate.left() || last.bottom() < gate.top(),
                "{last:?} {gate:?}"
            );
            assert!(harness.query_by_role(FIELD).is_some());

            // What is typed changes nothing: not the text, not the bench.
            let before = harness.state().sim.opened.project.clone();
            let text = harness.state().files.draft.text.clone();
            assert_eq!(text, before.write().unwrap());
            harness.get_by_role(FIELD).focus();
            harness.run_steps(2);
            harness.get_by_role(FIELD).type_text("{}");
            harness.run_steps(40);
            assert_eq!(harness.state().files.draft.text, text);
            assert_eq!(harness.state().sim.opened.project, before);
            assert!(!harness.state().files.draft.is_typed());
            // The others are read as ever.
            if size.x < NARROW {
                harness
                    .get_by_label(tr("All the files", "Todos os arquivos"))
                    .click();
                harness.run_steps(3);
            }
            file(&harness, "blink.hex").click();
            harness.run_steps(3);
            assert_eq!(harness.state().files.chosen.as_deref(), Some("blink.hex"));
            picture(&mut harness, &format!("files-{name}-hex.png"));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_is_typed_is_kept_in_the_file_that_is_followed() {
        let folder = std::env::temp_dir().join(format!("protobench-files-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let [.., blink] = &EXAMPLES;
        let path = folder.join("lamp.json");
        std::fs::write(&path, blink.project).unwrap();
        std::fs::write(folder.join("blink.hex"), blink.hex).unwrap();
        std::fs::write(folder.join("blink.c"), "int main(void) { for (;;) {} }\n").unwrap();
        let followed = path.clone();
        let mut harness = Harness::builder()
            .with_size(SIZE)
            .with_theme(egui::Theme::Dark)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(move |cc| {
                let opened = Opened::from_file(&followed).unwrap();
                let mut app = App::new(cc, opened).unwrap();
                app.follow(followed);
                app
            });
        harness.run_steps(4);
        harness.key_press(Key::F);
        harness.run_steps(30);
        project_file(&mut harness);
        picture(&mut harness, "files-followed.png");
        // The files have the names they have in their folder.
        let folder_name = folder.file_name().unwrap().to_string_lossy().into_owned();
        assert!(file(&harness, &folder_name).rect().is_positive());
        assert!(file(&harness, "lamp.json").rect().is_positive());
        file(&harness, "blink.c").click();
        harness.run_steps(3);
        let source = harness.get_by_role(FIELD).value().unwrap();
        assert_eq!(source, "int main(void) { for (;;) {} }\n");
        file(&harness, "lamp.json").click();
        harness.run_steps(3);

        retype(&mut harness, "\"ohms\": 220.0", "\"ohms\": 330.0");
        harness.run_steps(120);
        assert!((ohms(&harness) - 330.0).abs() < 1e-9);
        let on_file = Project::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(on_file, harness.state().sim.opened.project);

        // Written again by someone else, the text shows what it holds now.
        let mut theirs = on_file.clone();
        theirs.remove_part(2);
        std::fs::write(&path, theirs.write().unwrap()).unwrap();
        harness.run_steps(120);
        assert_eq!(harness.state().sim.opened.project, theirs);
        assert_eq!(harness.state().files.draft.text, theirs.write().unwrap());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
