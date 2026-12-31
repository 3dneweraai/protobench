//! A project that came by a link, `…/?open=owner/name`.
//!
//! It is someone else's, and it is only being looked at. So it does not take
//! the place of what the page kept from last time until the person builds on
//! it, and with nobody connected it still shows, runs and sounds: the bench can
//! be turned around, a button pressed, a knob turned, and what it says read,
//! which is playing and not building. Building asks for an account, as it does
//! everywhere.

use eframe::egui::{
    self, Align2, Color32, Id, OpenUrl, Painter, Pos2, Rect, RichText, Sense, Ui, pos2, vec2,
};
use protobench_project::Project;
use protobench_publish::Repository;
use protobench_view::{Camera, Thing};

#[cfg(any(test, target_arch = "wasm32"))]
use crate::{EXAMPLES, Opened};
use crate::{
    app::{App, NARROW},
    carry,
    feature::{self, Feature},
    github::design,
    hands, language,
    panels::speaker,
    store,
    text::tr,
    theme::{self, Glass, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("visit").places(&[
    ("visited", "the project being visited"),
    ("visit transport", "the bar of the run"),
    ("visit tools", "the tools of a visit"),
    ("visit hands", "the controls of a visit"),
    ("visit serial", "the serial monitor"),
    ("visit connect", "the gate"),
    ("visit connect small", "the gate"),
]);

/// Between a card and the edge of the window.
const EDGE: f32 = 10.0;
/// How tall a bar is, with the room under it.
const BAR: f32 = 54.0;
/// How wide the controls are beside the bench, and how wide anything under it
/// is at most.
const HANDS: f32 = 264.0;
const WIDEST: f32 = 620.0;
/// How long what a link has to say stays, in seconds: it is said when the
/// page opens, and the person may not be looking yet.
const LONG: f64 = 12.0;

/// What the window knows of the link it was opened by.
#[derive(Debug, Default)]
pub(crate) struct Visit {
    /// The repository a link asked for, until it comes or does not.
    pub(crate) pending: Option<String>,
    /// The project that came by a link, as it came.
    pub(crate) linked: Option<Project>,
    /// Whether that is what is on the bench, with nothing built on it.
    pub(crate) here: bool,
    /// What the project is asked for by, when it is one of ours.
    #[cfg(target_arch = "wasm32")]
    example: Option<String>,
    /// The query the address of the page has for the project.
    #[cfg(target_arch = "wasm32")]
    addressed: Option<String>,
    /// The name of the project the page is called after.
    #[cfg(target_arch = "wasm32")]
    titled: String,
    /// Whether the person, with no account, asked how to connect one.
    connecting: bool,
    /// Whether the link asked for a copy of the project it names, which is
    /// still to be offered.
    pub(crate) copies: bool,
    /// Whether the controls show. Until that is said, where they have room.
    pub(crate) hands: Option<bool>,
    /// The part held down from its control, and which key of it.
    pub(crate) pressed: Option<(usize, usize)>,
    pub(crate) sound: Sound,
    /// How wide the bar of the run is.
    run: f32,
}

/// How a visit is heard.
#[derive(Debug, Default)]
pub(crate) struct Sound {
    /// Whether it began to be. From then on it is as the person left it.
    pub(crate) began: bool,
    /// Whether the browser holds it back until a click, as of the last
    /// picture.
    waits: bool,
    /// And whether it did when something was last pressed.
    waited: bool,
}

/// Whether what is on the bench is the project that came by a link, with
/// nothing built on it. A switch flipped or a knob turned is not building.
pub(crate) fn is_as_it_came(linked: Option<&Project>, bench: &Project) -> bool {
    linked.is_some_and(|linked| {
        linked.repository == bench.repository && design(linked) == design(bench)
    })
}

/// Whether a link asks for a copy of the project it names, as "Remix" does in
/// the public page of one: `?open=owner/name&remix`.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn asks_for_a_copy(query: &str) -> bool {
    let query = query.strip_prefix('?').unwrap_or(query);
    query.split('&').any(|pair| pair == "remix")
}

/// The example of ours that a link names, as the public gallery does:
/// `?example=crossing`.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn example_in(query: &str) -> Option<&str> {
    let query = query.strip_prefix('?').unwrap_or(query);
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("example="))
}

impl App {
    /// Shows how to have a copy of the project that a link asked to copy: an
    /// account first, and then the panel with what makes one. It is made only
    /// when the person says so there, for anyone can send a link.
    pub(crate) fn offer_copy(&mut self) {
        if !self.visit.copies || !self.visit.here {
            return;
        }
        if self.github.account.is_none() {
            self.visit.connecting = true;
            return;
        }
        self.visit.copies = false;
        self.open_menu("github");
    }

    /// Puts a copy of someone else's project in a repository of the person's,
    /// with nothing built on it yet.
    pub(crate) fn copy_theirs(&mut self) {
        let project = self.sim.opened.project.clone();
        self.github.keep_it(&project, self.now);
    }

