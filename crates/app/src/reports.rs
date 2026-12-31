//! Asking the person what is done with the report of something that broke,
//! and sending it when they say so. Nothing goes before that, and nothing at
//! all from a build that was given nowhere to send it.

use std::collections::VecDeque;

use eframe::egui::{
    self, Align, Color32, Context, FontId, Id, Key, Layout, Modal, Modifiers, OpenUrl, Rect,
    RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, TextureHandle, Ui, Vec2,
    vec2,
};
use protobench_project::Project;
#[cfg(any(target_arch = "wasm32", test))]
use protobench_report::Address;
use protobench_report::{Attachment, Broke, Post, Recorder, SAW, What};
use protobench_view::Snapshot;

use crate::{
    App, Opened,
    faults::{Caught, Ready},
    feature::{Action, Feature, Heard, Section, Sheet, Sign, on_desk},
    preview, store,
    text::tr,
    theme::{self, Tokens, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("reports")
    .actions(ACTIONS)
    .tools(on_desk!(crate::mcp::report::TOOLS))
    .sheet(Sheet::to_answer(|app| app.offers.is_asking()));

const ACTIONS: &[Action] = &[Action::new(
    "report",
    Section::Window,
    ["Report a problem", "Relatar um problema"],
    "bug issue crash feedback erro falha defeito suporte",
    Sign::Icon(icon::INFO),
    |app, _| app.ask_to_tell(),
)
.desk_key(Modifiers::NONE, Key::F1)
.at(10)
.heard(Heard::Anywhere)];

/// Where reports go: what Sentry calls a DSN. A build that is not given one,
/// `PROTOBENCH_REPORTS_DSN=…`, sends nothing to anybody. A test has none.
const ADDRESS: Option<&str> = if cfg!(test) {
    None
} else {
    option_env!("PROTOBENCH_REPORTS_DSN")
};

/// How large the picture of the bench that goes with a report is, in pixels.
const PICTURE: (u32, u32) = (960, 600);

/// When it broke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    /// Before this window was opened. A page asks at once, and has none.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    LastTime,
    Now,
}

/// A picture of the bench: the file that would go, and the same to show.
struct Picture {
    png: Vec<u8>,
    shown: TextureHandle,
}

/// What the person is being asked about.
// Each is something to tick, open or do once, and none rules out another.
#[allow(clippy::struct_excessive_bools)]
struct Offer {
    caught: Caught,
    when: When,
    /// What they are writing of it, when it is them who tell.
    saw: String,
    /// What the bench looks like, once it was drawn.
    picture: Option<Picture>,
    /// The run that led to it, when it is of the bench there is.
    run: Option<Attachment>,
    /// What the real board did, when it was asked something.
    board: Option<String>,
    /// What they ticked: that the project goes with it, the picture and the
    /// run too, what the real board did, and that the next ones go without
    /// asking.
    with_project: bool,
    with_picture: bool,
    with_run: bool,
    with_board: bool,
    always: bool,
    /// Whether the report itself shows, and what it says.
    is_open: bool,
    lines: Vec<String>,
    /// What was just said of it.
    said: Option<&'static str>,
    /// Whether it shows for the first time.
    is_new: bool,
}

impl Offer {
    fn new(caught: Caught, when: When) -> Self {
        let mut offer = Self {
            caught,
            when,
            saw: String::new(),
            picture: None,
            run: None,
            board: None,
            with_project: false,
            with_picture: false,
            with_run: false,
            with_board: false,
            always: false,
            is_open: false,
            lines: Vec::new(),
            said: None,
            is_new: true,
        };
        offer.read();
        offer
    }

    /// Whether it is the person who tells, and nothing was caught.
    fn is_told(&self) -> bool {
        self.caught.report.fault.what == What::Told
    }

    /// What goes with it, of what they ticked.
    fn with(&self) -> Vec<Attachment> {
        let project = self.with_project.then(|| self.caught.with());
        let picture = self.picture.as_ref().filter(|_| self.with_picture);
        let picture = picture.and_then(|picture| Attachment::picture(&picture.png));
        let board = self.board.as_deref().filter(|_| self.with_board);
        let board = board.and_then(Attachment::board);
        let project = project.into_iter().flatten();
        let run = self.run.clone().filter(|_| self.with_run);
        project.chain(board).chain(picture).chain(run).collect()
    }

    /// Reads again what would go, to the letter.
    fn read(&mut self) {
        let text = self.caught.text(&self.with());
        self.lines = text.lines().map(str::to_owned).collect();
    }
}

/// One that is on its way.
struct Sending {
    offer: Offer,
    /// Whether it went without asking, as the person said it should.
    by_itself: bool,
}

/// What is said of a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Send,
    NotNow,
}

/// What a person asked to tell of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Telling {
    Anything,
    /// What the real board did.
    Board,
}

