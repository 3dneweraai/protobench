//! Why something on the bench does not do what was expected of it: a part is
//! pointed at, what it should do is picked, and each thing on the way to it
//! shows as there or as missing, with what was measured there. The first that
//! is missing has what to do about it, and does it where that is certain.

mod since;
#[cfg(not(target_arch = "wasm32"))]
mod tools;

use eframe::egui::{
    self, Align, Color32, Context, Id, Key, LayerId, Layout, Modifiers, Painter, Pos2, Rect,
    Response, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use protobench_project::{Answer, Check, Deed, Part, Project, Search, State, Step, Told, Wish};
use protobench_view::Thing;

use crate::{
    app::App,
    column::Column,
    cures::{self, Fix},
    feature::{Action, Feature, Section, Sign, on_desk},
    guide::{say, words_of},
    hurts,
    problems::checked,
    sim::Sim,
    text::tr,
    theme::{self, FINGER, Glass, Tokens, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("why")
    .actions(ACTIONS)
    .tools(on_desk!(tools::TOOLS))
    .places(&[("why", "why a part does not work")])
    .shows(&[("why a part does not work", |app| app.is_in_column(&COLUMN))])
    .column(&COLUMN);

/// The way to what was expected, where the inspector is. It stays while parts
/// are pointed at: that is how one is asked about.
const COLUMN: Column = Column::new("why", App::why_panel).stays(|app| pointed(app).is_some());

const ACTIONS: &[Action] = &[Action::new(
    "why",
    Section::Panels,
    ["Why doesn't it work?", "Por que não funciona?"],
    "help broken expected should blink dead nothing happens diagnose explain wrong ajuda quebrado \
     devia piscar nada acontece diagnostico explicar errado parado",
    Sign::Drawn(question),
    |app, _| {
        if app.comes_forward(|app| app.shows_in_column(&COLUMN)) {
            let part = pointed(app);
            app.toggle_column(&COLUMN);
            if let (true, Some(part)) = (app.is_in_column(&COLUMN), part) {
                app.asks_about(part);
            }
        }
    },
)
.key(Modifiers::NONE, Key::W)
.on(|app| app.shows_in_column(&COLUMN) && !app.is_behind())
.at(85)];

/// How often it is looked at again while it runs, in simulated seconds: the
/// way to one part, and whether each of them does what it is for.
const EACH: f64 = 0.25;
const EACH_OF_ALL: f64 = 1.0;
/// How wide the sign of a step is, and what is between two steps.
const SIGN: f32 = 26.0;
const BETWEEN: f32 = 4.0;
/// Past this a measure goes under its step, and not beside it.
const BESIDE: f32 = 92.0;

/// What is asked about. The parts are known by their ids: they stay the same
/// when others come and go.
#[derive(Debug, Default)]
struct Asking {
    part: Option<String>,
    deed: Option<Deed>,
    when: Option<String>,
    /// A search for when it stopped that did not get there yet.
    search: Option<(Wish, Search)>,
    /// The step that was clicked, to be seen on the bench.
    step: Option<usize>,
    /// What was asked when where it stops was last brought into view.
    seen: Option<Wish>,
    told: Option<Looked<(Answer, Option<Fix>)>>,
    all: Option<Looked<Vec<(Wish, State)>>>,
}

/// What came of a look at the bench, and what the bench was.
#[derive(Debug)]
struct Looked<T> {
    project: Project,
    seconds: f64,
    found: T,
}

impl<T> Looked<T> {
    fn at(sim: &Sim, found: T) -> Self {
        Self {
            project: sim.opened.project.clone(),
            seconds: sim.seconds(),
            found,
        }
    }

    /// Whether it still says how the bench is, or did a moment ago.
    fn holds(&self, sim: &Sim, each: f64) -> bool {
        let since = sim.seconds() - self.seconds;
        // Of an earlier instant, what is told is of that one and no other.
        let each = if sim.is_back() { f64::EPSILON } else { each };
        (0.0..each).contains(&since) && self.project == sim.opened.project
    }
}

/// The part that is pointed at, by itself or by one of its legs.
fn pointed(app: &App) -> Option<usize> {
    let (Thing::Part(part) | Thing::Leg { part, .. }) = app.asked? else {
        return None;
    };
    Wish::usual(&app.sim.opened.project, part).map(|wish| wish.part)
}

/// What is expected, in the words of who expects it.
fn expected(deed: Deed) -> &'static str {
    match deed {
        Deed::Lights => tr("It should light up", "Devia acender"),
        Deed::Blinks => tr("It should blink", "Devia piscar"),
        Deed::Sounds => tr("It should sound", "Devia tocar"),
        Deed::Turns => tr("It should turn", "Devia girar"),
        Deed::Pulls => tr("It should switch over", "Devia armar"),
        Deed::Shows => tr("It should show something", "Devia mostrar algo"),
        Deed::IsHeard => tr("The program should notice it", "O programa devia perceber"),
        Deed::LetsThrough => tr("Current should go through it", "Devia passar corrente"),
        Deed::Charges => tr("It should hold a charge", "Devia ficar carregado"),
        Deed::Outputs => tr("Its outputs should change", "As saídas deviam mudar"),
    }
}

/// When it should do it: as something else is used.
fn as_used(part: &Part) -> String {
    let package = part.kind.package();
    let mut hands = package.settings.iter().filter_map(|r| r.hand.as_ref());
    let is_pressed = package.presses.is_some() || !package.keys.is_empty();
    let (before, after) = match hands.find_map(|hand| hand.when.as_ref()) {
        Some(when) => (say(words_of(when)), ""),
        None if is_pressed => (tr("when I press", "quando aperto"), ""),
        None => (tr("when", "quando"), tr(" changes", " muda")),
    };
    format!("{before} {}{after}", part.called())
}

/// A question mark in a circle, around a point.
fn question(painter: &Painter, middle: Pos2, ink: Color32) {
    painter.circle_stroke(middle, 7.5, Stroke::new(1.4, ink));
    let center = egui::Align2::CENTER_CENTER;
    painter.text(middle, center, "?", theme::bold(11.0), ink);
}

/// What a step came to, as a sign around a point.
fn sign(painter: &Painter, t: Tokens, middle: Pos2, state: State) {
    match state {
        State::Passed => checked(painter, middle, 7.0, t.ok),
        State::Broken => {
            painter.circle_filled(middle, 8.0, t.danger);
            let stroke = Stroke::new(1.8, t.surface);
            for way in [1.0, -1.0] {
                let corner = vec2(3.0, 3.0 * way);
                painter.line_segment([middle - corner, middle + corner], stroke);
            }
        }
        State::Untried => question(painter, middle, t.warn),
    }
}

fn ink_of(t: Tokens, state: State) -> Color32 {
    match state {
        State::Passed => t.ok,
        State::Broken => t.danger,
        State::Untried => t.warn,
    }
}

/// What a state is in a word, for who hears it and does not see the sign.
fn state_word(state: State) -> &'static str {
    match state {
        State::Passed => tr("Passed", "Passou"),
        State::Broken => tr("Stops here", "Para aqui"),
        State::Untried => tr("Not tried yet", "Ainda não testado"),
    }
}

/// One of a few choices, tall enough for a finger.
fn choice(ui: &mut Ui, name: &str, is_on: bool) -> Response {
    let t = theme::of(ui);
    let most = (ui.max_rect().width() - 24.0).max(40.0);
    let ink = if is_on { t.accent } else { t.ink };
    let text = ui
        .painter()
        .layout(name.to_owned(), theme::medium(12.0), ink, most);
    let size = vec2(text.size().x + 22.0, (text.size().y + 14.0).max(FINGER));
    let (room, response) = ui.allocate_exact_size(size, Sense::click());
    let place = room.shrink2(vec2(0.0, 2.0));
    let fill = match (is_on, response.hovered()) {
        (true, _) => t.accent_soft,
        (false, true) => t.rule_strong,
        (false, false) => t.raised,
    };
    ui.painter().rect_filled(place, 9.0, fill);
    if is_on || response.has_focus() {
        let ring = Stroke::new(1.5, t.accent);
        ui.painter()
            .rect_stroke(place, 9.0, ring, StrokeKind::Inside);
    }
    ui.painter()
        .galley(place.center() - text.size() / 2.0, text, ink);
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_on, name));
    response
}

