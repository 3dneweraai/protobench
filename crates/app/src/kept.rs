//! Where the project on the bench is kept, said where it always shows: the
//! line under its name tells the account and the repository, and how the
//! two stand. And what follows from the person changing that: a project
//! unlinked from Protobench, one whose repository went away on GitHub, and
//! the pictures of the bench that published projects carry.

use std::collections::HashMap;

use eframe::{
    egui::{self, Align, Color32, Id, Layout, RichText, Sense, Stroke, Ui, UiBuilder, pos2, vec2},
    egui_wgpu::RenderState,
};
use protobench_project::Project;
use protobench_publish::{Problem, Published, Rename, Repository, slug};
use protobench_view::{Frame, Look, Snapshot};

use crate::{
    app::App,
    bars::{Place, TALL},
    gallery::Thumb,
    github::{Standing, is_trial},
    preview,
    text::tr,
    theme::{self, icon},
};

/// How long what happened to a repository stays said, in seconds: it is a
/// sentence or two, about something the person did not just do.
const LONG: f64 = 12.0;
/// The room the mark before the line takes.
const MARK: f32 = 12.0;
/// What is at each side of the name, on the bar.
const AROUND: f32 = 4.0;
/// How many pictures of other projects are kept ready to show.
const SHOWN: usize = 128;

/// The pictures the window deals with: the one of the bench that goes with
/// the project, while it is being taken, and the ones of other projects.
#[derive(Default)]
pub(crate) struct Pictures {
    snapshot: Option<Snapshot>,
    /// By where they are from. One that could not be read shows as none.
    shown: HashMap<String, Option<egui::TextureHandle>>,
}

impl std::fmt::Debug for Pictures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pictures")
            .field("shown", &self.shown.len())
            .finish_non_exhaustive()
    }
}

/// Whether a project says it is kept at that address.
pub(crate) fn names(project: &Project, at: &str) -> bool {
    let named = project.repository.as_deref();
    named.is_some_and(|named| named.eq_ignore_ascii_case(at))
}

/// How the line under the name of the project says each standing: the color
/// of its mark, whether the mark is filled, and the word for it.
fn word(standing: &Standing, t: theme::Tokens) -> (Color32, bool, &'static str) {
    match standing {
        Standing::Kept(_) => (t.ok, true, tr("kept", "guardado")),
        Standing::Sending => (t.accent, true, tr("going now", "indo agora")),
        Standing::Owed => (t.accent, false, tr("goes in a moment", "vai daqui a pouco")),
        Standing::Failed(_) => (t.warn, true, tr("not sent", "não enviado")),
        Standing::Nothing => (t.ink_faint, false, tr("not kept yet", "ainda não guardado")),
        Standing::Theirs(_) => (t.ink_dim, false, tr("someone else's", "de outra pessoa")),
        Standing::Apart => (t.ink_faint, false, tr("not kept", "não guardado")),
        Standing::Leaving => (t.accent, false, tr("unlinking", "desvinculando")),
    }
}

/// Every word it may say.
fn words(ui: &Ui) -> [&'static str; 8] {
    let at = Repository {
        owner: String::new(),
        name: String::new(),
    };
    let all = [
        Standing::Kept(at.clone()),
        Standing::Sending,
        Standing::Owed,
        Standing::Failed(Problem::Refused),
        Standing::Nothing,
        Standing::Theirs(at),
        Standing::Apart,
        Standing::Leaving,
    ];
    all.map(|standing| word(&standing, theme::of(ui)).2)
}

/// The same in a sentence, for whoever stops on the line.
fn sentence(standing: &Standing, at: Option<&str>) -> String {
    let at = at.unwrap_or_default();
    match standing {
        Standing::Kept(_) => format!(
            "{} {at}.",
            tr(
                "This project is kept, public, at",
                "Este projeto está guardado, público, em"
            )
        ),
        Standing::Sending => tr(
            "This project is going to your GitHub now.",
            "Este projeto está indo para o seu GitHub agora.",
        )
        .to_owned(),
        Standing::Owed => tr(
            "It changed. It goes to your GitHub in a moment, by itself.",
            "Mudou. Vai para o seu GitHub daqui a pouco, sozinho.",
        )
        .to_owned(),
        Standing::Failed(problem) => crate::sharing::say(problem),
        Standing::Nothing => tr(
            "Nothing to keep yet. An example becomes yours when you build on it.",
            "Nada para guardar ainda. Um exemplo vira seu quando você monta algo nele.",
        )
        .to_owned(),
        Standing::Theirs(_) => format!(
            "{} {at}. {}",
            tr("This project came from", "Este projeto veio de"),
            tr(
                "Change it and a copy goes to a repository of yours.",
                "Mude algo e uma cópia vai para um repositório seu.",
            )
        ),
        Standing::Apart => tr(
            "This project is not kept anywhere. Nothing of it goes to GitHub until you ask.",
            "Este projeto não está guardado em lugar nenhum. Nada dele vai para o GitHub até \
             você pedir.",
        )
        .to_owned(),
        Standing::Leaving => tr(
            "This project is being unlinked from Protobench.",
            "Este projeto está sendo desvinculado do Protobench.",
        )
        .to_owned(),
    }
}

impl App {
    /// The license every project is under, and who made it.
    pub(crate) fn open_line(&self) -> String {
        let project = &self.sim.opened.project;
        let author = project.author.as_deref();
        let author = author.unwrap_or(tr("anonymous", "anônimo"));
        let open = tr("Open", "Aberto");
        format!("{open} · {} · {author}", project.license.spdx())
    }

    /// The name of the project, in the title bar, and under it who is
    /// connected and where this is kept. A click on that shows all of it.
    pub(crate) fn name_of_project(&mut self, ui: &mut Ui, place: Place) {
        let t = theme::of(ui);
        let wide = place.wide - 2.0 * AROUND;
        ui.add_space((AROUND - ui.spacing().item_spacing.x).max(0.0));
        let (room, _) = ui.allocate_exact_size(vec2(wide, TALL), Sense::hover());
        // One under the other, in the room that was taken for the two whatever
        // they say: nothing beside them moves.
        let lines = UiBuilder::new()
            .max_rect(room)
            .layout(Layout::top_down(Align::Min));
        let mut lines = ui.new_child(lines);
        lines.spacing_mut().item_spacing.y = 0.0;
        lines.add_space(1.0);
        let name = RichText::new(&self.sim.opened.project.name).font(theme::bold(13.0));
        lines.add(egui::Label::new(name.color(t.ink)).truncate());
        if self.kept_line(&mut lines, wide) {
            self.open_menu("github");
        }
        ui.add_space((AROUND - ui.spacing().item_spacing.x).max(0.0));
    }