/// What broke, and what is done with it.
pub(crate) struct Offers {
    post: Post,
    /// Whether they go without asking.
    always: bool,
    pub(crate) ready: Ready,
    waiting: VecDeque<(Caught, When)>,
    showing: Option<Offer>,
    /// Those that did not go while the person was at another one.
    back: VecDeque<Offer>,
    sending: Option<Sending>,
    /// Whether the simulation had stopped with an error by the last frame.
    was_broken: bool,
    /// What whatever breaks was told is on the bench.
    held: Option<Opened>,
    /// What the person asked to tell of, and what they had written the last
    /// time, if it did not go.
    asked: Option<Telling>,
    draft: String,
    /// The picture of the bench that is being drawn for it.
    snapshot: Option<Snapshot>,
}

impl Offers {
    /// What there is to ask as a window opens: about what stopped the last
    /// one, if something did.
    pub(crate) fn new(ctx: &Context) -> Self {
        let mut offers = Self::of(Post::new(ADDRESS, line::new(ctx)));
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(caught) = crate::faults::file().and_then(|file| crate::faults::read(&file)) {
            // It is this window that asks about it, and another that opens
            // meanwhile does not.
            offers.ready.know(&caught.report);
            forget(&caught);
            offers.waiting.push_back((caught, When::LastTime));
        }
        offers.always = store::load_reports();
        offers
    }

    fn of(post: Post) -> Self {
        Self {
            post,
            always: false,
            ready: Ready::default(),
            waiting: VecDeque::new(),
            showing: None,
            back: VecDeque::new(),
            sending: None,
            was_broken: false,
            held: None,
            asked: None,
            draft: String::new(),
            snapshot: None,
        }
    }

    /// Whether the person is being asked, and the keys are for that.
    pub(crate) fn is_asking(&self) -> bool {
        self.showing.is_some()
    }

    /// Whether they go without asking, from now on and the next time.
    fn agree(&mut self, always: bool) {
        self.always = always;
        store::save_reports(always);
    }

    /// The way to tell of a problem, and whether reports go without asking,
    /// to be changed at any time. A build that sends nothing has nothing to
    /// ask.
    pub(crate) fn choice(&mut self, ui: &mut Ui) {
        ui.set_max_width(230.0);
        theme::rule(ui);
        let t = theme::of(ui);
        let mut tell = theme::button(ui, icon::INFO, tell(), t.ink);
        if cfg!(not(target_arch = "wasm32")) {
            tell = tell.on_hover_text("F1");
        }
        if tell.clicked() {
            self.asked = Some(Telling::Anything);
            ui.close();
        }
        if !self.post.has_address() {
            return;
        }
        ui.add_space(4.0);
        let mut always = self.always;
        let name = tr("Send crash reports", "Enviar relatos de falha");
        let what = tr(
            "Without asking, and never with your project.",
            "Sem perguntar, e nunca com o seu projeto.",
        );
        if tick(ui, &mut always, name, what) {
            self.agree(always);
        }
    }

    /// Goes on to the next one: sends it, where the person said that they go
    /// without asking, or else asks. With `is_free` false the person is in
    /// the middle of something, and is not interrupted.
    fn next(&mut self, is_free: bool) {
        if self.showing.is_some() || self.sending.is_some() {
            return;
        }
        if is_free && let Some(offer) = self.back.pop_front() {
            self.showing = Some(offer);
            return;
        }
        if self.always && !self.waiting.is_empty() {
            // Another window may have been told otherwise.
            self.always = store::load_reports();
        }
        if !(self.always && self.post.has_address()) {
            if is_free {
                let next = self.waiting.pop_front();
                self.showing = next.map(|(caught, when)| Offer::new(caught, when));
            }
        } else if let Some((caught, when)) = self.waiting.pop_front() {
            // The project never goes without asking.
            let agreed = caught.report.clone().agreed(Vec::new());
            if self.post.send(&agreed) {
                self.sending = Some(Sending {
                    offer: Offer::new(caught, when),
                    by_itself: true,
                });
            }
        }
    }

    /// The person said to send that one.
    fn send(&mut self, mut offer: Offer) {
        if offer.always {
            self.agree(true);
        }
        let with = offer.with();
        if self.post.send(&offer.caught.report.clone().agreed(with)) {
            self.sending = Some(Sending {
                offer,
                by_itself: false,
            });
        } else {
            offer.said = Some(did_not_go());
            self.showing = Some(offer);
        }
    }