/// What there is to click on a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    /// To see where it is on the bench.
    Where,
    /// To do what cures it.
    Cure,
}

/// A step, as it is drawn.
struct Row<'a> {
    state: State,
    told: &'a Told,
    /// What the button that cures it says.
    cure: Option<&'a str>,
    is_last: bool,
    is_picked: bool,
}

/// Draws a step: its sign, what was found, what was measured, and for the one
/// that is broken what to do.
fn row(ui: &mut Ui, t: Tokens, step: &Row<'_>) -> Option<Asked> {
    let wide = ui.available_width();
    let is_broken = step.state != State::Passed;
    let ink = if is_broken { t.ink } else { t.ink_dim };
    let layout = |text: &str, font, ink, wide: f32| {
        ui.painter()
            .layout(text.to_owned(), font, ink, wide.max(40.0))
    };
    let inner = wide - SIGN - 10.0;
    let measure = step.told.proof.as_ref().map(|proof| {
        let font = egui::FontId::monospace(11.5);
        layout(proof, font, ink_of(t, step.state), inner)
    });
    let beside = measure.as_ref().map(|measure| measure.size().x);
    let beside = beside.filter(|wide| *wide <= BESIDE);
    let room = inner - beside.map_or(0.0, |wide| wide + 10.0);
    let font = if is_broken {
        theme::medium(12.5)
    } else {
        theme::regular(12.5)
    };
    let what = layout(&step.told.what, font, ink, room);
    let cure = step.told.cure.as_ref();
    let cure = cure.map(|cure| layout(cure, theme::regular(12.0), t.ink_dim, inner));
    let mut tall = 8.0 + what.size().y;
    if beside.is_none() {
        tall += measure.as_ref().map_or(0.0, |it| it.size().y + BETWEEN);
    }
    tall += cure.as_ref().map_or(0.0, |it| it.size().y + BETWEEN);
    tall += step.cure.map_or(0.0, |_| FINGER + 6.0);
    let size = vec2(wide, (tall + 8.0).max(FINGER));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());

    let painter = ui.painter();
    let fill = match (is_broken || step.is_picked, response.hovered()) {
        (true, _) => t.raised,
        (false, true) => t.rule,
        (false, false) => Color32::TRANSPARENT,
    };
    painter.rect_filled(rect, 9.0, fill);
    if is_broken || step.is_picked || response.has_focus() {
        let ring = if response.has_focus() {
            t.accent
        } else {
            ink_of(t, step.state).gamma_multiply(0.7)
        };
        painter.rect_stroke(rect, 9.0, Stroke::new(1.2, ring), StrokeKind::Inside);
    }
    let middle = rect.min + vec2(SIGN / 2.0 + 2.0, 8.0 + 8.0);
    if !step.is_last {
        // On to the sign of the next one.
        let from = middle + vec2(0.0, 11.0);
        let to = pos2(middle.x, rect.bottom() + BETWEEN + 4.0);
        painter.line_segment([from, to], Stroke::new(1.5, t.rule_strong));
    }
    sign(painter, t, middle, step.state);
    let mut at = rect.min + vec2(SIGN + 4.0, 8.0);
    let what_tall = what.size().y;
    painter.galley(at, what, ink);
    if let (Some(measure), Some(wide)) = (&measure, beside) {
        let right = pos2(rect.right() - 6.0 - wide, at.y + 1.0);
        painter.galley(right, measure.clone(), ink);
    }
    at.y += what_tall + BETWEEN;
    if let (Some(measure), None) = (&measure, beside) {
        painter.galley(at, measure.clone(), ink);
        at.y += measure.size().y + BETWEEN;
    }
    if let Some(cure) = cure {
        let down = cure.size().y + 6.0;
        painter.galley(at, cure, t.ink_dim);
        at.y += down;
    }
    let named = format!(
        "{}: {}{}",
        state_word(step.state),
        step.told.what,
        step.told
            .proof
            .as_ref()
            .map_or(String::new(), |proof| format!(" {proof}"))
    );
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, step.is_picked, &named));
    if let Some(name) = step.cure {
        // On the step, which has its room already.
        let place = Rect::from_min_size(at, vec2(inner, FINGER));
        let mut on_it = ui.new_child(UiBuilder::new().max_rect(place));
        let draws = |painter: &Painter, middle: Pos2, ink| checked(painter, middle, 6.5, ink);
        if theme::button_as_tall(&mut on_it, FINGER, name, t.accent, draws).clicked() {
            return Some(Asked::Cure);
        }
    }
    response.clicked().then_some(Asked::Where)
}

