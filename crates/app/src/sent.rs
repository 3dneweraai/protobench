//! A project sent by a link, `…/?from=https://host/shared/<key>/<name>`.
//!
//! That is what `show` of a hosted `protobench mcp` answers: the address of a
//! project an assistant built, as one text (`crate::Bundle`). The page asks
//! for it, puts it on the bench as a visit, and goes on asking while it is
//! only looked at, so the bench follows what the assistant builds next.
//!
//! Anyone writes a link, so what comes by one is taken for what it is: data
//! that is built as any project is, and nothing of the person's. It is asked
//! for with nothing that says who asks. It is in no repository, whatever it
//! says of itself, and goes to none until something is built on it. And what
//! the page kept from last time stays kept, as with a link to a project on
//! GitHub.

use protobench_project::Project;

use crate::{Bundle, app::App, code::source_name, text::tr, visit::is_as_it_came};

/// What it adds to the window: the address is asked, and asked again.
#[cfg(target_arch = "wasm32")]
pub(crate) const FEATURE: crate::feature::Feature =
    crate::feature::Feature::new("sent").each_frame(App::sent_frame);

/// How long an address may be, in bytes.
const LONGEST: usize = 2048;
/// How long the text of a project may be, in bytes. A hosted server keeps
/// 2 MB for all the projects of a session.
#[cfg(target_arch = "wasm32")]
const LARGEST: usize = 4 << 20;
/// How long it waits to ask again, in seconds, while the project is followed.
const PACE: f64 = 3.0;
/// How long an answer is waited for before another is asked for.
const SLOW: f64 = 30.0;
/// How many times in a row nothing comes before it stops asking. Each time
/// it waits twice as long, up to eight times.
const PATIENCE: u32 = 8;
/// How long what a link has to say stays, in seconds: it is said when the
/// page opens, and the person may not be looking yet.
const LONG: f64 = 12.0;

/// A link whose address is not one the page asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Unfit;

/// The address a link asks the page to open a project from, read from the
/// query of the page's own: `?from=https://…`. `None` when the query has
/// none.
///
/// It may be any place that speaks `https`, or this computer over `http`:
/// what is there is only read, with nothing that says who asks, and is
/// built as any project is. Anything else is refused: another scheme, a
/// name and password, a host that is no name, an address that is not plain.
pub(crate) fn address(query: &str) -> Option<Result<String, Unfit>> {
    let query = query.strip_prefix('?').unwrap_or(query);
    let mut pairs = query.split('&');
    let value = pairs.find_map(|pair| pair.strip_prefix("from="))?;
    let plain = plain(value).filter(|address| is_fit(address));
    Some(plain.ok_or(Unfit))
}

/// What was written with `%` in a query, as it is. Nothing when that is no
/// text.
fn plain(value: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(value.len());
    let mut rest = value.bytes();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let high = char::from(rest.next()?).to_digit(16)?;
            let low = char::from(rest.next()?).to_digit(16)?;
            bytes.push(u8::try_from(high * 16 + low).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes).ok()
}

/// Whether the page may ask an address for a project.
fn is_fit(address: &str) -> bool {
    // A browser takes `\` for `/`, and drops what does not show.
    let is_plain = |c: char| c.is_ascii_graphic() && !"\\\"<>`{}|^".contains(c);
    if address.len() > LONGEST || !address.chars().all(is_plain) {
        return false;
    }
    let (is_safe, rest) = match (
        address.strip_prefix("https://"),
        address.strip_prefix("http://"),
    ) {
        (Some(rest), _) => (true, rest),
        (None, Some(rest)) => (false, rest),
        (None, None) => return false,
    };
    // Nothing after a `#` is ever asked for: a link that has one means
    // something else by it.
    if rest.contains('#') {
        return false;
    }
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let place = &rest[..end];
    // The port is after the last `:`, unless that is inside of `[::1]`.
    let (host, port) = match place.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, port),
        _ => (place, ""),
    };
    if port.len() > 5 || !port.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    if place.ends_with(':') {
        return false;
    }
    let is_here = ["localhost", "127.0.0.1", "[::1]"]
        .iter()
        .any(|here| host.eq_ignore_ascii_case(here));
    // A name, or numbers with dots: letters, digits, `-` and `.`, none of
    // the last two at an end or twice in a row.
    let is_name = !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            let fits = |c: char| c.is_ascii_alphanumeric() || c == '-';
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(fits)
        });
    is_here || is_safe && is_name
}