    /// Takes what came of the one that was on its way, and answers what
    /// there is to tell of it. One that went by itself and did not arrive is
    /// not spoken of: it is kept, and tried again the next time.
    fn arrived(&mut self) -> Option<&'static str> {
        let went = self.post.take()?;
        let Sending {
            mut offer,
            by_itself,
        } = self.sending.take()?;
        if went {
            Some(if by_itself {
                tr(
                    "Something broke, and a report of it was sent, as you asked.",
                    "Algo quebrou, e um relato foi enviado, como você pediu.",
                )
            } else {
                tr(
                    "The report was sent. Thank you.",
                    "O relato foi enviado. Obrigado.",
                )
            })
        } else {
            if by_itself {
                keep(&offer.caught);
            } else {
                offer.said = Some(did_not_go());
                self.back.push_front(offer);
                if self.showing.is_none() {
                    self.showing = self.back.pop_front();
                }
            }
            None
        }
    }

    /// The person puts it away: what they had written is there the next time.
    fn put_away(&mut self, offer: Offer) {
        self.snapshot = None;
        if offer.is_told() {
            self.draft = offer.saw;
        }
    }

    /// One that stopped something, and that nothing was said of yet: the next
    /// window asks about it.
    #[cfg(not(target_arch = "wasm32"))]
    fn unanswered(&mut self) -> Option<Caught> {
        let sending = self.sending.take().map(|sending| sending.offer);
        let offers = self.showing.take().into_iter().chain(sending);
        let offers = offers.chain(self.back.drain(..)).map(|offer| offer.caught);
        let waiting = self.waiting.drain(..).map(|(caught, _)| caught);
        offers.chain(waiting).find(stopped)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Offers {
    fn drop(&mut self) {
        // One that broke this window was kept already, and is the one to ask
        // about.
        if !std::thread::panicking()
            && let Some(caught) = self.unanswered()
        {
            keep(&caught);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn stopped(caught: &Caught) -> bool {
    caught.report.fault.what == What::Stopped
}

/// This window has that one, and no other is to ask about it.
#[cfg(not(target_arch = "wasm32"))]
fn forget(caught: &Caught) {
    if let Some(file) = crate::faults::file() {
        crate::faults::forget(&file, caught);
    }
}

/// Leaves that one for the next window, where there is one that can. What
/// stopped the simulation comes again by itself with the project.
fn keep(caught: &Caught) {
    #[cfg(not(target_arch = "wasm32"))]
    if stopped(caught)
        && let Some(file) = crate::faults::file()
    {
        // There is nobody to tell if it is not kept.
        let _ = crate::faults::keep(&file, caught);
    }
    #[cfg(target_arch = "wasm32")]
    let _ = caught;
}

fn did_not_go() -> &'static str {
    tr(
        "It did not go. Try again, or copy it.",
        "Não foi. Tente de novo, ou copie.",
    )
}

/// What it is called where the person asks for it.
pub(crate) fn tell() -> &'static str {
    tr("Report a problem", "Relatar um problema")
}

/// What happened, in one sentence.
fn title(what: What, when: When) -> &'static str {
    match (what, when) {
        (What::Told, _) => tell(),
        (What::Simulation, _) => tr(
            "The simulation stopped, and the fault is ours",
            "A simulação parou, e a falha é nossa",
        ),
        (What::Stopped, When::LastTime) => tr(
            "Protobench stopped unexpectedly last time",
            "O Protobench parou de repente da última vez",
        ),
        (What::Stopped, When::Now) => tr(
            "Something in Protobench broke",
            "Algo quebrou no Protobench",
        ),
    }
}

/// What a report has in it, and what it never has.
fn about(what: What) -> &'static str {
    if what == What::Told {
        return tr(
            "What you write goes as it is. With it go the version, your system, and the last \
             things you did, by names like “placed a part: led”. Nothing else you typed goes, \
             nor your GitHub account, nor your files.",
            "O que você escreve vai como está. Vão junto a versão, o seu sistema e as últimas \
             coisas que você fez, com nomes como “placed a part: led”. Não vai mais nada que \
             você digitou, nem sua conta do GitHub, nem seus arquivos.",
        );
    }
    tr(
        "The report says what broke, on what system, and the last things you did, by names like \
         “placed a part: led”. It has nothing you typed, nor your GitHub account, nor your files.",
        "O relato diz o que quebrou, em que sistema, e as últimas coisas que você fez, com nomes \
         como “placed a part: led”. Não leva nada que você digitou, nem sua conta do GitHub, nem \
         seus arquivos.",
    )
}

/// What can be done with it, for a build that sends and for one that does not.
fn ways(sends: bool) -> &'static str {
    if sends {
        tr(
            "Sending it to whoever makes Protobench helps them fix this.",
            "Enviar para quem faz o Protobench ajuda a consertar.",
        )
    } else {
        tr(
            "This copy of Protobench sends nothing by itself. To help fix this, copy the report \
             or open an issue with the short of it.",
            "Esta cópia do Protobench não envia nada sozinha. Para ajudar a consertar, copie o \
             relato ou abra uma issue com o resumo dele.",
        )
    }
}

fn with_project() -> (&'static str, &'static str) {
    (
        tr("With my project too", "Com o meu projeto também"),
        tr(
            "The circuit and the code that were on the bench.",
            "O circuito e o código que estavam na bancada.",
        ),
    )
}