impl App {
    /// Asks about a part from now on, and what is usual of it.
    fn asks_about(&mut self, part: usize) {
        let id = self.sim.opened.project.parts.get(part);
        let id = id.map(|part| part.id.clone());
        let asking = self.states.get_mut::<Asking>();
        if asking.part != id {
            *asking = Asking {
                part: id,
                all: asking.all.take(),
                ..Asking::default()
            };
        }
    }

    /// What is asked: of the part, what was picked if it still makes sense.
    fn wish(&self) -> Option<Wish> {
        let asking = self.states.get::<Asking>();
        let project = &self.sim.opened.project;
        let find = |id: &String| project.parts.iter().position(|part| part.id == *id);
        let part = find(asking.part.as_ref()?)?;
        let usual = Wish::usual(project, part)?;
        let kind = project.parts[part].kind;
        let deed = asking.deed.filter(|deed| kind.needs(*deed).is_some());
        let deed = deed.unwrap_or(usual.deed);
        let when = asking.when.as_ref().and_then(find);
        let when = when.filter(|when| triggers(project, part, deed).contains(when));
        Some(Wish { part, deed, when })
    }

    /// Whether the hand is going along the run: what each instant tells is
    /// looked at where it stops.
    fn goes_by(&self, ui: &Ui) -> bool {
        self.sim.is_back() && ui.input(|input| input.pointer.any_down())
    }

