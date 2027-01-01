//! The libraries of parts of a project: the ones it names, one more by the
//! repository it is in, another version of one, and one taken out.
//!
//! A library that a project names and is not here is asked for as soon as the
//! project is on the bench, and until it comes the bench stands still.

use std::collections::BTreeMap;

use eframe::egui::{
    self, Align, Color32, Context, Layout, Painter, Pos2, RichText, Stroke, TextEdit, Ui, Vec2,
    vec2,
};
use protobench_library::{Library, Pin, hash, shelve_pinned, shelved};
use protobench_project::Project;
use protobench_publish::{Bring, Brought, Problem, Repository, Response, Step};

use crate::{
    app::App,
    column::Column,
    feature::{Action, Feature, Section, Sign},
    library,
    net::Net,
    sharing::{self, field, link},
    store,
    text::{self, tr},
    theme::{self, Glass, Tokens, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("packs")
    .actions(ACTIONS)
    .places(&[("packs", "the libraries of parts")])
    .shows(&[("the libraries of parts", |app| app.is_in_column(&COLUMN))])
    .column(&COLUMN)
    .each_frame(App::packs_frame);

const COLUMN: Column = Column::new("packs", App::packs_panel);

const ACTIONS: &[Action] = &[Action::new(
    "packs",
    Section::Project,
    ["Libraries of parts", "Bibliotecas de peças"],
    "library github repository add import others components biblioteca repositorio adicionar \
     importar outros componentes pecas",
    Sign::Drawn(books),
    |app, _| app.toggle_column(&COLUMN),
)
.on(|app| app.shows_in_column(&COLUMN))];

/// Under what name the libraries that were let in are kept.
#[cfg(not(target_arch = "wasm32"))]
const KNOWN: &str = "libraries";
#[cfg(target_arch = "wasm32")]
const KNOWN: &str = "protobench.libraries";

/// Where a key for one repository is made. What to mark there is told beside.
const NEW_KEY: &str = "https://github.com/settings/personal-access-tokens/new";

/// Its sign: three books on a shelf.
fn books(painter: &Painter, middle: Pos2, ink: Color32) {
    let line = Stroke::new(1.5, ink);
    let at = |x: f32, y: f32| middle + vec2(x, y);
    painter.line_segment([at(-7.0, 7.0), at(7.0, 7.0)], line);
    painter.line_segment([at(-5.0, -6.0), at(-5.0, 5.0)], line);
    painter.line_segment([at(-1.0, -4.0), at(-1.0, 5.0)], line);
    painter.line_segment([at(2.0, -5.5), at(5.5, 5.0)], line);
}

/// What a library is being brought for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Errand {
    /// To be one more of the project, or another version of one it has.
    Add,
    /// The project on the bench names it.
    Need(Pin),
}

/// A library that came and was never let in here, with what is told of it
/// before it is.
struct Offered {
    brought: Brought,
    errand: Errand,
    library: Library,
}

/// What the bench had when its libraries were last looked at.
#[derive(Debug, PartialEq)]
struct Seen {
    epoch: u64,
    pins: Vec<Pin>,
    /// How many of them were at hand.
    here: usize,
}

#[derive(Default)]
struct Packs {
    /// The repository that is being typed, and the version.
    from: String,
    /// The key that is being typed, and for which library.
    key: String,
    private: Option<String>,
    keys: Option<BTreeMap<String, String>>,
    line: Option<Box<dyn Net>>,
    job: Option<(Bring, Errand)>,
    offered: Option<Offered>,
    /// The libraries that were let in here, each as whose it is and the hash
    /// of its file.
    known: Option<Vec<(String, String)>>,
    /// What did not come, and why: it is asked for again by hand.
    failed: Vec<(Pin, String)>,
    /// Why the last one that was asked for by hand was not added.
    trouble: Option<String>,
    seen: Option<Seen>,
    /// Whether an account was connected: without one, no key is kept.
    was_connected: bool,
}

impl std::fmt::Debug for Packs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the keys.
        f.debug_struct("Packs").finish_non_exhaustive()
    }
}

impl Packs {
    fn keys(&mut self) -> &mut BTreeMap<String, String> {
        self.keys.get_or_insert_with(store::load_library_keys)
    }

    fn known(&mut self) -> &mut Vec<(String, String)> {
        self.known.get_or_insert_with(|| {
            let kept = store::load_text(KNOWN).unwrap_or_default();
            let of = |line: &str| {
                let (from, hash) = line.split_once(' ')?;
                Some((from.to_owned(), hash.to_owned()))
            };
            kept.lines().filter_map(of).collect()
        })
    }