    /// As wide as the line under the name has to be for it to tell whose
    /// account it is and how the project stands, whatever that is.
    pub(crate) fn name_with_standing(&self, ui: &Ui) -> f32 {
        let place = self.login().unwrap_or_else(|| "GitHub".to_owned());
        let wide = |word: &str| {
            let line = format!("{place} · {word}");
            let (font, ink) = (theme::regular(11.0), Color32::WHITE);
            ui.painter().layout_no_wrap(line, font, ink).size().x
        };
        let line = words(ui).map(wide).into_iter().fold(0.0, f32::max);
        line.ceil() + MARK + 1.0 + 2.0 * AROUND
    }

    /// As wide as the name and the line under it are, whatever that line comes
    /// to say: what is beside them on the bar stays where it is.
    pub(crate) fn name_wide(&self, ui: &Ui) -> f32 {
        let wide = |text: &str, font| {
            let ink = Color32::WHITE;
            let laid = ui.painter().layout_no_wrap(text.to_owned(), font, ink);
            laid.size().x
        };
        let name = wide(&self.sim.opened.project.name, theme::bold(13.0));
        let word = words(ui).map(|word| wide(word, theme::regular(11.0)));
        let word = word.into_iter().fold(0.0, f32::max);
        let line = |place: &str| wide(&format!("{place} · "), theme::regular(11.0)) + word;
        let line = line(&self.place_to_say()) + MARK;
        name.max(line).ceil() + 1.0 + 2.0 * AROUND
    }

    /// Where the project is kept, or would be: once it is, the line says at
    /// what address, and that is known before.
    pub(crate) fn place_to_say(&self) -> String {
        let project = &self.sim.opened.project;
        let account = self.github.account.as_ref();
        let to_be = || account.map(|account| format!("{}/{}", account.login, slug(&project.name)));
        let place = project.repository.clone().or_else(to_be);
        place.unwrap_or_else(|| "GitHub".to_owned())
    }

    fn login(&self) -> Option<String> {
        let account = self.github.account.as_ref()?;
        Some(format!("@{}", account.login))
    }

