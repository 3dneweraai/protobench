//! GitHub in the window: the gate that asks for an account before anything
//! is built, and the panel that says where the project is kept and opens
//! others.

use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, Id, Layout, OpenUrl, Painter, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextEdit, Ui, vec2,
};
use protobench_project::Project;
use protobench_publish::{Fetched, Problem, Published, Repository};
use web_time::{SystemTime, UNIX_EPOCH};

use crate::{
    Opened,
    app::App,
    bars::{Bar, Menu, OnBar, Own},
    feature::{Action, Feature, Section, Sign},
    github::{Event, Github, Standing},
    shopping::Shopping,
    store,
    text::tr,
    theme::{self, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("sharing")
    .actions(ACTIONS)
    .places(&[("gate", "the gate")])
    .bar(&[
        OnBar::own(
            "name",
            Bar::Project,
            30,
            Own::new(App::name_with_standing, App::name_of_project)
                .short(7, |_, _| NAME)
                .grows(App::name_wide),
        ),
        OnBar::new("github", Bar::Project, 80)
            .called(|_| "GitHub")
            .menu(Menu::new(12, |app, ui, _, _| app.sharing(ui)).stays()),
    ]);

/// How wide the name of the project is at least, with where it is kept, and
/// no room for how that stands.
const NAME: f32 = 98.0;

const ACTIONS: &[Action] = &[
    Action::new(
        "github",
        Section::Project,
        ["Share and publish", "Compartilhar e publicar"],
        "github save account repository license salvar guardar conta repositorio licenca nome \
         rename project",
        Sign::Icon(icon::SHARE),
        |app, _| app.open_menu("github"),
    )
    .at(50),
    Action::new(
        "link",
        Section::Project,
        ["Copy the link", "Copiar o link"],
        "url address share send endereco compartilhar enviar mandar",
        Sign::Drawn(chain),
        |app, ctx| {
            if let Standing::Kept(at) | Standing::Theirs(at) = standing(app) {
                app.copy_link(ctx, &at);
            }
        },
    )
    .unless(is_nowhere)
    .at(60),
    Action::new(
        "embed",
        Section::Project,
        [
            "Copy the code to embed it",
            "Copiar o código para incorporar",
        ],
        "iframe site blog html page put pagina incorporar colocar",
        Sign::Word("</>"),
        |app, ctx| {
            if let Standing::Kept(at) | Standing::Theirs(at) = standing(app) {
                app.copy_embed(ctx, &at);
            }
        },
    )
    .unless(is_nowhere),
    Action::new(
        "remix",
        Section::Project,
        ["Make my copy", "Fazer minha cópia"],
        "remix fork duplicate github copiar duplicar",
        Sign::Icon(icon::PLUS),
        |app, _| {
            if is_theirs(app) {
                app.copy_theirs();
            }
        },
    )
    .unless(|app| {
        (!is_theirs(app)).then(|| {
            tr(
                "It is for a project of someone else",
                "É para um projeto de outra pessoa",
            )
        })
    }),
];

/// Two links of a chain.
fn chain(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    for x in [-3.8, 3.8] {
        let link = Rect::from_center_size(middle + vec2(x, 0.0), vec2(9.0, 6.4));
        painter.rect_stroke(link, 3.2, stroke, StrokeKind::Middle);
    }
}

fn standing(app: &App) -> Standing {
    app.github.standing(&app.sim.opened.project)
}

/// Whether what is on the bench is as someone else published it, and there is
/// an account for a copy to go to.
fn is_theirs(app: &App) -> bool {
    app.github.account.is_some() && matches!(standing(app), Standing::Theirs(_))
}

/// Why what is on the bench has no page to give anyone, when it has none.
fn is_nowhere(app: &App) -> Option<&'static str> {
    match standing(app) {
        Standing::Kept(_) | Standing::Theirs(_) => None,
        _ => Some(tr(
            "What is on the bench is not on GitHub yet",
            "O que está na bancada ainda não está no GitHub",
        )),
    }
}

/// By how many lines other projects are read: a list of thirty comes in the
/// time of a few.
const LINES: usize = 6;

/// Where a person makes a token that may make public repositories.
const TOKENS: &str =
    "https://github.com/settings/tokens/new?scopes=public_repo&description=Protobench";

/// The window's dealings with GitHub, as they were left last time.
#[cfg(not(test))]
pub(crate) fn connect(ctx: &egui::Context, opened: &Opened) -> Github {
    /// Who asks GitHub for a code: Protobench as it is registered there, or
    /// another app named when this is built, for a build that is not ours. A
    /// page in a browser can only ask through a relay, so without one it
    /// connects with a token.
    const CLIENT: Option<&str> = match (
        cfg!(target_arch = "wasm32"),
        crate::net::RELAY,
        option_env!("PROTOBENCH_GITHUB_CLIENT"),
    ) {
        (true, None, _) => None,
        (_, _, Some(other)) => Some(other),
        _ => Some(protobench_publish::device::PROTOBENCH),
    };
    let net = Box::new(crate::net::Line::new(ctx));
    let account = crate::store::load_account();
    let mut github = Github::new(net, account, CLIENT, crate::store::save_account);
    // Other projects come by lines of their own, and their pictures: none of
    // that is signed, and none waits for what is being sent.
    for _ in 0..LINES {
        github.show_pictures(Box::new(crate::net::Line::new(ctx)));
    }
    github.draws();
    recall(&mut github, opened);
    github
}

/// Does something on the GitHub in memory that the window talks to.
#[cfg(test)]
pub(crate) fn with_github(does: impl FnOnce(&mut protobench_publish::fake::GitHub)) {
    PRETEND.with(|pretend| does(&mut pretend.borrow().borrow_mut()));
}

/// The line the libraries of a project come by.
pub(crate) fn line_for_libraries(ctx: &egui::Context) -> Box<dyn crate::net::Net> {
    #[cfg(not(test))]
    return Box::new(crate::net::Line::new(ctx));
    #[cfg(test)]
    {
        let _ = ctx;
        let there = PRETEND.with(|pretend| pretend.borrow().clone());
        let offline = OFFLINE.with(|offline| offline.borrow().clone());
        Box::new(crate::net::pretend::Pretend::on(&there, &offline))
    }
}

/// The lines the versions of a project are read by.
#[cfg(not(test))]
pub(crate) fn lines(ctx: &egui::Context) -> Vec<Box<dyn crate::net::Net>> {
    let line = |_| Box::new(crate::net::Line::new(ctx)) as Box<dyn crate::net::Net>;
    (0..LINES).map(line).collect()
}

/// In a test they go to the GitHub in memory the window talks to.
#[cfg(test)]
pub(crate) fn lines(_: &egui::Context) -> Vec<Box<dyn crate::net::Net>> {
    let there = PRETEND.with(|pretend| pretend.borrow().clone());
    let offline = OFFLINE.with(|offline| offline.borrow().clone());
    let line = |_| {
        let line = crate::net::pretend::Pretend::on(&there, &offline);
        Box::new(line) as Box<dyn crate::net::Net>
    };
    (0..LINES).map(line).collect()
}

#[cfg(test)]
thread_local! {
    /// The GitHub in memory that the window made last on this thread talks to.
    static PRETEND: std::cell::RefCell<std::rc::Rc<std::cell::RefCell<protobench_publish::fake::GitHub>>> =
        std::cell::RefCell::default();
    /// Whether that GitHub cannot be reached.
    static OFFLINE: std::cell::RefCell<std::rc::Rc<std::cell::RefCell<bool>>> =
        std::cell::RefCell::default();
}

/// In a test the account is one of a GitHub in memory, already connected:
/// nothing is read from the person's own, and nothing leaves the machine.
#[cfg(test)]
pub(crate) fn connect(_: &egui::Context, opened: &Opened) -> Github {
    let net = crate::net::pretend::Pretend::default();
    PRETEND.with(|pretend| pretend.borrow_mut().clone_from(&net.github));
    OFFLINE.with(|offline| offline.borrow_mut().clone_from(&net.offline));
    let account = protobench_publish::Account {
        login: "ada".to_owned(),
        token: net.github.borrow_mut().connect("ada"),
        refresh: None,
        expires: None,
    };
    let (there, offline) = (net.github.clone(), net.offline.clone());
    let mut github = Github::new(Box::new(net), Some(account), None, |_| {});
    for _ in 0..LINES {
        let line = crate::net::pretend::Pretend::on(&there, &offline);
        github.show_pictures(Box::new(line));
    }
    github.draws();
    recall(&mut github, opened);
    github
}

/// A project that says where it came from keeps the program it came with,
/// and what that was made from is known again when it was kept.
fn recall(github: &mut Github, opened: &Opened) {
    let source = store::load_source(&opened.project, &opened.program);
    match &opened.project.repository {
        Some(at) => github.remember(at, &opened.program, source),
        None => github.came_with(&opened.program, source),
    }
}

/// What went wrong, in words for whoever is at the window.
pub(crate) fn say(problem: &Problem) -> String {
    match problem {
        Problem::Offline(_) => tr(
            "GitHub could not be reached. It will be tried again.",
            "Não deu para falar com o GitHub. Vou tentar de novo.",
        )
        .to_owned(),
        Problem::Refused => tr(
            "GitHub did not take it. Connect again, with a token that is still good.",
            "O GitHub não aceitou. Conecte de novo, com um token que ainda valha.",
        )
        .to_owned(),
        Problem::NotAllowed => tr(
            "This token may not make public repositories. Connect with one that has the \
             public_repo permission.",
            "Este token não pode criar repositórios públicos. Conecte com um que tenha a \
             permissão public_repo.",
        )
        .to_owned(),
        Problem::Busy(until) => format!(
            "{} {}.",
            tr(
                "GitHub asks to wait: too many requests. It answers again",
                "O GitHub pediu para esperar: pedidos demais. Ele volta a responder",
            ),
            crate::projects::again(*until),
        ),
        Problem::NotFound(at) => format!(
            "{} {at}.",
            tr(
                "There is no Protobench project at",
                "Não há projeto do Protobench em"
            ),
        ),
        Problem::NotAProject(why) => format!(
            "{}: {why}",
            tr(
                "That is not a project Protobench can open",
                "Isso não é um projeto que o Protobench abre",
            ),
        ),
        Problem::NoLibrary(at) => format!(
            "{} {at}. {}",
            tr("There is no library at", "Não há biblioteca em"),
            tr(
                "If it is private, it takes a key that reads it.",
                "Se for privada, precisa de uma chave que a leia."
            ),
        ),
        Problem::NotALibrary(why) => format!(
            "{}: {why}",
            tr(
                "That library cannot be used",
                "Não dá para usar essa biblioteca"
            ),
        ),
        Problem::ANewerLibrary(why) => format!(
            "{}: {why}",
            tr(
                "That library may be for a newer Protobench than this one",
                "Essa biblioteca pode ser pra um Protobench mais novo que este"
            ),
        ),
        Problem::Gone(at) => format!(
            "{at} {}",
            tr(
                "is not on your GitHub any more.",
                "não está mais no seu GitHub."
            ),
        ),
        Problem::NotYours(at) => format!(
            "{at} {}",
            tr(
                "is someone else's: only its owner changes it.",
                "é de outra pessoa: só quem é dono pode mudar.",
            ),
        ),
        Problem::NotAnAddress(_) => tr(
            "Write the address as owner/name, or paste the address of the repository.",
            "Escreva o endereço como dono/nome, ou cole o endereço do repositório.",
        )
        .to_owned(),
        Problem::NoName(name) => format!(
            "{} {name} {}",
            tr(
                "Every repository name like",
                "Todos os nomes de repositório parecidos com"
            ),
            tr(
                "is taken. Give the project another name.",
                "estão ocupados. Dê outro nome ao projeto.",
            ),
        ),
        Problem::Taken(name) => format!(
            "{} “{name}”.",
            tr(
                "Another version is already called",
                "Outra versão já se chama",
            ),
        ),
        Problem::NoRoom => tr(
            "There is no room left on this computer to write that down.",
            "Não há mais espaço neste computador para guardar isso.",
        )
        .to_owned(),
        Problem::Denied => tr(
            "The connection was refused on GitHub.",
            "A conexão foi recusada no GitHub.",
        )
        .to_owned(),
        Problem::Expired => tr(
            "The code ran out before it was typed. Ask for another.",
            "O código venceu antes de ser digitado. Peça outro.",
        )
        .to_owned(),
        Problem::Unexpected { status, said } => {
            format!(
                "{} {status}: {said}",
                tr("GitHub answered", "O GitHub respondeu")
            )
        }
    }
}

/// A field to type in, carved into the panel.
pub(crate) fn field(ui: &mut Ui, text: TextEdit<'_>) -> egui::Response {
    let t = theme::of(ui);
    let (place, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    ui.painter().rect_filled(place, 8.0, t.inset);
    let text = text.frame(egui::Frame::NONE).margin(egui::Margin::ZERO);
    let edit = ui.put(place.shrink2(vec2(10.0, 7.0)), text);
    if edit.has_focus() {
        let ring = egui::Stroke::new(2.0, t.accent);
        ui.painter()
            .rect_stroke(place, 8.0, ring, egui::StrokeKind::Inside);
    }
    edit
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

fn embed_button(ui: &mut Ui) -> egui::Response {
    let embed = tr(
        "Copy the code to embed it",
        "Copiar o código para incorporar",
    );
    theme::button(ui, icon::EXAMPLE, embed, theme::of(ui).ink)
}

/// Words that open a page when clicked.
fn owed() -> &'static str {
    tr(
        "It changed. It goes to your GitHub in a moment, by itself.",
        "Mudou. Vai para o seu GitHub daqui a pouco, sozinho.",
    )
}

fn kept() -> &'static str {
    tr("Kept, public, at", "Guardado, público, em")
}

pub(crate) fn link(ui: &mut Ui, text: &str, page: &str) {
    if ui.link(text).on_hover_text(page).clicked() {
        ui.ctx().open_url(OpenUrl::new_tab(page));
    }
}

impl App {
    /// The program that is a project's own: one that came from GitHub has
    /// the one it came with, whatever it is called, and any other the one
    /// that comes with Protobench under the name it gives.
    pub(crate) fn program_of(&self, project: &Project) -> Result<Vec<u16>, String> {
        let came_with = self.github.program_of(project);
        came_with
            .or_else(|| Opened::program_called(&project.firmware))
            .ok_or_else(|| crate::sim::no_program(&project.firmware))
    }

    /// Takes what GitHub had to say since the last frame.
    pub(crate) fn hear(&mut self, ctx: &egui::Context) {
        let clock = SystemTime::now().duration_since(UNIX_EPOCH);
        let clock = clock.map_or(0, |since| since.as_secs());
        let costs = &mut self.states.get_mut::<Shopping>().costs;
        if self.github.owes() {
            costs.want();
        }
        costs.keep_up(ctx, self.now);
        self.github.prices = costs.prices();
        let (project, program) = (&self.sim.opened.project, &self.sim.opened.program);
        for event in self.github.frame(self.now, clock, project, program) {
            match event {
                Event::Connected(login) => {
                    let connected = tr("Connected to GitHub as", "Conectado ao GitHub como");
                    self.tell(&format!("{connected} @{login}."));
                    self.offer_copy();
                }
                Event::Published {
                    published,
                    from,
                    name,
                } => self.published(&published, from.as_deref(), &name),
                Event::Opened(fetched) => self.opened(fetched),
                Event::Renamed { published, from } => self.renamed_there(&published, &from),
                Event::Released(at) => self.released(&at),
                Event::Gone(at) => self.gone(&at),
                Event::Trouble(problem) => self.trouble(&say(&problem)),
            }
        }
        self.picture_bench(ctx);
        #[cfg(target_arch = "wasm32")]
        self.page();
        if self.github.wants_frames() {
            // Nothing may be moving in the window, and time still has to pass.
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    /// The project went to GitHub: from now on it says where it is kept, here
    /// and in what can be taken back. `name` is what it is called on the
    /// bench, which may not be what it was called when it was sent.
    fn published(&mut self, published: &Published, from: Option<&str>, name: &str) {
        let at = published.repository.to_string();
        let is_it =
            |project: &Project| project.name == name && project.repository.as_deref() == from;
        if !is_it(&self.sim.opened.project) {
            // Something else is on the bench by now.
            return;
        }
        let whose = self.whose_versions();
        let source = &published.project.source;
        let stamp = |project: &mut Project| {
            if is_it(project) {
                project.repository = Some(at.clone());
                project.source.clone_from(source);
            }
        };
        for step in self.past.iter_mut().chain(&mut self.future) {
            stamp(&mut step.project);
        }
        stamp(&mut self.sim.opened.project);
        self.versions_went(whose.as_ref(), &at);
        self.keep();
        if published.is_new {
            let kept = tr(
                "This project is now on your GitHub, at",
                "Este projeto agora está no seu GitHub, em",
            );
            self.tell(&format!("{kept} {at}."));
        }
        self.moved(published, from);
        if self.history.sheet.open {
            // There is one more of them.
            self.read_versions();
        }
    }

    /// A project came from GitHub: it goes on the bench, and what was there
    /// can be had back with undo. One that came by a link is only visited:
    /// what the page kept from last time stays kept.
    fn opened(&mut self, fetched: Fetched) {
        let at = fetched.project.repository.clone();
        self.asked = None;
        self.projects.open = false;
        self.came_by_link(&fetched.project);
        self.turn_to(fetched.project);
        // It may be what was on the bench already, and then nothing moved.
        self.keep();
        if self.sim.opened.project.repository == at {
            self.see_all();
            let opened = tr("Opened from GitHub:", "Aberto do GitHub:");
            self.tell(&format!("{opened} {}.", at.unwrap_or_default()));
        }
        self.offer_copy();
    }

    /// Gives the project another name. Nothing restarts, and there is nothing
    /// to take back: what undo brings back is the same project, and has the
    /// new name too. Its repository is renamed after it the next time it
    /// goes to GitHub.
    pub(crate) fn rename(&mut self, name: &str) {
        let name: String = name.trim().chars().take(80).collect();
        let old = self.sim.opened.project.name.clone();
        if name.is_empty() || name == old {
            return;
        }
        let at = self.sim.opened.project.repository.clone();
        let is_it = |step: &&mut Opened| step.project.name == old && step.project.repository == at;
        for step in self.past.iter_mut().rev().take_while(is_it) {
            step.project.name.clone_from(&name);
        }
        for step in self.future.iter_mut().rev().take_while(is_it) {
            step.project.name.clone_from(&name);
        }
        self.sim.opened.project.name.clone_from(&name);
        self.github.renamed(&old, &name);
        self.versions_renamed();
        self.keep();
    }

    /// With no account, the bench runs behind glass and nothing on it can be
    /// touched: what shows is how to connect one.
    pub(crate) fn gate(&mut self, ui: &mut Ui) {
        if self.visit.here {
            // A project someone shared is there to be seen, by anyone.
            self.visiting(ui);
            return;
        }
        let rect = ui.max_rect();
        // What comes by a link is seen whole in the window as it is.
        self.whole_rect = rect;
        let camera = self.camera.unwrap_or_else(|| self.view_of_all(rect));
        let glass = self.draw(ui, &camera);
        ui.painter()
            .rect_filled(rect, 0.0, Color32::from_black_alpha(96));
        (self.carry, self.held, self.asked) = (None, None, None);
        self.projects.open = false;
        self.states.get_mut::<crate::schematic::Diagram>().open = false;
        // The files can be read behind the glass, and leave it less room.
        let room = self.files.free(rect);
        let wide = (room.width() - 64.0).min(400.0);
        let aside = room.center().x - rect.center().x;
        let ctx = ui.ctx().clone();
        egui::Area::new(Id::unique("gate"))
            // Below the bench, which is in the middle and is to be seen.
            .anchor(Align2::CENTER_BOTTOM, vec2(aside, -28.0))
            .show(&ctx, |ui| {
                glass.panel(ui, 18, 22, |ui| {
                    ui.set_width(wide);
                    self.connecting(ui);
                });
            });
        // The language is asked of nobody: it can be picked before anything.
        egui::Area::new(Id::unique("gate language"))
            .anchor(Align2::RIGHT_TOP, vec2(-10.0, 10.0))
            .show(&ctx, |ui| {
                glass.panel(ui, 14, egui::Margin::symmetric(8, 6), |ui| {
                    crate::language::button(ui, glass, |ui| self.under_the_languages(ui));
                });
            });
        // And what there is to say is said here too: a link that names
        // nothing, a project that did not come.
        egui::Area::new(Id::unique("gate status"))
            .anchor(Align2::CENTER_TOP, vec2(0.0, 10.0))
            .interactable(false)
            .show(&ctx, |ui| self.status(ui, glass, glass.whole.width()));
        self.files_behind_glass(ui, glass);
    }

    pub(crate) fn connecting(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        ui.spacing_mut().item_spacing.y = 10.0;
        let title = tr("Connect your GitHub", "Conecte seu GitHub");
        ui.label(RichText::new(title).font(theme::bold(17.0)).color(t.ink));
        let why = tr(
            "Everything made with Protobench is open. Each project of yours is kept in a public \
             repository on your GitHub, by itself, and anyone can open it from there.",
            "Tudo o que é feito com o Protobench é aberto. Cada projeto seu fica guardado num \
             repositório público no seu GitHub, sozinho, e qualquer pessoa pode abrir a partir \
             de lá.",
        );
        ui.label(RichText::new(why).color(t.ink_dim));

        if let Some(waiting) = &self.github.code {
            let (code, page) = (waiting.code.user.clone(), waiting.code.page.clone());
            ui.add_space(2.0);
            // The address shows too: a browser may not let a page open it.
            let at = page.trim_start_matches("https://").to_owned();
            let ask = tr("Type this code at", "Digite este código em");
            ui.label(RichText::new(format!("{ask} {at}:")).color(t.ink));
            ui.label(theme::figure(code.clone(), 26.0, t.ink));
            ui.horizontal(|ui| {
                let open = tr("Copy it and open GitHub", "Copiar e abrir o GitHub");
                if theme::button(ui, icon::SHARE, open, t.ink).clicked() {
                    ui.ctx().copy_text(code);
                    ui.ctx().open_url(OpenUrl::new_tab(page));
                }
                let cancel = tr("Cancel", "Cancelar");
                if theme::button(ui, icon::CLOSE, cancel, t.ink_dim).clicked() {
                    self.github.cancel();
                }
            });
            let waits = tr(
                "Waiting for you there. This closes by itself.",
                "Esperando você por lá. Isto fecha sozinho.",
            );
            ui.label(RichText::new(waits).color(t.ink_dim));
            return;
        }

        // With Protobench registered on GitHub nobody needs a token: it is
        // there for whoever would rather use one.
        let other = Id::unique("connect with a token");
        let mut with_token = !self.github.has_codes();
        if self.github.has_codes() {
            ui.add_space(2.0);
            let connect = tr("Connect with GitHub", "Conectar com o GitHub");
            ui.add_enabled_ui(!self.github.is_connecting(), |ui| {
                if theme::button(ui, icon::SHARE, connect, t.ink).clicked() {
                    self.github.ask_for_code();
                }
            });
            with_token = ui.data(|data| data.get_temp(other)).unwrap_or(false);
            if with_token {
                theme::rule(ui);
            } else {
                let token = tr(
                    "Connect another way, with a token",
                    "Conectar de outro jeito, com um token",
                );
                if ui.link(token).clicked() {
                    ui.data_mut(|data| data.insert_temp(other, true));
                }
            }
        }
        if with_token {
            self.with_token(ui);
        }
        if let Some(problem) = &self.github.trouble {
            ui.label(RichText::new(say(problem)).color(t.warn));
        }
        let stays = match (with_token, cfg!(target_arch = "wasm32")) {
            (true, true) => tr(
                "The token stays in this browser, and goes nowhere but GitHub.",
                "O token fica neste navegador, e não vai a lugar nenhum além do GitHub.",
            ),
            (true, false) => tr(
                "The token stays on this computer, in a file only you can read, and goes \
                 nowhere but GitHub.",
                "O token fica neste computador, num arquivo que só você lê, e não vai a lugar \
                 nenhum além do GitHub.",
            ),
            (false, true) => tr(
                "No password is asked for here. The key GitHub gives stays in this browser, \
                 and goes nowhere but GitHub.",
                "Nenhuma senha é pedida aqui. A chave que o GitHub dá fica neste navegador, e \
                 não vai a lugar nenhum além do GitHub.",
            ),
            (false, false) => tr(
                "No password is asked for here. The key GitHub gives stays on this computer, in \
                 a file only you can read, and goes nowhere but GitHub.",
                "Nenhuma senha é pedida aqui. A chave que o GitHub dá fica neste computador, num \
                 arquivo que só você lê, e não vai a lugar nenhum além do GitHub.",
            ),
        };
        ui.label(
            RichText::new(stays)
                .font(theme::regular(11.0))
                .color(t.ink_faint),
        );
    }

    /// A token the person made on GitHub, pasted in.
    fn with_token(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let paste = tr(
            "Paste a personal access token (classic) with the public_repo permission, the one \
             that lets it make public repositories.",
            "Cole um token de acesso pessoal (classic) com a permissão public_repo, a que deixa \
             criar repositórios públicos.",
        );
        ui.label(RichText::new(paste).color(t.ink_dim));
        let make = tr("Make one on GitHub", "Criar um no GitHub");
        link(ui, make, TOKENS);
        let hint = RichText::new("ghp_…").color(t.ink_faint);
        let text = TextEdit::singleline(&mut self.github.token)
            .password(true)
            .hint_text(hint);
        let edit = field(ui, text);
        let name = tr("GitHub token", "Token do GitHub");
        edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
        let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let connect = tr("Connect", "Conectar");
        ui.add_enabled_ui(!self.github.is_connecting(), |ui| {
            if theme::button(ui, icon::NEXT, connect, t.ink).clicked() || entered {
                self.github.connect();
            }
        });
    }

    /// Where the project is kept, the way to the others, and the account.
    pub(crate) fn sharing(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        ui.set_width(320.0);
        ui.spacing_mut().item_spacing.y = 8.0;

        ui.label(theme::section(t, tr("THIS PROJECT", "ESTE PROJETO")));
        let mut name = self.github.name.clone();
        let name = name.get_or_insert_with(|| self.sim.opened.project.name.clone());
        let edit = field(ui, TextEdit::singleline(name));
        let label = tr("Name of the project", "Nome do projeto");
        edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, label));
        if edit.changed() {
            self.github.name = Some(name.clone());
        }
        if edit.lost_focus()
            && let Some(name) = self.github.name.take()
        {
            self.rename(&name);
        }
        let open = RichText::new(self.open_line()).font(theme::regular(11.0));
        ui.add(egui::Label::new(open.color(t.ink_faint)).wrap())
            .on_hover_text(tr(
                "Every Protobench project is open: anyone can use, study, change and share it.",
                "Todo projeto do Protobench é aberto: qualquer um pode usar, estudar, mudar e \
                 compartilhar.",
            ));
        self.standing(ui);
        let about = tr(
            "Every version of this project, to look at and to go back to. (H)",
            "Todas as versões deste projeto, para olhar e para voltar. (H)",
        );
        if crate::versions::button(ui).on_hover_text(about).clicked() {
            ui.close();
            self.browse_versions();
        }
        self.gallery_question(ui);

        theme::rule(ui);
        let browse = tr("Browse projects", "Ver os projetos");
        let wide = ui.available_width();
        let button = theme::main_button_as_wide(ui, icon::SEARCH, browse, wide);
        let about = tr(
            "Yours and everyone's, to search and to open.",
            "Os seus e os de todos, para procurar e abrir.",
        );
        if button.on_hover_text(about).clicked() {
            ui.close();
            self.browse_projects();
        }

        theme::rule(ui);
        let login = self.github.account.as_ref().map(|a| a.login.clone());
        let login = login.unwrap_or_default();
        ui.horizontal(|ui| {
            let (place, _) = ui.allocate_exact_size(vec2(20.0, 28.0), Sense::hover());
            crate::projects::initial(ui, place.center(), &login);
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let leave = tr("Disconnect", "Desconectar");
                if theme::button(ui, icon::CLOSE, leave, t.ink_dim).clicked() {
                    self.github.disconnect();
                    ui.close();
                }
                ui.with_layout(Layout::left_to_right(egui::Align::Center), |ui| {
                    // The longest name an account may have takes two lines.
                    let login = RichText::new(format!("@{login}"));
                    let login = login.font(theme::medium(12.5)).color(t.ink);
                    ui.add(egui::Label::new(login).wrap());
                });
            });
        });
        self.unlinking(ui);
    }

    /// How the project on the bench stands with GitHub, and what can be done
    /// about it. A save begins and ends by itself with the panel open: what is
    /// said has the room of the longest of what a save says, and what waits
    /// for it is there and cannot be pressed, so that nothing under it moves.
    fn standing(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let standing = self.github.standing(&self.sim.opened.project);
        if standing == Standing::Apart {
            self.apart(ui);
            return;
        }
        let tall = self.tallest_of_a_save(ui);
        let room = vec2(ui.available_width(), tall);
        let ragged = Layout::top_down(egui::Align::Min);
        ui.allocate_ui_with_layout(room, ragged, |ui| {
            ui.set_min_height(tall);
            Self::said_of(ui, &standing);
        });
        if matches!(standing, Standing::Theirs(_)) {
            let copy = tr("Make my copy now", "Fazer minha cópia agora");
            if theme::button(ui, icon::PLUS, copy, t.ink).clicked() {
                self.copy_theirs();
            }
        }
        ui.horizontal(|ui| {
            let at = match &standing {
                Standing::Kept(at) | Standing::Theirs(at) => Some(at),
                _ => None,
            };
            self.share(ui, at);
            let again = match standing {
                Standing::Owed => Some((icon::SHARE, tr("Send it now", "Enviar agora"))),
                Standing::Failed(_) => Some((icon::RESTART, tr("Try again", "Tentar de novo"))),
                _ => None,
            };
            if let Some((sign, name)) = again
                && theme::button(ui, sign, name, t.ink).clicked()
            {
                self.github.send_now();
            }
        });
        let (Standing::Kept(at) | Standing::Theirs(at)) = &standing else {
            ui.add_enabled_ui(false, embed_button);
            return;
        };
        let about = tr(
            "The bench, to run in a page of yours: a site, a blog.",
            "A bancada, para rodar numa página sua: um site, um blog.",
        );
        if embed_button(ui).on_hover_text(about).clicked() {
            self.copy_embed(ui.ctx(), at);
        }
    }

    /// What is said of a project that stands so.
    fn said_of(ui: &mut Ui, standing: &Standing) {
        let t = theme::of(ui);
        let dim = |text: &str| RichText::new(text).color(t.ink_dim);
        let from = |ui: &mut Ui, text: &str, at: &Repository| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(dim(text));
                link(ui, &at.to_string(), &at.page());
            });
        };
        match standing {
            Standing::Nothing => {
                ui.label(dim(tr(
                    "Nothing to keep yet. An example becomes yours when you build on it.",
                    "Nada para guardar ainda. Um exemplo vira seu quando você monta algo nele.",
                )));
            }
            Standing::Sending => {
                ui.label(dim(tr("Going to your GitHub…", "Indo para o seu GitHub…")));
            }
            Standing::Owed => {
                ui.label(dim(owed()));
            }
            Standing::Failed(problem) => {
                ui.label(RichText::new(say(problem)).color(t.warn));
            }
            Standing::Kept(at) => from(ui, kept(), at),
            Standing::Leaving => {
                ui.label(dim(tr(
                    "Unlinking it from Protobench…",
                    "Desvinculando do Protobench…",
                )));
            }
            Standing::Theirs(at) => {
                from(ui, tr("From", "Veio de"), at);
                ui.label(dim(tr(
                    "Change it and a copy goes to a repository of yours.",
                    "Mude algo e uma cópia vai para um repositório seu.",
                )));
            }
            // It has words of its own, with what can be done.
            Standing::Apart => {}
        }
    }

    /// How tall the longest is of what is said while a project is kept, while
    /// it waits to go and while it goes.
    fn tallest_of_a_save(&self, ui: &Ui) -> f32 {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let at = self.place_to_say();
        let said = [owed().to_owned(), format!("{} {at}", kept())];
        let tall = said.map(|text| {
            let wide = ui.available_width();
            let laid = ui
                .painter()
                .layout(text, font.clone(), egui::Color32::WHITE, wide);
            laid.size().y
        });
        tall.into_iter().fold(0.0, f32::max)
    }

    /// A project that is on GitHub has a public page, for anyone, with nothing
    /// to install: this copies its link.
    fn share(&mut self, ui: &mut Ui, at: Option<&Repository>) {
        let t = theme::of(ui);
        let copy = tr("Copy the link", "Copiar o link");
        let button = |ui: &mut Ui| theme::button(ui, icon::SHARE, copy, t.ink);
        let button = ui.add_enabled_ui(at.is_some(), button).inner;
        let Some(at) = at else {
            return;
        };
        if button.on_hover_text(at.to_share()).clicked() {
            self.copy_link(ui.ctx(), at);
        }
    }
}