    /// Whether this one may come in with no question. Another version that
    /// the person asked for of one they let in may; one that a project names
    /// has to be the same file, for a project says whatever it likes.
    fn is_known(&mut self, pin: &Pin, errand: &Errand) -> bool {
        let is_asked = *errand == Errand::Add;
        let mut known = self.known().iter();
        known.any(|(from, hash)| *from == pin.from && (is_asked || *hash == pin.sha256))
    }

    /// Remembers that it was let in.
    fn know(&mut self, pin: &Pin) {
        let one = (pin.from.clone(), pin.sha256.clone());
        if !self.known().contains(&one) {
            self.known().push(one);
            let lines = self.known().iter();
            let lines: Vec<String> = lines.map(|(from, hash)| format!("{from} {hash}")).collect();
            store::save_text(KNOWN, &lines.join("\n"));
        }
    }

    fn start(&mut self, ctx: &Context, bring: Bring, errand: Errand) {
        let first = bring.start();
        let line = self
            .line
            .get_or_insert_with(|| sharing::line_for_libraries(ctx));
        line.send(first);
        self.job = Some((bring, errand));
    }

    /// What came, when all of it did, or why it did not.
    fn hear(&mut self) -> Option<(Errand, Result<Brought, Problem>)> {
        let answer = self.line.as_mut()?.take()?;
        let (mut bring, errand) = self.job.take()?;
        let step = answer
            .map_err(Problem::Offline)
            .and_then(|answer: Response| bring.answer(&answer));
        match step {
            Ok(Step::Done(brought)) => Some((errand, Ok(brought))),
            Ok(Step::Send(next) | Step::Wait(_, next)) => {
                self.line.as_mut()?.send(next);
                self.job = Some((bring, errand));
                None
            }
            Err(problem) => Some((errand, Err(problem))),
        }
    }
}

/// A repository and a version, as they are typed: `ada/lamps`, `ada/lamps
/// v1.2.0`, or the address of its page.
fn asked(text: &str) -> Result<(String, Option<String>), Problem> {
    let mut words = text.split_whitespace();
    let at = Repository::parse(words.next().unwrap_or_default())?;
    Ok((at.to_string(), words.next().map(str::to_owned)))
}

/// Why something did not come, in the language being spoken.
fn why(problem: &Problem) -> String {
    match problem {
        Problem::Offline(_) => tr(
            "GitHub could not be reached.",
            "Não deu para falar com o GitHub.",
        )
        .to_owned(),
        problem => sharing::say(problem),
    }
}

impl App {
    /// Shows the libraries, for what the bench waits for to be seen.
    pub(crate) fn show_packs(&mut self) {
        self.open_in_column(&COLUMN);
    }

    /// Why the bench stands still, when it is for a library.
    pub(crate) fn waits_for(&self) -> Option<String> {
        if !self.sim.waits() {
            return None;
        }
        let project = &self.sim.opened.project;
        let missing = project.missing();
        let Some(pin) = missing.first() else {
            let parts = project.unknown().join(", ");
            let none = tr(
                "Its library has no part called",
                "A biblioteca não tem a peça",
            );
            return Some(format!("{none} {parts}."));
        };
        let packs = self.states.get::<Packs>();
        if let Some(Offered { brought, .. }) = &packs.offered {
            let words = tr(
                "The simulation waits for you to let in the library",
                "A simulação espera você deixar entrar a biblioteca",
            );
            return Some(format!("{words} {}.", brought.pin.from));
        }
        let failed = packs.failed.iter().any(|(one, _)| one == *pin);
        let words = if failed {
            tr(
                "The simulation waits for a library that did not come:",
                "A simulação espera uma biblioteca que não veio:",
            )
        } else {
            tr("Bringing the library", "Buscando a biblioteca")
        };
        let end = if failed { "." } else { "…" };
        Some(format!("{words} {}{end}", pin.from))
    }

    /// Keeps what the lists have, and what the project needs, up to date.
    fn packs_frame(&mut self, ctx: &Context) {
        let project = &self.sim.opened.project;
        // Most have none.
        let has_none = project.libraries.is_empty() && self.portraits.len() == library::ours();
        let is_connected = self.github.account.is_some();
        let packs = self.states.get_mut::<Packs>();
        if packs.was_connected && !is_connected {
            packs.keys().clear();
            store::save_library_keys(packs.keys());
        }
        packs.was_connected = is_connected;
        if has_none && packs.job.is_none() && packs.offered.is_none() {
            packs.seen = None;
            return;
        }
        if let Some((errand, brought)) = packs.hear() {
            self.pack_came(errand, brought);
        }
        self.look_at_packs();
        self.ask_for_packs(ctx);
    }