    /// Looks again at the way to what is asked, when it is another or the run
    /// went on.
    fn look_why(&mut self, ui: &Ui, wish: Wish) {
        let known = self.states.get::<Asking>().told.as_ref();
        let known = known.filter(|it| it.found.0.wish == wish);
        if known.is_some_and(|it| self.goes_by(ui) || it.holds(&self.sim, EACH)) {
            return;
        }
        self.sim.recall_the_last_seconds();
        let told = self.sim.why(wish).map(|answer| {
            let project = &self.sim.opened.project;
            let finding = answer.stop().and_then(|step| step.finding.as_ref());
            let fix = finding.and_then(|finding| {
                let bodies = cures::in_the_way(project, &self.sim.scene);
                cures::fix(project, &bodies, self.sim.facts(), finding)
            });
            Looked::at(&self.sim, (answer, fix))
        });
        self.states.get_mut::<Asking>().told = told;
    }

    /// Looks again at whether each part does what it is for.
    fn look_at_all(&mut self, ui: &Ui) {
        let known = self.states.get::<Asking>().all.as_ref();
        if known.is_some_and(|it| self.goes_by(ui) || it.holds(&self.sim, EACH_OF_ALL)) {
            return;
        }
        self.sim.recall_the_last_seconds();
        let project = &self.sim.opened.project;
        let wishes = (0..project.parts.len()).filter_map(|part| Wish::usual(project, part));
        let all = wishes.filter_map(|wish| {
            let answer = self.sim.why(wish)?;
            Some((wish, answer.stop().map_or(State::Passed, |step| step.state)))
        });
        let all = Looked::at(&self.sim, all.collect());
        self.states.get_mut::<Asking>().all = Some(all);
    }