/// What an address answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    /// The text of a project.
    Came(String),
    /// Nothing is there: the session it was of ended, or there never was
    /// one.
    Gone,
    /// It did not answer, or not with a text the page reads.
    Silent,
}

/// What comes of an answer.
#[derive(Debug)]
enum Took {
    Nothing,
    /// A project to put on the bench, and whether it is the first.
    Project(Box<Bundle>, bool),
    /// Something to say, and nothing more is asked.
    Trouble(Trouble),
}

/// Why a link shows nothing, or nothing more.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Trouble {
    /// What came first does not open, and why.
    NoProject(String),
    /// Nothing was there when it was first asked.
    NeverThere,
    /// The session ended while the project was followed.
    Ended,
    /// The address did not answer the first time.
    NoAnswer,
    /// It stopped answering while the project was followed.
    Lost,
}

impl Trouble {
    fn say(&self) -> String {
        match self {
            Self::NoProject(why) => {
                let no = tr(
                    "What is at this link does not open:",
                    "O que está neste link não abre:",
                );
                format!("{no} {why}.")
            }
            Self::NeverThere => tr(
                "Nothing is at this link any more: the session it came from ended.",
                "Não há mais nada neste link: a sessão de onde ele veio terminou.",
            )
            .to_owned(),
            Self::Ended => tr(
                "The session this project came from ended. It stays here as it was last built.",
                "A sessão de onde este projeto veio terminou. Ele fica aqui como foi montado \
                 por último.",
            )
            .to_owned(),
            Self::NoAnswer => tr(
                "The project of this link did not come: its address does not answer.",
                "O projeto deste link não veio: o endereço não responde.",
            )
            .to_owned(),
            Self::Lost => tr(
                "The address of this project stopped answering. It stays here as it was last \
                 built.",
                "O endereço deste projeto parou de responder. Ele fica aqui como foi montado \
                 por último.",
            )
            .to_owned(),
        }
    }
}

/// What the window knows of the project a link sent.
#[derive(Debug, Default)]
pub(crate) struct Sent {
    /// Where it is asked for, while it is.
    from: Option<String>,
    /// The text that came last. The same again is nothing new.
    text: Option<String>,
    /// The project that came last, as it came. While that is what is on the
    /// bench, with nothing built on it, what is built next follows.
    project: Option<Project>,
    /// Since when an answer is waited for, in the time of the window.
    asked: Option<f64>,
    /// When to ask next.
    next: f64,
    /// How many times in a row nothing came.
    silent: u32,
    /// What the address answered since the last frame.
    #[cfg(target_arch = "wasm32")]
    inbox: std::rc::Rc<std::cell::RefCell<Option<Answer>>>,
}

impl Sent {
    /// The address to ask now, if it is time to: `is_seen` is whether the
    /// page is, and `follows` whether the bench still shows what came.
    fn wants(&mut self, now: f64, is_seen: bool, follows: bool) -> Option<String> {
        if self.project.is_some() && !follows {
            // Something was built on it, or something else is on the bench:
            // what is there is the person's, and stays as they left it.
            self.from = None;
        }
        let is_waited_for = self.asked.is_some_and(|since| now - since < SLOW);
        if !is_seen || is_waited_for || now < self.next {
            return None;
        }
        let from = self.from.clone()?;
        self.asked = Some(now);
        self.next = now + PACE * f64::from(1_u32 << self.silent.min(3));
        Some(from)
    }

    /// Takes what the address answered.
    fn takes(&mut self, answer: Answer, follows: bool) -> Took {
        self.asked = None;
        let is_first = self.project.is_none();
        if self.from.is_none() || !(is_first || follows) {
            self.from = None;
            return Took::Nothing;
        }
        match answer {
            Answer::Came(text) => {
                self.silent = 0;
                if self.text.as_ref() == Some(&text) {
                    return Took::Nothing;
                }
                // One that cannot be built changes nothing.
                let read = Bundle::read(&text).and_then(|bundle| {
                    bundle.opened.build()?;
                    Ok(bundle)
                });
                self.text = Some(text);
                match read {
                    Ok(bundle) => Took::Project(Box::new(bundle), is_first),
                    Err(why) if is_first => self.ends(Trouble::NoProject(why)),
                    // The next thing that is built may open.
                    Err(_) => Took::Nothing,
                }
            }
            Answer::Gone if is_first => self.ends(Trouble::NeverThere),
            Answer::Gone => self.ends(Trouble::Ended),
            Answer::Silent if is_first => self.ends(Trouble::NoAnswer),
            Answer::Silent => {
                self.silent += 1;
                if self.silent >= PATIENCE {
                    return self.ends(Trouble::Lost);
                }
                Took::Nothing
            }
        }
    }