    /// The project may have parts that were missing, and the lists others.
    fn look_at_packs(&mut self) {
        let project = &self.sim.opened.project;
        let seen = Seen {
            epoch: self.sim.epoch,
            pins: project.libraries.clone(),
            here: project.libraries.iter().filter_map(shelved).count(),
        };
        if self.states.get::<Packs>().seen.as_ref() == Some(&seen) {
            return;
        }
        if !project.is_whole()
            && let Ok(whole) = project.read_again()
            && whole != *project
        {
            // It is the same project: nothing to take back, or to publish.
            let program = self.sim.opened.program.clone();
            let opened = crate::Opened {
                project: whole,
                program,
            };
            match self.sim.open(opened) {
                Ok(()) => self.settle(),
                Err(error) => self.tell(&error),
            }
        }
        let project = &self.sim.opened.project;
        let mut lent = project.lent();
        for part in project
            .parts
            .iter()
            .filter(|part| part.kind.package().is_missing)
        {
            let is_new = |kind: &protobench_project::Kind| {
                !std::ptr::eq(kind.package(), part.kind.package())
            };
            if lent.iter().all(is_new) {
                lent.push(part.kind);
            }
        }
        let epoch = self.sim.epoch;
        self.lend(lent);
        self.states.get_mut::<Packs>().seen = Some(Seen { epoch, ..seen });
    }

    /// Asks for the first that is missing, one at a time.
    fn ask_for_packs(&mut self, ctx: &Context) {
        let missing = self.sim.opened.project.missing().into_iter();
        let missing: Vec<Pin> = missing.cloned().collect();
        let packs = self.states.get_mut::<Packs>();
        if let Some(Offered {
            brought, errand, ..
        }) = &packs.offered
            && matches!(errand, Errand::Need(_))
            && !missing.contains(&brought.pin)
        {
            // Another project came to the bench.
            packs.offered = None;
        }
        if packs.job.is_some() || packs.offered.is_some() {
            return;
        }
        let is_new = |pin: &Pin| packs.failed.iter().all(|(one, _)| one != pin);
        let Some(pin) = missing.into_iter().find(is_new) else {
            return;
        };
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(file) = crate::lent::kept(&pin) {
            let pin = pin.clone();
            self.pack_came(Errand::Need(pin.clone()), Ok(Brought { pin, file }));
            ctx.request_repaint();
            return;
        }
        let key = packs.keys().get(&pin.from).cloned();
        match Bring::pinned(&pin, key.as_deref()) {
            Ok(bring) => packs.start(ctx, bring, Errand::Need(pin)),
            Err(problem) => packs.failed.push((pin, why(&problem))),
        }
    }

    /// One that was asked for is here, or is not coming. What was never let in
    /// waits for the person to do it.
    fn pack_came(&mut self, errand: Errand, brought: Result<Brought, Problem>) {
        let packs = self.states.get_mut::<Packs>();
        let brought = match brought {
            Ok(brought) if !packs.is_known(&brought.pin, &errand) => {
                // The hash first: nothing is read of another file.
                let is_it = hash(&brought.file) == brought.pin.sha256;
                match Library::read(&brought.file) {
                    Ok(library) if is_it => {
                        packs.offered = Some(Offered {
                            brought,
                            errand,
                            library,
                        });
                        self.show_packs();
                        return;
                    }
                    // What is wrong with it is told below.
                    _ => Ok(brought),
                }
            }
            brought => brought,
        };
        self.let_in(&errand, brought);
    }