    /// Under the name of the project, in the title bar: the account that is
    /// connected, the repository the project is kept in, and how it stands.
    /// It says as much of that as there is room for, the repository first,
    /// and as much whatever the standing is. Whether it was clicked, to see
    /// the rest.
    fn kept_line(&mut self, ui: &mut Ui, room: f32) -> bool {
        let t = theme::of(ui);
        let project = &self.sim.opened.project;
        let standing = self.github.standing(project);
        let (ink, is_solid, state) = word(&standing, t);
        let login = self.login();
        let at = project.repository.clone();
        // What is kept nowhere has no place but the account it would go to.
        let place = at.clone().or_else(|| login.clone());
        let place = place.unwrap_or_else(|| "GitHub".to_owned());
        let also = login.clone().filter(|login| *login != place);
        let font = theme::regular(11.0);
        let wide = (room - MARK).max(24.0);
        let long = |state: &str| match &also {
            Some(login) => format!("{place} · {state} · {login}"),
            None => format!("{place} · {state}"),
        };
        let middle = |state: &str| format!("{place} · {state}");
        // Whether all that it may come to say has room.
        let fits = |line: &dyn Fn(&str) -> String| {
            words(ui).into_iter().all(|state| {
                let laid = ui
                    .painter()
                    .layout_no_wrap(line(state), font.clone(), t.ink_dim);
                laid.size().x <= wide
            })
        };
        let full = long(state);
        let said = if fits(&long) {
            full.clone()
        } else if fits(&middle) {
            middle(state)
        } else {
            place
        };
        let line = crate::sharing::one_line(ui, &said, font.clone(), t.ink_dim, wide);
        let size = vec2(MARK + line.size().x, 15.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let middle = rect.left_center() + vec2(4.5, 0.5);
        if is_solid {
            ui.painter().circle_filled(middle, 3.5, ink);
        } else {
            ui.painter()
                .circle_stroke(middle, 3.0, Stroke::new(1.4, ink));
        }
        let top = rect.center().y - line.size().y / 2.0;
        ui.painter()
            .galley(pos2(rect.left() + MARK, top), line, t.ink_dim);
        if response.has_focus() {
            let ring = Stroke::new(1.5, t.accent);
            let around = rect.expand(2.0);
            ui.painter()
                .rect_stroke(around, 4.0, ring, egui::StrokeKind::Outside);
        }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &full));
        let connected = match &login {
            Some(login) => format!("{} {login}. ", tr("Connected as", "Conectado como")),
            None => String::new(),
        };
        let about = format!(
            "{connected}{}\n{}",
            sentence(&standing, at.as_deref()),
            self.open_line()
        );
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        response.on_hover_text(about).clicked()
    }

    /// Takes the picture of the bench that goes with the project, when one
    /// is waited for: it is drawn beside what shows, and read a frame or two
    /// later. The lamps are as they are at that moment, and nothing is held.
    pub(crate) fn picture_bench(&mut self, ctx: &egui::Context) {
        if !self.github.wants_picture() {
            self.pictures.snapshot = None;
            return;
        }
        let device = &self.gpu.device;
        if let Some(snapshot) = &mut self.pictures.snapshot {
            if let Some(pixels) = snapshot.take(device) {
                let size = snapshot.size();
                let picture = pixels
                    .ok()
                    .and_then(|pixels| preview::encode(&pixels, size));
                self.github.picture(picture);
                self.pictures.snapshot = None;
            }
        } else {
            self.pictures.snapshot = Some(self.shoot_bench(preview::SIZE));
        }
        ctx.request_repaint();
    }

    /// Starts a picture of the whole bench as it is now, that large: its
    /// lamps, and nothing held or outlined.
    pub(crate) fn shoot_bench(&mut self, size: (u32, u32)) -> Snapshot {
        // It is of the bench, whatever is being looked at.
        self.draw_what_is_here();
        let RenderState { device, queue, .. } = &self.gpu;
        // A thousand pixels at most: the two are whole numbers a float holds.
        #[allow(clippy::cast_precision_loss)]
        let aspect = size.0 as f32 / size.1 as f32;
        let camera = self
            .sim
            .scene
            .view(aspect)
            .holding(&self.sim.scene.extent(), aspect);
        let (spins, screens) = (self.sim.spins(), self.sim.screens());
        let panels = self.sim.panels();
        let pictures = self.sim.pictures();
        let frame = Frame {
            camera: &camera,
            look: Look::Day,
            lamps: &self.sim.lamps,
            pressed: &[],
            spins: &spins,
            screens: &screens,
            panels: &panels,
            pictures: &pictures,
            focus: &[],
            hidden: &[],
        };
        self.renderer.snapshot(device, queue, size, &frame)
    }

    /// The picture of a published project, for a list: the one its repository
    /// carries, or nothing while it comes and when there is none.
    pub(crate) fn thumb(&mut self, ui: &Ui, at: &Repository) -> Option<egui::TextureHandle> {
        let key = at.to_string().to_lowercase();
        match self.github.thumb(at) {
            Thumb::Png(file) => {
                if self.pictures.shown.len() >= SHOWN && !self.pictures.shown.contains_key(&key) {
                    self.pictures.shown.clear();
                }
                let name = format!("preview {key}");
                let read = || {
                    let image = preview::decode(file)?;
                    let smooth = egui::TextureOptions::LINEAR;
                    Some(ui.ctx().load_texture(name, image, smooth))
                };
                self.pictures.shown.entry(key).or_insert_with(read).clone()
            }
            Thumb::Coming | Thumb::No => {
                // The one that was there is not the one that is coming.
                self.pictures.shown.remove(&key);
                None
            }
        }
    }

    /// What became of the repository when the project went with a new name,
    /// or went to one that was renamed on GitHub: said once.
    pub(crate) fn moved(&mut self, published: &Published, from: Option<&str>) {
        let at = published.repository.to_string();
        // What can be taken back names the address it had: it has the new
        // one too, and is not sent on from the old one every time.
        if let Some(from) = from.filter(|from| *from != at) {
            let follow = |project: &mut Project| {
                if names(project, from) {
                    project.repository = Some(at.clone());
                }
            };
            self.each_step(follow);
            self.saves.moved(from, &at);
        }
        let login = &published.repository.owner;
        let said = match &published.rename {
            Some(Rename::Done(was)) => format!(
                "{} {was} {} {at}. {}",
                tr("The repository", "O repositório"),
                tr("is now", "agora é"),
                tr(
                    "Links to the old address still open it.",
                    "Os links para o endereço antigo continuam abrindo.",
                ),
            ),
            Some(Rename::Taken(name)) => format!(
                "{} {login}/{name}. {} {at}.",
                tr(
                    "You already have a repository at",
                    "Você já tem um repositório em"
                ),
                tr(
                    "This project keeps its new name, and stays at",
                    "Este projeto fica com o nome novo, e continua em",
                ),
            ),
            Some(Rename::NotAllowed(_)) => format!(
                "{} {at}.",
                tr(
                    "This token may not rename a repository. The project keeps its new name, \
                     and stays at",
                    "Este token não pode renomear um repositório. O projeto fica com o nome \
                     novo, e continua em",
                ),
            ),
            None => {
                let was_own = from.and_then(|from| Repository::parse(from).ok());
                let was_own = was_own.filter(|was| was.is_of(login));
                let Some(was) = was_own.filter(|was| !names_it(was, &at) && !published.is_new)
                else {
                    return;
                };
                format!(
                    "{} {was} {} {at}. {}",
                    tr("On GitHub,", "No GitHub,"),
                    tr("is now called", "agora se chama"),
                    tr("This project follows it.", "Este projeto vai junto."),
                )
            }
        };
        self.tell_for(&said, LONG);
    }

    /// Does something to every project that can be taken back or done
    /// again.
    fn each_step(&mut self, mut change: impl FnMut(&mut Project)) {
        for step in self.past.iter_mut().chain(&mut self.future) {
            change(&mut step.project);
        }
    }

    /// Every version of the project that names a repository stops naming it,
    /// and stays apart: here, and in what can be taken back.
    fn set_apart(&mut self, at: &str) {
        let was_here = names(&self.sim.opened.project, at);
        let apart = |project: &mut Project| {
            if names(project, at) {
                project.repository = None;
                project.apart = true;
            }
        };
        self.each_step(apart);
        apart(&mut self.sim.opened.project);
        if was_here {
            self.versions_came_back(at);
        }
        self.keep();
    }

    /// A project was unlinked: it stays on the bench, kept nowhere.
    pub(crate) fn released(&mut self, at: &Repository) {
        let was_here = names(&self.sim.opened.project, &at.to_string());
        self.set_apart(&at.to_string());
        if !was_here {
            let said = tr(
                "is unlinked from Protobench. It stays on your GitHub as it is.",
                "foi desvinculado do Protobench. Ele continua no seu GitHub como está.",
            );
            self.tell_for(&format!("{at} {said}"), LONG);
            return;
        }
        let said = format!(
            "{at} {}",
            tr(
                "is unlinked from Protobench. It stays on your GitHub as it is, and this \
                 project is kept nowhere now.",
                "foi desvinculado do Protobench. Ele continua no seu GitHub como está, e este \
                 projeto não está mais guardado em lugar nenhum.",
            ),
        );
        self.tell_for(&said, LONG);
    }

    /// The repository of a project is not on the account any more. It is
    /// said, and the project is kept nowhere until the person asks: what
    /// they took away on GitHub is not put back by itself.
    pub(crate) fn gone(&mut self, at: &str) {
        self.set_apart(at);
        let said = format!(
            "{at} {}",
            tr(
                "is not on your GitHub any more: it was deleted there, or made private, or \
                 given away. This project is kept nowhere now. To keep it again, open the \
                 GitHub panel.",
                "não está mais no seu GitHub: foi apagado por lá, ou ficou privado, ou passou \
                 para outra conta. Este projeto não está mais guardado em lugar nenhum. Para \
                 guardar de novo, abra o painel do GitHub.",
            ),
        );
        self.tell_for(&said, LONG);
    }

    /// The person wants a project that was apart kept again: it goes to a
    /// new repository, now.
    pub(crate) fn keep_again(&mut self) {
        let name = self.sim.opened.project.name.clone();
        let back = |project: &mut Project| {
            if project.apart && project.name == name {
                project.apart = false;
            }
        };
        self.each_step(back);
        back(&mut self.sim.opened.project);
        self.keep();
        self.github.send_now();
    }

    /// In the panel, for a project that is kept nowhere: why, and the way
    /// back.
    pub(crate) fn apart(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        if is_trial(&self.sim.opened.project) {
            let text = tr(
                "It tries a library that is only on this computer. It stays in its file, and \
                 nothing of it goes to GitHub.",
                "Ele testa uma biblioteca que só existe neste computador. Fica no arquivo dele, \
                 e nada vai para o GitHub.",
            );
            ui.label(RichText::new(text).color(t.ink_dim));
            return;
        }
        let text = tr(
            "Not kept anywhere. This project stays on this bench, and nothing of it goes to \
             GitHub by itself.",
            "Não está guardado em lugar nenhum. Este projeto fica nesta bancada, e nada dele \
             vai para o GitHub sozinho.",
        );
        ui.label(RichText::new(text).color(t.ink_dim));
        let keep = tr("Keep it on my GitHub", "Guardar no meu GitHub");
        let button = theme::button(ui, icon::SHARE, keep, t.ink);
        let makes = tr(
            "Makes a new public repository for it.",
            "Cria um repositório público novo para ele.",
        );
        if button.on_hover_text(makes).clicked() {
            self.keep_again();
        }
    }

    /// The last of the panel and apart from the rest, for a project of the
    /// account: what became of its repository the last time it was given a
    /// name, and the way to unlink it, asked once and in full. It is there
    /// while a save goes on too, and cannot be pressed.
    pub(crate) fn unlinking(&mut self, ui: &mut Ui) {
        let project = &self.sim.opened.project;
        let at = project.repository.as_deref();
        let at = at.and_then(|at| Repository::parse(at).ok());
        let standing = self.github.standing(project);
        let is_kept = matches!(standing, Standing::Kept(_));
        let is_going = matches!(
            standing,
            Standing::Sending | Standing::Owed | Standing::Failed(_) | Standing::Leaving
        );
        let login = self.github.account.as_ref().map(|account| &account.login);
        let is_theirs = |at: &Repository| login.is_none_or(|login| !at.is_of(login));
        if !is_kept && !is_going {
            return;
        }
        theme::rule(ui);
        let Some(at) = at.filter(|at| !is_theirs(at)) else {
            // Its first save is not over.
            ui.add_enabled_ui(false, unlink_button);
            return;
        };
        // An address is one long word: lines with it are not spread out to
        // the width of the panel.
        let ragged = egui::Layout::top_down(egui::Align::Min);
        ui.with_layout(ragged, |ui| {
            ui.add_enabled_ui(is_kept, |ui| self.unlinking_ragged(ui, &at));
        });
    }

    fn unlinking_ragged(&mut self, ui: &mut Ui, at: &Repository) {
        let t = theme::of(ui);
        let dim = |text: String| RichText::new(text).color(t.ink_dim);
        let note = match &self.github.rename {
            Some(Rename::Done(was)) => Some(format!(
                "{} {was}. {}",
                tr("It was at", "Estava em"),
                tr(
                    "Links to that address still open it.",
                    "Os links para esse endereço continuam abrindo.",
                ),
            )),
            Some(Rename::Taken(name)) => Some(format!(
                "{} {}/{name}: {}",
                tr(
                    "You already have a repository at",
                    "Você já tem um repositório em"
                ),
                at.owner,
                tr(
                    "this one keeps the address it had. Give the project another name to \
                     rename it.",
                    "este fica no endereço que tinha. Dê outro nome ao projeto para renomear.",
                ),
            )),
            Some(Rename::NotAllowed(_)) => Some(
                tr(
                    "This token may not rename a repository: it keeps the address it had.",
                    "Este token não pode renomear um repositório: ele fica no endereço que tinha.",
                )
                .to_owned(),
            ),
            None => None,
        };
        if let Some(note) = note {
            ui.label(dim(note).font(theme::regular(11.0)));
        }
        let asking = Id::unique("unlinking a project");
        let key = at.to_string();
        let is_asking = ui.data(|data| data.get_temp::<String>(asking)) == Some(key.clone());
        if !is_asking {
            if unlink_button(ui).clicked() {
                ui.data_mut(|data| data.insert_temp(asking, key));
            }
            return;
        }
        let (title, stays, changes) = unlink_words(at, true);
        ui.label(RichText::new(title).font(theme::medium(12.5)).color(t.ink));
        ui.label(dim(stays));
        ui.label(dim(changes.to_owned()));
        ui.horizontal(|ui| {
            let unlink = tr("Unlink", "Desvincular");
            if theme::button(ui, icon::CLOSE, unlink, t.warn).clicked() {
                ui.data_mut(|data| data.remove::<String>(asking));
                self.github.release(at.clone());
            }
            let stay = tr("Keep it linked", "Manter vinculado");
            if theme::button(ui, icon::NEXT, stay, t.ink).clicked() {
                ui.data_mut(|data| data.remove::<String>(asking));
            }
        });
    }
}