    fn ends(&mut self, trouble: Trouble) -> Took {
        self.from = None;
        Took::Trouble(trouble)
    }
}

impl App {
    /// Asks for the project a link sent, or says that the link names no
    /// address the page asks.
    pub(crate) fn open_sent(&mut self, link: Result<String, Unfit>) {
        let text = match link {
            Ok(from) => {
                *self.states.get_mut::<Sent>() = Sent {
                    from: Some(from),
                    ..Sent::default()
                };
                tr(
                    "Opening the project of the link…",
                    "Abrindo o projeto do link…",
                )
            }
            Err(Unfit) => tr(
                "This link has no address the page can ask for a project. One that has ends \
                 in ?from=https://…",
                "Este link não tem um endereço de onde a página possa pedir um projeto. Um \
                 que tem termina em ?from=https://…",
            ),
        };
        self.tell_for(text, LONG);
    }

    /// Whether the bench still shows what the link sent, with nothing built
    /// on it.
    fn follows_sent(&self) -> bool {
        let sent = self.states.get::<Sent>().project.as_ref();
        self.visit.here && is_as_it_came(sent, &self.sim.opened.project)
    }

    /// The address to ask now, if it is time to.
    pub(crate) fn sent_wants(&mut self, is_seen: bool) -> Option<String> {
        let (now, follows) = (self.now, self.follows_sent());
        self.states.get_mut::<Sent>().wants(now, is_seen, follows)
    }

    /// Whether a project that was sent is still asked for.
    pub(crate) fn is_asking_sent(&self) -> bool {
        self.states.get::<Sent>().from.is_some()
    }

    /// Takes what the address answered: a project goes on the bench, and
    /// what cannot be shown is said.
    pub(crate) fn sent_answer(&mut self, answer: Answer) {
        let follows = self.follows_sent();
        match self.states.get_mut::<Sent>().takes(answer, follows) {
            Took::Nothing => {}
            Took::Project(bundle, is_first) => self.put_sent(*bundle, is_first),
            Took::Trouble(trouble) => self.tell_for(&trouble.say(), LONG),
        }
    }

