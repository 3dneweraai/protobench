//! What happened just before this: the bench goes back to the last time a pin
//! moved, a variable changed or a part burned, and it is said where that
//! was asked. Asked again there, it is the time before that one.
//!
//! It is found in what was recorded of the run, by doing that again backwards,
//! piece by piece: a long search goes on for some frames, and between two of
//! them the bench is where it was. More is in `docs/timeline.md`.

use eframe::egui::{
    Color32, Context, Key, Label, Modifiers, Painter, Pos2, RichText, Shape, Stroke, Ui, vec2,
};
use protobench_contracts::{Span, Time};
use protobench_engine_avr::{Mark, Trail};
use protobench_project::{Found, Look, Part, Search, Sought, Terminal};
use protobench_view::Thing;

use crate::{
    app::App,
    debug::{Image, Reading, Why, place_of},
    feature::{Action, Feature, Section, Sign},
    text::tr,
    theme,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("before")
    .actions(ACTIONS)
    .each_frame(App::before_frame);

const ACTIONS: &[Action] = &[
    Action::new(
        "before",
        Section::Selected,
        [
            "What happened just before this?",
            "O que aconteceu logo antes disto?",
        ],
        "last change previous cause back when pin burned ultima mudanca anterior causa \
         voltar quando pino queimou",
        Sign::Drawn(draw_before),
        |app, _| {
            if let Some(about) = app.asked.and_then(|thing| app.about(thing)) {
                app.ask_before(about);
            }
        },
    )
    .unless(|app| {
        let about = app.asked.and_then(|thing| app.about(thing));
        about.is_none().then(|| {
            tr(
                "Click a pin, a hole or a part first",
                "Clique antes num pino, num furo ou numa peça",
            )
        })
    }),
    Action::new(
        "step one back",
        Section::Run,
        ["One instruction back", "Uma instrução para trás"],
        "debugger-step reverse previous undo passo anterior voltar desfazer",
        Sign::Drawn(draw_step_back),
        |app, _| app.step_back(),
    )
    .desk_key(Modifiers::SHIFT, Key::F9)
    .unless(|app| {
        app.sim.past().is_none().then(|| {
            tr(
                "Record the run first, to go back in it",
                "Grave a execução antes, para voltar nela",
            )
        })
    })
    .at(125),
];

/// How long of each frame a search may take, in seconds.
const BUDGET: f64 = 0.012;

/// What is asked about.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum About {
    /// Any of the points of something on the bench.
    Points(Thing, Vec<Terminal>),
    /// A part that burned.
    Burned(usize),
    /// Something of the program or of the chip, by its name.
    Name(String),
}

#[derive(Debug, Default)]
struct Before {
    /// What is being looked for.
    search: Option<(About, Search)>,
    /// What was found last, and the instant it is of.
    found: Option<(About, Time, String)>,
}

/// A mark, and an arrow that goes back to it.
pub(crate) fn draw_before(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.5, ink);
    painter.line_segment([at(-6.0, -5.5), at(-6.0, 5.5)], stroke);
    painter.line_segment([at(-3.0, 0.0), at(6.5, 0.0)], stroke);
    let head = vec![at(0.5, -3.5), at(-3.0, 0.0), at(0.5, 3.5)];
    painter.add(Shape::line(head, stroke));
}

/// The point where the program is, and an arrow over it that goes back.
pub(crate) fn draw_step_back(painter: &Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let stroke = Stroke::new(1.5, ink);
    painter.circle_filled(at(0.0, 5.0), 2.0, ink);
    painter.line_segment([at(6.0, -2.0), at(-6.0, -2.0)], stroke);
    let head = vec![at(-2.5, -5.5), at(-6.0, -2.0), at(-2.5, 1.5)];
    painter.add(Shape::line(head, stroke));
}

fn clock(at: Time) -> String {
    format!("{:.6} s", (at - Time::ZERO).as_secs_f64())
}

/// What a point did, for a person.
fn moved(pin: Terminal, after: Option<bool>, at: Time) -> String {
    let did = match after {
        Some(true) => tr("went high at", "foi para nível alto em"),
        Some(false) => tr("went low at", "foi para nível baixo em"),
        None => tr("was let go of at", "ficou solto em"),
    };
    format!("{pin} {did} {}.", clock(at))
}

