//! The public gallery of the site: the way to it, and whether the project on
//! the bench is in it. That is asked in the panel of GitHub, where a project is
//! published, and is off until the person says yes: `docs/gallery.md`.

use eframe::egui::{
    Color32, Context, OpenUrl, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, vec2,
};
use protobench_publish::{InGallery, PAGE, Problem, Repository, Step};

use crate::{
    app::App,
    feature::{Action, Feature, Section, Sign},
    github::Standing,
    net::Net,
    reports::tick,
    sharing::{lines, say},
    text::tr,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("listed")
    .actions(ACTIONS)
    .each_frame(App::listed_frame);

const ACTIONS: &[Action] = &[Action::new(
    "gallery",
    Section::Project,
    ["Public gallery", "Galeria pública"],
    "site showcase vitrine divulgar",
    Sign::Drawn(sign),
    |_, ctx| open(ctx),
)
.at(35)];

/// The folder of the gallery, where Protobench itself is.
const FOLDER: &str = "gallery/";
/// For how long the panel has not been there when it is opened anew, in
/// seconds.
const AWAY: f64 = 1.0;

fn open(ctx: &Context) {
    ctx.open_url(OpenUrl::new_tab(format!("{PAGE}{FOLDER}")));
}

/// Its sign: a picture on a wall.
fn sign(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.4, ink);
    let frame = Rect::from_center_size(middle, vec2(15.0, 12.0));
    painter.rect_stroke(frame, 1.6, stroke, StrokeKind::Middle);
    let hills = [
        (-5.5, 3.5),
        (-2.0, -0.5),
        (0.5, 2.0),
        (2.5, 0.5),
        (5.5, 3.5),
    ];
    let hills = hills.map(|(x, y)| middle + vec2(x, y)).to_vec();
    painter.add(Shape::line(hills, stroke));
}

/// Why it could not be asked or changed. What is kept goes again by itself
/// once there is a network, and an answer does not.
fn why(problem: &Problem) -> String {
    match problem {
        Problem::Offline(_) => tr(
            "GitHub could not be reached: nothing changed in the gallery.",
            "Não deu para falar com o GitHub: nada mudou na galeria.",
        )
        .to_owned(),
        problem => say(problem),
    }
}

/// What is known of the project on the bench, and what is being asked.
#[derive(Default)]
struct Listed {
    net: Option<Box<dyn Net>>,
    out: Option<InGallery>,
    /// Whether that one is in the gallery.
    known: Option<(Repository, bool)>,
    /// Why that is not known of that one, or could not be changed.
    problem: Option<(Repository, Problem)>,
    /// When the question was last there to be seen, and about what.
    seen: Option<(f64, Repository)>,
    /// Whether it is still to be asked how it is.
    due: bool,
}

impl Listed {
    fn send(&mut self, ctx: &Context, flow: InGallery) {
        if self.net.is_none() {
            self.net = lines(ctx).pop();
        }
        if let Some(net) = &mut self.net {
            net.send(flow.start());
            self.out = Some(flow);
        }
    }
}

impl App {
    /// Whether the project may be in the public gallery, and the way there.
    pub(crate) fn gallery_question(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let standing = self.github.standing(&self.sim.opened.project);
        // What is someone else's is for them to say.
        if !matches!(standing, Standing::Theirs(_)) {
            self.ask_to_list(ui, &ctx, standing == Standing::Leaving);
        }
        let see = tr("See the public gallery", "Ver a galeria pública");
        if ui.link(see).clicked() {
            open(&ctx);
        }
    }

    fn ask_to_list(&mut self, ui: &mut Ui, ctx: &Context, is_leaving: bool) {
        let mine = self.own_repository();
        if let Some(mine) = &mine {
            self.look_if_listed(ctx, mine);
        }
        let listed = self.states.get::<Listed>();
        let is_it = |at: &Repository| mine.as_ref() == Some(at);
        let known = listed.known.as_ref().filter(|(at, _)| is_it(at));
        let known = known.map(|(_, is_in)| *is_in);
        let out = listed.out.as_ref();
        let turning = out.filter(|flow| is_it(flow.repository()));
        let turning = turning.and_then(InGallery::wanted);
        let problem = listed.problem.as_ref().filter(|(at, _)| is_it(at));
        let what = problem.map_or_else(
            || {
                tr(
                    "Anyone sees its picture, its name, its parts and your account. It takes \
                     about two hours to show, and to leave when you turn this off.",
                    "Qualquer pessoa vê a imagem, o nome, os componentes e a sua conta. Leva \
                     cerca de duas horas para aparecer, e para sair quando você desliga.",
                )
                .to_owned()
            },
            |(_, problem)| why(problem),
        );
        // What was just asked for shows at once.
        let mut is_in = turning.or(known).unwrap_or(false);
        let can = known.is_some() && turning.is_none() && !is_leaving;
        let name = tr(
            "Show it in the public gallery",
            "Mostrar na galeria pública",
        );
        let is_turned = ui.add_enabled_ui(can, |ui| tick(ui, &mut is_in, name, &what));
        if is_turned.inner
            && let (Some(mine), Some(account)) = (mine, &self.github.account)
        {
            let flow = InGallery::change(account, mine, is_in);
            self.states.get_mut::<Listed>().send(ctx, flow);
        }
    }

    /// The repository of the project on the bench, when it is the person's.
    fn own_repository(&self) -> Option<Repository> {
        let account = self.github.account.as_ref()?;
        let at = self.sim.opened.project.repository.as_deref()?;
        let at = Repository::parse(at).ok()?;
        at.is_of(&account.login).then_some(at)
    }