    /// Says something that stays for that many seconds.
    pub(crate) fn tell_for(&mut self, text: &str, seconds: f64) {
        self.said = Some((text.to_owned(), self.now + seconds));
    }

    /// Opens the project a link names, or says that it names none.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn open_link(&mut self, link: Result<Repository, protobench_publish::Problem>) {
        let opened = link.and_then(|at| {
            let at = at.to_string();
            self.github.open(&at).map(|()| at)
        });
        if let Ok(at) = opened {
            let opening = tr("Opening from GitHub:", "Abrindo do GitHub:");
            self.tell_for(&format!("{opening} {at}…"), LONG);
            #[cfg(target_arch = "wasm32")]
            {
                self.visit.addressed = Some(format!("?open={at}"));
            }
            self.visit.pending = Some(at);
        } else {
            self.names_none();
        }
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    fn names_none(&mut self) {
        let none = tr(
            "This link names no project. One that does ends in ?open=owner/name.",
            "Este link não aponta para nenhum projeto. Um que aponta termina em \
             ?open=dono/nome.",
        );
        self.tell_for(none, LONG);
    }

    /// Opens one of ours that a link names, as it comes: whoever has no
    /// account sees it run, and what the page kept is still what it keeps.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn open_ours(&mut self, name: &str) {
        let example = EXAMPLES.iter().find(|example| example.slug() == name);
        let opened = example.and_then(|example| {
            let read = Opened::read(example.project, |_| Ok(example.hex.to_owned()));
            let mut opened = read.ok()?;
            tr(example.name[0], example.name[1]).clone_into(&mut opened.project.name);
            Some(opened)
        });
        let Some(opened) = opened else {
            self.names_none();
            return;
        };
        self.asked = None;
        self.leave_version();
        self.versions_turn();
        self.visit.linked = Some(opened.project.clone());
        #[cfg(target_arch = "wasm32")]
        {
            self.visit.example = Some(name.to_owned());
        }
        self.exchange(opened);
        self.keep();
        self.see_all();
    }

    /// What a link asked for did not come: that is said for longer, and the
    /// bench stays as it was.
    pub(crate) fn trouble(&mut self, text: &str) {
        if self.visit.pending.take().is_some() {
            self.visit.copies = false;
            self.tell_for(text, LONG);
        } else {
            self.tell(text);
        }
    }

    /// A project came from GitHub. Whether it is the one a link asked for.
    pub(crate) fn came_by_link(&mut self, project: &Project) -> bool {
        let asked = self.visit.pending.take();
        let at = project.repository.as_deref();
        let is_it = asked
            .zip(at)
            .is_some_and(|(asked, at)| asked.eq_ignore_ascii_case(at));
        if is_it {
            self.visit.linked = Some(project.clone());
        } else {
            self.visit.copies = false;
        }
        is_it
    }

    /// Keeps what is on the bench for the next visit, with its program when
    /// that is its own. A project that came by a link and is only being
    /// looked at is not kept: what the person had before is still theirs,
    /// and still there the next time.
    pub(crate) fn keep(&mut self) {
        let project = &self.sim.opened.project;
        self.visit.here = is_as_it_came(self.visit.linked.as_ref(), project);
        if !self.visit.here {
            store::save(project);
            self.keep_program();
        }
    }

    /// Copies the link that takes anyone to the public page of a project.
    pub(crate) fn copy_link(&mut self, ctx: &egui::Context, at: &Repository) {
        let link = at.to_share();
        ctx.copy_text(link.clone());
        let copied = tr("Link copied:", "Link copiado:");
        self.tell(&format!("{copied} {link}"));
    }

    /// Copies the HTML that puts the bench of a project in another page.
    pub(crate) fn copy_embed(&mut self, ctx: &egui::Context, at: &Repository) {
        ctx.copy_text(at.embed(&self.sim.opened.project.name));
        self.tell(tr(
            "Copied. Paste it where your site takes HTML.",
            "Copiado. Cole onde o seu site aceita HTML.",
        ));
    }

    /// The page says what is on the bench. It is called after the project,
    /// so a tab and a bookmark of a link say what they open. And its address
    /// names the project too: the link, while the project that came by it is
    /// there as it came, and nothing once the bench is something else. So
    /// the address can be copied and sent on, a reload shows the same
    /// project again, and a reload never puts it over what the person built
    /// since.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn page(&mut self) {
        use eframe::wasm_bindgen::JsValue;
        let Some(window) = web_sys::window() else {
            return;
        };
        let name = &self.sim.opened.project.name;
        if *name != self.visit.titled {
            self.visit.titled.clone_from(name);
            if let Some(page) = window.document() {
                page.set_title(&format!("{name} · Protobench"));
            }
        }
        let Some(linked) = &self.visit.linked else {
            return;
        };
        if self.visit.pending.is_some() {
            return;
        }
        let wanted = match (&linked.repository, &self.visit.example) {
            _ if !self.visit.here => None,
            (Some(at), _) => Some(format!("?open={at}")),
            (None, example) => example.as_ref().map(|name| format!("?example={name}")),
        };
        if wanted == self.visit.addressed {
            return;
        }
        let (Ok(path), Ok(history)) = (window.location().pathname(), window.history()) else {
            return;
        };
        let address = match &wanted {
            Some(query) => format!("{path}{query}"),
            None => path,
        };
        let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&address));
        self.visit.addressed = wanted;
    }

    /// The bench to be looked at and played with, and nothing more: it turns,
    /// comes nearer, a button on it is held down and a switch flipped.
    /// Nothing is picked up, put down or asked about. Answers the room the
    /// labels take as well.
    pub(crate) fn look(&mut self, ui: &mut Ui) -> (Glass, Vec<Rect>) {
        let whole = self.view_of_all(ui.max_rect());
        let glass = self.look_around(ui, whole);
        self.current(ui, None);
        self.stores(ui, None);
        self.sound(ui);
        self.pin_names(ui);
        let notes = self.notes_on_bench(ui, true);
        let taken = self.tags(ui, None, notes);
        (glass, taken)
    }

    /// The same with nothing written over it: what is on the bench, and a hand
    /// that turns it and presses what can be pressed. `whole` is what a double
    /// click goes back to.
    pub(crate) fn look_around(&mut self, ui: &mut Ui, whole: Camera) -> Glass {
        let rect = ui.max_rect();
        let response = ui.interact(rect, Id::unique("looked at"), Sense::click_and_drag());
        let aspect = rect.width() / rect.height().max(1.0);
        let mut camera = *self.camera.get_or_insert(whole);
        self.whole_rect = rect;
        // What is not shown is not there for a hand either.
        let away = self.away();
        let ray = move |camera: &Camera, at: Pos2| {
            let at = (at - rect.min) / rect.size();
            camera.ray(glam::Vec2::new(at.x, at.y), aspect)
        };
        let slack = Camera::spread(11.0, rect.height());
        let under = |at: Pos2| {
            let thing = self.sim.scene.point(&ray(&camera, at), slack);
            thing.filter(|thing| !away.contains(thing))
        };
        // A finger that lifts is nowhere any more, and what it tapped still
        // has a place.
        let tapped = response
            .interact_pointer_pos()
            .filter(|_| response.clicked());
        self.pointed = response.hover_pos().or(tapped).and_then(under);
        let origin = ui.input(|i| i.pointer.press_origin());
        let down = response.is_pointer_button_down_on();
        let (pressed, primary) = ui.input(|i| (i.pointer.any_pressed(), i.pointer.primary_down()));
        if down && pressed && primary {
            self.held = match origin.and_then(under) {
                Some(Thing::Part(part)) if self.sim.is_keypad(part) => {
                    // The key under the finger, and none between two.
                    let finger = origin.map(|at| ray(&camera, at));
                    let key = finger.and_then(|ray| self.sim.scene.key_at(part, &ray));
                    self.sim.key = key.unwrap_or(0);
                    key.map(|_| part)
                }
                Some(Thing::Part(part)) if self.sim.is_button(part) => Some(part),
                _ => None,
            };
        }
        let fingers = ui.input(egui::InputState::multi_touch);
        if !down || fingers.is_some() {
            self.held = None;
        }
        // A bench that a scenario goes through is in its hands.
        let is_free = self.sim.play.is_none();
        if response.clicked()
            && let Some((part, kind)) = self
                .pointed
                .filter(|_| is_free)
                .and_then(|thing| carry::flips(&self.sim, thing))
        {
            self.set(part, kind);
        }
        (self.carry, self.grabbed, self.asked) = (None, None, None);

        // Two fingers slide the desk, one of them alone turns it, and a
        // button that is held keeps it still.
        if let Some(fingers) = fingers.filter(|_| response.hovered() || response.dragged()) {
            let slide = fingers.translation_delta;
            camera.pan(glam::Vec2::new(slide.x, slide.y), rect.height());
            self.flight = None;
        } else if self.held.is_none() && response.dragged() {
            let drag = response.drag_delta();
            let drag = glam::Vec2::new(drag.x, drag.y);
            let slides = camera.is_from_above()
                || ui.input(|i| i.modifiers.shift)
                || !response.dragged_by(egui::PointerButton::Primary);
            if slides {
                camera.pan(drag, rect.height());
            } else {
                camera.orbit(drag);
            }
            self.flight = None;
        }
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            camera.zoom((scroll * 0.0025).exp() * pinch);
            if scroll != 0.0 {
                self.flight = None;
            }
        }
        if response.double_clicked() {
            // Back to where everything shows.
            self.flight = Some(whole);
        }
        if let Some(there) = self.fly(ui, camera, false) {
            camera = there;
        }
        self.camera = Some(camera);
        let can_press = |thing: Thing| match thing {
            Thing::Part(part) => self.sim.is_button(part),
            _ => false,
        };
        let plays = |thing: Thing| can_press(thing) || carry::flips(&self.sim, thing).is_some();
        if is_free && self.pointed.is_some_and(plays) && !response.dragged() {
            ui.set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        if self.held.is_some() || response.dragged() {
            ui.ctx().request_repaint();
        }
        self.draw(ui, &camera)
    }

    /// Whether whoever is here has no account, and came to see a project.
    pub(crate) fn is_visitor(&self) -> bool {
        self.visit.here && self.github.account.is_none()
    }

    /// With no account, a project that came by a link is shown and runs: its
    /// name and whose it is, the bench to look at and play with, what it says
    /// and how it sounds, and how to connect an account to build on it.
    pub(crate) fn visiting(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let narrow = rect.width() < NARROW;
        // As it was in the last picture: the press that is the first click
        // may already let it be heard in this one.
        if ui.input(|i| i.pointer.any_pressed()) {
            self.visit.sound.waited = self.visit.sound.waits;
        }
        self.visit.sound.waits = self.speaker.is_held_back();
        let (glass, _) = self.look(ui);
        let ctx = ui.ctx().clone();

        let mut panels = vec![self.visited(&ctx, glass)];
        let below = if narrow { EDGE + BAR } else { EDGE };
        let run = egui::Area::new(Id::unique("visit transport"))
            .anchor(Align2::CENTER_TOP, vec2(0.0, below))
            .show(&ctx, |ui| self.run_alone(ui, glass));
        self.visit.run = run.response.rect.width();
        panels.push(run.response.rect);
        // On a phone each has a line of its own.
        let tools = if narrow { below + BAR } else { EDGE };
        let shown = egui::Area::new(Id::unique("visit tools"))
            .anchor(Align2::RIGHT_TOP, vec2(-EDGE, tools))
            .show(&ctx, |ui| self.visit_tools(ui, glass, narrow));
        panels.push(shown.response.rect);
        let below = if narrow { tools + BAR } else { below + BAR };
        egui::Area::new(Id::unique("visit status"))
            .anchor(Align2::CENTER_TOP, vec2(0.0, below))
            .interactable(false)
            .show(&ctx, |ui| self.status(ui, glass, glass.whole.width()));

        // One thing at a time comes from below, and connecting before any.
        let asked = self.visit.connecting || self.github.code.is_some();
        let serial = self.talk.open && !asked;
        let hands = self.shows_hands(narrow) && !(narrow && (asked || serial));
        let wide = rect.width() - 2.0 * EDGE;
        if hands {
            let (at, offset, size) = if narrow {
                let size = vec2(wide.min(WIDEST), rect.height() * 0.45);
                (Align2::CENTER_BOTTOM, vec2(0.0, -EDGE), size)
            } else {
                let size = vec2(HANDS, rect.height() - 2.0 * EDGE - BAR);
                (Align2::RIGHT_TOP, vec2(-EDGE, EDGE + BAR), size)
            };
            let shown = egui::Area::new(Id::unique("visit hands"))
                .anchor(at, offset)
                .show(&ctx, |ui| self.hands(ui, glass, size));
            panels.push(shown.response.rect);
        } else {
            self.visit.pressed = None;
        }
        if serial {
            // Beside the controls, where they are.
            let aside = if hands { HANDS + EDGE } else { 0.0 };
            let tall = (rect.height() * 0.4).clamp(200.0, 300.0);
            let size = vec2((wide - aside).min(WIDEST), tall);
            let shown = egui::Area::new(Id::unique("visit serial"))
                .anchor(Align2::CENTER_BOTTOM, vec2(-aside / 2.0, -EDGE))
                .show(&ctx, |ui| self.monitor(ui, glass, size));
            panels.push(shown.response.rect);
        }
        if !(serial || narrow && hands) {
            let wide = (rect.width() - 64.0).min(400.0);
            let shown = egui::Area::new(Id::unique("visit connect"))
                .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -28.0))
                .show(&ctx, |ui| self.visit_connects(ui, glass, wide, asked));
            panels.push(shown.response.rect);
        } else if !(crate::guest::is_hosted() || narrow && self.visit.sound.waits) {
            // Its place is taken, and there is still a way to it. A sound that
            // waits for a click says so there, and there was none yet.
            let below = if narrow { tools } else { EDGE + BAR };
            let shown = egui::Area::new(Id::unique("visit connect small"))
                .anchor(Align2::LEFT_TOP, vec2(EDGE, below))
                .show(&ctx, |ui| {
                    glass.panel(ui, 14, egui::Margin::symmetric(8, 6), |ui| {
                        self.connect_to_build(ui, theme::FINGER);
                    });
                });
            panels.push(shown.response.rect);
        }
        self.panels = panels;
    }

    /// Whether there is anything to press or to turn, and it shows: from the
    /// start where there is room beside the bench.
    fn shows_hands(&self, narrow: bool) -> bool {
        hands::has_any(&self.sim.opened.project) && self.visit.hands.unwrap_or(!narrow)
    }

    /// What the project is called, whose it is, and its link.
    fn visited(&mut self, ctx: &egui::Context, glass: Glass) -> Rect {
        let project = self.sim.opened.project.clone();
        let at = project.repository.as_deref();
        let at = at.and_then(|at| Repository::parse(at).ok());
        let wide = glass.whole.width();
        let room = if wide < NARROW {
            wide - 124.0
        } else {
            // Up to the bar of the run, which is in the middle.
            ((wide - self.visit.run) / 2.0 - EDGE - 8.0 - 116.0).min(350.0)
        };
        let shown = egui::Area::new(Id::unique("visited"))
            .anchor(Align2::LEFT_TOP, vec2(EDGE, EDGE))
            .show(ctx, |ui| {
                let t = theme::of(ui);
                glass.panel(ui, 14, egui::Margin::symmetric(8, 6), |ui| {
                    ui.horizontal(|ui| {
                        ui.set_height(34.0);
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.vertical(|ui| {
                            ui.set_max_width(room.max(96.0));
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add_space(1.0);
                            let name = RichText::new(&project.name).font(theme::bold(13.0));
                            ui.add(egui::Label::new(name.color(t.ink)).truncate());
                            let author = project.author.as_deref();
                            let author = author.unwrap_or(tr("anonymous", "anônimo"));
                            let open = tr("Open", "Aberto");
                            let text = format!("{open} · {} · {author}", project.license.spdx());
                            let text = RichText::new(text).font(theme::regular(11.0));
                            ui.add(egui::Label::new(text.color(t.ink_dim)).truncate());
                        });
                        ui.add_space(6.0);
                        if let Some(at) = &at {
                            let page = tr("Its repository on GitHub", "O repositório no GitHub");
                            if theme::icon_button(ui, icon::NEXT, page, false).clicked() {
                                ui.ctx().open_url(OpenUrl::new_tab(at.page()));
                            }
                            let copy = tr("Copy the link", "Copiar o link");
                            if theme::icon_button(ui, icon::SHARE, copy, false).clicked() {
                                self.copy_link(ui.ctx(), at);
                            }
                        }
                        language::button(ui, glass, |ui| self.offers.choice(ui));
                    });
                });
            });
        shown.response.rect
    }

    /// What opens what there is to turn and what the board says, and the
    /// loudspeaker.
    fn visit_tools(&mut self, ui: &mut Ui, glass: Glass, narrow: bool) {
        let project = &self.sim.opened.project;
        let (any, voice) = (hands::has_any(project), hands::has_a_voice(project));
        let t = theme::of(ui);
        glass.panel(ui, 14, egui::Margin::symmetric(8, 6), |ui| {
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                ui.spacing_mut().item_spacing.x = 4.0;
                if any {
                    let name = tr("Controls", "Controles");
                    let on = self.shows_hands(narrow) && !(narrow && self.talk.open);
                    if theme::drawn_button(ui, name, on, sliders).clicked() {
                        self.visit.hands = Some(!on);
                        if narrow && !on {
                            self.talk.open = false;
                        }
                        self.visit.connecting &= !narrow || on;
                    }
                }
                for (id, plots) in [("monitor", false), ("plotter", true)] {
                    let Some(action) = feature::action(id) else {
                        continue;
                    };
                    let on = self.talk.open && self.talk.plots == plots;
                    let sign = |painter: &Painter, at, ink| action.sign.paint(painter, at, ink);
                    if theme::drawn_button(ui, action.called().0, on, sign).clicked() {
                        (self.talk.open, self.talk.plots) = (!on, plots);
                        self.visit.connecting &= on;
                    }
                }
                if !voice {
                    return;
                }
                if self.visit.sound.waits && !self.muted {
                    // Any click lets it be heard, and this is one.
                    let hear = tr("Click to hear it", "Clique para ouvir");
                    theme::button_as_tall(ui, 30.0, hear, t.accent, |painter, at, ink| {
                        speaker(painter, at, ink, false);
                    });
                    return;
                }
                let muted = self.muted;
                let name = if muted {
                    tr("Turn the sound on", "Ligar o som")
                } else {
                    tr("Turn the sound off", "Desligar o som")
                };
                let draw = |painter: &Painter, at, ink| speaker(painter, at, ink, muted);
                if theme::drawn_button(ui, name, !muted, draw).clicked() && !self.visit.sound.waited
                {
                    self.muted = !muted;
                }
            });
        });
    }

    /// The card that says what a visit is, and how to build: or, once that
    /// was asked for, what it takes.
    fn visit_connects(&mut self, ui: &mut Ui, glass: Glass, wide: f32, asked: bool) {
        let t = theme::of(ui);
        glass.panel(ui, 18, if asked { 22 } else { 14 }, |ui| {
            ui.set_width(wide);
            if crate::guest::is_hosted() {
                crate::guest::hosted(ui);
                return;
            }
            if asked {
                self.connecting(ui);
                let look = tr("Keep looking", "Continuar olhando");
                if self.github.code.is_none() && ui.link(look).clicked() {
                    self.visit.connecting = false;
                }
                return;
            }
            ui.spacing_mut().item_spacing.y = 8.0;
            let looking = tr(
                "You are looking at a project someone shared. Turn it around, press its \
                 buttons. To change it, or to build your own, connect your GitHub.",
                "Você está olhando um projeto que alguém compartilhou. Gire, aperte os \
                 botões. Para mudar algo, ou montar o seu, conecte seu GitHub.",
            );
            ui.label(RichText::new(looking).color(t.ink_dim));
            self.connect_to_build(ui, 28.0);
        });
    }

    fn connect_to_build(&mut self, ui: &mut Ui, tall: f32) {
        let ink = theme::of(ui).ink;
        let connect = tr("Connect to build", "Conectar para montar");
        let sign = |painter: &Painter, at, ink| {
            let font = theme::icons(15.0);
            painter.text(at, Align2::CENTER_CENTER, icon::SHARE, font, ink);
        };
        if theme::button_as_tall(ui, tall, connect, ink, sign).clicked() {
            self.visit.connecting = true;
        }
    }
}