fn unlink_button(ui: &mut Ui) -> egui::Response {
    let unlink = tr("Unlink from Protobench", "Desvincular do Protobench");
    let ink = theme::of(ui).ink_dim;
    theme::button(ui, icon::CLOSE, unlink, ink)
}

/// What unlinking a project means, as it is asked: the question, what stays
/// and what changes. More changes when it is the one on the bench.
pub(crate) fn unlink_words(at: &Repository, is_here: bool) -> (&'static str, String, &'static str) {
    let title = tr(
        "Unlink this project from Protobench?",
        "Desvincular este projeto do Protobench?",
    );
    let stays = format!(
        "{} {at} {}",
        tr("The repository", "O repositório"),
        tr(
            "stays on your GitHub exactly as it is: every file and every commit, and its link \
             still opens it.",
            "continua no seu GitHub exatamente como está: todos os arquivos e todos os commits, \
             e o link dele continua abrindo.",
        ),
    );
    let changes = if is_here {
        tr(
            "What changes: it stops being listed as a Protobench project, and this bench stops \
             sending it there. The circuit stays here, kept nowhere, until you ask to keep it \
             on your GitHub again, in a new repository.",
            "O que muda: ele deixa de aparecer como projeto do Protobench, e esta bancada para \
             de enviar para lá. O circuito fica aqui, sem estar guardado em lugar nenhum, até \
             você pedir para guardar no seu GitHub de novo, num repositório novo.",
        )
    } else {
        tr(
            "What changes: it stops being listed as a Protobench project, for you and for \
             everyone.",
            "O que muda: ele deixa de aparecer como projeto do Protobench, para você e para \
             todo mundo.",
        )
    };
    (title, stays, changes)
}