    /// Why something does not work, in the room of the inspector.
    fn why_panel(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        if let Some(part) = pointed(self) {
            self.asks_about(part);
        }
        let wish = self.wish();
        ui.set_max_height(size.y);
        glass.panel(ui, 16, 14, |ui| {
            ui.set_width(size.x - 28.0);
            let t = theme::of(ui);
            ui.horizontal(|ui| {
                ui.set_height(28.0);
                let name = tr("Why doesn't it work?", "Por que não funciona?");
                let name = egui::RichText::new(name).font(theme::bold(14.0));
                ui.label(name.color(t.ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false).clicked() {
                        self.clear_column();
                    }
                });
            });
            let tall = (size.y - 28.0 - 34.0).max(60.0);
            glass.scroll(ui, "why", tall, |ui| match wish {
                Some(wish) => self.why_one(ui, wish),
                None => self.why_any(ui),
            });
        });
        if let Some(wish) = wish {
            self.why_marks(ui.ctx(), wish);
        }
    }

    /// Every part there is, and whether it does what it is for, to pick one.
    fn why_any(&mut self, ui: &mut Ui) {
        self.look_at_all(ui);
        let t = theme::of(ui);
        let point = tr(
            "Point at the part on the bench, or pick it here.",
            "Aponte a peça na bancada, ou escolha aqui.",
        );
        let point = egui::RichText::new(point).font(theme::regular(12.0));
        ui.add(egui::Label::new(point.color(t.ink_dim)).wrap());
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = BETWEEN;
        let all = self.states.get::<Asking>().all.as_ref();
        let all = all.map_or(&[][..], |all| &all.found[..]);
        let mut picked = None;
        // What does not work first, and what nobody tried after it.
        for state in [State::Broken, State::Untried, State::Passed] {
            for (wish, _) in all.iter().filter(|(_, its)| *its == state) {
                let Some(part) = self.sim.opened.project.parts.get(wish.part) else {
                    continue;
                };
                // Known by the part: they change places as the run goes.
                let shown = ui.push_id(&part.id, |ui| part_row(ui, t, part, wish.deed, state));
                if shown.inner.clicked() {
                    picked = Some(wish.part);
                }
            }
        }
        if all.is_empty() {
            let none = tr(
                "There is no part on the bench yet.",
                "Ainda não tem nenhuma peça na bancada.",
            );
            ui.label(egui::RichText::new(none).color(t.ink_dim));
        }
        if let Some(part) = picked {
            self.asks_about(part);
            self.frame_places(&[Thing::Part(part)]);
        }
    }

    /// What was expected of a part, and the way to it.
    fn why_one(&mut self, ui: &mut Ui, wish: Wish) {
        self.look_why(ui, wish);
        let t = theme::of(ui);
        ui.spacing_mut().item_spacing.y = BETWEEN;
        self.why_question(ui, wish);
        theme::rule(ui);
        let asking = self.states.get::<Asking>();
        let picked = asking.step;
        let Some(told) = &asking.told else {
            return;
        };
        let (answer, fix) = &told.found;
        let project = &self.sim.opened.project;
        verdict(ui, t, answer);
        let replaces = |step: &Step| {
            let burnt = step.check == Check::Whole && step.state == State::Broken;
            burnt.then(|| step.parts.first().copied()).flatten()
        };
        let mut asked = None;
        let is_new = asking.seen != Some(wish);
        let count = answer.steps.len();
        for (n, step) in answer.steps.iter().enumerate() {
            let is_stop = step.state != State::Passed;
            let cure = match fix {
                Some(fix) if is_stop => Some(fix.cure.name(tr)),
                _ if replaces(step).is_some() => Some(hurts::replace_it()),
                _ => None,
            };
            let drawn = Row {
                state: step.state,
                told: &step.words(project, tr, Part::called),
                cure,
                is_last: n + 1 == count,
                is_picked: picked == Some(n),
            };
            let top = ui.cursor().min;
            if let Some(what) = row(ui, t, &drawn) {
                asked = Some((n, what, step.clone(), replaces(step)));
            }
            if is_stop && is_new {
                // On a phone there may be more before it than fits.
                let end = ui.min_rect().right_bottom();
                ui.scroll_to_rect(Rect::from_min_max(top, end), None);
            }
        }
        let is_recorded = self.sim.remembers().is_some();
        let since = since::button(ui, t, answer, is_recorded).then(|| answer.clone());
        self.why_from(ui, t);
        let fix = fix.clone();
        self.states.get_mut::<Asking>().seen = Some(wish);
        match asked {
            Some((_, Asked::Cure, _, Some(part))) => self.replace_part(part),
            Some((_, Asked::Cure, ..)) => {
                if let Some(fix) = fix {
                    self.apply_fix(&fix);
                }
            }
            Some((n, Asked::Where, ..)) if picked == Some(n) => {
                self.states.get_mut::<Asking>().step = None;
                self.see_all();
            }
            Some((n, Asked::Where, step, _)) => {
                self.states.get_mut::<Asking>().step = Some(n);
                let places = self.places_of_step(&step);
                self.frame_places(&places);
            }
            None => {}
        }
        if let Some(answer) = since {
            self.go_to_since(&answer);
        }
    }

    /// The part, what it should do, and with what.
    fn why_question(&mut self, ui: &mut Ui, wish: Wish) {
        let t = theme::of(ui);
        let project = &self.sim.opened.project;
        let Some(part) = project.parts.get(wish.part) else {
            return;
        };
        let (name, kind) = (part.called().to_owned(), part.kind);
        let triggers: Vec<(String, String)> = triggers(project, wish.part, wish.deed)
            .into_iter()
            .map(|other| &project.parts[other])
            .map(|other| (other.id.clone(), as_used(other)))
            .collect();
        let when = wish.when.map(|when| project.parts[when].id.clone());
        let mut leaves = false;
        ui.horizontal(|ui| {
            ui.set_height(FINGER);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                leaves = choice(ui, tr("Another part", "Outra peça"), false).clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let name = egui::RichText::new(name).font(theme::bold(13.5));
                    ui.add(egui::Label::new(name.color(t.ink)).truncate());
                });
            });
        });
        let mut asked = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(BETWEEN);
            for (deed, _) in kind.deeds() {
                if choice(ui, expected(*deed), *deed == wish.deed).clicked() {
                    asked = Some((*deed, when.clone()));
                }
            }
        });
        if !triggers.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(BETWEEN);
                if choice(ui, tr("by itself", "sozinho"), when.is_none()).clicked() {
                    asked = Some((wish.deed, None));
                }
                for (id, name) in &triggers {
                    if choice(ui, name, when.as_ref() == Some(id)).clicked() {
                        asked = Some((wish.deed, Some(id.clone())));
                    }
                }
            });
        }
        let asking = self.states.get_mut::<Asking>();
        if let Some((deed, when)) = asked {
            (asking.deed, asking.when, asking.step) = (Some(deed), when, None);
        }
        if leaves {
            (asking.part, asking.step) = (None, None);
            self.asked = None;
            self.group.parts.clear();
        }
    }

    /// What all of it was read from.
    fn why_from(&self, ui: &mut Ui, t: Tokens) {
        let looked = self.states.get::<Asking>().told.as_ref();
        let seconds = looked.map_or(0.0, |told| told.found.0.seconds);
        let mut from = format!(
            "{} {seconds:.0} s {}",
            tr(
                "Read from the chip and the wires in the last",
                "Lido do chip e dos fios nos últimos"
            ),
            tr("of the run.", "da simulação.")
        );
        if !self.sim.running {
            from += " ";
            from += tr(
                "It is paused: run it for this to go on.",
                "Está pausada: rode pra isto continuar.",
            );
        }
        ui.add_space(2.0);
        let from = egui::RichText::new(from).font(theme::regular(11.0));
        ui.add(egui::Label::new(from.color(t.ink_faint)).wrap());
    }

    /// Where on the bench a step is.
    fn places_of_step(&self, step: &Step) -> Vec<Thing> {
        let project = &self.sim.opened.project;
        let parts = step.parts.iter().copied();
        let parts = parts.filter(|part| *part < project.parts.len());
        let at = step.at.iter().filter_map(|at| self.thing_at(*at));
        let wires = step.finding.iter().flat_map(|finding| &finding.wires);
        let wires = wires.copied().filter(|wire| *wire < project.wires.len());
        let mut all: Vec<Thing> = parts.map(Thing::Part).collect();
        all.extend(at);
        all.extend(wires.map(Thing::Wire));
        all
    }

    /// Draws on the bench around where it stops, and around the step that was
    /// clicked. The bench is drawn by now, and the panels go over it.
    fn why_marks(&self, ctx: &Context, wish: Wish) {
        let asking = self.states.get::<Asking>();
        let told = asking.told.as_ref();
        let Some(told) = told.filter(|it| it.found.0.wish == wish) else {
            return;
        };
        if told.project != self.sim.opened.project || self.carry.is_some() {
            return;
        }
        let answer = &told.found.0;
        let bench = UiBuilder::new()
            .layer_id(LayerId::background())
            .max_rect(self.whole_rect);
        let bench = Ui::new(ctx.clone(), Id::unique("why on the bench"), bench);
        let t = theme::of(&bench);
        let picked = asking.step.and_then(|step| answer.steps.get(step));
        if let Some(step) = picked.or(answer.stop()) {
            let stroke = Stroke::new(2.0, ink_of(t, step.state));
            for thing in self.places_of_step(step) {
                self.outline(&bench, thing, stroke);
            }
        }
    }
}