impl App {
    /// What there is to ask of something on the bench, if anything is.
    pub(crate) fn about(&self, thing: Thing) -> Option<About> {
        let parts = &self.sim.opened.project.parts;
        let points = match thing {
            Thing::Part(part) if self.sim.built.is_burnt(part) => {
                return Some(About::Burned(part));
            }
            Thing::Part(part) => parts.get(part)?.legs.clone(),
            Thing::Leg { part, leg } => vec![*parts.get(part)?.legs.get(leg)?],
            Thing::Pin(at) | Thing::Hole(at) => vec![at],
            _ => return None,
        };
        let there = points
            .into_iter()
            .filter(|at| self.sim.built.net(*at).is_some());
        let there: Vec<_> = there.collect();
        (!there.is_empty()).then_some(About::Points(thing, there))
    }

    /// Goes back to the last time something happened to it.
    pub(crate) fn ask_before(&mut self, about: About) {
        if self.sim.past().is_none() {
            self.record();
            self.tell(tr(
                "The run was not being recorded. It is from now on: ask again once it happens.",
                "A execução não estava sendo gravada. Agora está: pergunte de novo quando \
                 acontecer.",
            ));
            return;
        }
        if self.sim.running {
            self.sim.run_or_pause();
        }
        let sought = match &about {
            About::Points(_, points) => Some(Sought::Pins(points.clone())),
            About::Name(name) => {
                let map = self.sim.debug.map.as_deref();
                let chip = self.sim.chip();
                let place = chip.and_then(|chip| place_of(name, chip, map));
                place.map(|(from, count)| Sought::Chip(Trail::Change { from, count }))
            }
            About::Burned(part) => {
                let burned = self.sim.built.burned(*part);
                if let Some(at) = burned {
                    self.show_burning(&about, *part, at);
                    return;
                }
                None
            }
        };
        let Some(sought) = sought else {
            self.tell(tr(
                "It was before what is recorded of the run.",
                "Foi antes do que está gravado da execução.",
            ));
            return;
        };
        let search = self.sim.built.search(sought);
        let before = self.states.get_mut::<Before>();
        before.search = Some((about, search));
        before.found = None;
    }

    /// A moment before a part burned, with all as it was.
    fn show_burning(&mut self, about: &About, part: usize, at: Time) {
        let just_before = at.as_ps().saturating_sub(Span::from_ms(1).as_ps());
        self.go_to(Time::from_ps(just_before));
        let parts = &self.sim.opened.project.parts;
        let name = parts.get(part).map(Part::called).unwrap_or_default();
        let said = format!(
            "{name} {} {}. {}",
            tr("burned at", "queimou em"),
            clock(at),
            tr("This is the moment before.", "Este é o instante anterior."),
        );
        self.found_before(about.clone(), said);
    }

    /// Says it where it was asked: in the inspector, or under the name.
    fn found_before(&mut self, about: About, said: String) {
        let now = self.sim.built.bench.now();
        self.states.get_mut::<Before>().found = Some((about, now, said));
    }

    /// Goes one frame further with what is being looked for.
    fn before_frame(&mut self, ctx: &Context) {
        let Some((about, mut search)) = self.states.get_mut::<Before>().search.take() else {
            return;
        };
        let now = self.sim.past().map(|past| past.now);
        if self.sim.running || now != Some(search.from()) {
            // Something else was done meanwhile.
            return;
        }
        match self.sim.look_back(&mut search, BUDGET) {
            Some(Look::Further(_)) => {
                self.states.get_mut::<Before>().search = Some((about, search));
                ctx.request_repaint();
            }
            Some(Look::Found(found)) => self.show_found(about, &found),
            Some(Look::Nowhere) => self.tell(tr(
                "Nothing happened to it in all that is recorded.",
                "Nada aconteceu com isto em tudo que está gravado.",
            )),
            None => {}
        }
    }