/// Whether a repository is the one at that address.
fn names_it(repository: &Repository, at: &str) -> bool {
    repository.to_string().eq_ignore_ascii_case(at)
}

// A test runner on a pull request may have no GPU, so these wait to be asked
// for, like the others that open a window.
#[cfg(test)]
pub(crate) mod tests {
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_project::{Kind, Part, Terminal};
    use protobench_publish::{Account, PREVIEW, Publish, Work};

    use super::*;
    use crate::{
        app::tests::{picture, window},
        sharing::tests::{github, offline, shows},
    };

    const SIZE: egui::Vec2 = vec2(1360.0, 860.0);
    const BLINK: &str = "ada/blink-with-a-button";

    /// The person puts one more resistor on the bench: from then on the
    /// project is theirs.
    pub(crate) fn build(harness: &mut Harness<'static, App>) {
        let mut project = harness.state().sim.opened.project.clone();
        let n = project.parts.len();
        let hole = |column: usize| Terminal::parse(&format!("j{column}")).unwrap();
        project.parts.push(Part {
            id: format!("R{}", n + 10),
            kind: Kind::ours("resistor").with("ohms", 1e3),
            legs: vec![hole(2 * n - 4), hole(2 * n - 3)],
            stand: None,
            turn: 0,
            name: None,
            locked: false,
            notes: Vec::new(),
            card: std::collections::BTreeMap::new(),
        });
        harness.state_mut().turn_to(project);
        harness.run_steps(3);
    }

    /// What is owed goes now, and the frames it takes go by.
    fn send(harness: &mut Harness<'static, App>) {
        harness.state_mut().github.send_now();
        harness.run_steps(40);
    }

    /// The panel of GitHub opens, when it is not open already.
    fn open_panel(harness: &mut Harness<'static, App>) {
        if !shows(harness, tr("Name of the project", "Nome do projeto")) {
            harness.get_by_label("GitHub").click();
            harness.run_steps(4);
        }
    }

    /// The line under the name of the project, by all that it says.
    fn line(place: &str, state: &str) -> String {
        if place.starts_with('@') {
            format!("{place} · {state}")
        } else {
            format!("{place} · {state} · @ada")
        }
    }

    /// Someone has a project on GitHub, made with a build of Protobench
    /// that drew no picture.
    fn publishes(login: &str, name: &str) -> String {
        let github = github();
        let mut github = github.borrow_mut();
        let account = Account {
            login: login.to_owned(),
            token: github.connect(login),
            refresh: None,
            expires: None,
        };
        let opened = crate::Opened::blink().unwrap();
        let mut project = opened.project;
        name.clone_into(&mut project.name);
        project.parts.remove(2);
        let work = Work {
            project,
            program: opened.program,
            source: None,
            picture: None,
        };
        let mut publish = Publish::new(&account, work);
        let first = publish.start();
        let (published, _) = github.run(first, |answer| publish.answer(answer));
        published.unwrap().repository.to_string()
    }

    fn said(harness: &Harness<'static, App>) -> String {
        harness
            .state()
            .said
            .clone()
            .map(|said| said.0)
            .unwrap_or_default()
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_title_says_who_is_connected_and_where_the_project_is_kept() {
        let layouts = [
            ("night", SIZE, egui::Theme::Dark),
            ("day", SIZE, egui::Theme::Light),
            ("1000", vec2(1000.0, 760.0), egui::Theme::Dark),
            ("phone", vec2(390.0, 760.0), egui::Theme::Light),
        ];
        for (tag, size, theme) in layouts {
            let mut harness = window(size, theme);
            harness.run_steps(6);
            // Inside the card of the title, clear of the bar in the middle.
            let fits = |harness: &Harness<'static, App>, label: &str| {
                let line = harness.get_by_label(label).rect();
                let panels = &harness.state().panels;
                let (title, transport) = (panels[0], panels[1]);
                assert!(title.contains_rect(line), "{tag}: {line:?} in {title:?}");
                assert!(!line.intersects(transport), "{tag}: {line:?} {transport:?}");
                // A window barely wide has room for less of it, as it has
                // for less of the name.
                let least = if tag == "1000" { 30.0 } else { 100.0 };
                assert!(line.width() > least, "{tag}: {line:?}");
            };

            // An example as it comes: the account, and that nothing is kept.
            let nothing = line("@ada", tr("not kept yet", "ainda não guardado"));
            fits(&harness, &nothing);
            picture(&mut harness, &format!("kept-nothing-{tag}.png"));

            build(&mut harness);
            let owed = line("@ada", tr("goes in a moment", "vai daqui a pouco"));
            fits(&harness, &owed);
            picture(&mut harness, &format!("kept-owed-{tag}.png"));

            send(&mut harness);
            let kept = line(BLINK, tr("kept", "guardado"));
            fits(&harness, &kept);
            picture(&mut harness, &format!("kept-kept-{tag}.png"));
            let there = harness.state().sim.opened.project.repository.clone();
            assert_eq!(there.as_deref(), Some(BLINK));

            // A long name of a project is a long name of a repository.
            let long = "A night light that comes on in the dark, by the hands of an assistant";
            harness.state_mut().rename(long);
            send(&mut harness);
            let at = harness
                .state()
                .sim
                .opened
                .project
                .repository
                .clone()
                .unwrap();
            assert!(at.len() > 60, "{at}");
            fits(&harness, &line(&at, tr("kept", "guardado")));
            picture(&mut harness, &format!("kept-long-{tag}.png"));

            // A click on it shows all of it: the panel, with the repository
            // as a link and the account.
            harness.state_mut().rename("Blink with a button");
            send(&mut harness);
            harness.get_by_label(kept.as_str()).click();
            harness.run_steps(4);
            assert!(shows(
                &harness,
                tr("Name of the project", "Nome do projeto")
            ));
            assert!(shows(&harness, "@ada"));
            assert!(harness.query_all_by_label(BLINK).next().is_some());
            picture(&mut harness, &format!("kept-panel-{tag}.png"));
        }
    }