    fn let_in(&mut self, errand: &Errand, brought: Result<Brought, Problem>) {
        let done = brought.and_then(|Brought { pin, file }| {
            shelve_pinned(&pin, &file).map_err(|e| Problem::NotALibrary(e.to_string()))?;
            #[cfg(not(target_arch = "wasm32"))]
            crate::lent::remember(&pin, &file);
            Ok(pin)
        });
        let pin = match done {
            Ok(pin) => pin,
            Err(problem) => {
                let packs = self.states.get_mut::<Packs>();
                let from = match errand {
                    Errand::Need(pin) => pin.from.clone(),
                    Errand::Add => asked(&packs.from).map(|(from, _)| from).unwrap_or_default(),
                };
                if matches!(problem, Problem::NoLibrary(_)) && !from.is_empty() {
                    packs.private = Some(from);
                }
                let why = why(&problem);
                match errand {
                    Errand::Need(pin) => packs.failed.push((pin.clone(), why)),
                    Errand::Add => packs.trouble = Some(why),
                }
                return;
            }
        };
        let packs = self.states.get_mut::<Packs>();
        packs.trouble = None;
        packs.private = None;
        packs.know(&pin);
        packs.failed.retain(|(one, _)| one.from != pin.from);
        if *errand == Errand::Add {
            packs.from.clear();
            self.add_pack(pin);
        }
    }

    /// Puts a library that is at hand in the project, or another version of
    /// one that is there.
    fn add_pack(&mut self, pin: Pin) {
        let project = &self.sim.opened.project;
        let was = project.libraries.iter().find(|one| one.from == pin.from);
        if was == Some(&pin) {
            let same = tr(
                "is the last version there is.",
                "já é a última versão que há.",
            );
            return self.tell(&format!("{} {same}", pin.from));
        }
        let is_new = was.is_none();
        let from = pin.from.clone();
        match project.with_library(pin) {
            Ok(project) if project.is_whole() || !self.sim.opened.project.is_whole() => {
                self.swap(project);
                let words = if is_new {
                    tr(
                        "is in this project: its parts are in the list.",
                        "está neste projeto: as peças dela estão na lista.",
                    )
                } else {
                    tr(
                        "is at another version. Undo takes it back.",
                        "está em outra versão. Desfazer volta atrás.",
                    )
                };
                self.tell(&format!("{from} {words}"));
            }
            other => {
                let wrong = match other {
                    Ok(project) => project.unknown().join(", "),
                    Err(error) => error.to_string(),
                };
                let words = tr(
                    "That version is not one this project can use, and nothing changed:",
                    "Este projeto não pode usar essa versão, e nada mudou:",
                );
                self.states.get_mut::<Packs>().trouble = Some(format!("{words} {wrong}"));
            }
        }
    }

    fn bring_pack(&mut self, ctx: &Context, from: &str, version: Option<&str>) {
        let packs = self.states.get_mut::<Packs>();
        packs.trouble = None;
        let key = packs.keys().get(from).cloned();
        match Bring::new(from, version, key.as_deref()) {
            Ok(bring) => packs.start(ctx, bring, Errand::Add),
            Err(problem) => packs.trouble = Some(why(&problem)),
        }
    }