fn with_picture() -> (&'static str, &'static str) {
    (
        tr("With a picture of the bench", "Com uma foto da bancada"),
        tr(
            "This one. Nothing else of the window is in it.",
            "Esta. Nada mais da janela aparece nela.",
        ),
    )
}

fn with_run() -> (&'static str, &'static str) {
    (
        tr("With the run too", "Com a execução também"),
        tr(
            "The circuit, its program and all that was done since it was turned on, with what was \
             typed to the board. With it the very same run is seen again.",
            "O circuito, o programa e tudo o que foi feito desde que ligou, com o que foi \
             digitado para a placa. Com ela, a mesma execução é vista de novo.",
        ),
    )
}

fn with_board() -> (&'static str, &'static str) {
    (
        tr(
            "With what the real board did",
            "Com o que a placa de verdade fez",
        ),
        tr(
            "This. It names the parts and pins of the project, and has what the program printed.",
            "Isto. Cita os componentes e pinos do projeto, e tem o que o programa imprimiu.",
        ),
    )
}

/// What there is to write in the report.
fn what_you_saw() -> &'static str {
    tr(
        "What went wrong, and what did you expect?",
        "O que deu errado, e o que você esperava?",
    )
}

fn without_asking() -> (&'static str, &'static str) {
    (
        tr(
            "Send the next ones without asking",
            "Enviar os próximos sem perguntar",
        ),
        tr(
            "Never with your project. You can change it in the language menu.",
            "Nunca com o seu projeto. Dá para mudar no menu do idioma.",
        ),
    )
}

fn issues_are_public() -> &'static str {
    tr(
        "Anyone can read an issue on GitHub.",
        "Qualquer pessoa pode ler uma issue no GitHub.",
    )
}

/// What the page needs to ask by itself, once nothing here runs any more: the
/// words, what is shown, and the two that could be sent. They are made now,
/// and the page posts one of them only if the person says so there, or said
/// before that reports go without asking.
#[cfg(any(target_arch = "wasm32", test))]
fn page(caught: &Caught, address: Option<&Address>, always: bool) -> serde_json::Value {
    let post = address.map(|address| {
        let parcel = |with| {
            let parcel = address.parcel(&caught.report.clone().agreed(with));
            (parcel.url, String::from_utf8(parcel.body).ok())
        };
        let ((url, alone), (_, whole)) = (parcel(Vec::new()), parcel(caught.with()));
        serde_json::json!({ "url": url, "alone": alone, "whole": whole })
    });
    let (with, with_what) = with_project();
    let (next, next_what) = without_asking();
    serde_json::json!({
        "alone": caught.text(&[]),
        "whole": caught.text(&caught.with()),
        "has_project": !caught.with().is_empty(),
        "post": post,
        "always": always && address.is_some(),
        "issue": caught.report.issue(),
        "words": {
            "title": title(What::Stopped, When::Now),
            "stands": tr(
                "The bench stopped. What the page keeps is still there when it opens again.",
                "A bancada parou. O que a página guarda ainda estará aqui quando ela abrir de novo.",
            ),
            "about": about(What::Stopped),
            "ways": ways(address.is_some()),
            "see": tr("See exactly what goes", "Ver exatamente o que vai"),
            "with": with,
            "with_what": with_what,
            "next": next,
            "next_what": next_what,
            "send": tr("Send", "Enviar"),
            "copy": tr("Copy", "Copiar"),
            "copied": tr("Copied.", "Copiado."),
            "open_issue": tr("Open an issue", "Abrir uma issue"),
            "public": issues_are_public(),
            "again": tr("Open again", "Abrir de novo"),
            "sent": tr(
                "The report was sent. Thank you.",
                "O relato foi enviado. Obrigado.",
            ),
            "did_not_go": did_not_go(),
        },
    })
}

/// What the page is given to ask about something that broke.
#[cfg(target_arch = "wasm32")]
pub(crate) fn on_a_page(caught: &Caught) -> serde_json::Value {
    let address = ADDRESS.and_then(Address::read);
    page(caught, address.as_ref(), store::load_reports())
}

impl App {
    /// Sees whether something broke, and asks about it or sends it. It comes
    /// before anything that could break.
    pub(crate) fn reports_frame(&mut self, ctx: &Context) {
        self.reports_hold();
        if let Some(said) = self.offers.arrived() {
            self.tell(said);
        }
        let is_broken = self.sim.error.is_some();
        if let Some(error) = &self.sim.error
            && !self.offers.was_broken
        {
            let broke = Broke {
                what: What::Simulation,
                message: error,
                is_written: false,
                place: None,
                trace: None,
            };
            let caught = self.offers.ready.catch(&self.trail.recorder, &broke);
            let caught = caught.map(|caught| (caught, When::Now));
            self.offers.waiting.extend(caught);
        }
        self.offers.was_broken = is_broken;
        let elsewhere = self.offers.ready.take();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(caught) = &elsewhere {
            // It was kept in case the window was gone, and it is not.
            forget(caught);
        }
        let elsewhere = elsewhere.map(|caught| (caught, When::Now));
        self.offers.waiting.extend(elsewhere);

        if let Some(telling) = self.offers.asked.take()
            && !self.offers.is_asking()
        {
            self.report_a_problem(telling);
        }
        self.reports_picture(ctx);
        let is_busy = ctx.input(|i| i.pointer.any_down())
            || ctx.text_edit_focused()
            || self.carry.is_some()
            || self.projects.is_asking()
            || self.history.sheet.is_asking();
        self.offers.next(!is_busy);
        self.reports_run();
        self.ask_about_a_report(ctx);
    }