    /// The project is built on, waits, goes and is kept, and with no network
    /// does not go: the buttons beside its name stay where they are, and so
    /// does every row of its panel.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn nothing_moves_when_a_save_begins_or_ends() {
        let system = crate::text::language();
        for (size, tag) in [
            (SIZE, "1360"),
            (vec2(1000.0, 760.0), "1000"),
            (vec2(390.0, 760.0), "phone"),
        ] {
            for language in crate::text::Language::ALL {
                crate::text::speak(language);
                let tag = format!("{tag}-{}", language.code());
                let mut harness = window(size, egui::Theme::Dark);
                harness.run_steps(4);
                build(&mut harness);
                let bars = |harness: &Harness<'static, App>| {
                    let button = |name| harness.get_by_label(name).rect();
                    let files = tr("Files (F)", "Arquivos (F)");
                    let panels = &harness.state().panels;
                    [
                        button("GitHub"),
                        button(files),
                        panels[0],
                        panels[1],
                        panels[2],
                    ]
                };
                let before = bars(&harness);
                picture(&mut harness, &format!("save-owed-{tag}.png"));
                send(&mut harness);
                assert!(harness.state().sim.opened.project.repository.is_some());
                assert_eq!(bars(&harness), before, "{tag}");

                open_panel(&mut harness);
                let rows = |harness: &Harness<'static, App>| {
                    [
                        tr("Copy the link", "Copiar o link"),
                        tr(
                            "Copy the code to embed it",
                            "Copiar o código para incorporar",
                        ),
                        tr("History", "Histórico"),
                        tr("Browse projects", "Ver os projetos"),
                        tr("Disconnect", "Desconectar"),
                        tr("Unlink from Protobench", "Desvincular do Protobench"),
                    ]
                    .map(|row| harness.get_by_label(row).rect())
                };
                let kept = rows(&harness);
                assert!(kept.is_sorted_by(|a, b| a.bottom() <= b.top()), "{kept:?}");
                picture(&mut harness, &format!("save-panel-kept-{tag}.png"));
                build(&mut harness);
                assert_eq!(rows(&harness), kept, "{tag}: it waits");
                picture(&mut harness, &format!("save-panel-owed-{tag}.png"));
                let unlink = tr("Unlink from Protobench", "Desvincular do Protobench");
                harness.get_by_label(unlink).click();
                harness.run_steps(2);
                assert!(shows(&harness, unlink), "{tag}: pressed while it waits");
                harness.state_mut().github.send_now();
                for _ in 0..40 {
                    harness.run_steps(1);
                    assert_eq!(rows(&harness), kept, "{tag}: it goes");
                }
                assert_eq!(bars(&harness), before, "{tag}");
            }
        }
        crate::text::speak(system);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_button_does_what_it_does_at_the_first_click_while_a_save_goes() {
        let system = crate::text::language();
        crate::text::speak(crate::text::Language::Portuguese);
        let mut harness = window(SIZE, egui::Theme::Light);
        harness.run_steps(4);
        build(&mut harness);
        let schematic = crate::feature::action("schematic").unwrap();
        let mut seen = Vec::new();
        for click in 0..24 {
            // It waits to go, then it goes, and then it is there.
            if click == 4 {
                harness.state_mut().github.send_now();
                harness.run_steps(1);
            }
            let app = harness.state();
            let standing = app.github.standing(&app.sim.opened.project);
            let was = (schematic.on)(app);
            harness.get_by_label("Esquemático (S)").click();
            harness.run_steps(2);
            let is = (schematic.on)(harness.state());
            assert_ne!(is, was, "click {click}, {standing:?}");
            if !seen.contains(&standing) {
                seen.push(standing);
            }
        }
        assert!(seen.contains(&Standing::Owed), "{seen:?}");
        assert!(seen.contains(&Standing::Sending), "{seen:?}");
        crate::text::speak(system);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_title_never_reaches_the_bar_in_the_middle() {
        let long = "A night light that comes on in the dark, by the hands of an assistant";
        for wide in [980.0, 1000.0, 1100.0, 1179.0, 1180.0, 1360.0] {
            let mut harness = window(vec2(wide, 760.0), egui::Theme::Dark);
            harness.run_steps(4);
            {
                let project = &mut harness.state_mut().sim.opened.project;
                long.clone_into(&mut project.name);
                project.repository = Some(format!("ada/{}", long.replace([' ', ','], "-")));
            }
            // The bar in the middle is at its widest while it says the pace
            // the bench really goes at.
            for reached in [None, Some(0.5)] {
                harness.state_mut().sim.reached = reached;
                harness.run_steps(3);
                let panels = &harness.state().panels;
                let (title, transport) = (panels[0], panels[1]);
                let between = transport.left() - title.right();
                assert!(
                    between >= 6.0,
                    "{wide} {reached:?}: {title:?} {transport:?}"
                );
                let star = harness.get_by_label(tr("Build with AI", "Criar com IA"));
                assert!(title.contains_rect(star.rect()));
            }
        }

        // Barely wide, a new project is started from the menu of the examples,
        // and the examples are still there.
        let new = tr("New project", "Projeto novo");
        {
            let size = vec2(1000.0, 760.0);
            let mut harness = window(size, egui::Theme::Light);
            harness.run_steps(4);
            assert!(!shows(&harness, new));
            let both = tr("New project or an example", "Projeto novo ou um exemplo");
            harness.get_by_label(both).click();
            harness.run_steps(3);
            picture(&mut harness, &format!("title-folded-{}.png", size.x));
            let example = crate::EXAMPLES[0].name;
            assert!(shows(&harness, tr(example[0], example[1])));
            // The menu is under the title and in the window, and its last
            // line is reached.
            let title = harness.state().panels[0];
            assert!(harness.get_by_label(new).rect().top() > title.bottom());
            let last = crate::EXAMPLES[crate::EXAMPLES.len() - 1].name;
            let last = tr(last[0], last[1]);
            let button = egui::accesskit::Role::Button;
            let line = harness.get_by_role_and_label(button, last);
            assert!(line.rect().top() > size.y, "it was in sight");
            line.scroll_to_me();
            harness.run_steps(30);
            picture(&mut harness, &format!("title-folded-end-{}.png", size.x));
            let line = harness.get_by_role_and_label(button, last).rect();
            assert!(line.bottom() <= size.y, "{line:?}");
            // And the first one again.
            harness.get_by_label(new).scroll_to_me();
            harness.run_steps(30);
            harness.get_by_label(new).click();
            harness.run_steps(3);
            assert_eq!(harness.state().sim.opened.project.parts, []);
        }
        // Wide, and on a phone, where the bar goes across, it has a button of
        // its own.
        for size in [SIZE, vec2(390.0, 760.0)] {
            let mut harness = window(size, egui::Theme::Light);
            harness.run_steps(4);
            assert!(shows(&harness, new));
            assert!(shows(&harness, tr("Examples", "Exemplos")));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_title_says_what_is_going_what_failed_and_what_is_someone_elses() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(6);
        build(&mut harness);
        // With no network it is said in the line, and once in words.
        *offline().borrow_mut() = true;
        send(&mut harness);
        let failed = line("@ada", tr("not sent", "não enviado"));
        assert!(shows(&harness, &failed));
        picture(&mut harness, "kept-failed.png");
        *offline().borrow_mut() = false;
        send(&mut harness);
        assert!(shows(&harness, &line(BLINK, tr("kept", "guardado"))));

        // A project of someone else says whose it is.
        let theirs = publishes("grace", "Lamp of Grace");
        harness.state_mut().github.open(&theirs).unwrap();
        harness.run_steps(10);
        let label = line(&theirs, tr("someone else's", "de outra pessoa"));
        assert!(shows(&harness, &label));
        picture(&mut harness, "kept-theirs.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_new_name_in_the_panel_renames_the_repository() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(6);
        build(&mut harness);
        send(&mut harness);
        assert_eq!(github().borrow().repositories(), [BLINK]);

        let name = tr("Name of the project", "Nome do projeto");
        let rename = |harness: &mut Harness<'static, App>, to: &str| {
            if !shows(harness, name) {
                harness.get_by_label("GitHub").click();
                harness.run_steps(3);
            }
            harness.get_by_label(name).focus();
            harness.run_steps(1);
            harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            harness.run_steps(1);
            harness.get_by_label(name).type_text(to);
            harness.run_steps(1);
            harness.key_press(egui::Key::Tab);
            harness.run_steps(3);
        };
        rename(&mut harness, "Luz da noite");
        assert_eq!(harness.state().sim.opened.project.name, "Luz da noite");
        // The name went, and the repository follows the next time it goes.
        assert!(shows(
            &harness,
            &line(BLINK, tr("goes in a moment", "vai daqui a pouco"))
        ));
        harness
            .get_by_label(tr("Send it now", "Enviar agora"))
            .click();
        harness.run_steps(40);
        let there = "ada/luz-da-noite";
        assert_eq!(github().borrow().repositories(), [there]);
        let project = harness.state().sim.opened.project.clone();
        assert_eq!(project.repository.as_deref(), Some(there));
        assert!(shows(&harness, &line(there, tr("kept", "guardado"))));
        // It is said once, with what becomes of the old links.
        let told = said(&harness);
        assert!(told.contains(BLINK) && told.contains(there), "{told}");
        picture(&mut harness, "rename-done.png");
        // The link that is copied is the one of the new address.
        harness
            .get_by_label(tr("Copy the link", "Copiar o link"))
            .click();
        harness.step();
        let link = format!("{}s/{there}", protobench_publish::PAGE);
        let copied = egui::OutputCommand::CopyText(link);
        let commands = &harness.output().platform_output.commands;
        assert!(commands.contains(&copied), "{commands:?}");
        harness.run_steps(2);
        // What can be taken back is the same project, at the same address.
        harness.state_mut().undo();
        harness.run_steps(2);
        let before = harness.state().sim.opened.project.clone();
        assert_eq!(before.repository.as_deref(), Some(there));
        assert_eq!(before.name, "Luz da noite");
        harness.state_mut().redo();
        harness.run_steps(2);

        // A name another repository of the person has: both stay where they
        // are, and it is said why.
        let other = publishes("ada", "Lamp");
        rename(&mut harness, "Lamp");
        harness
            .get_by_label(tr("Send it now", "Enviar agora"))
            .click();
        harness.run_steps(40);
        assert_eq!(github().borrow().repositories(), [other.as_str(), there]);
        let project = harness.state().sim.opened.project.clone();
        assert_eq!(project.repository.as_deref(), Some(there));
        assert_eq!(project.name, "Lamp");
        let told = said(&harness);
        assert!(told.contains("ada/lamp") && told.contains(there), "{told}");
        picture(&mut harness, "rename-taken.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_project_is_unlinked_only_after_it_is_asked_in_full() {
        let layouts = [
            ("day", SIZE, egui::Theme::Light),
            ("phone", vec2(390.0, 760.0), egui::Theme::Dark),
        ];
        for (tag, size, theme) in layouts {
            let mut harness = window(size, theme);
            harness.run_steps(6);
            build(&mut harness);
            send(&mut harness);
            let files = github().borrow().files(BLINK).unwrap().clone();
            let commits = github().borrow().history(BLINK).len();

            open_panel(&mut harness);
            let unlink = tr("Unlink from Protobench", "Desvincular do Protobench");
            let question = tr(
                "Unlink this project from Protobench?",
                "Desvincular este projeto do Protobench?",
            );
            harness.get_by_label(unlink).click();
            harness.run_steps(3);
            // It is asked, and nothing happened yet.
            assert!(shows(&harness, question));
            picture(&mut harness, &format!("unlink-ask-{tag}.png"));
            assert_eq!(github().borrow().topics(BLINK), ["protobench"]);
            harness
                .get_by_label(tr("Keep it linked", "Manter vinculado"))
                .click();
            harness.run_steps(3);
            assert!(!shows(&harness, question));
            assert_eq!(github().borrow().topics(BLINK), ["protobench"]);

            harness.get_by_label(unlink).click();
            harness.run_steps(3);
            harness.get_by_label(tr("Unlink", "Desvincular")).click();
            harness.run_steps(12);
            // The repository is as it was, less the topic that listed it.
            assert_eq!(github().borrow().topics(BLINK), [""; 0]);
            assert_eq!(github().borrow().files(BLINK).unwrap(), &files);
            assert_eq!(github().borrow().history(BLINK).len(), commits);
            // The circuit is on the bench, kept nowhere, and it says so.
            let project = harness.state().sim.opened.project.clone();
            assert_eq!((project.repository.as_deref(), project.apart), (None, true));
            assert_eq!(project.parts.len(), 4);
            assert!(said(&harness).contains(BLINK));
            assert!(shows(
                &harness,
                &line("@ada", tr("not kept", "não guardado"))
            ));
            let keep = tr("Keep it on my GitHub", "Guardar no meu GitHub");
            assert!(shows(&harness, keep));
            assert!(!shows(&harness, BLINK));
            picture(&mut harness, &format!("unlink-done-{tag}.png"));

            // What is built from now on goes nowhere, and neither does what
            // is taken back.
            harness.key_press(egui::Key::Escape);
            harness.run_steps(2);
            build(&mut harness);
            harness.state_mut().github.send_now();
            harness.run_steps(40);
            harness.state_mut().undo();
            harness.run_steps(40);
            assert!(harness.state().sim.opened.project.apart);
            assert_eq!(github().borrow().history(BLINK).len(), commits);
            assert_eq!(github().borrow().repositories(), [BLINK]);

            // Until the person asks: a repository that is new.
            open_panel(&mut harness);
            harness.get_by_label(keep).click();
            harness.run_steps(40);
            let again = "ada/blink-with-a-button-2";
            assert_eq!(github().borrow().repositories(), [BLINK, again]);
            assert_eq!(github().borrow().history(BLINK).len(), commits);
            let project = harness.state().sim.opened.project.clone();
            assert_eq!(
                (project.repository.as_deref(), project.apart),
                (Some(again), false)
            );
            // The one that was let go is not in the list of one's own.
            harness.run_steps(6);
            assert!(!shows(&harness, BLINK));
            picture(&mut harness, &format!("unlink-kept-again-{tag}.png"));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_repository_deleted_on_github_is_said_and_the_project_stays_on_the_bench() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(6);
        build(&mut harness);
        send(&mut harness);
        github().borrow_mut().delete(BLINK);
        build(&mut harness);
        send(&mut harness);
        let told = said(&harness);
        assert!(told.contains(BLINK), "{told}");
        let project = harness.state().sim.opened.project.clone();
        assert_eq!((project.repository.as_deref(), project.apart), (None, true));
        assert_eq!(project.parts.len(), 5);
        assert_eq!(github().borrow().repositories(), [""; 0]);
        assert!(shows(
            &harness,
            &line("@ada", tr("not kept", "não guardado"))
        ));
        picture(&mut harness, "gone.png");
        // It is not made again by itself.
        build(&mut harness);
        send(&mut harness);
        assert_eq!(github().borrow().repositories(), [""; 0]);

        // One renamed there is followed, and it is said.
        open_panel(&mut harness);
        harness
            .get_by_label(tr("Keep it on my GitHub", "Guardar no meu GitHub"))
            .click();
        harness.run_steps(40);
        assert_eq!(github().borrow().repositories(), [BLINK]);
        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(github().borrow_mut().rename(BLINK, "lamp"));
        build(&mut harness);
        send(&mut harness);
        let project = harness.state().sim.opened.project.clone();
        assert_eq!(project.repository.as_deref(), Some("ada/lamp"));
        let told = said(&harness);
        assert!(told.contains(BLINK) && told.contains("ada/lamp"), "{told}");
        assert!(shows(&harness, &line("ada/lamp", tr("kept", "guardado"))));
        picture(&mut harness, "renamed-there.png");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_published_project_carries_a_picture_of_its_bench_and_the_lists_show_it() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(6);
        let theirs = publishes("grace", "Lamp of Grace");
        build(&mut harness);
        send(&mut harness);

        // The picture is on GitHub with the project, small, and the README
        // shows it.
        let file = github().borrow().bytes(BLINK, PREVIEW).map(<[u8]>::to_vec);
        let file = file.expect("a picture went with the project");
        assert!(file.len() < 100 * 1024, "{} bytes", file.len());
        let read = preview::decode(&file).unwrap();
        assert_eq!(read.resolution(), [480, 300]);
        // Something is drawn on it: not one color all over.
        let first = read.pixels()[0];
        assert!(
            read.pixels()
                .iter()
                .filter(|pixel| **pixel != first)
                .count()
                > 10_000
        );
        let readme = github().borrow().files(BLINK).unwrap()["README.md"].clone();
        assert!(readme.contains("](preview.png)"), "{readme}");
        if let Some(folder) = std::env::var_os("PROTOBENCH_PICTURES") {
            std::fs::write(std::path::Path::new(&folder).join("preview.png"), &file).unwrap();
        }
        // A knob turned or a switch thrown is no new picture, and what goes
        // with no change of the circuit takes none.
        let asked = github().borrow().asked.len();
        harness.state_mut().rename("Blink with a button!");
        send(&mut harness);
        let blobs = |asked: &[String]| asked.iter().filter(|a| a.ends_with("/git/blobs")).count();
        assert_eq!(blobs(&github().borrow().asked[asked..]), 0);

        // In the list of one's own it shows, once it came.
        harness.state_mut().browse_projects();
        harness.run_steps(12);
        let own = Repository::parse(BLINK).unwrap();
        assert!(matches!(
            harness.state_mut().github.thumb(&own),
            Thumb::Png(_)
        ));
        assert!(matches!(
            harness.state().pictures.shown.get(BLINK),
            Some(Some(_))
        ));
        picture(&mut harness, "thumbs-mine.png");
        // One with no picture has a drawing in its place.
        let everyone = format!("{}  2", tr("Everyone's", "De todos"));
        harness.get_by_label(&everyone).click();
        harness.run_steps(12);
        let other = Repository::parse(&theirs).unwrap();
        assert_eq!(harness.state_mut().github.thumb(&other), Thumb::No);
        picture(&mut harness, "thumbs-everyone.png");
        // Each was asked for once, of the host that serves files, unsigned.
        let github = github();
        let github = github.borrow();
        let pictures = |a: &&String| a.starts_with("GET file") && a.ends_with(PREVIEW);
        assert_eq!(github.asked.iter().filter(pictures).count(), 2);
    }
}