    fn packs_panel(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        ui.set_max_height(size.y);
        glass.panel(ui, 16, 14, |ui| {
            ui.set_width(size.x - 28.0);
            let t = theme::of(ui);
            ui.horizontal(|ui| {
                ui.set_height(28.0);
                let name = tr("Libraries of parts", "Bibliotecas de peças");
                ui.label(RichText::new(name).font(theme::bold(14.0)).color(t.ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false).clicked() {
                        self.clear_column();
                    }
                });
            });
            let tall = (size.y - 28.0 - 34.0).max(60.0);
            glass.scroll(ui, "packs", tall, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                if self.states.get::<Packs>().offered.is_some() {
                    self.packs_offered(ui, t);
                } else {
                    self.packs_new(ui, t);
                }
                self.packs_there(ui, t);
            });
        });
    }

    /// What came, before it is let in for the first time.
    fn packs_offered(&mut self, ui: &mut Ui, t: Tokens) {
        let packs = self.states.get_mut::<Packs>();
        let Some(Offered {
            brought,
            errand,
            library,
        }) = &packs.offered
        else {
            return;
        };
        let asks = match errand {
            Errand::Add => tr("LET THIS LIBRARY IN?", "DEIXAR ESTA BIBLIOTECA ENTRAR?"),
            Errand::Need(_) => tr(
                "THIS PROJECT BRINGS A LIBRARY",
                "ESTE PROJETO TRAZ UMA BIBLIOTECA",
            ),
        };
        ui.label(theme::section(t, asks));
        let title = text::of(library.name.clone());
        ui.label(RichText::new(title).font(theme::medium(13.0)).color(t.ink));
        let pin = &brought.pin;
        let coded = library.parts.iter().filter(|part| part.code.is_some());
        let carry = match coded.count() {
            0 => tr("none with code", "nenhuma com código").to_owned(),
            count => format!("{count} {}", tr("with code", "com código")),
        };
        let parts = count(library.parts.len());
        dim(ui, t, &format!("{} · {}", pin.from, version(pin)));
        dim(ui, t, &format!("{parts}, {carry} · {}", library.license));
        dim(
            ui,
            t,
            tr(
                "Nobody at Protobench checked it: it may be wrong about the part it says it is. \
                 It cannot read your files, use the network, or see another project.",
                "Ninguém do Protobench a conferiu: ela pode estar errada sobre a peça que diz \
                 ser. Ela não consegue ler seus arquivos, usar a rede nem ver outro projeto.",
            ),
        );
        let (mut is_in, mut is_out) = (false, false);
        ui.horizontal_wrapped(|ui| {
            let (use_it, leave) = (tr("Use it", "Usar"), tr("Leave it out", "Deixar de fora"));
            is_in = theme::button(ui, icon::NEXT, use_it, t.ink).clicked();
            is_out = theme::button(ui, icon::CLOSE, leave, t.ink).clicked();
        });
        if is_in {
            self.answer_pack(true);
        } else if is_out {
            self.answer_pack(false);
        }
    }

    /// What the person said of the one that waits.
    fn answer_pack(&mut self, is_in: bool) {
        let packs = self.states.get_mut::<Packs>();
        let Some(offered) = packs.offered.take() else {
            return;
        };
        if is_in {
            self.let_in(&offered.errand, Ok(offered.brought));
        } else if let Errand::Need(pin) = offered.errand {
            let why = tr("You left it out.", "Você a deixou de fora.");
            packs.failed.push((pin, why.to_owned()));
        }
    }

    /// One more, by the repository it is in.
    fn packs_new(&mut self, ui: &mut Ui, t: Tokens) {
        dim(
            ui,
            t,
            tr(
                "Parts that anybody published on GitHub. The code of a part runs shut in: it sees \
             the legs of the part, and nothing of this computer.",
                "Peças que qualquer pessoa publicou no GitHub. O código de uma peça roda isolado: vê \
             as pernas da peça, e nada deste computador.",
            ),
        );
        let packs = self.states.get_mut::<Packs>();
        let hint = RichText::new(tr("owner/name", "dono/nome")).color(t.ink_faint);
        let edit = field(ui, TextEdit::singleline(&mut packs.from).hint_text(hint));
        let name = tr("Repository of the library", "Repositório da biblioteca");
        edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
        let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let is_busy = packs.job.is_some();
        let is_typed = !packs.from.trim().is_empty();
        let wanted = packs.from.clone();
        let add = ui.add_enabled_ui(!is_busy && is_typed, |ui| {
            theme::button(ui, icon::PLUS, tr("Add", "Adicionar"), t.ink).clicked()
        });
        if (add.inner || entered) && !is_busy && is_typed {
            match asked(&wanted) {
                Ok((from, version)) => self.bring_pack(ui.ctx(), &from, version.as_deref()),
                Err(problem) => {
                    self.states.get_mut::<Packs>().trouble = Some(why(&problem));
                }
            }
        }
        let packs = self.states.get::<Packs>();
        if packs
            .job
            .as_ref()
            .is_some_and(|(_, errand)| *errand == Errand::Add)
        {
            dim(ui, t, tr("Asking GitHub…", "Perguntando ao GitHub…"));
        }
        if let Some(trouble) = &packs.trouble {
            let trouble = RichText::new(trouble).font(theme::regular(12.0));
            ui.add(egui::Label::new(trouble.color(t.warn)).wrap());
        }
        if let Some(from) = packs.private.clone() {
            self.packs_key(ui, t, &from);
        }
    }

    /// The key for a private one.
    fn packs_key(&mut self, ui: &mut Ui, t: Tokens, from: &str) {
        ui.label(theme::section(t, tr("IS IT PRIVATE?", "ELA É PRIVADA?")));
        let what = tr(
            "Give a key that reads only it. On the page of GitHub, choose “Only select \
             repositories”, that one, and in the permissions “Contents: Read-only”. It is kept on \
             this computer, and goes only to GitHub.",
            "Dê uma chave que lê só ela. Na página do GitHub, escolha “Only select repositories”, \
             esse repositório, e nas permissões “Contents: Read-only”. Ela fica guardada neste \
             computador, e só vai para o GitHub.",
        );
        dim(ui, t, what);
        link(
            ui,
            tr("Make a key on GitHub", "Criar uma chave no GitHub"),
            NEW_KEY,
        );
        let packs = self.states.get_mut::<Packs>();
        let hint = RichText::new("github_pat_…").color(t.ink_faint);
        let text = TextEdit::singleline(&mut packs.key)
            .password(true)
            .hint_text(hint);
        let edit = field(ui, text);
        let name = format!("{} {from}", tr("Key of", "Chave de"));
        edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, &name));
        let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let used = theme::button(ui, icon::NEXT, tr("Use it", "Usar"), t.ink).clicked();
        if !(used || entered) || packs.key.trim().is_empty() {
            return;
        }
        let key = std::mem::take(&mut packs.key).trim().to_owned();
        packs.keys().insert(from.to_owned(), key);
        store::save_library_keys(packs.keys());
        packs.private = None;
        packs.failed.retain(|(pin, _)| pin.from != from);
        // One that the project names is asked for again by itself.
        let is_named = self.sim.opened.project.libraries.iter();
        if !is_named.into_iter().any(|pin| pin.from == from) {
            let version = asked(&self.states.get::<Packs>().from).ok();
            let version = version.and_then(|(_, version)| version);
            self.bring_pack(ui.ctx(), from, version.as_deref());
        }
    }

    /// The ones the project has.
    fn packs_there(&mut self, ui: &mut Ui, t: Tokens) {
        let project = self.sim.opened.project.clone();
        if project.libraries.is_empty() {
            return;
        }
        ui.add_space(4.0);
        ui.label(theme::section(t, tr("IN THIS PROJECT", "NESTE PROJETO")));
        for pin in &project.libraries {
            ui.push_id(&pin.from, |ui| self.pack_row(ui, t, &project, pin));
        }
    }

    fn pack_row(&mut self, ui: &mut Ui, t: Tokens, project: &Project, pin: &Pin) {
        let library = shelved(pin);
        let title = library.map_or(pin.from.as_str(), |library| {
            tr(&library.name[0], &library.name[1])
        });
        ui.label(RichText::new(title).font(theme::medium(13.0)).color(t.ink));
        let mut told = format!("{} · {}", pin.from, version(pin));
        if let Some(library) = library {
            let count = count(library.parts.len());
            told = format!("{told} · {count} · {}", library.license);
        }
        dim(ui, t, &told);
        let used = project.parts_of(&pin.from);
        let packs = self.states.get::<Packs>();
        let failed = packs.failed.iter().find(|(one, _)| one == pin);
        if let Some((_, why)) = failed {
            let why = RichText::new(why).font(theme::regular(12.0));
            ui.add(egui::Label::new(why.color(t.warn)).wrap());
        } else if library.is_none() && packs.offered.is_none() {
            dim(ui, t, tr("Bringing it…", "Buscando…"));
        }
        let (has_failed, is_busy) = (failed.is_some(), packs.job.is_some());
        ui.horizontal_wrapped(|ui| {
            if has_failed {
                let again = tr("Try again", "Tentar de novo");
                if theme::button(ui, icon::NEXT, again, t.ink).clicked() {
                    let packs = self.states.get_mut::<Packs>();
                    packs.failed.retain(|(one, _)| one != pin);
                }
            } else if library.is_some() {
                let newest = tr("Update", "Atualizar");
                let update = ui.add_enabled_ui(!is_busy, |ui| {
                    theme::button(ui, icon::NEXT, newest, t.ink).clicked()
                });
                if update.inner {
                    self.bring_pack(ui.ctx(), &pin.from, None);
                }
            }
            if used.is_empty() {
                let remove = tr("Remove", "Remover");
                if theme::button(ui, icon::CLOSE, remove, t.ink).clicked() {
                    let from = pin.from.clone();
                    self.change(|project| project.libraries.retain(|one| one.from != from));
                }
            }
        });
        if !used.is_empty() {
            let it = tr("Used by", "Usada por");
            dim(ui, t, &format!("{it} {}.", used.join(", ")));
        }
    }
}

/// A version as it is told: its tag, or the start of its commit.
fn version(pin: &Pin) -> &str {
    pin.version.as_deref().unwrap_or(&pin.commit[..7])
}

fn count(parts: usize) -> String {
    match parts {
        1 => tr("1 part", "1 peça").to_owned(),
        count => format!("{count} {}", tr("parts", "peças")),
    }
}

fn dim(ui: &mut Ui, t: Tokens, words: &str) {
    let words = RichText::new(words).font(theme::regular(12.0));
    ui.add(egui::Label::new(words.color(t.ink_dim)).wrap());
}

#[cfg(test)]
mod tests;