    /// Asks for what [`tell`] is the name of, from anywhere in the window.
    pub(crate) fn ask_to_tell(&mut self) {
        self.offers.asked = Some(Telling::Anything);
    }

    /// The same, about what the real board did, which goes with it unless they
    /// say otherwise there.
    pub(crate) fn ask_to_tell_of_board(&mut self) {
        self.offers.asked = Some(Telling::Board);
    }

    /// Opens the report of something the person saw, for them to write in.
    fn report_a_problem(&mut self, telling: Telling) {
        let recorder = &self.trail.recorder;
        let mut offer = Offer::new(self.offers.ready.told(recorder), When::Now);
        offer.saw = std::mem::take(&mut self.offers.draft);
        offer.run = self.run_of_a_report();
        offer.board = self.selftest_letter();
        offer.with_board = telling == Telling::Board && offer.board.is_some();
        offer.tell(recorder);
        self.offers.showing = Some(offer);
        // It is drawn now, and goes only if they tick it.
        self.offers.snapshot = self
            .offers
            .post
            .has_address()
            .then(|| self.shoot_bench(PICTURE));
    }

    /// Of what stopped the simulation, the run that did is still there.
    fn reports_run(&mut self) {
        let offer = self.offers.showing.as_ref();
        let is_of_it = offer.is_some_and(|offer| {
            offer.is_new && offer.caught.report.fault.what == What::Simulation
        });
        if is_of_it && self.sim.error.is_some() {
            let run = self.run_of_a_report();
            if let Some(offer) = &mut self.offers.showing {
                offer.run = run;
            }
        }
    }

    /// The run so far, for whoever gets the report to see it again.
    fn run_of_a_report(&self) -> Option<Attachment> {
        Attachment::run(&self.run_in_text(true)?)
    }

    /// Takes the picture of the bench, once it was drawn, to the report that
    /// waits for it. With none, there is nothing to tick.
    fn reports_picture(&mut self, ctx: &Context) {
        let Some(snapshot) = &mut self.offers.snapshot else {
            return;
        };
        let Some(pixels) = snapshot.take(&self.gpu.device) else {
            ctx.request_repaint();
            return;
        };
        let size = snapshot.size();
        self.offers.snapshot = None;
        let png = pixels
            .ok()
            .and_then(|pixels| preview::encode(&pixels, size));
        // What is shown is read from what would go.
        let shown = png.as_deref().and_then(preview::decode);
        let offer = self.offers.showing.as_mut();
        let offer = offer.filter(|offer| offer.is_told());
        if let (Some(offer), Some(png), Some(image)) = (offer, png, shown) {
            let smooth = egui::TextureOptions::LINEAR;
            let shown = ctx.load_texture("the picture of a report", image, smooth);
            offer.picture = Some(Picture { png, shown });
        }
    }

    /// Whether something broke in this frame, and the next has to come for it
    /// to be asked about.
    pub(crate) fn has_just_broken(&self) -> bool {
        self.sim.error.is_some() && !self.offers.was_broken
    }

    /// Another project is about to be put on the bench: if that breaks, it is
    /// the one to look at.
    pub(crate) fn reports_change(&mut self, coming: &Project) {
        self.offers.ready.hold_project(coming);
        self.offers.ready.hold_code(None);
        self.offers.held = None;
    }

    /// Leaves what is on the bench ready for whatever breaks.
    fn reports_hold(&mut self) {
        let is = &self.sim.opened;
        let was = self.offers.held.as_ref();
        if was == Some(is) {
            return;
        }
        // Finding what a program was made from is not for every turn of a knob.
        let is_the_same = was.is_some_and(|was| {
            let of = |project: &Project| (project.firmware.clone(), project.repository.clone());
            was.program == is.program && of(&was.project) == of(&is.project)
        });
        if !is_the_same {
            let source = self.github.source_of(&is.project, &is.program);
            self.offers.ready.hold_code(source.map(|(_, text)| text));
        }
        self.offers.ready.hold_project(&is.project);
        self.offers.held = Some(is.clone());
    }

