//! Which Protobench this is, and whether there is a newer one. What was
//! downloaded as a release asks GitHub once a day at most, as its window
//! opens, and only tells: it downloads nothing, and can be told not to ask.
//! A page is always the newest, and what somebody built is theirs to build
//! again: neither asks.

use eframe::egui::{Context, OpenUrl, RichText, Ui};
use protobench_publish::{RELEASES, is_after, newest, read_newest};

use crate::{
    app::App,
    feature::Feature,
    net::Net,
    reports, store,
    text::tr,
    theme::{self, icon},
    trail::COMMIT,
    when,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("newer").each_frame(App::look_for_a_newer);

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Whether this was built to be given out: `.github/workflows/release.yml`
/// says so.
const RELEASED: bool =
    cfg!(not(target_arch = "wasm32")) && option_env!("PROTOBENCH_RELEASED").is_some();
/// How often GitHub is asked at most, in seconds.
const DAY: u64 = 24 * 60 * 60;
/// Under what names it is kept whether to ask, and when that was done last
/// and what was the newest then.
const ASKS: &str = "tells-of-new-versions";
const ASKED: &str = "newest-version";

/// What is known of the newest one.
struct Newer {
    /// Whether this is a release, which is what asks.
    is_release: bool,
    has_begun: bool,
    line: Option<Box<dyn Net>>,
    /// The newest one, when it came after this one.
    version: Option<String>,
}

impl Default for Newer {
    fn default() -> Self {
        Self {
            is_release: RELEASED,
            has_begun: false,
            line: None,
            version: None,
        }
    }
}

/// Whether the person lets it ask: until they say no, it does.
fn may_ask() -> bool {
    store::load_flag(ASKS).unwrap_or(true)
}

/// When it was asked last, in seconds since 1970, and what was the newest.
fn asked(kept: &str) -> Option<(u64, &str)> {
    let (when, version) = kept.split_once(' ')?;
    Some((when.parse().ok()?, version))
}

/// Whether it is time to ask again. A clock that was put back does not leave
/// it waiting for years.
fn is_time(last: u64, now: u64) -> bool {
    now < last || now - last >= DAY
}

/// That one, when it came after this one.
fn after_this(version: &str) -> Option<String> {
    is_after(version, VERSION).then(|| version.to_owned())
}

impl App {
    /// Asks which is the newest, once as the window opens, and takes the
    /// answer when it comes.
    fn look_for_a_newer(&mut self, ctx: &Context) {
        let newer = self.states.get_mut::<Newer>();
        if !newer.is_release {
            return;
        }
        if !newer.has_begun {
            newer.has_begun = true;
            if !may_ask() {
                return;
            }
            let kept = store::load_text(ASKED).unwrap_or_default();
            let (last, version) = asked(&kept).unwrap_or((0, ""));
            newer.version = after_this(version);
            if is_time(last, when::clock()) {
                // Kept before there is an answer: with none, it is not asked
                // again until tomorrow either.
                store::save_text(ASKED, &format!("{} {version}", when::clock()));
                let line = newer.line.get_or_insert_with(|| line(ctx));
                line.send(newest());
            }
        }
        // One that says no, or does not come, is not spoken of.
        let Some(Ok(answer)) = newer.line.as_mut().and_then(|line| line.take()) else {
            return;
        };
        let Some(version) = read_newest(&answer) else {
            return;
        };
        store::save_text(ASKED, &format!("{} {version}", when::clock()));
        let is_news = newer.version.as_deref() != Some(&version);
        newer.version = after_this(&version);
        if is_news && newer.version.is_some() {
            self.tell(&format!(
                "{} {version}. {}",
                tr(
                    "There is a newer Protobench,",
                    "Há um Protobench mais novo,"
                ),
                tr("It is in the language menu.", "Está no menu do idioma.")
            ));
        }
    }

    /// Which one this is, under the languages, with the newer one when there
    /// is, and whether it is asked for.
    pub(crate) fn which_this_is(&mut self, ui: &mut Ui) {
        ui.set_max_width(230.0);
        theme::rule(ui);
        let t = theme::of(ui);
        ui.label(RichText::new(this()).small().color(t.ink_dim));
        let newer = self.states.get_mut::<Newer>();
        if !newer.is_release {
            return;
        }
        if let Some(version) = &newer.version {
            let get = format!("{} {version}", tr("Get", "Baixar"));
            if theme::button(ui, icon::NEXT, &get, t.accent).clicked() {
                ui.ctx().open_url(OpenUrl::new_tab(RELEASES));
                ui.close();
            }
        }
        ui.add_space(4.0);
        let mut asks = may_ask();
        if reports::tick(ui, &mut asks, of_new_ones(), how_it_asks()) {
            store::save_flag(ASKS, asks);
            if !asks {
                newer.version = None;
            }
            // From now on, and not from the next time it opens.
            newer.has_begun = !asks;
        }
    }
}

/// Its name, its version and the commit it was built from, when that is known.
fn this() -> String {
    match COMMIT.get(..7) {
        Some(commit) => format!("Protobench {VERSION} · {commit}"),
        None => format!("Protobench {VERSION}"),
    }
}

fn of_new_ones() -> &'static str {
    tr("Tell me of new versions", "Avisar de versões novas")
}