    /// Puts on the bench a project that a link sent. It is only looked at: it
    /// does not take the place of what the page kept, and it is nobody's to
    /// send to GitHub until something is built on it.
    fn put_sent(&mut self, bundle: Bundle, is_first: bool) {
        // What a link shows follows what is built elsewhere: a run that is in
        // it is not done again.
        let Bundle {
            mut opened, code, ..
        } = bundle;
        // Whatever it says of itself, it came from no repository: named
        // after one of the person's, the next change would be written there.
        opened.project.repository = None;
        opened.project.apart = false;
        let source = code.map(|code| {
            let named = opened.project.source.clone();
            let name = named.unwrap_or_else(|| source_name(&opened.project.firmware));
            (name, code)
        });
        self.github.shown(&opened.project, &opened.program, source);
        self.states.get_mut::<Sent>().project = Some(opened.project.clone());
        self.visit.linked = Some(opened.project.clone());
        let name = opened.project.name.clone();
        if is_first {
            self.asked = None;
            self.projects.open = false;
            self.group.choosing = false;
            self.leave_version();
            self.versions_turn();
        }
        self.exchange(opened);
        self.keep();
        if is_first {
            self.see_all();
            let opened = tr("Opened by the link:", "Aberto pelo link:");
            self.tell(&format!("{opened} {name}."));
            #[cfg(target_arch = "wasm32")]
            page::forget_address();
        } else {
            // Whoever is looking sees it change, and is told what changed it.
            let again = tr("Built again:", "Montado de novo:");
            self.tell(&format!("{again} {name}."));
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod page {
    use std::time::Duration;

    use eframe::{
        egui::Context,
        wasm_bindgen::{JsCast, JsValue},
    };
    use wasm_bindgen_futures::JsFuture;

    use super::{Answer, LARGEST, PACE, Sent};
    use crate::app::App;

    /// Asks an address for the text of a project: with nothing that says who
    /// asks, and asking each time whether what the browser has of it is
    /// still so.
    async fn fetch(from: String) -> Answer {
        let init = web_sys::RequestInit::new();
        init.set_method("GET");
        init.set_cache(web_sys::RequestCache::NoCache);
        init.set_credentials(web_sys::RequestCredentials::Omit);
        let asked = web_sys::Request::new_with_str_and_init(&from, &init);
        let (Ok(asked), Some(window)) = (asked, web_sys::window()) else {
            return Answer::Silent;
        };
        let Ok(answer) = JsFuture::from(window.fetch_with_request(&asked)).await else {
            return Answer::Silent;
        };
        let Ok(answer) = answer.dyn_into::<web_sys::Response>() else {
            return Answer::Silent;
        };
        match answer.status() {
            200 => {}
            404 | 410 => return Answer::Gone,
            _ => return Answer::Silent,
        }
        let Ok(text) = answer.text() else {
            return Answer::Silent;
        };
        let text = JsFuture::from(text).await.ok();
        let text = text.and_then(|text| text.as_string());
        match text {
            Some(text) if text.len() <= LARGEST => Answer::Came(text),
            _ => Answer::Silent,
        }
    }

    /// Whether the page is seen: one in a tab behind another is not.
    fn is_seen() -> bool {
        let page = web_sys::window().and_then(|window| window.document());
        page.is_some_and(|page| !page.hidden())
    }

    /// Takes the link out of the address of the page. Whoever has it reads
    /// the projects of a session, so it is not left where an address is
    /// copied from to be sent on. And what is on the bench no longer depends
    /// on it.
    pub(super) fn forget_address() {
        let Some(window) = web_sys::window() else {
            return;
        };
        let (Ok(path), Ok(history)) = (window.location().pathname(), window.history()) else {
            return;
        };
        let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&path));
    }

    impl App {
        /// Between two pictures: what the address answered is taken, and it
        /// is asked again when it is time.
        pub(crate) fn sent_frame(&mut self, ctx: &Context) {
            let came = self.states.get::<Sent>().inbox.borrow_mut().take();
            if let Some(answer) = came {
                self.sent_answer(answer);
            }
            if let Some(from) = self.sent_wants(is_seen()) {
                let inbox = self.states.get::<Sent>().inbox.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let answer = fetch(from).await;
                    *inbox.borrow_mut() = Some(answer);
                    // The window may be asleep, with nothing moving on it.
                    ctx.request_repaint();
                });
            }
            if self.is_asking_sent() {
                // Nothing may be moving in the window, and time still has to
                // pass.
                ctx.request_repaint_after(Duration::from_secs_f64(PACE / 3.0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, vec2};
    use egui_kittest::Harness;
    use protobench_project::Kind;

    use super::*;
    use crate::{
        EXAMPLES,
        app::tests::{picture, window},
        sharing::tests::{github, shows},
    };

    const CODE: &str = "int main(void) { for (;;) {} }";

    /// What a server answers for one of the examples, under another name.
    fn text_of(firmware: &str, name: &str, change: impl FnOnce(&mut serde_json::Value)) -> String {
        let example = EXAMPLES.iter().find(|e| e.firmware == firmware).unwrap();
        let mut project: serde_json::Value = serde_json::from_str(example.project).unwrap();
        project["name"] = name.into();
        change(&mut project);
        Bundle::write(&project.to_string(), example.hex, Some(CODE)).unwrap()
    }

    fn from(query: &str) -> Option<Result<String, Unfit>> {
        address(query)
    }

    #[test]
    fn a_link_names_the_address_its_project_is_asked_of() {
        let at = "https://protobench-mcp.3dneweraai.com/shared/5f0c9a/first-light";
        assert_eq!(from(&format!("?from={at}")), Some(Ok(at.to_owned())));
        // With no `?`, among other things, and written as a query writes it.
        assert_eq!(from(&format!("from={at}")), Some(Ok(at.to_owned())));
        assert_eq!(
            from(&format!("?lang=pt&from={at}&x=1")),
            Some(Ok(at.to_owned()))
        );
        let written = "https%3A%2F%2Fprotobench-mcp.3dneweraai.com%2Fshared%2F5f0c9a%2Ffirst-light";
        assert_eq!(from(&format!("?from={written}")), Some(Ok(at.to_owned())));
        // This computer, which a server run by hand is on, needs no `https`.
        for here in [
            "http://127.0.0.1:8787/shared/5f0c/lamp",
            "http://localhost:8787/shared/5f0c/lamp",
            "http://LOCALHOST/shared/5f0c/lamp",
            "http://[::1]:8787/shared/5f0c/lamp",
            "https://[::1]:8787/shared/5f0c/lamp",
            "https://example.org",
            "https://example.org:8443/a?b=c",
        ] {
            assert_eq!(
                from(&format!("?from={here}")),
                Some(Ok(here.to_owned())),
                "{here}"
            );
        }
        // A link with none asks for nothing.
        assert_eq!(from(""), None);
        assert_eq!(from("?open=ada/dimmer"), None);
        assert_eq!(from("?fromage=https://example.org/x"), None);
    }

    #[test]
    fn an_address_the_page_must_not_ask_is_refused() {
        for bad in [
            "",
            "lamp",
            "/shared/5f0c/lamp",
            "//example.org/shared/5f0c/lamp",
            // Not this computer, and nothing says it is who it says.
            "http://example.org/shared/5f0c/lamp",
            "http://192.168.0.10:8787/shared/5f0c/lamp",
            "http://127.0.0.1.example.org/shared/5f0c/lamp",
            "http://localhost.example.org/shared/5f0c/lamp",
            "http://127.1/shared/5f0c/lamp",
            "http://0.0.0.0/shared/5f0c/lamp",
            // What is no address of the web.
            "javascript:alert(1)",
            "data:application/json,{}",
            "file:///etc/passwd",
            "blob:https://example.org/1",
            "ftp://example.org/lamp",
            "HTTPS://example.org/lamp",
            "https:/example.org/lamp",
            "https:example.org/lamp",
            // A name and a password, or what a browser reads as one.
            "https://ada:secret@example.org/lamp",
            "https://example.org@other.example/lamp",
            "https://example.org%40other.example/lamp",
            "https://example.org\\@other.example/lamp",
            "https://example.org%5C@other.example/lamp",
            // A host that is no name.
            "https://",
            "https:///lamp",
            "https://:8787/lamp",
            "https://example..org/lamp",
            "https://-example.org/lamp",
            "https://example.org-/lamp",
            "https://example.org./lamp",
            "https://exa_mple.org/lamp",
            "https://example.org:/lamp",
            "https://example.org:port/lamp",
            "https://example.org:123456/lamp",
            "https://[::1/lamp",
            "https://[2001:db8::1]/lamp",
            // What does not show, a part that is never asked for, what is
            // no text.
            "https://example.org/a b",
            "https://example.org/a%20b",
            "https://example.org/a%0Ab",
            "https://example.org/a%00b",
            "https://example.org/lamp#x",
            "https://example.org/%ff",
            "https://example.org/%zz",
            "https://example.org/%4",
            "https://example.org/é",
        ] {
            assert_eq!(from(&format!("?from={bad}")), Some(Err(Unfit)), "{bad:?}");
        }
        let long = format!("https://example.org/{}", "a".repeat(LONGEST));
        assert_eq!(from(&format!("?from={long}")), Some(Err(Unfit)));
    }

    fn asking() -> Sent {
        Sent {
            from: Some("https://example.org/shared/5f0c/lamp".to_owned()),
            ..Sent::default()
        }
    }

    /// What comes of a text that the address answered.
    fn takes(sent: &mut Sent, text: &str) -> Took {
        let follows = sent.project.is_some();
        sent.takes(Answer::Came(text.to_owned()), follows)
    }

    /// A project came and is on the bench: whether it is the first.
    fn comes(sent: &mut Sent, text: &str) -> bool {
        let took = takes(sent, text);
        let Took::Project(bundle, is_first) = took else {
            panic!("no project came: {took:?}");
        };
        sent.project = Some(bundle.opened.project);
        is_first
    }

    #[test]
    fn what_was_sent_is_asked_for_again_while_it_is_seen_and_only_looked_at() {
        let mut sent = asking();
        let at = sent.from.clone();
        // Not behind another tab, and one answer at a time.
        assert_eq!(sent.wants(0.0, false, false), None);
        assert_eq!(sent.wants(0.0, true, false), at);
        assert_eq!(sent.wants(1.0, true, false), None);
        assert_eq!(sent.wants(10.0, true, false), None);
        let lamp = text_of("blink.hex", "Lamp", |_| {});
        assert!(comes(&mut sent, &lamp));
        // A little later, and then again.
        assert_eq!(sent.wants(1.0, true, true), None);
        assert_eq!(sent.wants(PACE, true, true), at);
        // The same again is nothing new.
        assert!(matches!(
            sent.takes(Answer::Came(lamp.clone()), true),
            Took::Nothing
        ));
        assert_eq!(sent.wants(PACE + 1.0, true, true), None);
        assert_eq!(sent.wants(2.0 * PACE, true, true), at);
        // What was built next is not the first.
        let brighter = text_of("blink.hex", "Brighter lamp", |_| {});
        assert!(!comes(&mut sent, &brighter));
        // An answer that never comes is not waited for forever.
        assert_eq!(sent.wants(3.0 * PACE, true, true), at);
        assert_eq!(sent.wants(3.0 * PACE + SLOW - 1.0, true, true), None);
        assert_eq!(sent.wants(3.0 * PACE + SLOW, true, true), at);
        // Built on, it is the person's: nothing more is asked, and what
        // comes late changes nothing.
        assert_eq!(sent.wants(1000.0, true, false), None);
        assert_eq!(sent.from, None);
        assert!(matches!(
            sent.takes(Answer::Came(lamp), false),
            Took::Nothing
        ));
        assert_eq!(sent.wants(2000.0, true, true), None);
    }

    fn trouble(took: Took) -> Trouble {
        match took {
            Took::Trouble(trouble) => trouble,
            other => panic!("nothing was said: {other:?}"),
        }
    }

    #[test]
    fn a_link_that_shows_nothing_says_why_and_asks_no_more() {
        // The session ended, or the address is of nothing.
        let mut sent = asking();
        assert_eq!(
            trouble(sent.takes(Answer::Gone, false)),
            Trouble::NeverThere
        );
        assert_eq!(sent.wants(100.0, true, false), None);
        // Nothing answers there.
        let mut sent = asking();
        assert_eq!(
            trouble(sent.takes(Answer::Silent, false)),
            Trouble::NoAnswer
        );
        assert_eq!(sent.wants(100.0, true, false), None);
        // What answers is no project, or one newer than this reads, or one
        // that cannot be built.
        let lamp = text_of("blink.hex", "Lamp", |_| {});
        let mut newer: serde_json::Value = serde_json::from_str(&lamp).unwrap();
        newer["format"] = 2.into();
        let broken = text_of("blink.hex", "Lamp", |project| {
            project["parts"][0]["legs"][0] = "zz99".into();
        });
        for bad in ["<html>not found</html>", "{}", &newer.to_string(), &broken] {
            let mut sent = asking();
            let said = trouble(takes(&mut sent, bad));
            assert!(matches!(said, Trouble::NoProject(_)), "{bad}: {said:?}");
            assert_eq!(sent.wants(100.0, true, false), None, "{bad}");
        }
        for said in [
            Trouble::NoProject("why".to_owned()),
            Trouble::NeverThere,
            Trouble::Ended,
            Trouble::NoAnswer,
            Trouble::Lost,
        ] {
            assert!(said.say().ends_with('.'), "{said:?}");
        }
    }

    #[test]
    fn what_is_followed_stays_when_its_address_ends_or_stops_answering() {
        let lamp = text_of("blink.hex", "Lamp", |_| {});
        // The session ended: that is said once, and it is asked no more.
        let mut sent = asking();
        comes(&mut sent, &lamp);
        assert_eq!(trouble(sent.takes(Answer::Gone, true)), Trouble::Ended);
        assert_eq!(sent.wants(100.0, true, true), None);
        assert!(sent.project.is_some());

        // What does not open in the middle of it changes nothing: the next
        // thing built may.
        let mut sent = asking();
        comes(&mut sent, &lamp);
        assert!(matches!(takes(&mut sent, "{"), Took::Nothing));
        assert!(sent.from.is_some());
        assert!(!comes(&mut sent, &lamp));

        // An address that does not answer is asked less and less, and then
        // no more.
        let mut now = 0.0;
        let mut waits = Vec::new();
        loop {
            let before = now;
            while sent.wants(now, true, true).is_none() {
                now += 0.5;
                assert!(now < 1000.0, "it is never asked again");
            }
            waits.push(now - before);
            match sent.takes(Answer::Silent, true) {
                Took::Nothing => {}
                other => {
                    assert_eq!(trouble(other), Trouble::Lost);
                    break;
                }
            }
        }
        assert_eq!(waits.len(), PATIENCE as usize);
        assert!(waits.windows(2).all(|pair| pair[0] <= pair[1]), "{waits:?}");
        assert!(waits[waits.len() - 1] >= 8.0 * PACE, "{waits:?}");
        assert_eq!(sent.wants(now + 1000.0, true, true), None);
        // An answer in between and it is patient again.
        let mut sent = asking();
        comes(&mut sent, &lamp);
        for _ in 0..PATIENCE - 1 {
            assert!(matches!(sent.takes(Answer::Silent, true), Took::Nothing));
        }
        assert!(matches!(takes(&mut sent, &lamp), Took::Nothing));
        assert!(matches!(sent.takes(Answer::Silent, true), Took::Nothing));
        assert!(sent.from.is_some());
    }

    type Window = Harness<'static, App>;

    /// Asks as the page does, when it is time to, and answers with what
    /// the server has.
    fn answer(harness: &mut Window, answer: Answer) {
        let app = harness.state_mut();
        // The window tells the time again in each picture.
        app.now = app.now.max(app.states.get::<Sent>().next) + SLOW;
        assert!(app.sent_wants(true).is_some());
        app.sent_answer(answer);
        harness.run_steps(6);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_project_sent_by_a_link_is_shown_to_anyone_and_follows_what_is_built() {
        let gate = tr("Connect your GitHub", "Conecte seu GitHub");
        let build_on_it = tr("Connect to build", "Conectar para montar");
        for (size, theme, name) in [
            (vec2(1360.0, 860.0), egui::Theme::Dark, "sent-1360"),
            (vec2(1000.0, 700.0), egui::Theme::Light, "sent-1000"),
            (vec2(390.0, 760.0), egui::Theme::Dark, "sent-390"),
        ] {
            let mut harness = window(size, theme);
            harness.run_steps(4);
            harness.state_mut().github.disconnect();
            // On any computer it gets as far.
            harness.state_mut().sim.budget = f64::INFINITY;
            harness.run_steps(4);
            assert!(shows(&harness, gate), "{name}");
            let kept = crate::store::kept::project();

            // A link the page does not ask says so, and asks for nothing.
            harness.state_mut().open_sent(Err(Unfit));
            harness.run_steps(3);
            let said = harness.state().said.clone().unwrap().0;
            assert!(shows(&harness, &said) && shows(&harness, gate), "{name}");
            assert_eq!(harness.state_mut().sent_wants(true), None, "{name}");

            // One of a session that ended says so, and the page stays as it
            // would have opened.
            let at = "https://example.org/shared/5f0c/crossing".to_owned();
            harness.state_mut().open_sent(Ok(at.clone()));
            harness.run_steps(3);
            let said = harness.state().said.clone().unwrap().0;
            assert!(shows(&harness, &said), "{name}: {said}");
            answer(&mut harness, Answer::Gone);
            picture(&mut harness, &format!("{name}-ended.png"));
            let said = harness.state().said.clone().unwrap().0;
            assert_eq!(said, Trouble::NeverThere.say(), "{name}");
            assert!(shows(&harness, &said) && shows(&harness, gate), "{name}");
            assert!(!harness.state().is_asking_sent(), "{name}");
            assert_eq!(
                harness.state().sim.opened.project.name,
                "Blink with a button"
            );

            // One that answers shows its project to whoever has it: all of
            // it, running, with no account and nothing asked for one.
            harness.state_mut().open_sent(Ok(at));
            let crossing = text_of("crossing.hex", "Sent crossing", |project| {
                // Whatever it says of where it is kept.
                project["repository"] = "ada/blink".into();
            });
            answer(&mut harness, Answer::Came(crossing.clone()));
            harness.run_steps(10);
            picture(&mut harness, &format!("{name}.png"));
            let app = harness.state();
            assert_eq!(app.sim.opened.project.name, "Sent crossing");
            assert_eq!(app.sim.opened.project.repository, None, "{name}");
            assert_eq!(app.sim.error, None, "{name}");
            assert!(app.visit.here && app.is_asking_sent(), "{name}");
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let goes = app.flight.or(app.camera).unwrap();
            assert!(goes.is_at(&app.view_of_all(window)), "{name}: {goes:?}");
            assert!(shows(&harness, "Sent crossing"), "{name}");
            assert!(
                shows(&harness, build_on_it) && !shows(&harness, gate),
                "{name}"
            );
            // What it was made from came with it.
            let opened = &app.sim.opened;
            let source = app.github.source_of(&opened.project, &opened.program);
            assert_eq!(
                source.map(|(_, text)| text).as_deref(),
                Some(CODE),
                "{name}"
            );
            // And what the page kept is still what it keeps.
            assert_eq!(crate::store::kept::project(), kept, "{name}");

            // Playing with it is still looking, and the same again changes
            // nothing: it goes on running from where it was.
            let sensor = opened.project.parts.iter().position(|part| part.id == "R6");
            let dark = Kind::ours("light_sensor").with("light", 0.1);
            harness.state_mut().set(sensor.unwrap(), dark);
            harness.run_steps(20);
            let seconds = harness.state().sim.seconds();
            answer(&mut harness, Answer::Came(crossing));
            assert!(harness.state().sim.seconds() > seconds, "{name}");
            assert!(harness.state().is_asking_sent(), "{name}");

            // What the assistant builds next takes its place.
            let melody = text_of("melody.hex", "Sent melody", |_| {});
            answer(&mut harness, Answer::Came(melody));
            picture(&mut harness, &format!("{name}-next.png"));
            let app = harness.state();
            assert_eq!(app.sim.opened.project.name, "Sent melody");
            assert!(app.visit.here && app.is_asking_sent(), "{name}");
            assert!(shows(&harness, "Sent melody"), "{name}");
            let said = app.said.clone().unwrap().0;
            assert!(said.contains("Sent melody"), "{name}: {said}");
            assert_eq!(crate::store::kept::project(), kept, "{name}");

            // The session ends: what was built last stays, and that is said.
            answer(&mut harness, Answer::Gone);
            let app = harness.state();
            assert_eq!(app.said.clone().unwrap().0, Trouble::Ended.say(), "{name}");
            assert_eq!(app.sim.opened.project.name, "Sent melody");
            assert!(app.visit.here && !app.is_asking_sent(), "{name}");
            assert!(!shows(&harness, gate), "{name}");
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_a_link_sent_is_nobodys_until_something_is_built_on_it() {
        let mut harness = window(vec2(1360.0, 860.0), egui::Theme::Dark);
        harness.run_steps(4);
        let own = harness.state().sim.opened.project.clone();
        // It names a repository of the person who opens it.
        harness
            .state_mut()
            .open_sent(Ok("https://example.org/shared/5f0c/crossing".to_owned()));
        let crossing = text_of("crossing.hex", "Sent crossing", |project| {
            project["repository"] = "ada/blink".into();
            project["apart"] = true.into();
        });
        answer(&mut harness, Answer::Came(crossing));
        github().borrow_mut().asked.clear();
        // Long enough for a project of the person's to go by itself.
        let ctx = harness.ctx.clone();
        for _ in 0..8 {
            let app = harness.state_mut();
            app.now += crate::github::QUIET + 1.0;
            app.hear(&ctx);
        }
        harness.run_steps(2);
        picture(&mut harness, "sent-with-an-account.png");
        let app = harness.state();
        assert!(app.github.account.is_some());
        assert_eq!(app.sim.opened.project.name, "Sent crossing");
        assert_eq!(app.sim.opened.project.repository, None);
        assert!(!app.sim.opened.project.apart);
        assert!(app.visit.here && app.is_asking_sent());
        let asked = github().borrow().asked.clone();
        assert_eq!(
            asked,
            Vec::<String>::new(),
            "GitHub was asked for something"
        );
        assert!(github().borrow().files("ada/sent-crossing").is_none());

        // Undo brings back what was there, which nothing was written over.
        harness.state_mut().undo();
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened.project, own);
        harness.state_mut().redo();
        harness.run_steps(2);
        assert!(harness.state().visit.here);

        // Built on, it is the person's: it is kept, it is followed no more,
        // and what the assistant builds after that does not take its place.
        let last = harness.state().sim.opened.project.parts.len() - 1;
        harness.state_mut().change(|project| {
            project.remove_part(last);
        });
        harness.run_steps(2);
        let project = harness.state().sim.opened.project.clone();
        assert!(!harness.state().visit.here);
        assert_eq!(crate::store::kept::project(), Some(project.clone()));
        harness.state_mut().now += 2.0 * SLOW;
        assert_eq!(harness.state_mut().sent_wants(true), None);
        let melody = text_of("melody.hex", "Sent melody", |_| {});
        harness.state_mut().sent_answer(Answer::Came(melody));
        harness.run_steps(4);
        assert_eq!(harness.state().sim.opened.project, project);
        assert!(!harness.state().is_asking_sent());
    }
}