/// The way here from the list of what is wrong, for what that list does not
/// tell. Answers whether it was clicked.
pub(crate) fn way_here(ui: &mut Ui) -> bool {
    let t = theme::of(ui);
    let name = tr("Why doesn't it work?", "Por que não funciona?");
    theme::button_as_tall(ui, FINGER, name, t.accent, question).clicked()
}

/// The parts that may make another do that when they are used.
fn triggers(project: &Project, part: usize, deed: Deed) -> Vec<usize> {
    if matches!(deed, Deed::IsHeard | Deed::LetsThrough | Deed::Charges) {
        return Vec::new();
    }
    let parts = project.parts.iter().enumerate();
    let heard =
        parts.filter(|(other, its)| *other != part && its.kind.needs(Deed::IsHeard).is_some());
    heard.map(|(other, _)| other).collect()
}

/// What came of it, over the steps.
fn verdict(ui: &mut Ui, t: Tokens, answer: &Answer) {
    let (state, words) = match answer.stop().map(|step| step.state) {
        None => (
            State::Passed,
            tr(
                "It does. All it needs is there.",
                "Funciona. Tudo que precisa está lá.",
            ),
        ),
        Some(State::Untried) => (
            State::Untried,
            tr(
                "Up to here all is well. Try it, and it goes on.",
                "Até aqui está tudo certo. Teste, e ele segue.",
            ),
        ),
        Some(_) => (
            State::Broken,
            tr("This is what stops it:", "É isto que impede:"),
        ),
    };
    let words = egui::RichText::new(words).font(theme::bold(13.0));
    ui.add(egui::Label::new(words.color(ink_of(t, state))).wrap());
}

/// A part in the list of all of them: whether it does what it is for.
fn part_row(ui: &mut Ui, t: Tokens, part: &Part, deed: Deed, state: State) -> Response {
    let size = vec2(ui.available_width(), 40.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if response.hovered() {
        t.rule_strong
    } else {
        t.raised
    };
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, 9.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(1.5, t.accent);
        painter.rect_stroke(rect, 9.0, ring, StrokeKind::Inside);
    }
    let middle = pos2(rect.left() + 18.0, rect.center().y);
    sign(&painter, t, middle, state);
    let text = |down: f32, text: &str, font, ink| {
        let at = pos2(rect.left() + 36.0, rect.top() + down);
        painter.text(at, egui::Align2::LEFT_CENTER, text, font, ink);
    };
    text(13.0, part.called(), theme::medium(12.5), t.ink);
    text(28.0, expected(deed), theme::regular(11.5), t.ink_dim);
    let named = format!("{}: {}", part.called(), state_word(state));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &named));
    response
}

#[cfg(test)]
mod tests {
    use eframe::egui::Theme;
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_contracts::Span;

    use super::*;
    use crate::{
        Opened,
        app::tests::{picture, place, window},
        cures::Cure,
    };

    type Window = Harness<'static, App>;