    /// Asks GitHub how it is each time the panel is opened: the topic can be
    /// put and taken off there too.
    fn look_if_listed(&mut self, ctx: &Context, mine: &Repository) {
        let listed = self.states.get_mut::<Listed>();
        let seen = listed.seen.replace((self.now, mine.clone()));
        let is_new = seen.is_none_or(|(when, at)| self.now - when > AWAY || at != *mine);
        listed.due |= is_new;
        if listed.due
            && listed.out.is_none()
            && let Some(account) = &self.github.account
        {
            listed.due = false;
            listed.problem = None;
            listed.send(ctx, InGallery::look(account, mine.clone()));
        }
    }

    /// Takes what GitHub answered, whether the panel is still there or not.
    fn listed_frame(&mut self, ctx: &Context) {
        let listed = self.states.get_mut::<Listed>();
        let Some(answer) = listed.net.as_mut().and_then(|net| net.take()) else {
            return;
        };
        let Some(mut flow) = listed.out.take() else {
            return;
        };
        let answer = answer.map_err(Problem::Offline);
        let next = answer.and_then(|answer| flow.answer(&answer));
        let at = flow.repository().clone();
        let is_change = flow.wanted().is_some();
        let said = match next {
            Ok(Step::Send(request) | Step::Wait(_, request)) => {
                if let Some(net) = &mut listed.net {
                    net.send(request);
                }
                listed.out = Some(flow);
                return;
            }
            Ok(Step::Done(is_in)) => {
                listed.known = Some((at, is_in));
                listed.problem = None;
                if is_in {
                    tr(
                        "It shows in the public gallery in about two hours.",
                        "Ele aparece na galeria pública em cerca de duas horas.",
                    )
                    .to_owned()
                } else {
                    tr(
                        "It leaves the public gallery in about two hours.",
                        "Ele sai da galeria pública em cerca de duas horas.",
                    )
                    .to_owned()
                }
            }
            Err(problem) => {
                let said = why(&problem);
                listed.problem = Some((at, problem));
                said
            }
        };
        if is_change {
            self.tell(&said);
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Theme;
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_publish::GALLERY;

    use super::*;
    use crate::{
        app::tests::{picture, window},
        kept::tests::build,
        palette::tests::finds,
        sharing::tests::{github, offline, shows},
    };

    type Window = Harness<'static, App>;

    #[test]
    fn it_is_found_by_what_people_call_it() {
        finds(&[
            ("public gallery", "gallery"),
            ("galeria pública", "gallery"),
        ]);
    }

    #[test]
    fn it_does_not_say_it_will_try_again() {
        let offline = Problem::Offline(String::new());
        assert_ne!(why(&offline), say(&offline));
        assert_eq!(why(&Problem::Refused), say(&Problem::Refused));
    }

    fn name() -> &'static str {
        tr(
            "Show it in the public gallery",
            "Mostrar na galeria pública",
        )
    }

    fn press(harness: &mut Window, label: &str) {
        harness.get_by_label(label).click();
        harness.run_steps(6);
    }

    fn topics(harness: &Window) -> Vec<String> {
        let at = harness.state().sim.opened.project.repository.clone();
        github().borrow().topics(&at.unwrap()).to_vec()
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_project_is_in_the_gallery_only_when_the_person_says_yes() {
        for (tag, size, theme) in [
            ("night", vec2(1360.0, 860.0), Theme::Dark),
            ("day", vec2(1000.0, 760.0), Theme::Light),
            ("phone", vec2(390.0, 760.0), Theme::Light),
        ] {
            let mut harness = window(size, theme);
            harness.run_steps(4);
            build(&mut harness);
            harness.state_mut().github.send_now();
            harness.run_steps(40);
            // Published, it is not in it, and the question says no.
            assert_eq!(topics(&harness), ["protobench"], "{tag}");
            press(&mut harness, "GitHub");
            let is_in = |harness: &Window| harness.state().states.get::<Listed>().known.clone();
            assert!(is_in(&harness).is_some_and(|(_, is_in)| !is_in), "{tag}");
            assert_eq!(topics(&harness), ["protobench"], "{tag}");
            picture(&mut harness, &format!("listed-no-{tag}.png"));

            press(&mut harness, name());
            assert_eq!(topics(&harness), ["protobench", GALLERY], "{tag}");
            assert!(is_in(&harness).is_some_and(|(_, is_in)| is_in), "{tag}");
            picture(&mut harness, &format!("listed-yes-{tag}.png"));

            // With no network it says so, and nothing is changed.
            *offline().borrow_mut() = true;
            press(&mut harness, name());
            assert!(is_in(&harness).is_some_and(|(_, is_in)| is_in), "{tag}");
            let problem = harness.state().states.get::<Listed>().problem.clone();
            assert!(problem.is_some(), "{tag}");
            picture(&mut harness, &format!("listed-offline-{tag}.png"));
            *offline().borrow_mut() = false;

            press(&mut harness, name());
            assert_eq!(topics(&harness), ["protobench"], "{tag}");
            assert!(is_in(&harness).is_some_and(|(_, is_in)| !is_in), "{tag}");
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_is_in_no_repository_of_the_person_is_not_asked_about() {
        let mut harness = window(vec2(1360.0, 860.0), Theme::Dark);
        harness.run_steps(4);
        // An example as it comes: the question is there, and cannot be
        // answered yet.
        press(&mut harness, "GitHub");
        assert!(shows(&harness, name()));
        press(&mut harness, name());
        assert!(harness.state().states.get::<Listed>().out.is_none());
        let is_about_topics = |asked: &String| asked.ends_with("/topics");
        assert!(!github().borrow().asked.iter().any(is_about_topics));
    }
}