// A test runner on a pull request may have no GPU, so these wait to be asked
// for, like the others that open a window.
#[cfg(test)]
pub(crate) mod tests {
    use std::{cell::RefCell, rc::Rc};

    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_publish::{PROJECT, Publish, Work, fake::GitHub};
    use protobench_view::Thing;

    use super::*;
    use crate::app::tests::{at, drag, picture, place, window};

    const SIZE: egui::Vec2 = vec2(1360.0, 860.0);

    /// The GitHub the window talks to.
    pub(crate) fn github() -> Rc<RefCell<GitHub>> {
        PRETEND.with(|pretend| pretend.borrow().clone())
    }

    /// Whether the GitHub the window talks to cannot be reached.
    pub(crate) fn offline() -> Rc<RefCell<bool>> {
        OFFLINE.with(|offline| offline.borrow().clone())
    }

    pub(crate) fn shows(harness: &Harness<'static, App>, label: &str) -> bool {
        harness.query_all_by_label(label).next().is_some()
    }

    /// The person moves the button of the blink to another place.
    fn build(harness: &mut Harness<'static, App>) {
        let from = place(harness, Thing::Part(2), SIZE);
        let to = at(harness, "e26", SIZE).lerp(at(harness, "f26", SIZE), 0.5);
        drag(harness, from, to);
        harness.drop_at(to);
        harness.run_steps(2);
    }