    /// The window that shows a report and asks what is done with it.
    fn ask_about_a_report(&mut self, ctx: &Context) {
        let Some(mut offer) = self.offers.showing.take() else {
            return;
        };
        let sends = self.offers.post.has_address();
        let recorder = self.trail.recorder.clone();
        let t = theme::tokens(ctx.global_style().visuals.dark_mode);
        let whole = ctx.content_rect();
        let frame = egui::Frame::new()
            .fill(t.surface)
            .stroke(Stroke::new(1.0, t.rule_strong))
            .corner_radius(16)
            .inner_margin(20);
        let shown = Modal::new(Id::unique("a report"))
            .backdrop_color(Color32::from_black_alpha(90))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width((whole.width() - 72.0).min(440.0));
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                // What is said scrolls in a low window, and the buttons are
                // always there. So is the bar, or nobody would know there is
                // more under what shows.
                ui.spacing_mut().scroll.dormant_handle_opacity = 0.5;
                let room = (whole.height() - 210.0).max(120.0);
                ScrollArea::vertical()
                    .id_salt("what a report says")
                    .max_height(room)
                    .show(ui, |ui| offer.show(ui, t, sends, room, &recorder));
                offer.answers(ui, t, sends)
            });
        let answer = if shown.should_close() {
            Some(Answer::NotNow)
        } else {
            shown.inner
        };
        match answer {
            None => self.offers.showing = Some(offer),
            Some(Answer::NotNow) => self.offers.put_away(offer),
            Some(Answer::Send) => self.offers.send(offer),
        }
    }
}

impl Offer {
    /// What happened, what a report of it says and what goes with it.
    fn show(&mut self, ui: &mut Ui, t: Tokens, sends: bool, room: f32, recorder: &Recorder) {
        ui.set_width(ui.available_width());
        let fault = self.caught.report.fault.clone();
        let title = title(fault.what, self.when);
        ui.label(RichText::new(title).font(theme::bold(16.0)).color(t.ink));
        if !fault.message.is_empty() {
            let said: String = fault.message.chars().take(200).collect();
            let said = RichText::new(said).font(FontId::monospace(11.5));
            ui.label(said.color(t.ink_dim));
        }
        if self.is_told() {
            self.field(ui, t, recorder);
        }
        ui.label(RichText::new(ways(sends)).color(t.ink));
        ui.label(RichText::new(about(fault.what)).color(t.ink_dim));
        ui.add_space(2.0);

        let name = if self.is_open {
            tr("Hide it", "Esconder")
        } else {
            tr("See exactly what goes", "Ver exatamente o que vai")
        };
        if theme::button(ui, icon::INFO, name, t.ink).clicked() {
            self.is_open = !self.is_open;
        }
        if self.is_open {
            self.letter(ui, t, (room * 0.5).clamp(120.0, 300.0));
        }
        ui.add_space(2.0);

        if !self.caught.with().is_empty() {
            let (name, what) = with_project();
            if tick(ui, &mut self.with_project, name, what) {
                self.read();
            }
        }
        if let Some(board) = self.board.clone() {
            let (name, what) = with_board();
            if tick(ui, &mut self.with_board, name, what) {
                self.read();
            }
            ui.horizontal(|ui| {
                ui.add_space(26.0);
                board_said(ui, t, &board);
            });
        }
        if let Some(shown) = self.picture.as_ref().map(|picture| picture.shown.clone()) {
            let (name, what) = with_picture();
            if tick(ui, &mut self.with_picture, name, what) {
                self.read();
            }
            let wide = (ui.available_width() - 26.0).clamp(80.0, 200.0);
            ui.horizontal(|ui| {
                ui.add_space(26.0);
                let image = egui::Image::new(&shown).max_width(wide).corner_radius(8);
                ui.add(image.alt_text(tr("The picture of the bench", "A foto da bancada")));
            });
        }
        if self.run.is_some() {
            let (name, what) = with_run();
            if tick(ui, &mut self.with_run, name, what) {
                self.read();
            }
        }
        if sends && !self.is_told() {
            let (name, what) = without_asking();
            tick(ui, &mut self.always, name, what);
        }
        ui.add_space(2.0);
    }

    /// Puts in the report what the person has written so far.
    fn tell(&mut self, recorder: &Recorder) {
        recorder.tell(&mut self.caught.report, self.saw.trim());
        self.read();
    }