fn how_it_asks() -> &'static str {
    tr(
        "Asks GitHub once a day at most. Nothing is downloaded.",
        "Pergunta ao GitHub no máximo uma vez por dia. Nada é baixado.",
    )
}

#[cfg(not(test))]
fn line(ctx: &Context) -> Box<dyn Net> {
    Box::new(crate::net::Line::new(ctx))
}

/// A test has the one it put there, and opens no connection.
#[cfg(test)]
fn line(_: &Context) -> Box<dyn Net> {
    unreachable!("the test put none")
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use eframe::egui::{Theme, vec2};
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_publish::{Request, Response};

    use super::*;
    use crate::app::tests::{picture, window};

    /// GitHub, with one release, and all it was asked.
    #[derive(Clone, Default)]
    struct There {
        tag: &'static str,
        asked: Rc<RefCell<Vec<Request>>>,
        answer: Option<Response>,
    }

    impl Net for There {
        fn send(&mut self, request: Request) {
            self.asked.borrow_mut().push(request);
            self.answer = Some(Response {
                status: 200,
                body: format!(r#"{{"tag_name":"{}"}}"#, self.tag),
                again: None,
            });
        }

        fn take(&mut self) -> Option<Result<Response, String>> {
            self.answer.take().map(Ok)
        }
    }

    /// A window that just opened, of a release, where that is the newest.
    fn opens(tag: &'static str, wide: f32) -> (Harness<'static, App>, There) {
        let mut harness = window(vec2(wide, 860.0), Theme::Dark);
        let there = There {
            tag,
            ..There::default()
        };
        *harness.state_mut().states.get_mut::<Newer>() = Newer {
            is_release: true,
            line: Some(Box::new(there.clone())),
            ..Newer::default()
        };
        harness.run_steps(4);
        (harness, there)
    }

    fn shows(harness: &Harness<'static, App>, label: &str) -> bool {
        harness.query_all_by_label(label).next().is_some()
    }

    fn click(harness: &mut Harness<'static, App>, label: &str) {
        harness.get_by_label(label).click();
        harness.run_steps(3);
    }

    #[test]
    fn it_is_asked_once_a_day_at_most() {
        assert_eq!(asked("1000 0.2.0"), Some((1000, "0.2.0")));
        assert_eq!(asked("1000 "), Some((1000, "")));
        for broken in ["", "1000", "soon 0.2.0"] {
            assert_eq!(asked(broken), None, "{broken}");
        }
        assert!(is_time(0, 1_800_000_000));
        assert!(!is_time(1_800_000_000, 1_800_000_000));
        assert!(!is_time(1_800_000_000, 1_800_000_000 + DAY - 1));
        assert!(is_time(1_800_000_000, 1_800_000_000 + DAY));
        assert!(is_time(1_800_000_000, 1_700_000_000));
    }

    #[test]
    fn only_one_that_came_after_this_is_newer() {
        assert_eq!(after_this("999.0.0"), Some("999.0.0".to_owned()));
        assert_eq!(after_this(VERSION), None);
        assert_eq!(after_this("0.0.1"), None);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_newer_one_is_told_once_and_stays_in_the_menu() {
        for wide in [1360.0, 390.0] {
            store::save_text(ASKED, "");
            let (mut harness, there) = opens("v999.0.0", wide);
            assert_eq!(there.asked.borrow().as_slice(), [newest()]);
            let said = harness.state().said.clone().unwrap().0;
            assert!(said.contains("999.0.0"), "{said}");
            click(&mut harness, tr("Language", "Idioma"));
            assert!(shows(&harness, &this()));
            let get = format!("{} 999.0.0", tr("Get", "Baixar"));
            let screen = harness.ctx.content_rect();
            assert!(screen.contains_rect(harness.get_by_label(&get).rect()));
            picture(&mut harness, &format!("newer-{wide}.png"));
        }
        // Opened again the same day, it knows and does not ask.
        let (mut harness, there) = opens("v999.0.0", 1360.0);
        assert!(there.asked.borrow().is_empty());
        assert!(harness.state().said.is_none());
        click(&mut harness, tr("Language", "Idioma"));
        assert!(shows(&harness, &format!("{} 999.0.0", tr("Get", "Baixar"))));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn with_no_newer_one_nothing_is_said_and_told_not_to_it_does_not_ask() {
        store::save_text(ASKED, "");
        let tag: &'static str = format!("v{VERSION}").leak();
        let (mut harness, there) = opens(tag, 1360.0);
        assert_eq!(there.asked.borrow().len(), 1);
        assert!(harness.state().said.is_none());
        click(&mut harness, tr("Language", "Idioma"));
        click(&mut harness, of_new_ones());
        assert_eq!(store::load_flag(ASKS), Some(false));

        store::save_text(ASKED, "");
        let (_, there) = opens("v999.0.0", 1360.0);
        assert!(there.asked.borrow().is_empty());
        store::save_flag(ASKS, true);
    }

    /// It asks before there is an account, so it is told not to there too.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn with_no_account_it_says_which_it_is_and_can_be_told_not_to_ask() {
        for wide in [1360.0, 390.0] {
            store::save_flag(ASKS, true);
            store::save_text(ASKED, "");
            let (mut harness, _) = opens("v999.0.0", wide);
            harness.state_mut().github.disconnect();
            harness.run_steps(4);
            assert!(shows(
                &harness,
                tr("Connect your GitHub", "Conecte seu GitHub")
            ));
            click(&mut harness, tr("Language", "Idioma"));
            assert!(shows(&harness, &this()));
            assert!(shows(&harness, &format!("{} 999.0.0", tr("Get", "Baixar"))));
            let screen = harness.ctx.content_rect();
            let tick = harness.get_by_label(of_new_ones()).rect();
            assert!(screen.contains_rect(tick), "{tick:?}");
            picture(&mut harness, &format!("newer-gate-{wide}.png"));
            click(&mut harness, of_new_ones());
            assert_eq!(store::load_flag(ASKS), Some(false));
        }
        store::save_flag(ASKS, true);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_is_no_release_says_which_it_is_and_asks_nobody() {
        store::save_text(ASKED, "");
        // `line` would panic if it asked.
        let mut harness = window(vec2(1360.0, 860.0), Theme::Light);
        harness.run_steps(4);
        click(&mut harness, tr("Language", "Idioma"));
        assert!(shows(&harness, &this()));
        assert!(!shows(&harness, of_new_ones()));
        assert!(this().starts_with(concat!("Protobench ", env!("CARGO_PKG_VERSION"))));
    }
}