    /// Someone else has a project of theirs on GitHub.
    fn grace_publishes() -> String {
        let github = github();
        let mut github = github.borrow_mut();
        let account = protobench_publish::Account {
            login: "grace".to_owned(),
            token: github.connect("grace"),
            refresh: None,
            expires: None,
        };
        let opened = Opened::read(
            include_str!("../../../examples/crossing/crossing.json"),
            |_| Ok(include_str!("../../../examples/crossing/crossing.hex").to_owned()),
        )
        .unwrap();
        let mut project = opened.project;
        project.name = "Crossing of Grace".to_owned();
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

    #[test]
    fn publishing_is_found_by_its_words() {
        use crate::palette::tests::finds;
        finds(&[
            ("publicar", "github"),
            ("iframe", "embed"),
            ("incorporar", "embed"),
            ("remix", "remix"),
        ]);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn with_no_account_the_bench_is_behind_glass_until_one_is_connected() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        harness.state_mut().github.disconnect();
        harness.run_steps(4);
        picture(&mut harness, "gate.png");
        assert!(shows(
            &harness,
            tr("Connect your GitHub", "Conecte seu GitHub")
        ));
        // The bar that changes the bench is not there, and the bench is not
        // to be touched.
        assert!(!shows(&harness, tr("Pause", "Pausar")));
        assert!(!shows(&harness, "GitHub"));
        let before = harness.state().sim.opened.project.clone();
        build(&mut harness);
        assert_eq!(harness.state().held, None);
        assert_eq!(harness.state().sim.opened.project, before);
        // It still runs, to be looked at.
        let seconds = harness.state().sim.seconds();
        harness.run_steps(4);
        assert!(harness.state().sim.seconds() > seconds);

        // A token GitHub does not know is said, and changes nothing.
        let token = tr("GitHub token", "Token do GitHub");
        let connect = tr("Connect", "Conectar");
        harness.get_by_label(token).focus();
        harness.run_steps(1);
        harness.get_by_label(token).type_text("ghp_made_up");
        harness.run_steps(1);
        harness.get_by_label(connect).click();
        harness.run_steps(4);
        assert_eq!(harness.state().github.account, None);
        assert!(shows(&harness, &say(&Problem::Refused)));
        picture(&mut harness, "gate-refused.png");

        // One it knows opens the bench.
        let good = github().borrow_mut().connect("grace");
        harness.get_by_label(token).focus();
        harness.run_steps(1);
        // What was typed is still there, to be mended or typed over.
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run_steps(1);
        harness.get_by_label(token).type_text(&good);
        harness.run_steps(1);
        harness.get_by_label(connect).click();
        harness.run_steps(4);
        let account = harness.state().github.account.clone().unwrap();
        assert_eq!(account.login, "grace");
        assert_eq!(harness.state().github.token, "");
        assert!(!shows(
            &harness,
            tr("Connect your GitHub", "Conecte seu GitHub")
        ));
        assert!(shows(&harness, tr("Pause", "Pausar")));
        build(&mut harness);
        assert_ne!(harness.state().sim.opened.project, before);
    }

    /// The project a link names, as the page reads it from its address.
    fn link(at: &str) -> Result<Repository, Problem> {
        let query = Repository::parse(at).unwrap().link();
        let query = query.strip_prefix(protobench_publish::PAGE).unwrap();
        Repository::linked(query).unwrap()
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_link_opens_a_project_and_what_was_kept_stays_kept() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        // The person has something of their own, kept for the next visit.
        build(&mut harness);
        let own = harness.state().sim.opened.project.clone();
        assert_eq!(crate::store::kept::project(), Some(own.clone()));

        let theirs = grace_publishes();
        harness.state_mut().open_link(link(&theirs));
        harness.run_steps(2);
        assert!(
            shows(&harness, &format!("Abrindo do GitHub: {theirs}…"))
                || shows(&harness, &format!("Opening from GitHub: {theirs}…"))
        );
        harness.run_steps(8);
        picture(&mut harness, "link-opened.png");
        let app = harness.state();
        let visited = app.sim.opened.project.clone();
        assert_eq!(visited.name, "Crossing of Grace");
        assert_eq!(visited.repository.as_deref(), Some(theirs.as_str()));
        assert!(app.visit.here);
        assert!(app.said.as_ref().unwrap().0.contains(&theirs));
        // It runs, with the program it came with, and what was kept is
        // still what the person had.
        assert_eq!(app.sim.error, None);
        assert_eq!(crate::store::kept::project(), Some(own.clone()));
        assert_eq!(crate::store::kept::program(), None);

        // Playing with it is still only looking.
        let sensor = visited.parts.iter().position(|part| part.id == "R6");
        let dark = protobench_project::Kind::ours("light_sensor").with("light", 0.1);
        harness.state_mut().set(sensor.unwrap(), dark);
        harness.run_steps(2);
        assert!(harness.state().visit.here);
        assert_eq!(crate::store::kept::project(), Some(own.clone()));

        // Undo brings back what was there, and redo the visit: neither
        // writes the visit over what was kept.
        harness.state_mut().undo();
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened.project, own);
        assert!(!harness.state().visit.here);
        harness.state_mut().redo();
        harness.run_steps(2);
        assert!(harness.state().visit.here);
        assert_eq!(crate::store::kept::project(), Some(own));

        // Built on, it is the person's, and kept with the program it runs.
        let last = visited.parts.len() - 1;
        harness.state_mut().change(|project| {
            project.remove_part(last);
        });
        harness.run_steps(2);
        let app = harness.state();
        assert!(!app.visit.here);
        assert_eq!(app.sim.opened.project.parts.len(), last);
        let project = app.sim.opened.project.clone();
        assert_eq!(crate::store::kept::project(), Some(project));
        let program = (Some(theirs), app.sim.opened.program.clone());
        assert_eq!(crate::store::kept::program(), Some(program));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_shared_project_is_shown_and_runs_for_someone_with_no_account() {
        let title = tr("Connect your GitHub", "Conecte seu GitHub");
        let build_on_it = tr("Connect to build", "Conectar para montar");
        for (size, name) in [(SIZE, "visit"), (vec2(390.0, 760.0), "phone-visit")] {
            let mut harness = window(size, egui::Theme::Dark);
            harness.run_steps(4);
            harness.state_mut().github.disconnect();
            // In a browser there was no other picture before this one.
            harness.state_mut().whole_rect = egui::Rect::NOTHING;
            harness.run_steps(4);
            assert!(shows(&harness, title));
            let kept = crate::store::kept::project();

            // A link that names nothing is said, and the gate stays.
            let nothing = Repository::linked("?open=grace/../x").unwrap();
            harness.state_mut().open_link(nothing);
            harness.run_steps(3);
            picture(&mut harness, &format!("{name}-no-project.png"));
            assert!(harness.state().said.is_some());
            assert!(shows(&harness, &harness.state().said.clone().unwrap().0));
            assert!(shows(&harness, title));
            // So is one to a project that is not there.
            harness.state_mut().open_link(link("grace/nothing-there"));
            harness.run_steps(6);
            let said = harness.state().said.clone().unwrap().0;
            assert!(said.contains("grace/nothing-there"), "{said}");
            assert!(shows(&harness, &said) && shows(&harness, title));

            let theirs = grace_publishes();
            harness.state_mut().open_link(link(&theirs));
            harness.run_steps(10);
            picture(&mut harness, &format!("{name}.png"));
            let app = harness.state();
            // All of it shows, in a window of this size.
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let goes = app.flight.or(app.camera).unwrap();
            assert!(goes.is_at(&app.view_of_all(window)), "{name}: {goes:?}");
            assert_eq!(app.sim.opened.project.name, "Crossing of Grace");
            assert_eq!(app.github.account, None);
            assert!(app.visit.here);
            // What it is and how to build on it show; what builds does not.
            assert!(shows(&harness, "Crossing of Grace"));
            assert!(shows(&harness, build_on_it) && !shows(&harness, title));
            for building in [
                "GitHub",
                tr("Real board (U)", "Placa de verdade (U)"),
                tr("New project", "Projeto novo"),
                tr("New project or an example", "Projeto novo ou um exemplo"),
                tr("Examples", "Exemplos"),
                tr("Undo", "Desfazer"),
                tr("List of parts", "Lista de componentes"),
            ] {
                assert!(!shows(&harness, building), "{building}");
            }
            // It runs, and can be paused.
            let seconds = harness.state().sim.seconds();
            harness.run_steps(4);
            assert!(harness.state().sim.seconds() > seconds);
            harness.get_by_label(tr("Pause", "Pausar")).click();
            harness.run_steps(2);
            assert!(!harness.state().sim.running);
            harness.get_by_label(tr("Run", "Rodar")).click();
            harness.run_steps(2);

            // Its button can be pressed, and nothing can be picked up.
            let before = harness.state().sim.opened.project.clone();
            let parts = &before.parts;
            let button = parts.iter().position(|part| part.id == "S1").unwrap();
            // From close by: on a phone it is a few pixels, behind the buzzer.
            let body = harness.state().sim.scene.body(Thing::Part(button)).unwrap();
            let close = harness.state().camera.unwrap().close_to(&body);
            harness.state_mut().camera = Some(close);
            harness.run_steps(2);
            let on = place(&harness, Thing::Part(button), size);
            harness.hover_at(on);
            harness.drag_at(on);
            harness.run_steps(3);
            picture(&mut harness, &format!("{name}-pressed.png"));
            assert_eq!(harness.state().held, Some(button));
            assert!(harness.state().sim.is_held(button));
            harness.hover_at(on + vec2(30.0, 12.0));
            harness.run_steps(2);
            assert_eq!(harness.state().carry, None);
            harness.drop_at(on + vec2(30.0, 12.0));
            harness.run_steps(2);
            assert_eq!(harness.state().held, None);
            let whole = harness.state().view_of_all(harness.state().whole_rect);
            harness.state_mut().camera = Some(whole);
            harness.run_steps(2);
            let resistor = place(&harness, Thing::Part(0), size);
            let to = at(&harness, "d20", size);
            drag(&mut harness, resistor, to);
            assert_eq!(harness.state().carry, None);
            harness.drop_at(to);
            harness.run_steps(2);
            assert_eq!(harness.state().sim.opened.project, before);
            assert_eq!(harness.state().asked, None);
            // The same drag turned the bench around: it is there to be seen.
            assert!((harness.state().camera.unwrap().yaw - whole.yaw).abs() > 0.01);
            // Nothing of it was kept in place of what the person had.
            assert_eq!(crate::store::kept::project(), kept);

            // The link can be copied, to send on.
            harness
                .get_by_label(tr("Copy the link", "Copiar o link"))
                .click();
            harness.step();
            let copied = egui::OutputCommand::CopyText(link(&theirs).unwrap().to_share());
            let commands = &harness.output().platform_output.commands;
            assert!(commands.contains(&copied), "{commands:?}");
            assert!(harness.state().said.clone().unwrap().0.contains("/s/"));

            // Asked how, it tells how to connect, and can be put away again.
            harness.get_by_label(build_on_it).click();
            harness.run_steps(3);
            picture(&mut harness, &format!("{name}-connect.png"));
            assert!(shows(&harness, title));
            let look = tr("Keep looking", "Continuar olhando");
            harness.get_by_label(look).click();
            harness.run_steps(3);
            assert!(!shows(&harness, title));

            // Connected, the bench is theirs to build on, with the visit on it.
            harness.get_by_label(build_on_it).click();
            harness.run_steps(3);
            let token = tr("GitHub token", "Token do GitHub");
            let good = github().borrow_mut().connect("bob");
            harness.get_by_label(token).focus();
            harness.run_steps(1);
            harness.get_by_label(token).type_text(&good);
            harness.run_steps(1);
            harness.get_by_label(tr("Connect", "Conectar")).click();
            harness.run_steps(6);
            picture(&mut harness, &format!("{name}-connected.png"));
            let app = harness.state();
            assert_eq!(app.github.account.clone().unwrap().login, "bob");
            assert_eq!(app.sim.opened.project.name, "Crossing of Grace");
            assert!(shows(&harness, tr("Undo", "Desfazer")));
            assert!(!shows(&harness, build_on_it));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn with_protobench_registered_a_code_connects_and_no_token_is_asked_for() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        // Time has to go by here, and the bench need not run meanwhile.
        harness.get_by_label(tr("Pause", "Pausar")).click();
        harness.run_steps(2);
        harness.state_mut().github.disconnect();
        harness.state_mut().github.client = Some("Iv1.protobench");
        harness.run_steps(4);
        picture(&mut harness, "gate-code.png");
        let token = tr("GitHub token", "Token do GitHub");
        assert!(!shows(&harness, token));
        let other = tr(
            "Connect another way, with a token",
            "Conectar de outro jeito, com um token",
        );
        harness.get_by_label(other).click();
        harness.run_steps(3);
        assert!(shows(&harness, token));
        assert!(!shows(&harness, other));

        let connect = tr("Connect with GitHub", "Conectar com o GitHub");
        harness.get_by_label(connect).click();
        harness.run_steps(4);
        picture(&mut harness, "gate-code-shown.png");
        // The code GitHub gave is what shows, and the token is out of the way.
        assert!(shows(&harness, "WDJB-MJHT"));
        assert!(!shows(&harness, token));
        // Nothing happens until the person types it there.
        harness.run_steps(400);
        assert_eq!(harness.state().github.account, None);
        github().borrow_mut().approve("grace");
        harness.run_steps(400);
        let account = harness.state().github.account.clone().unwrap();
        assert_eq!(account.login, "grace");
        assert!(!shows(
            &harness,
            tr("Connect your GitHub", "Conecte seu GitHub")
        ));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_gate_fits_a_phone() {
        let size = vec2(390.0, 760.0);
        let mut harness = window(size, egui::Theme::Light);
        harness.run_steps(4);
        // With an account, the button to GitHub is in the bar, on the screen.
        let button = harness.get_by_label("GitHub").rect();
        assert!(egui::Rect::from_min_size(egui::Pos2::ZERO, size).contains_rect(button));
        harness.state_mut().github.disconnect();
        harness.run_steps(4);
        picture(&mut harness, "phone-gate.png");
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        for label in [
            tr("Connect your GitHub", "Conecte seu GitHub"),
            tr("GitHub token", "Token do GitHub"),
            tr("Connect", "Conectar"),
        ] {
            let rect = harness.get_by_label(label).rect();
            assert!(screen.contains_rect(rect), "{label}: {rect:?}");
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_is_built_goes_to_github_from_the_panel() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        // The example as it comes is nobody's to publish.
        harness.get_by_label("GitHub").click();
        harness.run_steps(3);
        picture(&mut harness, "github-nothing.png");
        let send = tr("Send it now", "Enviar agora");
        assert!(!shows(&harness, send));
        assert!(shows(&harness, "@ada"));
        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);

        build(&mut harness);
        harness.run_steps(4);
        assert_eq!(github().borrow().repositories(), [] as [&str; 0]);
        if !shows(&harness, send) {
            harness.get_by_label("GitHub").click();
            harness.run_steps(3);
        }
        picture(&mut harness, "github-owed.png");
        harness.get_by_label(send).click();
        harness.run_steps(24);
        picture(&mut harness, "github-kept.png");

        let project = harness.state().sim.opened.project.clone();
        let at = project.repository.clone().unwrap();
        assert!(at.starts_with("ada/"), "{at}");
        let github = github();
        let github = github.borrow();
        assert_eq!(github.repositories(), [at.as_str()]);
        let kept: Project = serde_json::from_str(&github.files(&at).unwrap()[PROJECT]).unwrap();
        assert_eq!(kept, project);
        // The panel says where it is.
        assert_eq!(harness.query_all_by_label(&at).count(), 1);
        assert!(!shows(&harness, send));
        assert!(harness.state().said.is_some());
        drop(github);

        // Now that it is on GitHub, the link that opens it can be copied.
        harness
            .get_by_label(tr("Copy the link", "Copiar o link"))
            .click();
        harness.step();
        let link = format!("{}s/{at}", protobench_publish::PAGE);
        let copied = egui::OutputCommand::CopyText(link.clone());
        let commands = &harness.output().platform_output.commands;
        assert!(commands.contains(&copied), "{commands:?}");
        harness.run_steps(2);
        picture(&mut harness, "github-link-copied.png");
        assert!(harness.state().said.clone().unwrap().0.contains(&link));

        // And so can what puts its bench in another page.
        let embed = tr(
            "Copy the code to embed it",
            "Copiar o código para incorporar",
        );
        if !shows(&harness, embed) {
            harness.get_by_label("GitHub").click();
            harness.run_steps(3);
        }
        harness.get_by_label(embed).click();
        harness.step();
        let name = harness.state().sim.opened.project.name.clone();
        let code = Repository::parse(&at).unwrap().embed(&name);
        let copied = egui::OutputCommand::CopyText(code);
        let commands = &harness.output().platform_output.commands;
        assert!(commands.contains(&copied), "{commands:?}");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_link_that_asks_for_a_copy_makes_one_only_when_told_to() {
        let copy = tr("Make my copy now", "Fazer minha cópia agora");
        for (size, name) in [(SIZE, "remix"), (vec2(390.0, 760.0), "phone-remix")] {
            let mut harness = window(size, egui::Theme::Light);
            harness.run_steps(4);
            let theirs = grace_publishes();
            // With no account it says how to connect one.
            harness.state_mut().github.disconnect();
            harness.run_steps(2);
            harness.state_mut().visit.copies = true;
            harness.state_mut().open_link(link(&theirs));
            harness.run_steps(10);
            assert!(shows(
                &harness,
                tr("Connect your GitHub", "Conecte seu GitHub")
            ));
            picture(&mut harness, &format!("{name}-connect.png"));

            // Connected, the panel offers the copy, and nothing was made yet.
            harness.state_mut().github.token = github().borrow_mut().connect("bob");
            harness.state_mut().github.connect();
            harness.run_steps(8);
            picture(&mut harness, &format!("{name}.png"));
            assert!(shows(&harness, copy));
            assert_eq!(github().borrow().repositories(), [theirs.as_str()]);

            harness.get_by_label(copy).click();
            harness.run_steps(24);
            let at = harness.state().sim.opened.project.repository.clone();
            assert_eq!(at.as_deref(), Some("bob/crossing-of-grace"));
            assert!(!harness.state().visit.here);
            let github = github();
            let github = github.borrow();
            assert_eq!(github.repositories().len(), 2);
            assert!(github.files("bob/crossing-of-grace").is_some());
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_project_of_someone_else_opens_and_is_not_published_again() {
        let mut harness = window(SIZE, egui::Theme::Light);
        harness.run_steps(4);
        let theirs = grace_publishes();
        let blink = harness.state().sim.opened.project.clone();

        harness
            .state_mut()
            .github
            .open("grace/nothing-there")
            .unwrap();
        harness.run_steps(6);
        // What is not there is said, and the bench stays as it was.
        assert_eq!(harness.state().sim.opened.project, blink);
        assert!(harness.state().said.is_some());

        harness.state_mut().github.open(&theirs).unwrap();
        harness.run_steps(8);
        picture(&mut harness, "github-opened.png");
        let opened = harness.state().sim.opened.project.clone();
        assert_eq!(opened.name, "Crossing of Grace");
        assert_eq!(opened.repository.as_deref(), Some(theirs.as_str()));
        // It runs, with the program it came with.
        let seconds = harness.state().sim.seconds();
        harness.run_steps(4);
        assert!(harness.state().sim.seconds() > seconds);
        // Looked at and not changed, it is not published again.
        assert_eq!(github().borrow().repositories(), [theirs.as_str()]);

        // What was on the bench comes back.
        harness.state_mut().undo();
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened.project, blink);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn nothing_in_the_panel_of_github_leaves_it() {
        let layouts = [
            ("night", SIZE, egui::Theme::Dark),
            ("day", SIZE, egui::Theme::Light),
            ("1000", vec2(1000.0, 760.0), egui::Theme::Dark),
            ("phone", vec2(390.0, 760.0), egui::Theme::Light),
        ];
        for (tag, size, theme) in layouts {
            let mut harness = window(size, theme);
            harness.run_steps(4);
            // Built by its parts and not by the hand, which would need to
            // know where the bench is in each of these windows.
            crate::kept::tests::build(&mut harness);
            harness
                .state_mut()
                .rename("A night light that comes on in the dark by itself");
            harness.state_mut().github.send_now();
            harness.run_steps(40);
            harness.get_by_label("GitHub").click();
            harness.run_steps(4);
            picture(&mut harness, &format!("github-panel-{tag}.png"));
            let at = harness.state().sim.opened.project.repository.clone();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let browse = harness
                .get_by_label(tr("Browse projects", "Ver os projetos"))
                .rect();
            for label in [
                at.unwrap().as_str(),
                "@ada",
                tr("Disconnect", "Desconectar"),
                tr("Copy the link", "Copiar o link"),
                tr(
                    "Copy the code to embed it",
                    "Copiar o código para incorporar",
                ),
                tr("Unlink from Protobench", "Desvincular do Protobench"),
                tr(
                    "Show it in the public gallery",
                    "Mostrar na galeria pública",
                ),
                tr("See the public gallery", "Ver a galeria pública"),
            ] {
                let rect = harness.get_by_label(label).rect();
                assert!(screen.contains_rect(rect), "{tag} {label}: {rect:?}");
                assert!(
                    rect.left() >= browse.left() - 1.0,
                    "{tag} {label}: {rect:?}"
                );
                assert!(
                    rect.right() <= browse.right() + 1.0,
                    "{tag} {label}: {rect:?}"
                );
            }
        }
    }
}