    /// Where the person writes what they saw.
    fn field(&mut self, ui: &mut Ui, t: Tokens, recorder: &Recorder) {
        let frame = egui::Frame::new()
            .fill(t.inset)
            .corner_radius(8)
            .inner_margin(10);
        let shown = frame.show(ui, |ui| {
            let hint = RichText::new(what_you_saw()).color(t.ink_faint);
            let field = TextEdit::multiline(&mut self.saw)
                .id_salt("what a person saw")
                .hint_text(hint)
                .char_limit(SAW)
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO);
            ui.add(field)
        });
        let edit = shown.inner;
        let name = what_you_saw();
        edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
        if self.is_new {
            edit.request_focus();
        }
        if edit.has_focus() {
            let ring = Stroke::new(2.0, t.accent);
            ui.painter()
                .rect_stroke(shown.response.rect, 8.0, ring, StrokeKind::Inside);
        }
        if edit.changed() {
            self.said = None;
            self.tell(recorder);
        }
    }

    /// Whether the person is to write something first: a report with neither
    /// a fault, nor a word of theirs, nor what a board did says nothing.
    fn is_empty(&self) -> bool {
        self.is_told() && self.caught.report.saw.is_empty() && !self.with_board
    }

    /// What would go, to the letter.
    fn letter(&self, ui: &mut Ui, t: Tokens, tall: f32) {
        let font = FontId::monospace(11.0);
        let row = ui.fonts_mut(|fonts| fonts.row_height(&font));
        egui::Frame::new()
            .fill(t.inset)
            .corner_radius(8)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ScrollArea::both()
                    .id_salt("the report itself")
                    .max_height(tall)
                    .auto_shrink([false, true])
                    .show_rows(ui, row, self.lines.len(), |ui, shown| {
                        for line in self.lines.get(shown).unwrap_or_default() {
                            let line = RichText::new(line).font(font.clone()).color(t.ink);
                            ui.add(egui::Label::new(line).extend());
                        }
                    });
            });
    }

    /// The buttons, and what was just said.
    fn answers(&mut self, ui: &mut Ui, t: Tokens, sends: bool) -> Option<Answer> {
        ui.horizontal_wrapped(|ui| {
            let copy = theme::button_with(ui, tr("Copy", "Copiar"), t.ink, |painter, at, ink| {
                // Two sheets, one over the other.
                let line = Stroke::new(1.3, ink);
                let sheet = |by: f32| Rect::from_center_size(at + Vec2::splat(by), vec2(8.0, 8.0));
                let under = sheet(-2.0);
                let corner = [
                    under.right_top() + vec2(0.0, 1.0),
                    under.right_top(),
                    under.left_top(),
                    under.left_bottom(),
                    under.left_bottom() + vec2(1.0, 0.0),
                ];
                painter.add(Shape::line(corner.to_vec(), line));
                painter.rect_stroke(sheet(2.0), 1.5, line, StrokeKind::Middle);
            });
            if copy.clicked() {
                ui.ctx().copy_text(self.lines.join("\n"));
                self.said = Some(tr("Copied.", "Copiado."));
            }
            let issue = tr("Open an issue", "Abrir uma issue");
            if theme::button(ui, icon::SHARE, issue, t.ink).clicked() {
                let address = self.caught.report.issue();
                ui.ctx().open_url(OpenUrl::new_tab(address));
            }
        });
        let said = self.said.unwrap_or(issues_are_public());
        ui.label(RichText::new(said).small().color(t.ink_dim));
        let size = vec2(ui.available_width(), 32.0);
        let is_new = std::mem::take(&mut self.is_new);
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            let sent = sends && theme::main_button(ui, icon::NEXT, tr("Send", "Enviar")).clicked();
            let not_now = tr("Not now", "Agora não");
            let not_now = theme::button(ui, icon::CLOSE, not_now, t.ink);
            if is_new && !self.is_told() {
                not_now.request_focus();
            }
            if sent && self.is_empty() {
                self.said = Some(tr(
                    "Write what went wrong first.",
                    "Escreva antes o que deu errado.",
                ));
                None
            } else if sent {
                Some(Answer::Send)
            } else {
                not_now.clicked().then_some(Answer::NotNow)
            }
        })
        .inner
    }
}

/// What a real board did, as it would go.
fn board_said(ui: &mut Ui, t: Tokens, text: &str) {
    egui::Frame::new()
        .fill(t.inset)
        .corner_radius(8)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical()
                .id_salt("what a real board did")
                .max_height(110.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let text = RichText::new(text).font(FontId::monospace(11.0));
                    ui.add(egui::Label::new(text.color(t.ink_dim)).wrap());
                });
        });
}