    const WIDE: Vec2 = vec2(1360.0, 860.0);
    const SIZES: [(Vec2, &str); 3] = [
        (WIDE, "1360"),
        (vec2(1000.0, 700.0), "1000"),
        (vec2(390.0, 760.0), "390"),
    ];
    const THEMES: [(Theme, &str); 2] = [(Theme::Light, "day"), (Theme::Dark, "night")];
    const LIGHT: usize = 1;
    const BUTTON: usize = 2;

    fn shows(harness: &Window, label: &str) -> usize {
        harness.query_all_by_label(label).count()
    }

    /// Puts that on the bench, and lets it run for a while.
    fn put(harness: &mut Window, change: impl FnOnce(&mut Project)) {
        let mut opened = Opened::blink().unwrap();
        change(&mut opened.project);
        harness.state_mut().sim.open(opened).unwrap();
        harness.state_mut().settle();
        run(harness, 2_000);
    }

    fn run(harness: &mut Window, ms: u64) {
        harness.state_mut().sim.run_for(Span::from_ms(ms));
        harness.run_steps(4);
    }

    fn answer(harness: &Window) -> &Answer {
        let told = harness.state().states.get::<Asking>().told.as_ref();
        &told.unwrap().found.0
    }

    /// The names of the steps that show, as they are heard.
    fn steps(harness: &Window) -> usize {
        let states = [State::Passed, State::Broken, State::Untried].map(state_word);
        let named = |state: &str| {
            let state = format!("{state}: ");
            harness.query_all_by_label_contains(&state).count()
        };
        states.into_iter().map(named).sum()
    }

    #[test]
    fn it_is_found_by_what_a_person_would_type() {
        use crate::palette::tests::finds;
        finds(&[
            ("why", "why"),
            ("por que nao funciona", "why"),
            ("diagnostico", "why"),
        ]);
    }