    fn show_found(&mut self, about: About, found: &Found) {
        let said = match (found, &about) {
            (Found::Pin { pin, at, after, .. }, _) => {
                let did = moved(*pin, *after, *at);
                let by = self.sim.instruction_before();
                self.go_to(*at);
                match by {
                    Some(by) => format!(
                        "{did} {} {}.",
                        tr("The program was", "O programa estava"),
                        self.whereabouts_of(by.address),
                    ),
                    None => did,
                }
            }
            (Found::Chip(mark), About::Name(name)) => {
                self.go_to(mark.at);
                self.written(name, mark)
            }
            (Found::Chip(mark), _) => {
                self.go_to(mark.at);
                clock(mark.at)
            }
        };
        self.sim.debug.why = Some(Why::Step);
        self.found_before(about, said);
    }

    /// Who changed something, and to what. The bench is right before that.
    fn written(&self, name: &str, mark: &Mark<u32>) -> String {
        let map = self.sim.debug.map.as_deref();
        let values = self.sim.chip().and_then(|chip| {
            let (from, _) = place_of(name, chip, map)?;
            let before = Reading::of(name, chip, map).ok()?.value;
            let then = Image::of(chip).with(from, &mark.after);
            let after = Reading::of(name, &then, map).ok()?.value;
            Some(format!(": {before} → {after}"))
        });
        format!(
            "{name} {} {}{}. {} {}.",
            tr("changed at", "mudou em"),
            clock(mark.at),
            values.unwrap_or_default(),
            tr("The program is", "O programa está"),
            self.whereabouts_of(mark.address),
        )
    }

    /// Where in the program an instruction is: the line and the function when
    /// the source is known.
    fn whereabouts_of(&self, address: u32) -> String {
        let place = self.sim.debug.map.as_ref().map(|map| map.place(address));
        let (line, function) = place.map_or((None, None), |place| (place.line, place.function));
        let said = match line {
            Some(line) => format!("{} {line}", tr("at line", "na linha")),
            None => format!("{} 0x{address:04x}", tr("at", "em")),
        };
        match function {
            Some(function) => format!("{said}, {} {function}", tr("in", "em")),
            None => said,
        }
    }

    /// Goes back by one instruction.
    pub(crate) fn step_back(&mut self) {
        if self.sim.running {
            self.sim.run_or_pause();
        }
        if let Some(mark) = self.sim.instruction_before() {
            self.go_to(mark.at);
            self.sim.debug.why = Some(Why::Step);
        }
    }

    /// The question, in the inspector of something, and under it what came of
    /// it while the bench is there.
    pub(crate) fn before_button(&mut self, ui: &mut Ui, thing: Thing) {
        let Some(about) = self.about(thing) else {
            return;
        };
        let t = theme::of(ui);
        ui.add_space(4.0);
        let name = tr(
            "What happened just before this?",
            "O que aconteceu logo antes disto?",
        );
        let button = theme::button_as_tall(ui, theme::FINGER, name, t.accent, draw_before);
        if button.clicked() {
            self.ask_before(about.clone());
        }
        self.said_before(ui, &about);
    }

    /// What came of a question, or how far it got.
    pub(crate) fn said_before(&self, ui: &mut Ui, about: &About) {
        let before = self.states.get::<Before>();
        let is_looked_for = before
            .search
            .as_ref()
            .is_some_and(|(known, _)| known == about);
        let now = self.sim.built.bench.now();
        // Of a part that burned this is asked when it had not yet.
        let is_same = |known: &About| match (known, about) {
            (About::Burned(part), About::Points(Thing::Part(other), _)) => part == other,
            _ => known == about,
        };
        let found = before.found.as_ref();
        let found = found.filter(|(known, at, _)| is_same(known) && *at == now);
        let said = match found {
            _ if is_looked_for => tr("Looking back…", "Procurando para trás…"),
            Some((_, _, said)) => said,
            None => return,
        };
        let t = theme::of(ui);
        let said = RichText::new(said).font(theme::regular(12.0)).color(t.ink);
        ui.add_space(2.0);
        ui.add(Label::new(said).wrap());
    }
}

#[cfg(test)]
mod tests;