/// Something to tick, and what it means under it. Whether it was changed.
pub(crate) fn tick(ui: &mut Ui, on: &mut bool, name: &str, what: &str) -> bool {
    let t = theme::of(ui);
    let wide = ui.available_width();
    let write = |text: &str, font, ink| {
        let text = text.to_owned();
        ui.painter().layout(text, font, ink, wide - 26.0)
    };
    let title = write(name, theme::medium(13.0), t.ink);
    let under = write(what, theme::regular(11.5), t.ink_dim);
    let down = title.size().y + 2.0;
    let size = vec2(wide, down + under.size().y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
    }
    let square = Rect::from_min_size(rect.min + vec2(1.0, 0.0), Vec2::splat(16.0));
    let (fill, edge) = match (*on, response.hovered()) {
        (true, _) => (t.accent, t.accent),
        (false, true) => (t.raised, t.ink_dim),
        (false, false) => (t.inset, t.ink_faint),
    };
    let edge = Stroke::new(1.0, edge);
    ui.painter()
        .rect(square, 4.0, fill, edge, StrokeKind::Inside);
    if *on {
        let ink = if t.dark { t.deep } else { Color32::WHITE };
        let mark = [vec2(4.0, 8.4), vec2(7.0, 11.2), vec2(12.0, 5.2)];
        let mark = mark.map(|at| square.min + at).to_vec();
        ui.painter().add(Shape::line(mark, Stroke::new(1.8, ink)));
    }
    if response.has_focus() {
        let ring = Stroke::new(2.0, t.accent);
        ui.painter()
            .rect_stroke(square.expand(3.0), 6.0, ring, StrokeKind::Inside);
    }
    let left = rect.min + vec2(26.0, 0.0);
    ui.painter().galley(left, title, t.ink);
    ui.painter()
        .galley(left + vec2(0.0, down), under, t.ink_dim);
    let is_on = *on;
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, is_on, name));
    response.clicked()
}

/// What carries a report away: a thread on a desktop, `fetch` on a page.
#[cfg(not(test))]
mod line {
    use std::sync::{Arc, Mutex};

    use eframe::egui::Context;
    use protobench_report::{Line, Outcome, Parcel};

    #[derive(Clone)]
    struct Away {
        ctx: Context,
        outcome: Arc<Mutex<Option<Outcome>>>,
    }

    pub(super) fn new(ctx: &Context) -> Box<dyn Line> {
        Box::new(Away {
            ctx: ctx.clone(),
            outcome: Arc::default(),
        })
    }

    /// Tells what came of a parcel when it is let go of, so that something is
    /// told even if whatever carries it breaks, or never starts.
    struct Telling {
        away: Away,
        came: Outcome,
    }

    impl Telling {
        fn that(mut self, came: Outcome) {
            self.came = came;
        }
    }

    impl Drop for Telling {
        fn drop(&mut self) {
            if let Ok(mut outcome) = self.away.outcome.lock() {
                *outcome = Some(self.came);
            }
            // The window may be asleep, with nothing moving on it.
            self.away.ctx.request_repaint();
        }
    }

    impl Line for Away {
        fn send(&mut self, parcel: Parcel) {
            let telling = Telling {
                away: self.clone(),
                came: Outcome::Offline,
            };
            #[cfg(not(target_arch = "wasm32"))]
            {
                let carry = move || {
                    let kind = "application/x-sentry-envelope";
                    let status = protobench_publish::native::post(&parcel.url, kind, &parcel.body);
                    telling.that(status.map_or(Outcome::Offline, Outcome::Answered));
                };
                // A system with no thread to give lets go of it at once.
                let _ = std::thread::Builder::new().spawn(carry);
            }
            #[cfg(target_arch = "wasm32")]
            wasm_bindgen_futures::spawn_local(async move {
                let status = super::web::post(&parcel).await;
                telling.that(status.map_or(Outcome::Offline, Outcome::Answered));
            });
        }

        fn take(&mut self) -> Option<Outcome> {
            self.outcome.lock().ok()?.take()
        }
    }
}

/// A test sends nothing: one that wants to see what would go has a line of
/// its own.
#[cfg(test)]
mod line {
    use eframe::egui::Context;
    use protobench_report::{Line, fake::Pretend};

    pub(super) fn new(_: &Context) -> Box<dyn Line> {
        Box::new(Pretend::default())
    }
}

#[cfg(all(target_arch = "wasm32", not(test)))]
mod web {
    use eframe::wasm_bindgen::{JsCast, JsValue};
    use protobench_report::Parcel;
    use wasm_bindgen_futures::JsFuture;

    /// Posts it with nothing that says who or where the person is, and
    /// answers the status.
    pub(super) async fn post(parcel: &Parcel) -> Result<u16, JsValue> {
        let headers = web_sys::Headers::new()?;
        // A browser asks no leave before it sends this kind.
        headers.set("Content-Type", "text/plain;charset=UTF-8")?;
        let init = web_sys::RequestInit::new();
        init.set_method("POST");
        init.set_headers(headers.as_ref());
        init.set_credentials(web_sys::RequestCredentials::Omit);
        init.set_referrer_policy(web_sys::ReferrerPolicy::NoReferrer);
        init.set_body(&web_sys::js_sys::Uint8Array::from(parcel.body.as_slice()));
        let asked = web_sys::Request::new_with_str_and_init(&parcel.url, &init)?;
        let window = web_sys::window().ok_or("there is no window")?;
        let answer = JsFuture::from(window.fetch_with_request(&asked)).await?;
        Ok(answer.dyn_into::<web_sys::Response>()?.status())
    }
}

#[cfg(test)]
pub(crate) mod tests;