/// Two sliders, one over the other.
fn sliders(painter: &Painter, middle: Pos2, ink: Color32) {
    for (down, at) in [(-3.5, 3.0), (3.5, -3.0)] {
        let y = middle.y + down;
        let line = egui::Rangef::new(middle.x - 7.5, middle.x + 7.5);
        painter.hline(line, y, egui::Stroke::new(1.5, ink));
        painter.circle_filled(pos2(middle.x + at, y), 2.8, ink);
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Theme, Vec2};
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_project::Kind;

    use super::*;
    use crate::app::tests::picture;

    type Window = Harness<'static, App>;

    /// Somebody with no account, who came by a link to one of the examples.
    fn visit(example: &str, size: Vec2, theme: Theme) -> Window {
        let example = crate::EXAMPLES.iter().find(|e| e.firmware == example);
        let example = example.unwrap();
        let mut opened = Opened::read(example.project, |_| Ok(example.hex.to_owned())).unwrap();
        opened.project.repository = Some("grace/shared".to_owned());
        let mut harness = Harness::builder()
            .with_size(size)
            .with_theme(theme)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(|cc| {
                let project = opened.project.clone();
                let mut app = App::new(cc, opened).unwrap();
                (app.visit.linked, app.visit.here) = (Some(project), true);
                app.github.account = None;
                // As it is in a browser.
                app.muted = true;
                app
            });
        // On any computer it gets as far.
        harness.state_mut().sim.budget = f64::INFINITY;
        harness.run_steps(8);
        harness
    }

    fn shows(harness: &Window, name: &str) -> bool {
        harness.query_all_by_label(name).next().is_some()
    }

    fn press(harness: &mut Window, name: &str) {
        harness.get_by_label(name).click();
        harness.run_steps(3);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_visit_sounds_until_it_is_muted() {
        let (off, on) = (
            tr("Turn the sound off", "Desligar o som"),
            tr("Turn the sound on", "Ligar o som"),
        );
        let hear = tr("Click to hear it", "Clique para ouvir");
        let mut harness = visit("melody.hex", vec2(1000.0, 648.0), Theme::Dark);
        // There is a silence between two notes, and it is not to be taken for
        // one of the whole.
        let heard = |harness: &mut Window| {
            let mut most = 0;
            for _ in 0..40 {
                harness.run_steps(1);
                most = most.max(harness.state().speaker.playing().len());
            }
            most
        };
        assert_eq!(heard(&mut harness), 1);
        press(&mut harness, off);
        assert_eq!(heard(&mut harness), 0);
        press(&mut harness, on);
        assert_eq!(heard(&mut harness), 1);

        // Where the browser holds it back it says so, and the click that lets
        // it be heard does not mute it.
        harness.state_mut().speaker.is_held_back = true;
        harness.run_steps(2);
        picture(&mut harness, "visit-hushed.png");
        let at = harness.get_by_label(hear).rect().center();
        harness.hover_at(at);
        harness.drag_at(at);
        harness.run_steps(1);
        harness.state_mut().speaker.is_held_back = false;
        harness.run_steps(2);
        harness.drop_at(at);
        harness.run_steps(2);
        assert!(!shows(&harness, hear) && shows(&harness, off));
        assert_eq!(heard(&mut harness), 1);

        // With no project being visited, what is behind the gate is silent.
        harness.state_mut().visit.here = false;
        harness.run_steps(2);
        assert_eq!(heard(&mut harness), 0);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_visitor_turns_what_there_is_to_turn_and_changes_nothing_of_it() {
        let mut harness = visit("talk.hex", vec2(1360.0, 748.0), Theme::Light);
        let kept = crate::store::kept::project();
        let slider = harness.get_by_role(egui::Role::Slider).rect();
        let end = slider.right_center() - vec2(1.0, 0.0);
        harness.hover_at(end);
        harness.drag_at(end);
        harness.run_steps(2);
        harness.drop_at(end);
        // The board sees it, and says so.
        press(&mut harness, tr("Serial monitor", "Monitor serial"));
        harness.run_steps(90);
        let app = harness.state();
        let turned = app.sim.opened.project.parts.iter().map(|part| part.kind);
        let mut turned = turned.filter_map(|kind| match kind {
            Kind::Potentiometer { turn, .. } => Some(turn),
            _ => None,
        });
        assert!(turned.next().unwrap() > 0.98);
        assert!(app.sim.heard.said().contains("The knob is at 10"));
        assert!(app.visit.here);
        assert_eq!(crate::store::kept::project(), kept);
        picture(&mut harness, "visit-serial.png");
        // It is not asked which board it is that talks.
        assert!(!shows(&harness, tr("Real board", "Real")));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_button_and_a_key_are_held_from_their_controls() {
        let mut harness = visit("safe.hex", vec2(1360.0, 748.0), Theme::Dark);
        let is_key = |harness: &Window| {
            let sim = &harness.state().sim;
            let parts = 0..sim.opened.project.parts.len();
            let held = parts.into_iter().any(|part| sim.is_held(part));
            held.then_some(sim.key)
        };
        assert_eq!(is_key(&harness), None);
        let at = harness.get_by_label("KP1, 5").rect().center();
        harness.hover_at(at);
        harness.drag_at(at);
        harness.run_steps(3);
        picture(&mut harness, "visit-keys.png");
        assert_eq!(is_key(&harness), Some(5));
        harness.drop_at(at);
        harness.run_steps(3);
        assert_eq!(is_key(&harness), None);
        // With the controls put away none is left held.
        press(&mut harness, tr("Close", "Fechar"));
        assert!(!shows(&harness, "KP1, 5"));
        press(&mut harness, tr("Controls", "Controles"));
        assert!(shows(&harness, "KP1, 5"));
    }

    /// Every panel of a visit is in the window whole, and over no other: at
    /// the heights that are left under a bar of the site.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn nothing_of_a_visit_is_cut_or_covered_at_any_width() {
        let (serial, plotter) = (
            tr("Serial monitor", "Monitor serial"),
            tr("Serial plotter", "Plotter serial"),
        );
        let connect = tr("Connect to build", "Conectar para montar");
        let apart = |harness: &Window, when: &str| {
            let app = harness.state();
            for (n, panel) in app.panels.iter().enumerate() {
                let whole = app.whole_rect;
                assert!(whole.contains_rect(*panel), "{when}: {n} {panel:?}");
                for (m, other) in app.panels.iter().enumerate().skip(n + 1) {
                    let is_over = panel.shrink(0.5).intersects(other.shrink(0.5));
                    assert!(!is_over, "{when}: {n} {panel:?} and {m} {other:?}");
                }
            }
            for slider in harness.query_all_by_role(egui::Role::Slider) {
                let at = slider.rect();
                let is_whole = app.panels.iter().any(|panel| panel.contains_rect(at));
                assert!(is_whole, "{when}: a control at {at:?} is cut");
            }
        };
        for (size, theme) in [
            (vec2(1360.0, 748.0), Theme::Dark),
            (vec2(1000.0, 648.0), Theme::Light),
            (vec2(390.0, 708.0), Theme::Dark),
        ] {
            for example in ["parking.hex", "filter.hex", "crossing.hex"] {
                let mut harness = visit(example, size, theme);
                let name = format!("visit-{}-{}", example.trim_end_matches(".hex"), size.x);
                apart(&harness, &name);
                assert!(shows(&harness, connect), "{name}");
                picture(&mut harness, &format!("{name}.png"));
                if size.x < NARROW {
                    press(&mut harness, tr("Controls", "Controles"));
                    assert!(harness.state().shows_hands(true));
                    apart(&harness, &format!("{name}, its controls"));
                    assert!(shows(&harness, connect), "{name}, its controls");
                    picture(&mut harness, &format!("{name}-hands.png"));
                }
                press(&mut harness, serial);
                apart(&harness, &format!("{name}, its serial port"));
                press(&mut harness, plotter);
                harness.run_steps(60);
                apart(&harness, &format!("{name}, its plotter"));
                assert!(shows(&harness, connect), "{name}, its plotter");
                picture(&mut harness, &format!("{name}-plot.png"));
                // Whoever wants to connect gets the whole card.
                press(&mut harness, connect);
                assert!(shows(
                    &harness,
                    tr("Connect your GitHub", "Conecte seu GitHub")
                ));
                apart(&harness, &format!("{name}, connecting"));
            }
        }
    }

    fn crossing() -> Project {
        let mut project =
            Project::read(include_str!("../../../examples/crossing/crossing.json")).unwrap();
        project.repository = Some("grace/crossing".to_owned());
        project
    }

    #[test]
    fn a_link_asks_for_a_copy_only_in_so_many_words() {
        for query in ["?open=ada/lamp&remix", "open=ada/lamp&remix&x=1"] {
            assert!(asks_for_a_copy(query), "{query}");
        }
        for query in [
            "",
            "?",
            "?open=ada/remix",
            "?open=ada/lamp&remixed",
            "?x=remix",
        ] {
            assert!(!asks_for_a_copy(query), "{query}");
        }
    }

    #[test]
    fn a_link_names_one_of_ours() {
        assert_eq!(example_in("?example=crossing"), Some("crossing"));
        assert_eq!(example_in("lang=pt&example=dimmer&x"), Some("dimmer"));
        for query in ["", "?", "?open=ada/lamp", "?examples=crossing", "?example"] {
            assert_eq!(example_in(query), None, "{query}");
        }
    }

    /// The gallery is built with no Protobench at hand, so it has a list of
    /// its own of what ours are called and say: `scripts/gallery-ours.json`.
    #[test]
    fn the_gallery_has_each_example_as_it_is_here() {
        let list = include_str!("../../../scripts/gallery-ours.json");
        let list: serde_json::Value = serde_json::from_str(list).unwrap();
        let there = list["examples"].as_array().unwrap();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert_eq!(there.len(), EXAMPLES.len());
        for (there, example) in there.iter().zip(&EXAMPLES) {
            let called = example.slug();
            assert_eq!(there["example"], called);
            assert_eq!(there["name"], serde_json::json!(example.name), "{called}");
            assert_eq!(there["about"], serde_json::json!(example.about), "{called}");
            let file = there["file"].as_str().unwrap();
            let file = root.join(file);
            let text = std::fs::read_to_string(&file).unwrap();
            assert!(text == example.project, "{called} is not {file:?}");
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn one_of_ours_opens_by_a_link_to_anyone_until_something_is_built_on_it() {
        let gate = tr("Connect your GitHub", "Conecte seu GitHub");
        let build_on_it = tr("Connect to build", "Conectar para montar");
        let mut harness = crate::app::tests::window(vec2(1360.0, 860.0), Theme::Dark);
        harness.run_steps(4);
        harness.state_mut().github.disconnect();
        // On any computer it gets as far.
        harness.state_mut().sim.budget = f64::INFINITY;
        harness.run_steps(4);
        assert!(shows(&harness, gate));
        let kept = store::kept::project();
        let before = harness.state().sim.opened.clone();

        // One that is not there says so, and the bench stays as it was.
        harness.state_mut().open_ours("toaster");
        harness.run_steps(3);
        let said = harness.state().said.clone().unwrap().0;
        assert!(shows(&harness, &said) && shows(&harness, gate), "{said}");
        assert_eq!(harness.state().sim.opened, before);

        // One that is shows whole and runs, with no account.
        harness.state_mut().open_ours("parking-sensor");
        harness.run_steps(10);
        picture(&mut harness, "visit-ours.png");
        let app = harness.state();
        assert_eq!(app.sim.opened.project.parts.len(), parking().parts.len());
        assert_eq!(app.sim.error, None);
        assert!(app.visit.here);
        assert!(shows(&harness, build_on_it) && !shows(&harness, gate));
        let whose = harness.query_all_by_label_contains("· 3D New Era AI");
        assert_eq!(whose.count(), 1);
        assert_eq!(store::kept::project(), kept);

        // What is built on it is the person's, and is kept.
        let mut mine = harness.state().sim.opened.clone();
        mine.project.name = "Mine now".to_owned();
        harness.state_mut().exchange(mine);
        harness.state_mut().keep();
        assert!(!harness.state().visit.here);
        assert_ne!(store::kept::project(), kept);
    }

    fn parking() -> Project {
        Project::read(include_str!("../../../examples/parking/parking.json")).unwrap()
    }

    #[test]
    fn a_project_that_came_by_a_link_is_a_visit_until_something_is_built_on_it() {
        let linked = crossing();
        assert!(is_as_it_came(Some(&linked), &linked));
        // No link, no visit; and another project on the bench is not one.
        assert!(!is_as_it_came(None, &linked));
        let blink = Opened::blink().unwrap().project;
        assert!(!is_as_it_came(Some(&linked), &blink));

        // Playing with it is still looking: a knob turned, a switch flipped.
        let mut played = linked.clone();
        played.parts.push(protobench_project::Part {
            id: "S9".to_owned(),
            kind: Kind::Switch { closed: false },
            legs: vec![
                protobench_project::Terminal::parse("j1").unwrap(),
                protobench_project::Terminal::parse("j2").unwrap(),
            ],
            stand: None,
            turn: 0,
            name: None,
            locked: false,
            notes: Vec::new(),
        });
        let with_switch = played.clone();
        played.parts.last_mut().unwrap().kind = Kind::Switch { closed: true };
        assert!(is_as_it_came(Some(&with_switch), &played));

        // Building is not: a part more, a part less, another name.
        assert!(!is_as_it_came(Some(&linked), &with_switch));
        let mut less = linked.clone();
        less.parts.pop();
        assert!(!is_as_it_came(Some(&linked), &less));
        let mut renamed = linked.clone();
        renamed.name = "Mine now".to_owned();
        assert!(!is_as_it_came(Some(&linked), &renamed));
        // Nor is the same circuit kept somewhere else: that one is a copy
        // someone published as theirs.
        let mut copy = linked.clone();
        copy.repository = Some("ada/crossing".to_owned());
        assert!(!is_as_it_came(Some(&linked), &copy));
    }
}