    #[test]
    fn only_what_the_program_hears_can_make_a_part_do_something() {
        let project = Opened::blink().unwrap().project;
        assert_eq!(triggers(&project, LIGHT, Deed::Lights), [BUTTON]);
        assert_eq!(triggers(&project, BUTTON, Deed::IsHeard), [0; 0]);
        assert_eq!(triggers(&project, BUTTON, Deed::LetsThrough), [0; 0]);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_light_that_works_shows_each_step_with_what_was_measured() {
        for (size, name) in SIZES {
            for (theme, hour) in THEMES {
                let mut harness = window(size, theme);
                harness.run_steps(4);
                run(&mut harness, 2_000);
                harness.state_mut().select(vec![LIGHT]);
                harness.key_press(Key::W);
                harness.run_steps(4);
                assert!(answer(&harness).works(), "{:?}", answer(&harness).stop());
                assert_eq!(steps(&harness), answer(&harness).steps.len());
                picture(&mut harness, &format!("why-works-{name}-{hour}.png"));

                // It stays when what is expected is another thing.
                harness.get_by_label(expected(Deed::Blinks)).click();
                harness.run_steps(4);
                assert_eq!(answer(&harness).wish.deed, Deed::Blinks);
                assert!(answer(&harness).works());
            }
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_wrong_way_around_is_where_it_stops_and_one_click_turns_it() {
        for (size, name) in SIZES {
            for (theme, hour) in THEMES {
                let mut harness = window(size, theme);
                harness.run_steps(4);
                put(&mut harness, |project| {
                    project.parts[LIGHT].legs.reverse();
                });
                harness.state_mut().select(vec![LIGHT]);
                harness.key_press(Key::W);
                harness.run_steps(40);
                let stop = answer(&harness).stop().unwrap();
                assert_eq!((stop.check, stop.state), (Check::Faces, State::Broken));
                picture(&mut harness, &format!("why-stops-{name}-{hour}.png"));

                let button = harness.get_by_label(Cure::Turn.name(tr));
                assert!(button.rect().height() >= 32.0);
                button.click();
                harness.run_steps(4);
                run(&mut harness, 2_000);
                // The question is still there, and the answer is another.
                assert!(answer(&harness).works(), "{:?}", answer(&harness).stop());
                assert_eq!(shows(&harness, Cure::Turn.name(tr)), 0);
                let ctx = harness.ctx.clone();
                let undo = crate::feature::action("undo").unwrap();
                (undo.act)(harness.state_mut(), &ctx);
                harness.run_steps(4);
                let legs = &harness.state().sim.opened.project.parts[LIGHT].legs;
                let was = Opened::blink().unwrap().project;
                assert_ne!(*legs, was.parts[LIGHT].legs);
            }
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn with_nothing_pointed_at_every_part_says_whether_it_works() {
        for (size, name) in SIZES {
            for (theme, hour) in THEMES {
                let mut harness = window(size, theme);
                harness.run_steps(4);
                put(&mut harness, |project| {
                    project.parts[LIGHT].legs.reverse();
                });
                harness.key_press(Key::W);
                harness.run_steps(4);
                let stops = format!("D1: {}", state_word(State::Broken));
                let untried = format!("S1: {}", state_word(State::Untried));
                assert_eq!((shows(&harness, &stops), shows(&harness, &untried)), (1, 1));
                picture(&mut harness, &format!("why-any-{name}-{hour}.png"));

                harness.get_by_label(&stops).click();
                harness.run_steps(60);
                assert_eq!(answer(&harness).wish.part, LIGHT);
                assert!(!answer(&harness).works());
                harness
                    .get_by_label(tr("Another part", "Outra peça"))
                    .click();
                harness.run_steps(4);
                assert_eq!(shows(&harness, &untried), 1);
            }
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_list_of_what_is_wrong_leads_here_at_any_width() {
        for (size, name) in SIZES {
            let mut harness = window(size, Theme::Light);
            harness.run_steps(4);
            run(&mut harness, 1_000);
            harness.state_mut().toggle_problems();
            harness.run_steps(4);
            picture(&mut harness, &format!("why-from-problems-{name}-day.png"));
            let way = harness.get_by_label(tr("Why doesn't it work?", "Por que não funciona?"));
            assert!(way.rect().height() >= 32.0);
            way.click();
            harness.run_steps(4);
            assert!(harness.state().shows_in_column(&COLUMN), "{name}");
            assert!(!harness.state().shows_problems());
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_button_that_nobody_pressed_is_not_said_to_be_broken() {
        let mut harness = window(WIDE, Theme::Dark);
        harness.run_steps(4);
        run(&mut harness, 1_000);
        harness.state_mut().select(vec![BUTTON]);
        harness.key_press(Key::W);
        harness.run_steps(4);
        assert_eq!(answer(&harness).stop().unwrap().state, State::Untried);
        picture(&mut harness, "why-untried-1360-night.png");
        for held in [Some(BUTTON), None] {
            harness.state_mut().sim.hold(held);
            harness.state_mut().sim.run_for(Span::from_ms(600));
        }
        harness.run_steps(4);
        assert!(answer(&harness).works(), "{:?}", answer(&harness).stop());
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_click_on_the_bench_asks_about_another_part_and_a_step_is_gone_to() {
        let mut harness = window(WIDE, Theme::Light);
        harness.run_steps(4);
        run(&mut harness, 2_000);
        harness.key_press(Key::W);
        harness.run_steps(4);
        let at = place(&harness, Thing::Part(LIGHT), WIDE);
        harness.hover_at(at);
        harness.drag_at(at);
        harness.drop_at(at);
        harness.run_steps(4);
        // It is asked about here, and the inspector does not come over it.
        assert!(harness.state().shows_in_column(&COLUMN));
        assert_eq!(answer(&harness).wish.part, LIGHT);
        let named = |harness: &Window| {
            let app = harness.state();
            let step = answer(harness).steps[0].clone();
            let told = step.words(&app.sim.opened.project, tr, Part::called);
            format!("{}: {}", state_word(step.state), told.what)
        };
        let first = named(&harness);
        harness.get_by_label_contains(&first).click();
        harness.run_steps(90);
        assert_eq!(harness.state().states.get::<Asking>().step, Some(0));
        assert!(!harness.state().is_seeing_all());
        picture(&mut harness, "why-step-1360-day.png");
        harness.key_press(Key::W);
        harness.run_steps(3);
        assert!(!harness.state().shows_in_column(&COLUMN));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_part_that_burned_is_what_stops_it_and_is_replaced_from_there() {
        let mut harness = window(WIDE, Theme::Dark);
        harness.run_steps(4);
        put(&mut harness, |project| {
            project.parts[0].kind = protobench_project::Kind::ours("resistor").with("ohms", 22.0);
        });
        let ctx = harness.ctx.clone();
        let burn = crate::feature::action("burn").unwrap();
        (burn.act)(harness.state_mut(), &ctx);
        harness.run_steps(2);
        run(&mut harness, 8_000);
        harness.state_mut().select(vec![LIGHT]);
        harness.key_press(Key::W);
        harness.run_steps(40);
        assert_eq!(answer(&harness).stop().unwrap().check, Check::Whole);
        picture(&mut harness, "why-burnt-1360-night.png");
        // One on the bench, and one in the panel.
        let replace = tr("Replace it", "Trocar a peça");
        let all: Vec<_> = harness.query_all_by_label(replace).collect();
        assert_eq!(all.len(), 2);
        let right = all
            .iter()
            .max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
        right.unwrap().click();
        harness.run_steps(3);
        assert!(!harness.state().sim.built.is_burnt(LIGHT));
    }
}
